//! The automatic retries of a task that the daemon failed for a rate limit or
//! a quiet agent (009 rule 50).
//!
//! Each change here is one transaction with the task's own move, so no
//! reader sees a failed task that has no retry yet, or a retry that was
//! claimed and not yet run.

use std::time::Duration;

use ariadne_core::id::new_id;
use ariadne_core::{Actor, TaskStatus};
use chrono::{DateTime, SecondsFormat, Utc};

use crate::{Change, Result, Store, StoreError, Task, now};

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

/// What the orchestrator of a task's goal is owed about one retry.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct RetryNotice {
    /// The identity of this notice, unique for each one written.
    pub id: String,
    pub task_id: String,
    pub goal_id: String,
    pub title: String,
    pub attempt: u32,
    /// `scheduled` or `started`.
    pub kind: String,
    pub of_total: u32,
    /// For `scheduled`, when the retry is due; for `started`, the earliest
    /// time of the next retry, or none after the last one.
    pub due_at: Option<String>,
    /// Why the task failed.
    pub reason: String,
}

fn stamp(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::Millis, true)
}

impl Store {
    /// Fail a task the daemon gives up on, and schedule its next automatic
    /// retry in the same transaction: `delays[n]` after `at` for the retry
    /// numbered `n + 1`. With no `delays`, or once every delay is spent, no
    /// retry is scheduled and the task stays failed.
    pub async fn fail_task_for_retry(
        &self,
        task_id: &str,
        reason: &str,
        delays: Option<&[Duration]>,
        at: DateTime<Utc>,
    ) -> Result<(Task, Option<ScheduledRetry>)> {
        if self.source_task_reference(task_id).await?.is_some() {
            return Err(StoreError::Conflict(
                "remote transitions require the worker acknowledgment".into(),
            ));
        }
        let mut tx = self.w().begin().await?;
        let task: Task = Self::fetch_by_in_tx(&mut tx, "task", "tasks", task_id).await?;
        let transition = Self::transition_in_tx(
            &mut tx,
            &task,
            TaskStatus::Failed,
            Actor::Daemon,
            Some(reason),
            None,
        )
        .await?;
        let mut scheduled = None;
        if let Some(delays) = delays {
            let spent: Option<i64> =
                sqlx::query_scalar("SELECT attempts FROM task_auto_retries WHERE task_id = ?")
                    .bind(task_id)
                    .fetch_optional(&mut *tx)
                    .await?;
            let spent = spent.unwrap_or(0) as usize;
            if let Some(delay) = delays.get(spent) {
                let retry = ScheduledRetry {
                    attempt: spent as u32 + 1,
                    of: delays.len() as u32,
                    due_at: stamp(at + *delay),
                };
                sqlx::query(
                    "INSERT INTO task_auto_retries (task_id, attempts, due_at) VALUES (?, ?, ?)
                     ON CONFLICT(task_id) DO UPDATE SET attempts = excluded.attempts, due_at = excluded.due_at",
                )
                .bind(task_id)
                .bind(retry.attempt)
                .bind(&retry.due_at)
                .execute(&mut *tx)
                .await?;
                sqlx::query(
                    "INSERT INTO task_auto_retry_notices (id, task_id, attempt, kind, of_total, due_at, reason)
                     VALUES (?, ?, ?, 'scheduled', ?, ?, ?)",
                )
                .bind(new_id())
                .bind(task_id)
                .bind(retry.attempt)
                .bind(retry.of)
                .bind(&retry.due_at)
                .bind(reason)
                .execute(&mut *tx)
                .await?;
                scheduled = Some(retry);
            }
        }
        tx.commit().await?;
        let task = self.get_task(task_id).await?;
        self.publish(Change::TaskUpdated {
            task: task.clone(),
            transition: Some(transition),
        });
        Ok((task, scheduled))
    }

    /// Remove the scheduled retry of a task, and the count of the ones it had.
    /// The notices not yet told stay until they are told.
    pub async fn clear_auto_retry(&self, task_id: &str) -> Result<()> {
        sqlx::query("DELETE FROM task_auto_retries WHERE task_id = ?")
            .bind(task_id)
            .execute(self.w())
            .await?;
        Ok(())
    }

    /// The tasks whose automatic retry is due at `at`.
    pub async fn due_auto_retries(&self, at: DateTime<Utc>) -> Result<Vec<String>> {
        Ok(sqlx::query_scalar(
            "SELECT r.task_id FROM task_auto_retries r JOIN tasks t ON t.id = r.task_id
             LEFT JOIN goals g ON g.id = t.goal_id
             WHERE r.due_at IS NOT NULL AND r.due_at <= ? AND (g.id IS NULL OR g.status NOT IN ('completed', 'cancelled'))
             ORDER BY r.due_at",
        )
        .bind(stamp(at))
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

    /// Run a retry that is due at `at`: the task goes back to `ready` as the
    /// daemon's own move, keeping its count, in one transaction with the
    /// claim. Answers `None` when no retry is due or the task is no longer
    /// failed.
    pub async fn run_auto_retry(
        &self,
        task_id: &str,
        delays: &[Duration],
        at: DateTime<Utc>,
    ) -> Result<Option<(Task, u32)>> {
        let mut tx = self.w().begin().await?;
        let attempt: Option<i64> = sqlx::query_scalar(
            "SELECT r.attempts FROM task_auto_retries r JOIN tasks t ON t.id = r.task_id
             LEFT JOIN goals g ON g.id = t.goal_id
             WHERE r.task_id = ? AND r.due_at IS NOT NULL AND r.due_at <= ?
               AND (g.id IS NULL OR g.status NOT IN ('completed', 'cancelled'))",
        )
        .bind(task_id)
        .bind(stamp(at))
        .fetch_optional(&mut *tx)
        .await?;
        let Some(attempt) = attempt else {
            return Ok(None);
        };
        let task: Task = Self::fetch_by_in_tx(&mut tx, "task", "tasks", task_id).await?;
        if task.status() != TaskStatus::Failed {
            sqlx::query("UPDATE task_auto_retries SET due_at = NULL WHERE task_id = ?")
                .bind(task_id)
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
            return Ok(None);
        }
        let reason: Option<String> = sqlx::query_scalar(
            "SELECT reason FROM task_transitions WHERE task_id = ? AND to_status = 'failed' ORDER BY id DESC LIMIT 1",
        )
        .bind(task_id)
        .fetch_optional(&mut *tx)
        .await?
        .flatten();
        let transition = Self::transition_in_tx(
            &mut tx,
            &task,
            TaskStatus::Ready,
            Actor::Daemon,
            Some("automatic retry"),
            None,
        )
        .await?;
        sqlx::query("UPDATE task_auto_retries SET due_at = NULL WHERE task_id = ?")
            .bind(task_id)
            .execute(&mut *tx)
            .await?;
        // The request the task was published as is not its request any more,
        // as with a manual retry.
        sqlx::query(
            "UPDATE tasks SET pr_url = NULL, updated_at = ? WHERE id = ? AND pr_url IS NOT NULL",
        )
        .bind(now())
        .bind(task_id)
        .execute(&mut *tx)
        .await?;
        let next = delays.get(attempt as usize).map(|delay| stamp(at + *delay));
        sqlx::query(
            "INSERT INTO task_auto_retry_notices (id, task_id, attempt, kind, of_total, due_at, reason)
             VALUES (?, ?, ?, 'started', ?, ?, ?)",
        )
        .bind(new_id())
        .bind(task_id)
        .bind(attempt)
        .bind(delays.len() as i64)
        .bind(next)
        .bind(reason.unwrap_or_default())
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        let task = self.get_task(task_id).await?;
        self.publish(Change::TaskUpdated {
            task: task.clone(),
            transition: Some(transition),
        });
        Ok(Some((task, attempt as u32)))
    }

    /// The retry notices not yet handed to an orchestrator.
    pub async fn pending_retry_notices(&self) -> Result<Vec<RetryNotice>> {
        Ok(sqlx::query_as::<_, RetryNotice>(
            "SELECT n.id, n.task_id, t.goal_id, t.title, n.attempt, n.kind, n.of_total, n.due_at, n.reason
             FROM task_auto_retry_notices n JOIN tasks t ON t.id = n.task_id
             JOIN goals g ON g.id = t.goal_id
             WHERE g.status NOT IN ('completed', 'cancelled') AND n.claimed = 0 ORDER BY n.rowid",
        )
        .fetch_all(self.r())
        .await?)
    }

    /// Claim a notice as its prompt goes out. Answers false where another
    /// hand-over claimed it first, or it is told: a notice goes out once.
    pub async fn claim_retry_notice(&self, id: &str) -> Result<bool> {
        Ok(sqlx::query(
            "UPDATE task_auto_retry_notices SET claimed = 1 WHERE id = ? AND claimed = 0",
        )
        .bind(id)
        .execute(self.w())
        .await?
        .rows_affected()
            == 1)
    }

    /// A prompt that never went out gives its claim back.
    pub async fn release_retry_notice(&self, id: &str) -> Result<()> {
        sqlx::query("UPDATE task_auto_retry_notices SET claimed = 0 WHERE id = ?")
            .bind(id)
            .execute(self.w())
            .await?;
        Ok(())
    }

    /// The orchestrator's turn on the notice ended: forget the notice.
    pub async fn retry_notice_told(&self, id: &str) -> Result<()> {
        sqlx::query("DELETE FROM task_auto_retry_notices WHERE id = ?")
            .bind(id)
            .execute(self.w())
            .await?;
        Ok(())
    }
}
