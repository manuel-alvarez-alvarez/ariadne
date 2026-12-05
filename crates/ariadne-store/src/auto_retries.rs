//! The automatic retries of a task that the daemon failed for a rate limit or
//! a quiet agent (009 rule 50).

use std::time::Duration;

use ariadne_core::{Actor, TaskStatus};

use crate::{Result, Store, Task, now};

/// One scheduled automatic retry: which one it is, and when it is due.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduledRetry {
    /// The retry's number, from 1.
    pub attempt: u32,
    /// The most automatic retries one task gets.
    pub of: u32,
    /// When the retry is due, as an RFC 3339 timestamp.
    pub due_at: String,
}

impl Store {
    /// Schedule the next automatic retry of a task, `delays[n]` after now for
    /// the retry numbered `n + 1`. Answers `None` once every delay is spent:
    /// the task then stays failed.
    pub async fn schedule_auto_retry(
        &self,
        task_id: &str,
        delays: &[Duration],
    ) -> Result<Option<ScheduledRetry>> {
        let spent: Option<i64> =
            sqlx::query_scalar("SELECT attempts FROM task_auto_retries WHERE task_id = ?")
                .bind(task_id)
                .fetch_optional(self.r())
                .await?;
        let spent = spent.unwrap_or(0) as usize;
        let Some(delay) = delays.get(spent) else {
            return Ok(None);
        };
        let due = chrono::Utc::now() + *delay;
        let due_at = due.to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        sqlx::query(
            "INSERT INTO task_auto_retries (task_id, attempts, due_at) VALUES (?, ?, ?)
             ON CONFLICT(task_id) DO UPDATE SET attempts = excluded.attempts, due_at = excluded.due_at",
        )
        .bind(task_id)
        .bind(spent as i64 + 1)
        .bind(&due_at)
        .execute(self.w())
        .await?;
        Ok(Some(ScheduledRetry {
            attempt: spent as u32 + 1,
            of: delays.len() as u32,
            due_at,
        }))
    }

    /// Remove the scheduled retry of a task, and the count of the ones it had.
    pub async fn clear_auto_retry(&self, task_id: &str) -> Result<()> {
        sqlx::query("DELETE FROM task_auto_retries WHERE task_id = ?")
            .bind(task_id)
            .execute(self.w())
            .await?;
        Ok(())
    }

    /// The tasks whose automatic retry is due.
    pub async fn due_auto_retries(&self) -> Result<Vec<String>> {
        Ok(sqlx::query_scalar(
            "SELECT task_id FROM task_auto_retries WHERE due_at IS NOT NULL AND due_at <= ? ORDER BY due_at",
        )
        .bind(now())
        .fetch_all(self.r())
        .await?)
    }

    /// The time of the automatic retry a task waits for, if one is scheduled.
    pub async fn auto_retry_due_at(&self, task_id: &str) -> Result<Option<String>> {
        Ok(sqlx::query_scalar::<_, Option<String>>(
            "SELECT due_at FROM task_auto_retries WHERE task_id = ?",
        )
        .bind(task_id)
        .fetch_optional(self.r())
        .await?
        .flatten())
    }

    /// Run a due retry: the task goes back to `ready` as the daemon's own
    /// move, and keeps its count. Answers `None` when the retry was removed
    /// or the task is no longer failed.
    pub async fn run_auto_retry(&self, task_id: &str) -> Result<Option<(Task, u32)>> {
        let claimed = sqlx::query(
            "UPDATE task_auto_retries SET due_at = NULL WHERE task_id = ? AND due_at IS NOT NULL AND due_at <= ?",
        )
        .bind(task_id)
        .bind(now())
        .execute(self.w())
        .await?
        .rows_affected();
        if claimed == 0 {
            return Ok(None);
        }
        let attempt: i64 =
            sqlx::query_scalar("SELECT attempts FROM task_auto_retries WHERE task_id = ?")
                .bind(task_id)
                .fetch_one(self.w())
                .await?;
        let task = self.get_task(task_id).await?;
        if task.status() != TaskStatus::Failed {
            return Ok(None);
        }
        let task = self
            .transition_task(
                task_id,
                TaskStatus::Ready,
                Actor::Daemon,
                Some("automatic retry"),
                None,
            )
            .await?;
        self.clear_task_pull_request(task_id).await?;
        Ok(Some((self.get_task(&task.id).await?, attempt as u32)))
    }
}
