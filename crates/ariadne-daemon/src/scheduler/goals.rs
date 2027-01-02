//! What a goal wants, by status: an orchestrator while it is being planned, its
//! tasks while it is active, and nothing running once it is over.

use std::collections::HashSet;
use std::time::Instant;

use tracing::{info, warn};

use ariadne_core::{
    Actor, AttentionReason, GoalStatus, PromptKind, Seat, SessionStatus, TaskStatus,
};
use ariadne_store::{AgentSession, Goal, SessionFilter, Task, TaskFilter};

use crate::agents::prompts;

use super::{GOAL_DONE_REPEATS, GoalDone, SPAWN_RETRY_BUDGET};

impl super::Scheduler {
    pub(super) async fn reconcile_goal(&mut self, goal_id: &str) -> anyhow::Result<()> {
        let goal = self.store.get_goal(goal_id).await?;
        if !goal.status().is_terminal() && !self.launcher.cfg.portable.allows_goal(&goal.id) {
            return Ok(());
        }
        match goal.status() {
            // A goal in planning wants a live orchestrator session.
            GoalStatus::Planning => {
                if !goal.orchestrated {
                    return Ok(());
                }
                // A switch of this seat is under way, and wakes a pass at its end.
                let Some(_seats) = self.launcher.acp.try_seats(&goal.id) else {
                    return Ok(());
                };
                self.keep_orchestrator(&goal).await?;
                // An orchestrator has no task to flag: its session carries the
                // stall, which is the only place a goal still in planning has
                // to say that nothing is happening. But idle is the
                // orchestrator between turns, waiting on the user's answer to
                // whatever it last asked — that is not silence, so it is
                // never nudged and never flagged for it. A turn that never
                // ends is the one silence a planning orchestrator can have,
                // and that is still watched.
                for orchestrator in self
                    .live_sessions(goal_id, None, Seat::Orchestrator)
                    .await?
                {
                    if orchestrator.status() != SessionStatus::Running {
                        continue;
                    }
                    let template = prompts::template_for(PromptKind::OrchestratorResume);
                    let nudge = prompts::orchestrator_resume_briefing(template, &goal);
                    self.check_session_quiet(
                        &orchestrator,
                        goal.status.clone(),
                        &nudge,
                        Some(PromptKind::OrchestratorResume),
                    )
                    .await?;
                }
            }
            // A goal under way wants its orchestrator too. It is the one agent
            // that outlives its own hand-off: the user talks to it about work
            // already running, and the daemon has somebody to tell when a task
            // needs a decision no column's agent can make. What it is *not* under way
            // is quiet — an orchestrator with every task running has nothing
            // to do — so no watchdog nudges it here. It is woken by what
            // happened, and by nothing else.
            GoalStatus::Active => {
                if goal.orchestrated {
                    // A switch of this seat is under way, and wakes a pass at its end.
                    let Some(_seats) = self.launcher.acp.try_seats(&goal.id) else {
                        return Ok(());
                    };
                    self.keep_orchestrator(&goal).await?;
                    let tasks = self
                        .store
                        .list_tasks(TaskFilter {
                            goal_id: Some(goal.id.clone()),
                            status: None,
                        })
                        .await?;
                    self.tell_plan_started(&goal).await?;
                    self.tell_orchestrator(&goal, &tasks).await?;
                }
            }
            // Cancelled: tear everything down; tasks are cancelled on behalf
            // of the user who cancelled the goal.
            GoalStatus::Cancelled => {
                let tasks = self
                    .store
                    .list_tasks(TaskFilter {
                        goal_id: Some(goal.id.clone()),
                        status: None,
                    })
                    .await?;
                let live = self.live_task_ids(&goal.id).await;
                for task in &tasks {
                    if !task.status().is_terminal() && task.status() != TaskStatus::Failed {
                        let _ = self
                            .store
                            .transition_task(
                                &task.id,
                                TaskStatus::Cancelled,
                                Actor::User,
                                Some("goal cancelled"),
                                None,
                            )
                            .await;
                    }
                    if task.worktree_path.is_some() || live.contains(&task.id) {
                        self.remove_tasks_worktree(&task.id).await;
                    }
                }
                self.kill_goal_sessions(&goal.id).await;
            }
            // Nothing left to do, but the teardown is repeated rather than
            // assumed: the kill on the way in is a one-off, and anything that
            // puts a session back on its feet afterwards — a `resume` racing
            // the transition, a kill that did not take — would otherwise keep
            // an agent alive under a finished goal for ever, holding the
            // machine awake with it. Every other arm converges on each tick;
            // so does this one. Sessions are killed at most once in practice,
            // because a killed one is no longer live.
            //
            // A task's own worktree is removed the same way a cancelled
            // goal's is: a task failed or cancelled on its own while this
            // goal was still active kept its worktree for a retry that is no
            // longer coming, now the goal it belonged to is over
            // (repositories-branches-and-worktrees, "Removal at the end of a
            // goal"). A finished task has usually lost its worktree already, to
            // the per-task cleanup `reconcile_steps` ran on it (workflows); the
            // check below is what catches one a daemon restart raced past that,
            // and what stops a goal settled long ago from paying a worktree and
            // a session query, every task, every tick, for ever.
            GoalStatus::Completed => {
                let tasks = self
                    .store
                    .list_tasks(TaskFilter {
                        goal_id: Some(goal.id.clone()),
                        status: None,
                    })
                    .await?;
                let live = self.live_task_ids(&goal.id).await;
                for task in &tasks {
                    if task.worktree_path.is_some() || live.contains(&task.id) {
                        self.remove_tasks_worktree(&task.id).await;
                    }
                }
                self.kill_goal_sessions(&goal.id).await;
            }
        }
        Ok(())
    }

    /// Every task of this goal with a live session, by task id: one query
    /// for the whole goal rather than one per task, the same shape
    /// `reconcile_entities` reads to decide which terminal task of an active
    /// goal still needs a look.
    async fn live_task_ids(&self, goal_id: &str) -> std::collections::HashSet<String> {
        self.store
            .list_sessions(SessionFilter {
                goal_id: Some(goal_id.to_string()),
                live_only: true,
                ..Default::default()
            })
            .await
            .unwrap_or_default()
            .into_iter()
            .filter_map(|s| s.task_id)
            .collect()
    }

    /// Take a task's worktree down now the goal that owns it is over,
    /// whatever the task's own status is — never its branch, which
    /// `delete_merged_branches` only ever reaches through a merge
    /// (repositories-branches-and-worktrees, "Removal at the end of a goal").
    /// Idempotent, like [`crate::launcher::Launcher::cleanup_task`] itself: a
    /// goal that stays `cancelled` or `completed` calls this on a task again
    /// only while that task still has a worktree or a live session to account
    /// for.
    async fn remove_tasks_worktree(&self, task_id: &str) {
        let _ = self
            .launcher
            .cleanup_task(
                task_id,
                self.launcher.cfg.live_settings().delete_merged_worktrees,
                false,
                false,
            )
            .await;
    }

    /// Whether to have another go at starting this goal's orchestrator.
    ///
    /// Not for ever. `spawn_orchestrator` writes the session row before it
    /// launches, so an attempt that dies on the way leaves a `starting` row
    /// the liveness sweep retires and flags `disconnected` — and a goal in
    /// planning always wants an orchestrator, so a launch nothing on this
    /// machine can perform (a model the agent does not know, an agent that
    /// is not installed) would put a fresh alarm on the strip every tick, for
    /// ever. [`SPAWN_RETRY_BUDGET`] attempts is what it gets, the same budget
    /// a task's agents spend, out of the same map.
    ///
    /// What holds the daemon back afterwards is the alarm itself rather than
    /// the count, which is how a task retried out of `failed` gets a clean
    /// one: taking the flag down is the user saying they have dealt with what
    /// stopped it — resuming that session does exactly that
    /// (`restart_session`) — and the next pass starts again from zero. A
    /// spawn that never got as far as a row has nothing to raise and nothing
    /// to take down, so there the count alone holds it, until a daemon
    /// restart drops it with the rest of the map.
    async fn orchestrator_wanted(&mut self, goal: &Goal) -> bool {
        if self.spawn_failures.get(&goal.id).copied().unwrap_or(0) < SPAWN_RETRY_BUDGET {
            return true;
        }
        // A store that would not say leaves the pass concluding nothing.
        let Some(orchestrators) = self.orchestrator_sessions(&goal.id).await else {
            return false;
        };
        // Held on every pass that finds the daemon holding off, not only where
        // an attempt is counted: nothing is counted again once the budget is
        // out, and the sweep can still flag another of these dead rows on any
        // tick.
        self.one_alarm_between_them(&orchestrators).await;
        match alarm_row(&orchestrators) {
            Some(alarm) if alarm.attention_reason() == Some(AttentionReason::Disconnected) => false,
            None => false,
            _ => {
                info!(goal = %goal.id, "the orchestrator's alarm was dealt with; trying to start one again");
                self.spawn_failures.remove(&goal.id);
                true
            }
        }
    }

    /// Count an orchestrator spawn that did not get off the ground, and leave
    /// one row per goal saying anything about it.
    ///
    /// While the budget lasts nothing new is raised, the next pass being about
    /// to try again; when it runs out the alarm goes up on the row that is
    /// left, and the goal's own thread says why.
    async fn orchestrator_could_not_start(&mut self, goal: &Goal) {
        let failures = self.spawn_failures.entry(goal.id.clone()).or_insert(0);
        *failures += 1;
        let failures = *failures;
        let Some(orchestrators) = self.orchestrator_sessions(&goal.id).await else {
            return;
        };
        let Some(alarm) = self.one_alarm_between_them(&orchestrators).await else {
            return;
        };
        if failures < SPAWN_RETRY_BUDGET {
            return;
        }
        warn!(goal = %goal.id, session = %alarm, failures, "the orchestrator will not start, giving up");
        let _ = self
            .store
            .set_session_attention(&alarm, AttentionReason::Disconnected)
            .await;
        // Distinct from the flag above: that one is also what an ordinary
        // crash raises, and the liveness sweep may still resolve it on its
        // own. This mark is the budget actually running out — the
        // attention producer's own evidence that nothing automatic is
        // coming for this goal any more.
        let _ = self
            .store
            .set_goal_orchestrator_given_up(&goal.id, false)
            .await;
    }

    /// Leave one row of this goal saying anything about an orchestrator that
    /// will not start, and answer which row that is.
    ///
    /// The rows a failed attempt leaves are retired here rather than left for
    /// the liveness sweep to find: what the user has to see is an orchestrator
    /// that will not start, once, not a line per attempt. Two kinds of row are
    /// that same attempt — one that never launched, and one that came up and
    /// died without a word (scheduler-attention-and-watchdogs, "Death on
    /// arrival") — and the second of them is the sweep's as much as this
    /// pass's, since a dead agent is retired wherever the scheduler notices it
    /// first. So a sweep landing between two deaths raises an alarm of its own
    /// on a row this goal has already given up on, and it is taken down here. A
    /// session that was heard from and then lost its agent is news of its own,
    /// and the sweep's to tell.
    async fn one_alarm_between_them(&self, orchestrators: &[AgentSession]) -> Option<String> {
        let alarm = alarm_row(orchestrators).map(|s| s.id.clone())?;
        for session in orchestrators
            .iter()
            .filter(|s| s.launched_at.is_none() || s.died_on_arrival())
        {
            if session.status().is_live() {
                let _ = self
                    .store
                    .set_session_status(&session.id, SessionStatus::Exited)
                    .await;
            }
            if session.id != alarm
                && session.attention_reason() == Some(AttentionReason::Disconnected)
            {
                let _ = self.store.clear_session_attention(&session.id).await;
            }
        }
        Some(alarm)
    }

    /// The goal's orchestrator sessions, oldest first, or `None` when the store
    /// would not say — which is not the same as a goal that has none.
    async fn orchestrator_sessions(&self, goal_id: &str) -> Option<Vec<AgentSession>> {
        let sessions = self
            .store
            .list_sessions(SessionFilter {
                goal_id: Some(goal_id.to_string()),
                ..Default::default()
            })
            .await
            .ok()?;
        Some(
            sessions
                .into_iter()
                .filter(|s| s.seat() == Some(Seat::Orchestrator))
                .collect(),
        )
    }

    /// Make sure this goal has an orchestrator, whatever it is doing.
    ///
    /// One per goal, for the whole goal: the agent the user talks to, and the
    /// only one that holds the plan. A goal whose orchestrator has been heard
    /// from gives back whatever earlier attempts spent; one that has none gets
    /// another go, until [`Self::orchestrator_wanted`] says the budget is out.
    ///
    /// Heard from, rather than merely started, because a launch that works and
    /// an agent that runs are not the same thing. An agent that comes up and
    /// exits on a dialog nobody answered leaves the seat empty again within a
    /// tick, and a budget handed back at every launch is no budget at all: the
    /// goal starts an orchestrator every five seconds for as long as it lives,
    /// and nothing ever reaches the user, since the alarm each death raises is
    /// cleared by the replacement that dies the same way. So a death on
    /// arrival spends an attempt like a launch that never got off the ground,
    /// and ends the same way — one alarm, on one row, and the daemon stops.
    ///
    /// The caller holds the seats of the goal.
    async fn keep_orchestrator(&mut self, goal: &Goal) -> anyhow::Result<()> {
        let live = self
            .live_sessions(&goal.id, None, Seat::Orchestrator)
            .await?;
        if let Some(orchestrator) = live.first() {
            self.spent_on_a_dead_launch(&goal.id, &goal.id, orchestrator);
            // A live process is not by itself genuine recovery: the
            // watchdog's own exhausted-relaunch give-up
            // (`quiet::relaunch_wedged`) leaves a wedged session's process
            // running, silent, exactly as it was — and that same
            // still-live, still-silent session must not clear its own
            // give-up mark on every later pass that merely finds it still
            // there. Only a session that has reported *something* since
            // the mark was set — its own `last_activity_at` moved past
            // `orchestrator_given_up_at` — is the genuine progress that
            // answers for it.
            if let Some(given_up) = goal.orchestrator_given_up_at.as_deref()
                && orchestrator
                    .last_activity_at
                    .as_deref()
                    .is_some_and(|at| at > given_up)
            {
                let _ = self.store.clear_goal_orchestrator_given_up(&goal.id).await;
            }
            return Ok(());
        }
        let last = self
            .orchestrator_sessions(&goal.id)
            .await
            .and_then(|orchestrators| orchestrators.last().cloned());
        if last
            .as_ref()
            .is_some_and(|session| session.attention_reason() == Some(AttentionReason::Exhausted))
        {
            return Ok(());
        }
        if let Some(last) = &last
            && self.spent_on_a_dead_launch(&goal.id, &goal.id, last)
        {
            warn!(goal = %goal.id, session = %last.id, "the orchestrator came up and was never heard from");
            self.orchestrator_could_not_start(goal).await;
        }
        if !self.orchestrator_wanted(goal).await {
            return Ok(());
        }
        // The orchestrator that went away is put back on its feet, on the
        // conversation that holds the plan: a daemon restart takes every agent
        // down, and a fresh one would start the goal over from its briefing.
        // Not where the last launch died on arrival, though — a conversation
        // the agent will not reopen is no better the next time, so a fresh
        // orchestrator takes over from it.
        let resumable = last
            .as_ref()
            .is_some_and(|last| last.internal_session_id.is_some() && !last.died_on_arrival());
        let started = match resumable {
            true => {
                info!(goal = %goal.id, "resuming orchestrator");
                let template = prompts::template_for(PromptKind::OrchestratorResume);
                let text = prompts::orchestrator_resume_briefing(template, goal);
                self.launcher.resume_orchestrator(&goal.id, &text).await
            }
            false => {
                info!(goal = %goal.id, "spawning orchestrator");
                self.launcher.spawn_orchestrator(&goal.id).await
            }
        };
        if let Err(e) = started {
            self.orchestrator_could_not_start(goal).await;
            return Err(e);
        }
        let _ = self.store.clear_goal_orchestrator_given_up(&goal.id).await;
        Ok(())
    }

    /// Hand the live orchestrator the news that the user approved the plan
    /// (plan-documents), once. With no live one, the news waits for the next.
    async fn tell_plan_started(&mut self, goal: &Goal) -> anyhow::Result<()> {
        let Some(notice) = self.store.due_plan_notice(&goal.id).await? else {
            return Ok(());
        };
        let orchestrators = self
            .live_sessions(&goal.id, None, Seat::Orchestrator)
            .await?;
        if let Some(orchestrator) = orchestrators.first() {
            let text = prompts::plan_started_notice(&notice);
            let sent = self
                .launcher
                .acp
                .send_plan_notice(&orchestrator.id, goal.id.clone(), text);
            self.handed(orchestrator, sent);
        }
        Ok(())
    }

    /// Tell the orchestrator what its tasks need, once per situation —
    /// and again, whatever `goal_told` says, until every failure it names
    /// is actually confirmed.
    ///
    /// Three things it is woken for, and the text names whichever of them is
    /// true: a task that failed, a task that has gone quiet, and a goal with
    /// nothing left to do. Everything else is work in progress, which is
    /// exactly what the orchestrator delegated and has no business
    /// interrupting.
    ///
    /// Once per situation rather than once per pass, with one exception:
    /// `goal_told` is an in-memory cache of what was *handed off*, not of
    /// what actually reached a confirmed turn — a prompt whose write
    /// failed, or whose turn never finished before the connection it ran
    /// under ended, leaves the cache believing a failure was told that
    /// was not. So the cache alone never suppresses a resend while any
    /// currently failed task is still missing from
    /// `Goal::orchestrator_answered_failed_task_ids`: only once every one
    /// of them is actually confirmed does the identical situation stop
    /// being re-queued. Sent as a prompt to the live agent rather than as
    /// a resume, since the session is up and the user may be mid-
    /// conversation with it.
    async fn tell_orchestrator(&mut self, goal: &Goal, tasks: &[Task]) -> anyhow::Result<()> {
        if !every_task_done(tasks) {
            self.goal_done.remove(&goal.id);
            self.launcher.acp.clear_goal_done_open(&goal.id);
        }
        // A failed task that waits for an automatic retry is not news: the
        // orchestrator has its notice (scheduler-attention-and-watchdogs,
        // "Notices of a retry").
        let mut waiting = std::collections::HashSet::new();
        for task in tasks.iter().filter(|t| t.status() == TaskStatus::Failed) {
            if self.store.auto_retry_due_at(&task.id).await?.is_some() {
                waiting.insert(task.id.clone());
            }
        }
        let Some(situation) = goal_attention_except(tasks, &waiting) else {
            self.goal_told.remove(&goal.id);
            self.goal_held.remove(&goal.id);
            return Ok(());
        };
        // Tagged with exactly the failed tasks this prompt would name,
        // each with the id of the transition that actually failed it —
        // stable evidence a later metadata edit (`Store::update_task`,
        // allowed on a `failed` task) does not move, unlike
        // `Task::updated_at`.
        let mut failed_tasks: Vec<(String, String)> = Vec::new();
        for task in tasks
            .iter()
            .filter(|t| t.status() == TaskStatus::Failed && !waiting.contains(&t.id))
        {
            if let Some(transition_id) = self
                .store
                .latest_transition_to(&task.id, TaskStatus::Failed)
                .await?
            {
                failed_tasks.push((task.id.clone(), transition_id));
            }
        }
        // The user hears of the open goal one interval after the third
        // repeat, whatever the orchestrator is doing then: the item is not
        // a message to it.
        if every_task_done(tasks)
            && self.goal_done.get(&goal.id).is_some_and(|done| {
                done.repeats >= GOAL_DONE_REPEATS && done.last.elapsed() >= self.goal_done_repeat
            })
        {
            self.launcher.acp.mark_goal_done_open(&goal.id);
        }
        let orchestrators = self
            .live_sessions(&goal.id, None, Seat::Orchestrator)
            .await?;
        let Some(orchestrator) = orchestrators
            .iter()
            .find(|s| s.status() == SessionStatus::Idle)
        else {
            // Nothing to tell: an orchestrator still starting, or one
            // mid-turn. The situation is not written down, so the pass that
            // finds it idle says it then.
            let reason = match orchestrators.first() {
                Some(live) => format!("the orchestrator is {}, not idle", live.status().as_str()),
                None => "the goal has no live orchestrator".to_string(),
            };
            self.hold_goal_attention(&goal.id, &situation, reason);
            return Ok(());
        };
        // Locked against `acp::prompt_once` confirming this exact goal's
        // last delivery: on the daemon's multi-threaded runtime, no
        // ordering inside this pass excludes that confirmation landing on
        // another worker between the read below and the send further
        // down, however few lines separate them — nothing short of a lock
        // either side actually waits on closes that gap. Whichever of the
        // two acquires it first — this pass's whole read-and-send, or that
        // turn's whole confirm-and-dequeue — runs to completion before the
        // other even starts its own read, so the read below always sees
        // either the confirmation whole or not at all, never half-landed.
        let goal_attention_lock = self.launcher.acp.goal_attention_lock();
        let _goal_attention_guard = goal_attention_lock.lock().await;
        let confirmed: Vec<(String, String)> = self
            .store
            .get_goal(&goal.id)
            .await?
            .orchestrator_answered_failed_task_ids
            .as_deref()
            .and_then(|json| serde_json::from_str(json).ok())
            .unwrap_or_default();
        let all_confirmed = failed_tasks.iter().all(|pair| confirmed.contains(pair));
        // A goal with every task done is told again after each interval,
        // up to three times. One interval after the last repeat, the goal
        // has an attention item for the user.
        let mut repeating = false;
        if self.goal_told.get(&goal.id) == Some(&situation) && all_confirmed {
            let due = self
                .goal_done
                .get(&goal.id)
                .filter(|done| {
                    every_task_done(tasks) && done.last.elapsed() >= self.goal_done_repeat
                })
                .map(|done| done.repeats);
            match due {
                Some(sent) if sent < GOAL_DONE_REPEATS => repeating = true,
                Some(_) => {
                    self.launcher.acp.mark_goal_done_open(&goal.id);
                    return Ok(());
                }
                None => {
                    self.hold_goal_attention(
                        &goal.id,
                        &situation,
                        "the orchestrator was already told this situation".to_string(),
                    );
                    return Ok(());
                }
            }
        }
        let template = prompts::template_for(PromptKind::GoalAttention);
        let text = prompts::goal_attention_briefing(template, goal, &situation);
        // The delivery itself carries its own confirmation evidence,
        // written only once this exact prompt's own turn ends
        // (`acp::prompt_once`), so an unrelated turn landing on the
        // same session first can never confirm a failure it never
        // carried.
        if !self.hand_goal_attention(orchestrator, text, &goal.id, failed_tasks) {
            return Ok(());
        }
        info!(goal = %goal.id, session = %orchestrator.id, "the goal's tasks need the orchestrator");
        self.goal_told.insert(goal.id.clone(), situation.clone());
        self.goal_held.remove(&goal.id);
        if every_task_done(tasks) {
            let repeats = self.goal_done.get(&goal.id).map_or(0, |d| d.repeats);
            self.goal_done.insert(
                goal.id.clone(),
                GoalDone {
                    repeats: repeats + u32::from(repeating),
                    last: Instant::now(),
                },
            );
        }
        Ok(())
    }

    /// Say why this goal's situation is not sent to its orchestrator now:
    /// once for each reason and situation, never once per pass.
    fn hold_goal_attention(&mut self, goal_id: &str, situation: &str, reason: String) {
        let held = self
            .goal_held
            .entry(goal_id.to_string())
            .or_insert_with(|| (situation.to_string(), HashSet::new()));
        if held.0 != situation {
            *held = (situation.to_string(), HashSet::new());
        }
        if !held.1.insert(reason.clone()) {
            return;
        }
        info!(goal = %goal_id, reason = %reason, "the daemon holds back the goal's message to the orchestrator");
    }

    /// Every live session of a goal, whatever ended it.
    async fn kill_goal_sessions(&self, goal_id: &str) {
        self.kill_sessions(
            SessionFilter {
                goal_id: Some(goal_id.to_string()),
                live_only: true,
                ..Default::default()
            },
            None,
            "the goal it belongs to is finished",
        )
        .await;
    }
}

/// The row a goal's orchestrator trouble is told on: the one already saying
/// it where there is one — an agent that vanished under an orchestrator that
/// was running is flagged by the sweep, and that is this same trouble seen a
/// moment earlier — and otherwise the last attempt's own row.
fn alarm_row(orchestrators: &[AgentSession]) -> Option<&AgentSession> {
    orchestrators
        .iter()
        .find(|s| s.attention_reason() == Some(AttentionReason::Disconnected))
        .or_else(|| orchestrators.last())
}

/// What the tasks of a goal need from its orchestrator, one line each, or
/// `None` where they need nothing.
///
/// Three situations, and a goal can be in more than one. A failed task and a
/// stalled task are both decisions somebody has to make and no column's agent can:
/// retry it, rewrite it, staff it differently, or give it up. A goal whose
/// tasks are all done is the one moment `complete_goal` is called.
///
/// Work in progress is not in here. The orchestrator delegated it, and a
/// running task is the delegation working.
#[cfg(test)]
fn goal_attention(tasks: &[Task]) -> Option<String> {
    goal_attention_except(tasks, &std::collections::HashSet::new())
}

/// [`goal_attention`] without the failed tasks in `waiting`, which wait for
/// an automatic retry.
fn goal_attention_except(
    tasks: &[Task],
    waiting: &std::collections::HashSet<String>,
) -> Option<String> {
    let mut lines: Vec<String> = Vec::new();
    for task in tasks {
        let title = &task.title;
        match task.status() {
            TaskStatus::Failed if waiting.contains(&task.id) => {}
            TaskStatus::Failed => lines.push(format!("- {title} ({}) failed", task.id)),
            _ if task.is_stalled() => {
                lines.push(format!("- {title} ({}) has gone quiet", task.id));
            }
            _ => {}
        }
    }
    // Every task done is the end of the goal, and it is worth saying on its
    // own line: a goal that ends with a task cancelled and the rest finished
    // is still a goal that is over.
    if every_task_done(tasks) {
        lines.push("- Every task is done.".to_string());
    }
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// Whether a goal has tasks and each one is finished or cancelled.
pub(crate) fn every_task_done(tasks: &[Task]) -> bool {
    !tasks.is_empty()
        && tasks
            .iter()
            .all(|t| matches!(t.status(), TaskStatus::Finished | TaskStatus::Cancelled))
}

#[cfg(test)]
mod tests {
    use super::goal_attention;

    use ariadne_store::Task;

    fn task(title: &str, status: &str, stalled: bool) -> Task {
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
            id: format!("01{title}"),
            goal_id: Some("01goal".into()),
            repo_id: "01repo".into(),
            title: title.into(),
            description: String::new(),
            status: status.into(),
            branch: title.into(),
            worktree_path: None,
            stalled: stalled as i64,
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

    /// Work in progress is what the orchestrator delegated, so it is not
    /// woken for it.
    #[test]
    fn a_goal_whose_tasks_are_running_needs_nothing() {
        assert_eq!(
            goal_attention(&[task("a", "in_progress", false), task("b", "ready", false)]),
            None
        );
        // Nor is a goal with no tasks at all, which is a plan being written.
        assert_eq!(goal_attention(&[]), None);
    }

    /// The two decisions no column's agent can make, each named with the task it is
    /// about: the orchestrator has to know which one to act on.
    #[test]
    fn a_failed_task_and_a_quiet_one_are_each_named() {
        let lines = goal_attention(&[
            task("Build it", "failed", false),
            task("Wire it", "in_progress", true),
            task("Ship it", "in_progress", false),
        ])
        .expect("two tasks need it");
        assert!(lines.contains("Build it (01Build it) failed"), "{lines}");
        assert!(
            lines.contains("Wire it (01Wire it) has gone quiet"),
            "{lines}"
        );
        assert!(!lines.contains("Ship it"), "{lines}");
    }

    /// Every task done is the goal over, whether they were finished or
    /// cancelled, and it is the one moment `complete_goal` is called.
    #[test]
    fn a_goal_with_nothing_left_to_do_says_so() {
        let lines = goal_attention(&[task("a", "finished", false), task("b", "cancelled", false)])
            .expect("the goal is over");
        assert_eq!(lines, "- Every task is done.");

        // One task still running and the goal is not over, whatever the rest
        // did.
        assert_eq!(
            goal_attention(&[
                task("a", "finished", false),
                task("b", "in_progress", false)
            ]),
            None
        );
    }

    /// Every line `goal_attention` writes is Simplified Technical English
    /// (prompts-and-simplified-technical-english, "STE of the lines that the
    /// daemon builds").
    #[test]
    fn goal_attention_lines_are_simplified_technical_english() {
        use ariadne_store::defaults::ste;

        let lines = goal_attention(&[
            task("Build the widget importer", "failed", false),
            task("Wire up the exporter", "in_progress", true),
        ])
        .expect("two tasks need it");
        let done = goal_attention(&[task("a", "finished", false), task("b", "cancelled", false)])
            .expect("the goal is over");

        for text in [lines, done] {
            for sentence in ste::sentences(&text) {
                let words = sentence.split_whitespace().count();
                assert!(
                    words <= ste::MAX_WORDS,
                    "a goal attention line runs a sentence of {words} words: {sentence}"
                );
            }
            assert_eq!(
                ste::banned_word(&text),
                None,
                "a goal attention line: {text}"
            );
        }
    }
}
