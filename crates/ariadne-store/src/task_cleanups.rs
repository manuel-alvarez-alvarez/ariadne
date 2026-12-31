//! The record of a completed cleanup of an ended task, and the tasks without
//! a local goal that the scheduler still has work for
//! (scheduler-attention-and-watchdogs).

use crate::{Result, Store, Task};

/// What a cleanup took down, beside the task's live sessions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, sqlx::FromRow)]
pub struct TaskCleanup {
    /// The worktrees.
    pub worktrees: bool,
    /// The branch, where it was the task's to delete.
    pub branch: bool,
}

impl Store {
    /// Record a completed cleanup of `task_id`. A later one that takes down
    /// less loses nothing of it. Nothing is recorded while an agent of the
    /// task is live: a cleanup that could not kill it is not complete.
    pub async fn record_task_cleanup(&self, task_id: &str, done: TaskCleanup) -> Result<()> {
        sqlx::query(
            "INSERT INTO task_cleanups (task_id, worktrees, branch)
             SELECT ?1, ?2, ?3 WHERE NOT EXISTS (
               SELECT 1 FROM agent_sessions WHERE task_id = ?1 AND seat IS NOT 'explainer'
                 AND status IN ('starting', 'running', 'idle'))
             ON CONFLICT(task_id) DO UPDATE SET
               worktrees = MAX(worktrees, excluded.worktrees),
               branch = MAX(branch, excluded.branch)",
        )
        .bind(task_id)
        .bind(done.worktrees)
        .bind(done.branch)
        .execute(self.w())
        .await?;
        Ok(())
    }

    /// What the recorded cleanup of `task_id` took down, where it has one.
    pub async fn task_cleanup(&self, task_id: &str) -> Result<Option<TaskCleanup>> {
        Ok(
            sqlx::query_as("SELECT worktrees, branch FROM task_cleanups WHERE task_id = ?")
                .bind(task_id)
                .fetch_optional(self.r())
                .await?,
        )
    }

    /// The tasks without a local goal that the scheduler has work for: each
    /// one that has not ended, and each ended one with a live session or with
    /// a cleanup still owed. `wanted` is what a finished task's cleanup takes
    /// down now; one that ended unfinished keeps its worktree and its branch.
    ///
    /// The daemon cleans up nothing for a far task, for the task of a pull
    /// request operation or for a draft that no source authorized, so none
    /// of them owes a cleanup.
    pub async fn tasks_without_local_goals(&self, wanted: TaskCleanup) -> Result<Vec<Task>> {
        Ok(sqlx::query_as(
            "SELECT t.* FROM tasks t
             WHERE (t.goal_id IS NULL
                 OR EXISTS (SELECT 1 FROM remote_task_contexts r WHERE r.task_id = t.id))
               AND (t.status NOT IN ('finished', 'failed', 'cancelled')
                 OR EXISTS (SELECT 1 FROM agent_sessions s WHERE s.task_id = t.id
                              AND s.status IN ('starting', 'running', 'idle'))
                 OR (t.host IS NULL
                   AND NOT EXISTS (SELECT 1 FROM task_pull_requests p WHERE p.task_id = t.id)
                   AND NOT EXISTS (SELECT 1 FROM remote_task_contexts r
                                    WHERE r.task_id = t.id AND r.authorized_revision IS NULL)
                   AND NOT EXISTS (SELECT 1 FROM task_cleanups c WHERE c.task_id = t.id
                     AND (t.status <> 'finished' OR (c.worktrees >= ?1 AND c.branch >= ?2)))))
             ORDER BY t.id",
        )
        .bind(wanted.worktrees)
        .bind(wanted.branch)
        .fetch_all(self.r())
        .await?)
    }
}
