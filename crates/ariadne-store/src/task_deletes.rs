//! The deletion of a task that ended (goal-and-task-lifecycle, "Deletion of a
//! task").
use ariadne_core::TaskStatus;

use crate::subtasks::TREE_IDS;
use crate::{Change, Result, Store, StoreError, Task};

impl Store {
    /// Refuse the deletion of `task` unless it ended and no task that can
    /// still run depends on it.
    pub async fn check_task_deletable(&self, task: &Task) -> Result<()> {
        let mut tx = self.r().begin().await?;
        Self::task_deletable_in_tx(&mut tx, task).await
    }

    async fn task_deletable_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        task: &Task,
    ) -> Result<()> {
        if !task.status().is_terminal() && task.status() != TaskStatus::Failed {
            return Err(StoreError::Conflict(format!(
                "task is {}, cancel it before deleting it",
                task.status
            )));
        }
        let dependents: Vec<String> = sqlx::query_scalar(
            "SELECT t.title FROM task_dependencies d JOIN task_index t ON t.id = d.task_id
             WHERE d.depends_on_task_id = ? AND t.status NOT IN ('finished', 'cancelled')
             ORDER BY t.id",
        )
        .bind(&task.id)
        .fetch_all(&mut **tx)
        .await?;
        if !dependents.is_empty() {
            return Err(StoreError::Conflict(format!(
                "these tasks depend on it: {}; delete or cancel them first",
                dependents.join(", ")
            )));
        }
        // The deletion takes the subtasks, so none of them can be under way
        // (goal-and-task-lifecycle, "Deletion of a task with subtasks").
        let open: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT t.title FROM task_index t WHERE t.id IN ({TREE_IDS}) AND t.id <> ?
                AND t.status IN ('pending', 'ready', 'in_progress')
              ORDER BY t.id",
        )))
        .bind(&task.id)
        .bind(&task.id)
        .fetch_all(&mut **tx)
        .await?;
        if !open.is_empty() {
            return Err(StoreError::Conflict(format!(
                "these subtasks have not ended: {}; cancel them first",
                open.join(", ")
            )));
        }
        Ok(())
    }

    /// Delete task `id` for good, with its sessions, events, usage and
    /// dependencies: the local record, or the source's record of a far task.
    /// Refused as [`Self::check_task_deletable`] says, and while an agent of
    /// the task is live.
    pub async fn delete_task(&self, id: &str) -> Result<()> {
        let mut tx = self.w().begin().await?;
        let task: Task = Self::fetch_by_in_tx(&mut tx, "task", "task_index", id).await?;
        Self::task_deletable_in_tx(&mut tx, &task).await?;
        // The subtasks go with the task, the deepest first: a subtask names
        // its parent.
        let mut tree: Vec<(String, Option<String>)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT t.id, t.parent_id FROM task_index t WHERE t.id IN ({TREE_IDS}) AND t.id <> ?
              ORDER BY t.id DESC",
        )))
        .bind(id)
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;
        let live: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT EXISTS(SELECT 1 FROM agent_sessions WHERE task_id IN ({TREE_IDS}) AND status IN ('starting', 'running', 'idle'))",
        )))
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if live {
            return Err(StoreError::Conflict(
                "the task has a running agent; try again once it stopped".into(),
            ));
        }
        // A create of this copy that arrives late makes no copy.
        sqlx::query(
            "INSERT OR IGNORE INTO remote_task_revocations (task_id, move_id)
             SELECT task_id, move_id FROM remote_task_contexts WHERE task_id = ?",
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
        let moving: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT EXISTS(SELECT 1 FROM source_task_references WHERE id IN ({TREE_IDS}) AND moving IS NOT NULL)",
        )))
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if moving {
            return Err(StoreError::Conflict(
                "the task is moving to another host; read it again after the move".into(),
            ));
        }
        // A subtask is created after its parent, so the newest id is the
        // deepest of its branch of the tree.
        for (subtask, _) in &tree {
            for table in ["source_task_references", "tasks"] {
                sqlx::query(sqlx::AssertSqlSafe(format!(
                    "DELETE FROM {table} WHERE id = ?"
                )))
                .bind(subtask)
                .execute(&mut *tx)
                .await?;
            }
        }
        for table in ["source_task_references", "tasks"] {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "DELETE FROM {table} WHERE id = ?"
            )))
            .bind(id)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        let goal_id = task.goal_id.filter(|goal| !goal.is_empty());
        for (subtask, parent_id) in tree.drain(..) {
            self.publish(Change::TaskDeleted {
                id: subtask,
                goal_id: None,
                parent_id,
            });
        }
        self.publish(Change::TaskDeleted {
            id: id.to_string(),
            goal_id: goal_id.clone(),
            parent_id: task.parent_id.clone(),
        });
        // The goal counts its tasks and their spend. The goal of a worker's
        // copy is not here.
        if let Some(goal_id) = goal_id
            && self.get_goal(&goal_id).await.is_ok()
        {
            self.publish_goal_update(&goal_id).await?;
        }
        Ok(())
    }
}
