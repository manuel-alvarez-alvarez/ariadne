//! What a task tree wants: a subtask that starts only after the pass of its
//! fan-out step, the end of that step when each subtask ended, the news of a
//! failed subtask for the agent of the step, and the cleanup that the end of
//! a parent owes its subtasks.

use tracing::{info, warn};

use ariadne_core::TaskStatus;
use ariadne_store::{SessionFilter, Task};

use crate::agents::prompts;

use super::{SPAWN_RETRY_BUDGET, Scheduler};

/// What the agent of a fan-out step has still to hear of a subtask: the key
/// of its one message, and the text.
type News = (String, String);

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
            let _ = self.store.clear_task_orchestrator_given_up(&task.id).await;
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
        let mut untold: Vec<News> = Vec::new();
        for failure in self.store.untold_subtask_failures(task).await? {
            let text = prompts::subtask_failed_notice(&failure.subtask, failure.reason.as_deref());
            untold.push((failure.transition, text));
        }
        // A squash that the worktree of this task cannot take is news too
        // (hosts, "News of a blocked merge").
        for blocked in self.store.untold_blocked_landings(task).await? {
            let text = prompts::blocked_merge_notice(&blocked.subtask, blocked.reason.as_deref());
            untold.push((blocked.transition, text));
        }
        if untold.is_empty() {
            return Ok(());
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
        let of_agent =
            |s: &&ariadne_store::AgentSession| s.task_agent_id.as_ref() == Some(&agent.id);
        let live = sessions
            .iter()
            .rev()
            .filter(of_agent)
            .find(|s| self.launcher.acp.is_running(&s.id));
        let session = match live {
            Some(session) => session.clone(),
            None => {
                // The orchestrator that could not start is started no more:
                // the task keeps its wait, and one item tells the user.
                if self
                    .store
                    .task_orchestrator_given_up(&task.id)
                    .await?
                    .is_some()
                {
                    return Ok(());
                }
                let budget = format!("orchestrator:{}", task.id);
                if let Some(last) = sessions.iter().rev().find(of_agent)
                    && self.spent_on_a_dead_launch(&agent.id, &budget, last)
                    && self.orchestrator_start_failed(task, &budget).await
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
                        self.orchestrator_start_failed(task, &budget).await;
                        return Ok(());
                    }
                }
            }
        };
        let transitions: Vec<String> = untold.iter().map(|(key, _)| key.clone()).collect();
        let claimed = self.store.claim_subtask_failures(&transitions).await?;
        let news: Vec<String> = untold
            .iter()
            .filter(|(key, _)| claimed.contains(key))
            .map(|(_, text)| text.clone())
            .collect();
        if news.is_empty() {
            return Ok(());
        }
        if !self.hand_prompt(&session, news.join("\n\n")) {
            self.store.release_subtask_failures(&claimed).await?;
        }
        Ok(())
    }

    /// Count a start of the orchestrator of waiting task `task` that came to
    /// nothing, and say whether it was the last one: the daemon then starts
    /// that agent no more, and the task keeps its wait
    /// (scheduler-attention-and-watchdogs, "Given-up orchestrator of a waiting
    /// task").
    async fn orchestrator_start_failed(&mut self, task: &Task, budget: &str) -> bool {
        let failures = self.spawn_failures.entry(budget.to_string()).or_insert(0);
        *failures += 1;
        if *failures < SPAWN_RETRY_BUDGET {
            return false;
        }
        self.spawn_failures.remove(budget);
        warn!(task = %task.id, "retry budget exhausted, the orchestrator of the waiting task starts no more");
        if let Err(error) = self.store.set_task_orchestrator_given_up(&task.id).await {
            warn!(task = %task.id, %error, "the give-up mark of the orchestrator was not written");
        }
        true
    }
}
