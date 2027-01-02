//! What a task tree wants: a subtask that starts only after the pass of its
//! fan-out step, the end of that step when each subtask ended, the news of a
//! failed subtask for the agent of the step, and the cleanup that the end of
//! a parent owes its subtasks.

use tracing::{info, warn};

use ariadne_core::{AttentionReason, SessionStatus, TaskStatus};
use ariadne_store::{AgentSession, SessionFilter, Task};

use crate::agents::prompts;

use super::{SPAWN_RETRY_BUDGET, Scheduler};

/// What the agent of a fan-out step has still to hear of its subtasks.
#[derive(Default)]
struct News {
    /// One text for each thing to say.
    texts: Vec<String>,
    /// The key of each failure among them, which the turn confirms.
    failures: Vec<String>,
    /// The quiet subtasks among them.
    quiet: Vec<String>,
}

impl Scheduler {
    /// Whether subtask `task` has still to wait for the pass of its fan-out
    /// step: it starts only while its parent is `in_progress` on that step
    /// and waits for its subtasks (goal-and-task-lifecycle, "Start of a
    /// subtask"). A task with no parent waits for none.
    pub(super) async fn waits_for_pass(&self, task: &Task) -> anyhow::Result<bool> {
        let Some(parent) = self.store.parent_of(task).await? else {
            return Ok(false);
        };
        Ok(parent.status() != TaskStatus::InProgress
            || !parent.waits_for_subtasks()
            || parent.step != task.parent_step)
    }

    /// What the end of `task` owes its tree. A subtask that ended can end the
    /// fan-out step of its parent, and a failed one is news for the agent of
    /// that step. A parent that is `finished` or `cancelled` takes the
    /// agents and the worktrees of its subtasks down, and no branch
    /// (repositories-branches-and-worktrees, "Removal at the end of a
    /// parent").
    pub(super) async fn tree_ended(&mut self, task: &Task) -> anyhow::Result<()> {
        if matches!(task.status(), TaskStatus::Finished | TaskStatus::Cancelled) {
            self.quiet_subtasks_told.remove(&task.id);
            let remove = self.launcher.cfg.live_settings().delete_merged_worktrees;
            for id in self.store.tree_task_ids(&task.id).await?.iter().skip(1) {
                self.starts.forget(id);
                if let Err(error) = self.launcher.cleanup_task(id, remove, false, false).await {
                    warn!(task = %id, %error, "the cleanup of a subtask failed");
                }
            }
        }
        let Some(parent) = self.store.parent_of(task).await? else {
            return Ok(());
        };
        // The worker of a far parent ends the steps of it.
        if parent.is_far() {
            return Ok(());
        }
        // The parent gets a pass of its own: a pass inside this one would
        // grow with the depth of the tree.
        if parent.status() == TaskStatus::InProgress {
            self.launcher.acp.wake_task(&parent.id);
        }
        Ok(())
    }

    /// One pass over a task that waits for its subtasks: the end of its step
    /// where each subtask ended, the start of each subtask that can start,
    /// and the news of each failed one for the agent of the step. That agent
    /// is never nudged and never relaunched for sitting idle
    /// (scheduler-attention-and-watchdogs, "Agent of a passed fan-out step").
    pub(super) async fn reconcile_waiting_parent(&mut self, task: &Task) -> anyhow::Result<()> {
        if let Some(ended) = self.store.end_fan_out_step(&task.id).await? {
            info!(task = %task.id, "each subtask ended, the fan-out step ends");
            self.launcher.acp.wake_task(&ended.id);
            return Ok(());
        }
        let Some(step) = task.step.clone() else {
            return Ok(());
        };
        for subtask in self.store.subtasks(&task.id).await? {
            if subtask.parent_step.as_deref() == Some(&step)
                && matches!(subtask.status(), TaskStatus::Pending | TaskStatus::Ready)
            {
                self.launcher.acp.wake_task(&subtask.id);
            }
        }
        let steps = self.store.task_steps(task).await?;
        let column = ariadne_store::agent_column(&steps, &step);
        let agents = self.store.list_task_agents(&task.id).await?;
        let Some(agent) = agents.iter().find(|agent| agent.step == column) else {
            return Ok(());
        };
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
        let of_agent = |s: &&AgentSession| s.task_agent_id.as_ref() == Some(&agent.id);
        let live = sessions
            .iter()
            .rev()
            .filter(of_agent)
            .find(|s| self.launcher.acp.is_running(&s.id));
        let mut given_up = self.store.task_orchestrator_given_up(&task.id).await?;
        // Only a sign of life after the mark takes it down: a wedged session
        // that the watchdog left in place is live too (needs-attention, "Clear
        // of the give-up mark").
        if let (Some(session), Some((at, _))) = (live, &given_up)
            && [&session.last_activity_at, &session.launched_at]
                .into_iter()
                .flatten()
                .any(|heard| heard > at)
        {
            self.store
                .clear_task_orchestrator_given_up(&task.id)
                .await?;
            given_up = None;
        }
        // Idle is not quiet here. Only a turn that never ends is watched.
        if let Some(session) = live
            && given_up.is_none()
            && !self.between_turns(session).await
        {
            let resume = prompts::orchestrator_wait_resume(task, &step);
            let situation = format!("waiting:{step}");
            if let Err(error) = self
                .check_session_quiet(session, situation, &resume, None)
                .await
            {
                warn!(task = %task.id, error = %format!("{error:#}"), "the wedged orchestrator did not start again");
                let budget = format!("orchestrator:{}", task.id);
                self.orchestrator_start_failed(task, &agent.id, &budget)
                    .await;
            }
            return Ok(());
        }
        // The orchestrator that could not start is started no more: the task
        // keeps its wait, and one item tells the user.
        if live.is_none() && given_up.is_some() {
            self.one_orchestrator_alarm(task, &agent.id).await;
            return Ok(());
        }
        if self.subtask_news(task, &step).await?.texts.is_empty() {
            return Ok(());
        }
        let session = match live {
            Some(session) => {
                // A turn is under way or owed: its end wakes a pass, and that
                // pass reads what the turn confirmed.
                if self.launcher.acp.owes_turn(&session.id).await == Some(true) {
                    return Ok(());
                }
                session.clone()
            }
            None => {
                let budget = format!("orchestrator:{}", task.id);
                if let Some(last) = sessions.iter().rev().find(of_agent)
                    && self.spent_on_a_dead_launch(&agent.id, &budget, last)
                    && self
                        .orchestrator_start_failed(task, &agent.id, &budget)
                        .await
                {
                    return Ok(());
                }
                if self.task_held(task, true, None).await? {
                    return Ok(());
                }
                info!(task = %task.id, column = %step, "a subtask has news, resuming the agent of the step");
                match self.launcher.start_step_agent(task, agent).await {
                    Ok(session) => session,
                    Err(error) => {
                        warn!(task = %task.id, error = %format!("{error:#}"), "the agent of the fan-out step did not start");
                        self.orchestrator_start_failed(task, &agent.id, &budget)
                            .await;
                        return Ok(());
                    }
                }
            }
        };
        // Read again under the lock: a turn that ended since the first read
        // can have confirmed some of it (needs-attention, "Fresh read of the
        // confirmed list").
        let _news = self.launcher.acp.subtask_news_lock(&task.id).await;
        let news = self.subtask_news(task, &step).await?;
        if news.texts.is_empty() {
            return Ok(());
        }
        let sent = self.launcher.acp.send_subtask_news(
            &session.id,
            task.id.clone(),
            news.failures,
            news.texts.join("\n\n"),
        );
        if self.handed(&session, sent) {
            let told = self.quiet_subtasks_told.entry(task.id.clone());
            told.or_default().extend(news.quiet);
        }
        Ok(())
    }

    /// What the agent of fan-out step `step` of `task` has still to hear: each
    /// failed subtask whose failure no turn confirmed, each squash that the
    /// worktree of the task cannot take (hosts, "News of a blocked merge"), and
    /// each subtask that went quiet and was not told since. A failed subtask
    /// with a scheduled retry is no news: the retry has a notice of its own
    /// (scheduler-attention-and-watchdogs, "Silence during a scheduled retry").
    async fn subtask_news(&mut self, task: &Task, step: &str) -> anyhow::Result<News> {
        let mut news = News::default();
        for failure in self.store.untold_subtask_failures(task).await? {
            let id = &failure.subtask.id;
            if self.store.auto_retry_due_at(id).await?.is_some() {
                continue;
            }
            let reason = failure.reason.as_deref();
            let text = prompts::subtask_failed_notice(&failure.subtask, reason);
            news.texts.push(text);
            news.failures.push(failure.transition);
        }
        for blocked in self.store.untold_blocked_landings(task).await? {
            let reason = blocked.reason.as_deref();
            let text = prompts::blocked_merge_notice(&blocked.subtask, reason);
            news.texts.push(text);
            news.failures.push(blocked.transition);
        }
        let mut quiet = self.store.subtasks(&task.id).await?;
        quiet.retain(|subtask| {
            subtask.is_stalled()
                && subtask.status() == TaskStatus::InProgress
                && subtask.parent_step.as_deref() == Some(step)
        });
        let told = self.quiet_subtasks_told.entry(task.id.clone()).or_default();
        told.retain(|id| quiet.iter().any(|subtask| &subtask.id == id));
        for subtask in quiet.iter().filter(|subtask| !told.contains(&subtask.id)) {
            news.texts.push(prompts::subtask_quiet_notice(subtask));
            news.quiet.push(subtask.id.clone());
        }
        if told.is_empty() {
            self.quiet_subtasks_told.remove(&task.id);
        }
        Ok(news)
    }

    /// Count a start of the orchestrator of waiting task `task` that came to
    /// nothing, and say whether it was the last one: the daemon then starts
    /// that agent no more, and the task keeps its wait
    /// (scheduler-attention-and-watchdogs, "Given-up orchestrator of a waiting
    /// task").
    async fn orchestrator_start_failed(
        &mut self,
        task: &Task,
        agent_id: &str,
        budget: &str,
    ) -> bool {
        let alarm = self.one_orchestrator_alarm(task, agent_id).await;
        let failures = self.spawn_failures.entry(budget.to_string()).or_insert(0);
        *failures += 1;
        if *failures < SPAWN_RETRY_BUDGET {
            return false;
        }
        self.spawn_failures.remove(budget);
        warn!(task = %task.id, "retry budget exhausted, the orchestrator of the waiting task starts no more");
        if let Err(error) = self
            .store
            .set_task_orchestrator_given_up(&task.id, false)
            .await
        {
            warn!(task = %task.id, %error, "the give-up mark of the orchestrator was not written");
        }
        if let Some(alarm) = alarm {
            let _ = self
                .store
                .set_session_attention(&alarm, AttentionReason::Disconnected)
                .await;
        }
        true
    }

    /// Leave one session of agent `agent_id` of waiting task `task` that can
    /// say that its orchestrator does not start, and answer which one. Each
    /// attempt that failed leaves a row: one that never launched, or one that
    /// died without a word. The liveness sweep can raise an alarm of its own on
    /// each of them (scheduler-attention-and-watchdogs, "One alarm however
    /// deaths were noticed"). A session that was heard from and then lost its
    /// agent is news of its own, and keeps what it says.
    async fn one_orchestrator_alarm(&self, task: &Task, agent_id: &str) -> Option<String> {
        let mut sessions = self
            .store
            .list_sessions(SessionFilter {
                task_id: Some(task.id.clone()),
                ..Default::default()
            })
            .await
            .ok()?;
        sessions.retain(|s| s.task_agent_id.as_deref() == Some(agent_id));
        let disconnected =
            |s: &&AgentSession| s.attention_reason() == Some(AttentionReason::Disconnected);
        let alarm = sessions.iter().find(disconnected).or(sessions.last())?;
        for session in sessions
            .iter()
            .filter(|s| s.launched_at.is_none() || s.died_on_arrival())
        {
            if session.status().is_live() {
                let _ = self
                    .store
                    .set_session_status(&session.id, SessionStatus::Exited)
                    .await;
            }
            if session.id != alarm.id && disconnected(&session) {
                let _ = self.store.clear_session_attention(&session.id).await;
            }
        }
        Some(alarm.id.clone())
    }
}
