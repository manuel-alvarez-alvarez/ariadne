//! The automatic retry of a task the daemon failed for a rate limit or a quiet
//! agent, after a capped backoff (009 rule 50).

use ariadne_core::{Actor, Seat, TaskStatus};
use ariadne_store::{ScheduledRetry, Task};
use tracing::{info, warn};

/// What the task's orchestrator is owed about one automatic retry.
#[derive(Clone)]
pub(super) struct RetryNotice {
    goal_id: String,
    text: String,
}

impl super::Scheduler {
    /// Fail a task for a reason a later try may cure, and schedule its next
    /// automatic retry. With the watchdog on (042 rule 61) the daemon only
    /// fails the task and schedules nothing.
    pub(super) async fn fail_for_retry(&mut self, task_id: &str, reason: &str) {
        let schedule = if self.store.watchdog_setting().await.is_ok_and(|s| s.enabled) {
            None
        } else {
            // The retry is written before the failure, so that no pass sees
            // the failed task before it sees that it waits for a retry.
            self.store
                .schedule_auto_retry(task_id, &self.auto_retry_delays)
                .await
                .inspect_err(|error| warn!(task = %task_id, %error, "scheduling a retry failed"))
                .ok()
                .flatten()
        };
        let failed = self
            .store
            .transition_task(
                task_id,
                TaskStatus::Failed,
                Actor::Daemon,
                Some(reason),
                None,
            )
            .await;
        match (failed, schedule) {
            (Ok(task), Some(retry)) => {
                info!(task = %task_id, attempt = retry.attempt, due_at = %retry.due_at, "scheduled an automatic retry");
                self.retry_notice(
                    &task,
                    scheduled_text(&task, reason, &retry),
                    retry.attempt,
                    "scheduled",
                );
            }
            (Err(_), Some(_)) => {
                let _ = self.store.clear_auto_retry(task_id).await;
            }
            _ => {}
        }
    }

    /// Run each retry that is due, and tell the orchestrator.
    pub(super) async fn auto_retry_sweep(&mut self) {
        let Ok(due) = self.store.due_auto_retries().await else {
            return;
        };
        for task_id in due {
            let reason = self.failure_reason(&task_id).await;
            match self.store.run_auto_retry(&task_id).await {
                Ok(Some((task, attempt))) => {
                    info!(task = %task_id, attempt, "ran an automatic retry");
                    let text = started_text(&task, &reason, attempt, self.auto_retry_delays.len());
                    self.retry_notice(&task, text, attempt, "started");
                    self.reconcile(super::Target::Task(&task.id)).await;
                }
                Ok(None) => {}
                Err(error) => warn!(task = %task_id, %error, "running an automatic retry failed"),
            }
        }
        self.tell_retry_notices().await;
    }

    async fn failure_reason(&self, task_id: &str) -> String {
        self.store
            .list_task_transitions(task_id)
            .await
            .ok()
            .and_then(|all| {
                all.into_iter()
                    .rev()
                    .find(|t| t.to_status == TaskStatus::Failed.as_str())
                    .and_then(|t| t.reason)
            })
            .unwrap_or_default()
    }

    fn retry_notice(&mut self, task: &Task, text: String, attempt: u32, kind: &str) {
        let Some(goal_id) = task.goal_id.clone() else {
            return;
        };
        self.retry_notices.insert(
            format!("{}:{attempt}:{kind}", task.id),
            RetryNotice { goal_id, text },
        );
    }

    pub(super) async fn tell_retry_notices(&mut self) {
        for (key, notice) in self.retry_notices.clone() {
            let Ok(orchestrators) = self
                .live_sessions(&notice.goal_id, None, Seat::Orchestrator)
                .await
            else {
                continue;
            };
            let Some(orchestrator) = orchestrators.first() else {
                continue;
            };
            if self.hand_prompt(orchestrator, notice.text) {
                self.retry_notices.remove(&key);
            }
        }
    }
}

fn scheduled_text(task: &Task, reason: &str, retry: &ScheduledRetry) -> String {
    format!(
        "Task \"{}\" failed: {reason}. Ariadne retries it by itself. Retry {} of {} is due at {}.",
        task.title, retry.attempt, retry.of, retry.due_at
    )
}

fn started_text(task: &Task, reason: &str, attempt: u32, of: usize) -> String {
    let next = if attempt as usize >= of {
        "This is the last automatic retry.".to_string()
    } else {
        "If it fails again, Ariadne schedules the next retry.".to_string()
    };
    format!(
        "Ariadne started retry {attempt} of {of} of task \"{}\". It failed before: {reason}. {next}",
        task.title
    )
}
