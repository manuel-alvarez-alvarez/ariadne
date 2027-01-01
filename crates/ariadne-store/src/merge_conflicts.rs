//! The branches that the daemon could not merge into a task's branch, kept
//! for the agent that resolves them (workflows, "Conflict in a restarted
//! column").

use ariadne_core::{Actor, TaskStatus};

use crate::{Change, Result, Store, Task};

/// A branch that did not merge cleanly into a task's branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeConflict {
    pub branch: String,
    /// The tip of `branch` that the daemon tried to merge.
    pub commit: String,
    /// The paths in conflict. Empty where another merge was open in the
    /// worktree and `branch` has no conflict of its own.
    pub files: Vec<String>,
}

impl Store {
    /// [`Store::start_first_step`] with the upstream branches that conflict:
    /// the start and its record are one write, so no stop of the daemon
    /// between the two loses a conflict. The record of an earlier start goes.
    pub async fn start_first_step_in_conflict(
        &self,
        task_id: &str,
        conflicts: &[MergeConflict],
    ) -> Result<Task> {
        let mut tx = self.w().begin().await?;
        let task: Task = Self::fetch_by_in_tx(&mut tx, "task", "tasks", task_id).await?;
        let transition = Self::transition_in_tx(
            &mut tx,
            &task,
            TaskStatus::InProgress,
            Actor::Daemon,
            None,
            None,
        )
        .await?;
        Self::set_merge_conflicts_in_tx(&mut tx, task_id, transition.to_step.as_deref(), conflicts)
            .await?;
        tx.commit().await?;
        let task = self.get_task(task_id).await?;
        self.publish(Change::TaskUpdated {
            task: task.clone(),
            transition: Some(transition),
        });
        Ok(task)
    }

    /// Replace the merge conflicts of the task with those that the agent of
    /// its column `step` resolves.
    pub async fn set_merge_conflicts(
        &self,
        task_id: &str,
        step: &str,
        conflicts: &[MergeConflict],
    ) -> Result<()> {
        let mut tx = self.w().begin().await?;
        Self::set_merge_conflicts_in_tx(&mut tx, task_id, Some(step), conflicts).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn set_merge_conflicts_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        task_id: &str,
        step: Option<&str>,
        conflicts: &[MergeConflict],
    ) -> Result<()> {
        sqlx::query("DELETE FROM task_merge_conflicts WHERE task_id = ?")
            .bind(task_id)
            .execute(&mut **tx)
            .await?;
        for (ordinal, conflict) in (0_i64..).zip(conflicts) {
            sqlx::query(
                "INSERT INTO task_merge_conflicts (task_id, ordinal, step, branch, commit_id, files)
                 VALUES (?, ?, ?, ?, ?, ?)",
            )
            .bind(task_id)
            .bind(ordinal)
            .bind(step)
            .bind(&conflict.branch)
            .bind(&conflict.commit)
            .bind(serde_json::to_string(&conflict.files).unwrap_or_else(|_| "[]".into()))
            .execute(&mut **tx)
            .await?;
        }
        Ok(())
    }

    /// The merge conflicts recorded for the agent of the task's column
    /// `step`, resolved or not, in the order of their merges.
    pub async fn merge_conflicts(&self, task_id: &str, step: &str) -> Result<Vec<MergeConflict>> {
        let rows: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT branch, commit_id, files FROM task_merge_conflicts
             WHERE task_id = ? AND step = ? ORDER BY ordinal",
        )
        .bind(task_id)
        .bind(step)
        .fetch_all(self.r())
        .await?;
        Ok(rows
            .into_iter()
            .map(|(branch, commit, files)| MergeConflict {
                branch,
                commit,
                files: serde_json::from_str(&files).unwrap_or_default(),
            })
            .collect())
    }
}
