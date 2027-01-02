//! The base branch that work starts from and lands on
//! (goal-and-task-lifecycle, "Base in effect of a task").
//!
//! A task with no parent can name its base at the create. Work that
//! names none follows the base branch of its repository, so the base is
//! resolved here at each use and never stored. The base of a subtask is the
//! branch of its parent (goal-and-task-lifecycle, "Base in effect of a
//! subtask").

use std::collections::HashMap;

use crate::task_parts::{IDS, ids_json};
use crate::{Result, Store, Task, not_found};

impl Store {
    /// The base in effect of `task`.
    pub async fn task_base_branch(&self, task: &Task) -> Result<String> {
        self.task_base_branches(&[&task.id])
            .await?
            .remove(&task.id)
            .ok_or_else(|| not_found("task", &task.id))
    }

    /// The base in effect of each task in `ids`, in one query.
    pub(crate) async fn task_base_branches(&self, ids: &[&str]) -> Result<HashMap<String, String>> {
        let rows: Vec<(String, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT t.id, COALESCE(NULLIF(p.branch, ''), p.base_branch, t.base_branch,
                                   r.base_branch)
               FROM task_index t
               JOIN repositories r ON r.id = t.repo_id
               LEFT JOIN task_index p ON p.id = t.parent_id
              WHERE t.id IN ({IDS})"
        )))
        .bind(ids_json(ids.iter().copied()))
        .fetch_all(self.r())
        .await?;
        Ok(rows.into_iter().collect())
    }

    /// The checkouts where `branch` is the named base of a task that has not
    /// ended, by the path of each repository.
    pub async fn checkouts_based_on(&self, branch: &str) -> Result<Vec<String>> {
        Ok(sqlx::query_scalar(
            "SELECT DISTINCT r.path FROM task_index t JOIN repositories r ON r.id = t.repo_id
              WHERE t.base_branch = ?1 AND t.status NOT IN ('finished', 'cancelled')",
        )
        .bind(branch)
        .fetch_all(self.r())
        .await?)
    }
}
