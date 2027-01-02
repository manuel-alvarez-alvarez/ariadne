//! What a task wants, by status: its dependencies watched while it waits, the
//! agent of its current column from `ready` to the last column, and the
//! cleanup its ending owes.

use std::ops::ControlFlow;

use tracing::{debug, info, warn};

use ariadne_core::{
    Actor, AttentionReason, GoalStatus, PromptKind, Seat, SessionStatus, TaskStatus,
};
use ariadne_store::{
    AgentSession, GoalStep, MergeConflict, SessionFilter, Store, StoreError, Task, TaskAgent,
    TaskTransition,
};

use crate::agents::prompts;
use crate::launcher::{self, StepWork};

use super::SPAWN_RETRY_BUDGET;
use super::starts::{Item, Rank, Start};

/// What one agent of the current step of a task works, and the key of its
/// briefing for the entry into that step.
struct PartWork<'a> {
    work: StepWork<'a>,
    agent: &'a TaskAgent,
    entry: String,
}

/// The reads of one pass that each agent of the current step shares.
struct TaskPass<'a> {
    task: &'a Task,
    steps: &'a [GoalStep],
    transitions: &'a [TaskTransition],
    sessions: &'a [AgentSession],
}

/// Why a task starts on the branches of its unfinished upstreams
/// (goal-and-task-lifecycle, "Reason of a stacked start"): each one by title
/// and branch.
fn stacked_start(upstreams: &[Task]) -> String {
    let named: Vec<String> = upstreams
        .iter()
        .map(|upstream| format!("\"{}\" ({})", upstream.title, upstream.branch))
        .collect();
    format!(
        "every upstream passed review; the task starts on their branches: {}",
        named.join(", ")
    )
}

/// The upstreams a task starts stacked on (goal-and-task-lifecycle, "Start on
/// the upstream branches"): every dependency that has not finished, once each
/// of them stands in the last column of its workflow. `None` while one has
/// still to pass its review, where one runs on a host or in another repository,
/// whose branch is not in this task's repository, where every one finished, or
/// where the workflow of one does not end in a `request-merged` column: such a
/// task waits for every upstream to finish.
pub(crate) async fn stacked_upstreams(
    store: &Store,
    task: &Task,
) -> Result<Option<Vec<Task>>, StoreError> {
    let unfinished = store.task_dependencies_unfinished(&task.id).await?;
    if unfinished.is_empty()
        || unfinished
            .iter()
            .any(|upstream| upstream.is_far() || upstream.repo_id != task.repo_id)
    {
        return Ok(None);
    }
    for id in store.list_task_dependencies(&task.id).await? {
        let upstream = store.get_task(&id).await?;
        let steps = store.task_steps(&upstream).await?;
        let Some(last) = steps.last() else {
            return Ok(None);
        };
        if !upstream.keeps_request(last) {
            return Ok(None);
        }
        if upstream.status() != TaskStatus::Finished
            && (upstream.status() != TaskStatus::InProgress
                || upstream.step.as_ref() != Some(&last.id))
        {
            return Ok(None);
        }
    }
    Ok(Some(unfinished))
}

/// Each branch in conflict and its files, for the log.
fn named(conflicts: &[MergeConflict]) -> String {
    let named: Vec<String> = conflicts
        .iter()
        .map(|conflict| format!("{} on {}", conflict.branch, conflict.files.join(", ")))
        .collect();
    named.join("; ")
}

/// Why a request column waits (workflows): its request opens once every
/// upstream request has merged.
const UPSTREAM_WAIT: &str = "waits for every upstream request to merge";

impl super::Scheduler {
    pub(super) async fn reconcile_task(&mut self, task_id: &str) -> anyhow::Result<()> {
        let task = self.store.get_task(task_id).await?;
        let goal = self.store.task_goal(&task).await?;
        if goal.status() != GoalStatus::Active {
            return Ok(());
        }
        // The task of a pull request operation has no branch, no worktree
        // of its own and no column to walk: the request's pass owns its
        // session and its ending (reviewing-a-request).
        if self.store.task_pull_request(&task.id).await?.is_some() {
            return Ok(());
        }
        // A far task runs on its host (hosts): the far task worker sends it
        // there and mirrors it. This daemon manages dependencies.
        if task.is_far() {
            return Box::pin(self.reconcile_far(task)).await;
        }
        // The branch is only followed while somebody is working on it.
        // Finished and cancelled tasks are let go by the cleanup below, but a
        // failed one keeps its worktree — a user can retry it — and until one
        // does there is nobody committing on its branch to report.
        if !launcher::worth_following(&task) {
            self.launcher.branches.unwatch(&task.id);
        }
        // Heap-allocate the large branch future. Dependency reconciliation
        // can poll this method recursively, so its inline state multiplies on
        // the stack even when a different branch owns the current task.
        Box::pin(self.reconcile_steps(task)).await
    }

    /// One pass over a stepped task: the dependencies it waits on, the column
    /// it is in and the one agent of that column, and the cleanup its ending
    /// owes.
    async fn reconcile_steps(&mut self, mut task: Task) -> anyhow::Result<()> {
        if task.status().is_terminal() {
            self.starts.forget(&task.id);
            self.store.set_task_wait(&task.id, None).await?;
        }
        // A subtask starts only after the pass of its fan-out step.
        if matches!(task.status(), TaskStatus::Pending | TaskStatus::Ready)
            && Box::pin(self.waits_for_pass(&task)).await?
        {
            return Ok(());
        }
        match task.status() {
            TaskStatus::Finished => {
                // Post-merge cleanup (idempotent), then wake dependents.
                // Worktrees and the branch go by default; set
                // delete_merged_worktrees = false to keep merged work around
                // for inspection. The agent whose `complete_step` finished
                // the task ends its turn before its kill, and the worktree
                // goes once it is gone.
                self.launcher
                    .cleanup_task(
                        &task.id,
                        self.launcher.cfg.live_settings().delete_merged_worktrees,
                        self.launcher.cfg.live_settings().delete_merged_branches,
                        true,
                    )
                    .await?;
                // The request this task opened, if it has one, is nobody's
                // to keep now — but nothing else tells the scheduler that:
                // a task finishing publishes only its own change, never the
                // request's, so without this its own end would otherwise
                // wait on the periodic tick to notice.
                if let Some(pull) = self.store.pull_request_of_task(&task.id).await? {
                    self.reconcile_pull_request(&pull.id).await;
                }
                for dependent in self.dependents_of(&task, true).await? {
                    Box::pin(self.reconcile_task(&dependent)).await?;
                }
                return Box::pin(self.tree_ended(&task)).await;
            }
            TaskStatus::Failed | TaskStatus::Cancelled => {
                // A dependent started on this task's branch ends with it.
                self.wake_dependents(&task, true).await?;
                // Kill leftover agents; always keep worktrees and branch — a
                // failed or cancelled task may hold uncommitted work worth
                // salvaging, and a failed one may be retried into it. A
                // failed task's agent ends its turn first, as a finished
                // one's does; a cancel is the user's, and kills at once.
                let let_turn_end = task.status() == TaskStatus::Failed;
                self.launcher
                    .cleanup_task(&task.id, false, false, let_turn_end)
                    .await?;
                return Box::pin(self.tree_ended(&task)).await;
            }
            TaskStatus::Pending => {
                // A dependency that ended without finishing is never going
                // to, so neither is the wait on it: the task ends too, naming
                // what stopped it, and the user can retry it once the
                // dependency has landed. Only the terminal endings count — a
                // dependency retried and working again is one this task can
                // still wait for. A goal being cancelled never reaches here:
                // its tasks are cancelled by `reconcile_goal`, and this pass
                // returns above as soon as the goal is no longer active.
                if self.fail_blocked(&task).await? {
                    return Ok(());
                }
                // A task whose upstreams all keep a request starts once each
                // of them has passed its review, on their branches
                // (goal-and-task-lifecycle, "Start on the upstream branches").
                let reason = if self.store.task_dependencies_merged(&task.id).await? {
                    info!(task = %task.id, "dependencies finished, task ready");
                    None
                } else if let Some(upstreams) = stacked_upstreams(&self.store, &task).await? {
                    info!(task = %task.id, "every upstream passed review, task ready on their branches");
                    Some(stacked_start(&upstreams))
                } else {
                    // A task that was ready and waited for a host waits for
                    // its dependencies again.
                    self.store.set_task_wait(&task.id, None).await?;
                    return Ok(());
                };
                task = self
                    .store
                    .transition_task(
                        &task.id,
                        TaskStatus::Ready,
                        Actor::Daemon,
                        reason.as_deref(),
                        None,
                    )
                    .await?;
            }
            // A task that waits for its host ends as one that waits for its
            // dependencies does.
            TaskStatus::Ready
                if self.store.task_unplaced(&task.id).await?
                    && self.fail_blocked(&task).await? =>
            {
                return Ok(());
            }
            // A task started on its upstream branches ends as a waiting one
            // does when one of them fails or is cancelled.
            TaskStatus::InProgress => {
                if self.fail_blocked(&task).await? {
                    return Ok(());
                }
                // A task that reaches its request column has passed its
                // review, which can start the tasks waiting on it.
                let steps = self.store.task_steps(&task).await?;
                if steps.last().is_some_and(|last| {
                    task.step.as_ref() == Some(&last.id) && task.keeps_request(last)
                }) {
                    self.wake_dependents(&task, false).await?;
                }
            }
            _ => {}
        }
        if task.status() == TaskStatus::Ready && Box::pin(self.wait_for_dependencies(&task)).await?
        {
            return Ok(());
        }
        // The host of a task that names none is chosen now, when it can start
        // (hosts). The task comes back here once this daemon is its host.
        if task.status() == TaskStatus::Ready && self.store.task_unplaced(&task.id).await? {
            self.launcher.placements.ask(&task.id);
            return Ok(());
        }
        if task.status() == TaskStatus::Ready {
            let portable = self.launcher.cfg.portable.clone();
            let _admission = portable.admission.read().await;
            if !self.launcher.cfg.portable.allows_task(&task.id) {
                return Ok(());
            }
            if self.task_held(&task, true, None).await? {
                return Ok(());
            }
            // A task starts on its first column and walks every one of them,
            // so each needs its agent before the first is started. The store
            // refuses a staffing that leaves one out once the goal runs, and
            // the approval of a plan and a retry refuse by name; what reaches here
            // unstaffed is a task a database from before workflows carried
            // (0023). It fails naming the column rather than spending its
            // launch budget on an agent that is not there, and the retry is
            // refused until the orchestrator staffs it.
            let unstaffed = self.store.unstaffed_columns(&task).await?;
            if !unstaffed.is_empty() {
                let reason = format!(
                    "no agent on column {}; staff it with update_task and retry",
                    unstaffed.join(", ")
                );
                warn!(task = %task.id, columns = %unstaffed.join(", "), "a column has no agent, failing the task before it starts");
                self.store
                    .transition_task(
                        &task.id,
                        TaskStatus::Failed,
                        Actor::Daemon,
                        Some(&reason),
                        None,
                    )
                    .await?;
                return Ok(());
            }
            // A stacked start cuts the branch from the base and merges every
            // upstream branch into it. One that conflicts starts the task all
            // the same: the agent of its first column merges it
            // (goal-and-task-lifecycle, "Conflict of the upstream branches").
            let branches: Vec<String> = self
                .store
                .task_dependencies_unfinished(&task.id)
                .await?
                .into_iter()
                .map(|upstream| upstream.branch)
                .collect();
            let conflicts = if branches.is_empty() {
                Vec::new()
            } else {
                self.launcher.merge_into_task(&task, &branches).await?
            };
            if !conflicts.is_empty() {
                warn!(task = %task.id, conflicts = %named(&conflicts), "upstream branches conflict, the agent of the first column merges them");
            }
            task = self
                .store
                .start_first_step_in_conflict(&task.id, &conflicts)
                .await?;
        }
        if task.status() != TaskStatus::InProgress {
            return Ok(());
        }
        // The agent passed the step, and the user has the next word: no agent
        // of the task has work until then.
        if task.waits_for_approval() {
            return self.launcher.end_waiting_agents(&task.id).await;
        }
        // The agent passed its fan-out step, and the subtasks have the work:
        // the daemon ends the step when each of them ended.
        if task.waits_for_subtasks() {
            return Box::pin(self.reconcile_waiting_parent(&task)).await;
        }
        let steps = self.store.task_steps(&task).await?;
        if steps.is_empty() {
            return self.run_without_workflow(&task).await;
        }
        let step = steps
            .iter()
            .find(|s| Some(&s.id) == task.step.as_ref())
            .ok_or_else(|| anyhow::anyhow!("task has no current column"))?;
        // A merged request is the request column's to act on, which moves
        // the task on (workflows).
        if task.pr_url.is_some() && Box::pin(self.merge_ended(&task)).await? {
            return Ok(());
        }
        // The task was read before its transitions, and an agent completing
        // its column in between moves the task on: the newest entry is then
        // the next column's, and briefing the column read above on it would
        // spend the next column's briefing on the agent that just left it.
        // The move wakes a pass of its own, which reads both afresh.
        let transitions = self.store.list_task_transitions(&task.id).await?;
        let entry = transitions
            .last()
            .ok_or_else(|| anyhow::anyhow!("step has no entry transition"))?;
        if !entry.enters(&step.id) {
            return Ok(());
        }
        if task.keeps_request(step)
            && task.pr_url.is_none()
            && Box::pin(self.hold_request(&task, &step.id, &entry.id)).await?
        {
            return Ok(());
        }
        // A switch of a seat of this task is under way, and wakes a pass at
        // its end.
        let Some(_seats) = self.launcher.acp.try_seats(&task.id) else {
            return Ok(());
        };
        // A column with `session:` is worked by the agent of the column it
        // names, in that agent's session, and a parallel step by the agent of
        // each member that has not ended (workflows).
        let agents = self.store.list_task_agents(&task.id).await?;
        let agent_of = |column: &str| {
            agents
                .iter()
                .find(|a| a.step == column)
                .ok_or_else(|| anyhow::anyhow!("column {column} has no agent"))
        };
        let mut works = Vec::new();
        if step.is_parallel() {
            let members = self.store.task_members(&task.id).await?;
            for part in &step.members {
                if members.iter().any(|m| m.id == part.id && m.runs()) {
                    works.push(PartWork {
                        work: StepWork { step, part },
                        agent: agent_of(&part.id)?,
                        entry: ariadne_store::member_entry(&entry.id, &part.id),
                    });
                }
            }
        } else {
            works.push(PartWork {
                work: StepWork { step, part: step },
                agent: agent_of(ariadne_store::agent_column(&steps, &step.id))?,
                entry: entry.id.clone(),
            });
        }
        let sessions = self
            .store
            .list_sessions(SessionFilter {
                task_id: Some(task.id.clone()),
                ..Default::default()
            })
            .await?;
        // Only the current column's agent is owed anything: a flag another
        // column's agent still carries says nothing anybody has to act on.
        // An explainer reads beside the columns, and owns its flag
        // (explanations).
        for session in &sessions {
            if !works
                .iter()
                .any(|part| session.task_agent_id.as_ref() == Some(&part.agent.id))
                && session.seat() != Some(Seat::Explainer)
                && session.attention_reason().is_some()
            {
                self.store.clear_session_attention(&session.id).await?;
            }
        }
        // The agent of a task that waited for the user ends with its turn, and
        // work handed to it now would end with it. The end of it wakes a pass,
        // which starts the agent again on this entry.
        works.retain(|part| {
            !sessions.iter().any(|s| {
                s.task_agent_id.as_ref() == Some(&part.agent.id)
                    && self.launcher.acp.is_kill_held(&s.id)
            })
        });
        // A column that has no agent up, or whose agent has not had its
        // briefing yet, starts here: a held host starts it once the hold
        // lifts. An agent at work on its column goes on, and so does one
        // that has its briefing in its queue.
        let mut ready = Vec::new();
        let mut starting = Vec::new();
        for part in works {
            let live = sessions.iter().rev().find(|s| {
                s.task_agent_id.as_ref() == Some(&part.agent.id)
                    && self.launcher.acp.is_running(&s.id)
            });
            let starts = match live {
                Some(session) => {
                    !self.starts.has_entry(&task.id, &part.entry, session)
                        && !self.store.step_briefed(&part.entry).await?
                }
                None => true,
            };
            match starts {
                true => starting.push((part, live)),
                false => ready.push((part, live)),
            }
        }
        // The task has one waiting reason, so its members ask for their starts
        // one after the other, up to the first that is held.
        if starting.is_empty() && !ready.is_empty() {
            self.task_held(&task, false, None).await?;
        }
        let pass = TaskPass {
            task: &task,
            steps: &steps,
            transitions: &transitions,
            sessions: &sessions,
        };
        // One member that fails to start stops no other one: the first error
        // is the answer of the pass, after each member had its turn.
        let mut outcome = Ok(());
        let parts = ready.into_iter().map(|part| (false, part));
        for (starts, (part, live)) in parts.chain(starting.into_iter().map(|part| (true, part))) {
            if starts
                && self
                    .task_held(&task, true, live.map(|s| s.id.as_str()))
                    .await?
            {
                break;
            }
            match Box::pin(self.reconcile_part(&pass, &part, live)).await {
                Ok(ControlFlow::Continue(())) => {}
                // The budget of the launches ran out, and the task failed.
                Ok(ControlFlow::Break(())) => return Ok(()),
                Err(error) => outcome = outcome.and(Err(error)),
            }
        }
        outcome
    }

    /// One pass over one agent of the step that a task is on: start it where
    /// it has no live session, hand it the briefing of the entry once, and
    /// nudge it when it goes quiet. `Break` where the task failed.
    async fn reconcile_part(
        &mut self,
        pass: &TaskPass<'_>,
        PartWork { work, agent, entry }: &PartWork<'_>,
        live: Option<&AgentSession>,
    ) -> anyhow::Result<ControlFlow<()>> {
        let TaskPass {
            task,
            steps,
            transitions,
            sessions,
        } = *pass;
        let StepWork { step, part } = *work;
        let launched = live.is_none();
        let session = match live {
            Some(session) => {
                // Up and reporting: what earlier attempts at starting this
                // agent spent of the task's budget comes back here rather
                // than at the launch that started it.
                self.spent_on_a_dead_launch(&agent.id, &task.id, session);
                session.clone()
            }
            None => {
                // An agent that came up and was never heard from spends an
                // attempt like a launch that never got off the ground.
                // Without that, a CLI that exits the moment it starts — a
                // dialog nobody answered, a folder it will not open — is a
                // task that starts an agent every tick for as long as its
                // goal is active, and says so to nobody.
                if let Some(last) = sessions
                    .iter()
                    .rev()
                    .find(|s| s.task_agent_id.as_ref() == Some(&agent.id))
                {
                    if last.attention_reason() == Some(AttentionReason::Exhausted) {
                        return Ok(ControlFlow::Continue(()));
                    }
                    if self.spent_on_a_dead_launch(&agent.id, &task.id, last)
                        && self
                            .record_spawn_failure(
                                &task.id,
                                "its agent stopped as soon as it started",
                            )
                            .await
                    {
                        return Ok(ControlFlow::Break(()));
                    }
                }
                info!(task = %task.id, column = %part.id, "the column has no live agent, starting one");
                match self.launcher.start_step_agent(task, agent).await {
                    Ok(session) => session,
                    Err(e) => {
                        // The task still wants this agent and could not get
                        // one: the ended session is the thing the user has to
                        // look at.
                        self.flag_last_disconnected(task, &agent.id).await;
                        return Err(e);
                    }
                }
            }
        };
        if !self.store.step_briefed(entry).await? {
            // A fresh conversation on a column the task has visited before
            // has read nothing: it is briefed on the task first, then told
            // what the return says.
            let fresh = launched && !sessions.iter().any(|s| s.id == session.id);
            let (mut briefing, full) = self
                .launcher
                .column_entry_briefing(task, steps, *work, transitions, fresh)
                .await?;
            if let Some(brief) = agent.brief.as_ref().filter(|_| full) {
                briefing.push_str("\n\n");
                briefing.push_str(brief);
            }
            self.hand_entry(task, &session, entry, briefing, launched);
            return Ok(ControlFlow::Continue(()));
        }
        let resume = match step.fans_out() {
            true => prompts::orchestrator_step_resume(task, step),
            false => {
                prompts::agent_resume(prompts::template_for(PromptKind::AgentResume), task, part)
            }
        };
        if launched {
            // A turn that a stop of the daemon cut short can have lost the
            // conflict of the briefing, and a fresh conversation never had it
            // (workflows, "Conflict in a restarted column").
            let resume = match self.launcher.open_merge_conflicts(task, step).await? {
                Some(conflicts) => format!("{conflicts}\n\n{resume}"),
                None => resume,
            };
            // Whatever the user is owed comes back up with the agent
            // ([`Self::keep_waiting_user`]): starting the agent again is the
            // recovery for the agent, and no answer at all to a message
            // still waiting on them.
            self.keep_waiting_user(&session, None).await?;
            if sessions.iter().any(|s| s.id == session.id) {
                self.hand_nudge(&session, resume, PromptKind::AgentResume);
            } else {
                let resume = format!(
                    "{}\n\n{resume}",
                    self.launcher.step_first_briefing(task, part, "").await?
                );
                self.hand_prompt(&session, resume);
            }
        } else if !(task.pr_url.is_some() && session.status() == SessionStatus::Idle) {
            // An agent that keeps an open request waits on the forge between
            // its news (workflows): idle there is not quiet, and it is never
            // nudged for it. Only a turn that never ends is watched.
            self.check_session_quiet(
                &session,
                entry.clone(),
                &resume,
                Some(PromptKind::AgentResume),
            )
            .await?;
        }
        Ok(ControlFlow::Continue(()))
    }

    /// Keep the one agent of a task with no workflow at work: start it when it
    /// has no live session, brief it once, and nudge it when it goes quiet.
    /// The task has no column, so its agent's step calls end the task.
    async fn run_without_workflow(&mut self, task: &Task) -> anyhow::Result<()> {
        let transitions = self.store.list_task_transitions(&task.id).await?;
        let entry = transitions
            .last()
            .ok_or_else(|| anyhow::anyhow!("task has no entry transition"))?;
        if entry.to_status != "in_progress" {
            return Ok(());
        }
        let agent = self
            .store
            .list_task_agents(&task.id)
            .await?
            .into_iter()
            .next()
            .ok_or_else(|| anyhow::anyhow!("task has no agent"))?;
        // A switch of this seat is under way, and wakes a pass at its end.
        let Some(_seats) = self.launcher.acp.try_seats(&task.id) else {
            return Ok(());
        };
        let sessions = self
            .store
            .list_sessions(SessionFilter {
                task_id: Some(task.id.clone()),
                ..Default::default()
            })
            .await?;
        let live = sessions.iter().rev().find(|s| {
            s.task_agent_id.as_ref() == Some(&agent.id) && self.launcher.acp.is_running(&s.id)
        });
        let starts = match live {
            Some(session) => {
                !self.starts.has_entry(&task.id, &entry.id, session)
                    && !self.store.step_briefed(&entry.id).await?
            }
            None => true,
        };
        if self
            .task_held(task, starts, live.map(|s| s.id.as_str()))
            .await?
        {
            return Ok(());
        }
        let launched = live.is_none();
        let session = match live {
            Some(session) => {
                self.spent_on_a_dead_launch(&agent.id, &task.id, session);
                session.clone()
            }
            None => {
                if let Some(last) = sessions
                    .iter()
                    .rev()
                    .find(|s| s.task_agent_id.as_ref() == Some(&agent.id))
                {
                    if last.attention_reason() == Some(AttentionReason::Exhausted) {
                        return Ok(());
                    }
                    if self.spent_on_a_dead_launch(&agent.id, &task.id, last)
                        && self
                            .record_spawn_failure(
                                &task.id,
                                "its agent stopped as soon as it started",
                            )
                            .await
                    {
                        return Ok(());
                    }
                }
                info!(task = %task.id, "the task has no live agent, starting one");
                match self.launcher.start_step_agent(task, &agent).await {
                    Ok(session) => session,
                    Err(e) => {
                        self.flag_last_disconnected(task, &agent.id).await;
                        return Err(e);
                    }
                }
            }
        };
        if !self.store.step_briefed(&entry.id).await? {
            let mut briefing = self.launcher.task_first_briefing(task).await?;
            if let Some(brief) = &agent.brief {
                briefing.push_str("\n\n");
                briefing.push_str(brief);
            }
            self.hand_entry(task, &session, &entry.id, briefing, launched);
            return Ok(());
        }
        let resume = prompts::task_resume(task);
        if launched {
            self.keep_waiting_user(&session, None).await?;
            if sessions.iter().any(|s| s.id == session.id) {
                self.hand_nudge(&session, resume, PromptKind::AgentResume);
            } else {
                let resume = format!(
                    "{}\n\n{resume}",
                    self.launcher.task_first_briefing(task).await?
                );
                self.hand_prompt(&session, resume);
            }
        } else {
            self.check_session_quiet(
                &session,
                entry.id.clone(),
                &resume,
                Some(PromptKind::AgentResume),
            )
            .await?;
        }
        Ok(())
    }

    /// [`Self::held_back`] for a task that `starts` work on its column, in
    /// the session `live` where its agent is up.
    pub(super) async fn task_held(
        &mut self,
        task: &Task,
        starts: bool,
        live: Option<&str>,
    ) -> anyhow::Result<bool> {
        let place = (Rank::of_task(task), Item::Task(task.id.clone()));
        self.held_back(task, place, starts.then_some(Start::Work), live)
            .await
    }

    /// Hand the agent of a column the briefing of the entry `entry`. A column
    /// that an agent already up starts paces the next start, as the launch of
    /// an agent does.
    fn hand_entry(
        &mut self,
        task: &Task,
        session: &AgentSession,
        entry: &str,
        briefing: String,
        launched: bool,
    ) {
        let handed = self.launcher.acp.send_step(&session.id, entry, briefing);
        if !self.handed(session, handed) || self.starts.has_entry(&task.id, entry, session) {
            return;
        }
        self.starts.entry_handed(&task.id, entry, session);
        if !launched {
            self.launcher
                .cfg
                .load
                .agent_started(tokio::time::Instant::now());
        }
    }

    /// Count an attempt at giving this task an agent that came to nothing, and
    /// say whether that was the last one there was.
    ///
    /// `why` is what the task will carry if it was: a launch that could not be
    /// performed and an agent that died the moment it started are both a task
    /// nobody is coming back to, and the two are worth telling apart by the
    /// user reading it afterwards.
    pub(super) async fn record_spawn_failure(&mut self, task_id: &str, why: &str) -> bool {
        let failures = self.spawn_failures.entry(task_id.to_string()).or_insert(0);
        *failures += 1;
        if *failures < SPAWN_RETRY_BUDGET {
            return false;
        }
        warn!(task = %task_id, failures, why, "retry budget exhausted, failing task");
        let _ = self
            .store
            .transition_task(task_id, TaskStatus::Failed, Actor::Daemon, Some(why), None)
            .await;
        self.spawn_failures.remove(task_id);
        true
    }

    /// The sessions for this seat whose agent is still running, as the
    /// runtime answers for it. Their number decides whether to spawn.
    pub(super) async fn live_sessions(
        &self,
        goal_id: &str,
        task_id: Option<&str>,
        seat: Seat,
    ) -> anyhow::Result<Vec<AgentSession>> {
        let sessions = self
            .store
            .list_sessions(SessionFilter {
                goal_id: Some(goal_id.to_string()),
                task_id: task_id.map(str::to_string),
                live_only: true,
                ..Default::default()
            })
            .await?;
        let mut out = Vec::new();
        for s in sessions {
            if s.seat() == Some(seat) && self.launcher.session_process_alive(&s).await {
                out.push(s);
            }
        }
        Ok(out)
    }

    /// Send a ready task whose dependencies have not all finished back to
    /// `pending`, and say whether it was.
    ///
    /// A retry makes a task ready whatever its dependencies say: one that
    /// failed because its dependency failed is retried while that dependency,
    /// retried as well, is still at work. It waits in `pending` again, which
    /// starts it once they finish — or fails it again, naming the dependency,
    /// if one has ended unmerged. The next pass decides which, not this one:
    /// dependencies that move under it would otherwise bounce it between the
    /// two, a level deeper each time. Boxed by its caller, as
    /// `reconcile_task`'s future is already as large as a test thread's
    /// stack holds.
    async fn wait_for_dependencies(&self, task: &Task) -> anyhow::Result<bool> {
        if self.store.task_dependencies_merged(&task.id).await?
            || stacked_upstreams(&self.store, task).await?.is_some()
        {
            return Ok(false);
        }
        info!(task = %task.id, "retried before its dependencies finished, waiting for them");
        self.store
            .transition_task(
                &task.id,
                TaskStatus::Pending,
                Actor::Daemon,
                Some("waits for its dependencies to finish"),
                None,
            )
            .await?;
        Ok(true)
    }

    /// Hold a task's request column until every upstream finishes, then
    /// merge the base branch into a stacked task's branch before the
    /// column's agent starts, so its request shows only its own change
    /// (pull-requests, workflows). A base that conflicts is the column's agent
    /// to merge, and holds nothing. Answers whether the task waits.
    async fn hold_request(&self, task: &Task, step: &str, entry: &str) -> anyhow::Result<bool> {
        if !self
            .store
            .task_dependencies_unfinished(&task.id)
            .await?
            .is_empty()
        {
            self.store
                .set_task_wait(&task.id, Some(UPSTREAM_WAIT))
                .await?;
            debug!(task = %task.id, "the request column waits for its upstream requests to merge");
            return Ok(true);
        }
        if self.store.step_briefed(entry).await?
            || !self.store.task_started_stacked(&task.id).await?
        {
            return Ok(false);
        }
        let base = self.store.task_base_branch(task).await?;
        let conflicts = self
            .launcher
            .merge_into_task(task, std::slice::from_ref(&base))
            .await?;
        if !conflicts.is_empty() {
            warn!(task = %task.id, conflicts = %named(&conflicts), "the base branch conflicts, the agent of the request column merges it");
        }
        self.store
            .set_merge_conflicts(&task.id, step, &conflicts)
            .await?;
        Ok(false)
    }

    /// One pass over a far task (hosts). A merged one lets its dependents
    /// start. A pending one fails when a task it depends on ended unmerged.
    async fn reconcile_far(&mut self, task: Task) -> anyhow::Result<()> {
        match task.status() {
            TaskStatus::Finished | TaskStatus::Failed | TaskStatus::Cancelled => {
                for dependent in self.dependents_of(&task, false).await? {
                    Box::pin(self.reconcile_task(&dependent)).await?;
                }
                // The end of a far subtask is the business of its parent here,
                // as the end of a local one is (hosts, "End of a fan-out step
                // with far subtasks"). A parent on the worker is not.
                Box::pin(self.tree_ended(&task)).await?;
            }
            TaskStatus::Pending if !Box::pin(self.waits_for_pass(&task)).await? => {
                self.fail_blocked(&task).await?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Fail a pending task whose dependency ended without finishing, naming
    /// what stopped it. Answers whether it did.
    async fn fail_blocked(&self, task: &Task) -> anyhow::Result<bool> {
        let Some(blocker) = self.store.task_dependencies_blocked(&task.id).await? else {
            return Ok(false);
        };
        let reason = blocked_reason(&blocker);
        warn!(task = %task.id, dependency = %blocker.id, "dependency ended unfinished, failing task");
        if self.store.source_task_reference(&task.id).await?.is_some() {
            self.store.fail_source_dependency(&task.id, &reason).await?;
        } else {
            self.store
                .transition_task(
                    &task.id,
                    TaskStatus::Failed,
                    Actor::Daemon,
                    Some(&reason),
                    None,
                )
                .await?;
        }
        Ok(true)
    }

    /// The tasks waiting on `task`: pending ones, and with `started` also
    /// those ready to start on its branch or in progress there
    /// (goal-and-task-lifecycle, "Failure of a stacked task").
    async fn dependents_of(&self, task: &Task, started: bool) -> anyhow::Result<Vec<String>> {
        let mut out = Vec::new();
        for id in self.store.task_dependents(&task.id).await? {
            let candidate = self.store.get_task(&id).await?;
            let waits = match candidate.status() {
                TaskStatus::Pending => true,
                TaskStatus::Ready | TaskStatus::InProgress => started,
                _ => false,
            };
            if waits && (task.goal_id.is_none() || candidate.goal_id == task.goal_id) {
                out.push(candidate.id);
            }
        }
        Ok(out)
    }

    /// Reconcile the tasks waiting on `task` ([`Self::dependents_of`]). A
    /// dependent's own failure is its pass's to report, never this task's.
    async fn wake_dependents(&mut self, task: &Task, started: bool) -> anyhow::Result<()> {
        for dependent in self.dependents_of(task, started).await? {
            if let Err(e) = Box::pin(self.reconcile_task(&dependent)).await {
                warn!(task = %dependent, upstream = %task.id, error = %format!("{e:#}"), "reconciling a dependent failed");
            }
        }
        Ok(())
    }

    /// Put back on the agent that came up what a human still owes its work.
    ///
    /// `waiting_user` is nobody's flag but the user's: it says a person owes
    /// this task something — a message written to them — and putting the
    /// agent underneath back on its feet answers none of it. Both ways of
    /// doing that lose it all the same: a resume revives the row through
    /// `restart_session`, which drops its attention with everything else,
    /// and a spawn that had to start afresh leaves the flag on a row nobody
    /// looks at any more (`clear_superseded_attention`). So it goes back on
    /// the session that came up. `carried` is what the row that went down
    /// was flagged with, for the caller that has that row.
    ///
    /// A request that last read ready to merge is deliberately not read
    /// here any more: no attention item says that a request is ready
    /// (needs-attention, "Request that is ready to merge"), and this session's
    /// bare `ready` flag on its own says nothing about a current approval, an
    /// open review comment, a failing check or an unconfirmed mergeability.
    pub(super) async fn keep_waiting_user(
        &self,
        back: &AgentSession,
        carried: Option<AttentionReason>,
    ) -> anyhow::Result<()> {
        if carried.is_some_and(|reason| reason.is_for_the_user()) {
            info!(session = %back.id, seat = ?back.seat, "the agent is back on its feet and the user is still owed, raising it again");
            self.store
                .set_session_attention(&back.id, AttentionReason::WaitingUser)
                .await?;
        }
        Ok(())
    }

    /// Raise `disconnected` on the session that was last this agent's,
    /// whatever state it ended in. Best effort: this runs while another
    /// failure is being reported, and adds nothing to it if it fails too.
    async fn flag_last_disconnected(&self, task: &Task, agent_id: &str) {
        let Ok(sessions) = self
            .store
            .list_sessions(SessionFilter {
                task_id: Some(task.id.clone()),
                ..Default::default()
            })
            .await
        else {
            return;
        };
        if let Some(previous) = sessions
            .iter()
            .rev()
            .find(|s| s.task_agent_id.as_deref() == Some(agent_id))
        {
            warn!(task = %task.id, session = %previous.id, "starting the column's agent failed, flagging its last session disconnected");
            let _ = self
                .store
                .set_session_attention(&previous.id, AttentionReason::Disconnected)
                .await;
        }
    }
}

/// Why a task waiting on a dependency that ended is ending too: which
/// dependency it was, and how it ended.
fn blocked_reason(dependency: &Task) -> String {
    let ended = match dependency.status() {
        TaskStatus::Cancelled => "was cancelled",
        _ => "failed",
    };
    format!(
        "dependency \"{}\" ({}) {ended}",
        dependency.title,
        short_id(&dependency.id)
    )
}

/// An id as a person can read it back: 26-character ULIDs are unreadable in
/// full, and the tail is enough to tell two apart — the same shortening the
/// CLI's attention board and the UI show.
fn short_id(id: &str) -> String {
    match id.char_indices().nth_back(7) {
        Some((i, _)) if id.len() > 10 => format!("…{}", &id[i..]),
        _ => id.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launcher::previous_report;

    fn column(id: &str, ordinal: i64) -> ariadne_store::GoalStep {
        ariadne_store::GoalStep {
            goal_id: "01goal".into(),
            ordinal,
            id: id.into(),
            title: id.into(),
            description: String::new(),
            skills: "[]".into(),
            ranks: "[]".into(),
            session: None,
            gates: "[]".into(),
            subflow: None,
            members: Vec::new(),
        }
    }

    fn move_to(from: Option<&str>, to: &str, reason: &str) -> ariadne_store::TaskTransition {
        ariadne_store::TaskTransition {
            from_step: from.map(str::to_string),
            to_step: Some(to.to_string()),
            id: String::new(),
            task_id: "01task".into(),
            from_status: "in_progress".into(),
            to_status: "in_progress".into(),
            actor: "agent".into(),
            reason: Some(reason.into()),
            created_at: String::new(),
        }
    }

    /// A return to a column brings the report of the column before it, never
    /// the reason of the return; with no column before it, the report is empty.
    #[test]
    fn the_previous_report_is_the_last_forward_move_into_the_column() {
        let steps = [column("develop", 0), column("review", 1)];
        let transitions = [
            move_to(None, "develop", "start"),
            move_to(Some("develop"), "review", "The feature is committed."),
            move_to(Some("review"), "develop", "Fix the edge case."),
        ];
        assert_eq!(previous_report(&transitions, &steps, &steps[0]), "");
        let transitions = [
            move_to(Some("develop"), "review", "First report."),
            move_to(Some("review"), "develop", "Fix it."),
            move_to(Some("develop"), "review", "Second report."),
            move_to(Some("review"), "develop", "Fix it again."),
        ];
        assert_eq!(
            previous_report(&transitions, &steps, &steps[1]),
            "Second report."
        );
        // The entry itself is the return part's, never the previous report.
        let transitions = [
            move_to(Some("develop"), "review", "First report."),
            move_to(Some("review"), "develop", "Fix it."),
            move_to(Some("develop"), "review", "Second report."),
        ];
        assert_eq!(
            previous_report(&transitions, &steps, &steps[1]),
            "First report."
        );
    }

    fn dependency(title: &str, id: &str, status: &str) -> Task {
        Task {
            base_branch: None,
            landing: "merge".into(),
            wait: None,
            parent_id: None,
            parent_step: None,
            subtask_ordinal: None,
            issue_url: None,
            title_source: None,
            title_session_id: None,
            step: None,
            id: id.into(),
            goal_id: Some("01goal".into()),
            repo_id: "01repo".into(),
            title: title.into(),
            description: String::new(),
            status: status.into(),
            branch: "dep".into(),
            worktree_path: None,
            stalled: 0,
            merge_commit: None,
            pr_url: None,
            created_at: String::new(),
            updated_at: String::new(),
            host: None,
            far_goal_id: None,
            far_task_id: None,
            host_unreachable: 0,
            origin_task_id: None,
        }
    }

    /// A task that fails because its dependency ended carries which one and
    /// how, with the id shortened the way the board shows it.
    #[test]
    fn a_blocked_task_names_the_dependency_and_how_it_ended() {
        assert_eq!(
            blocked_reason(&dependency(
                "Build it",
                "01m0sktv47w6b8ze6xf4r9jr7c",
                "failed"
            )),
            "dependency \"Build it\" (…f4r9jr7c) failed"
        );
        assert_eq!(
            blocked_reason(&dependency("Ship it", "short", "cancelled")),
            "dependency \"Ship it\" (short) was cancelled"
        );
    }
}
