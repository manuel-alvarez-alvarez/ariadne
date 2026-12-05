//! A task that moves to another host (037): the swap of its record, the
//! copies it leaves on its old workers, and how it starts on its new host.
use ariadne_core::{TaskStatus, id::new_id};
use sqlx::{Sqlite, Transaction};

use crate::{
    Change, GoalStep, NewTaskAgent, Result, SourceTaskReference, Store, StoreError, Task, now,
};

/// How a task that moved here starts (037).
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct TaskMove {
    pub task_id: String,
    /// The column the task was in on its old host. Its next start enters
    /// this column, not the first one. None once that start is made.
    pub step: Option<String>,
    /// 1 until the task's worktree is made again: the branch then starts
    /// from the forge's copy of it, else from the base branch.
    pub fresh_branch: i64,
}

/// The copy that a moved task left on its old worker (037).
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct RevokedTaskCopy {
    pub task_id: String,
    pub host: String,
    pub worker_id: String,
    pub created_at: String,
}

/// A task that moves from a worker to this daemon.
pub struct MoveHere {
    pub title: String,
    pub description: String,
    pub agents: Vec<NewTaskAgent>,
    /// The workflow of a task of no goal. A goal task takes its goal's.
    pub workflow: Option<String>,
    /// The columns of a task of no goal.
    pub steps: Vec<GoalStep>,
    /// The column the task was in on its old host.
    pub step: Option<String>,
}

/// The statuses that a task can move in.
const MOVABLE: [&str; 3] = ["pending", "ready", "failed"];

fn movable(status: &str) -> Result<()> {
    if MOVABLE.contains(&status) {
        return Ok(());
    }
    Err(StoreError::Conflict(format!(
        "a {status} task cannot move; only a pending, ready or failed task can"
    )))
}

impl Store {
    /// Move local task `id` to a worker, as `reference`, in one write. The
    /// task keeps its id, goal and dependencies. Its local record, with its
    /// sessions and transitions, goes.
    pub async fn move_local_task_to_source(
        &self,
        id: &str,
        reference: SourceTaskReference,
    ) -> Result<Task> {
        let mut tx = self.w().begin().await?;
        let task: Task = Self::fetch_by_in_tx(&mut tx, "task", "tasks", id).await?;
        movable(&task.status)?;
        let live: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM agent_sessions WHERE task_id = ? AND status IN ('starting', 'running', 'idle'))",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if live {
            return Err(StoreError::Conflict(
                "the task has a running agent; it cannot move".into(),
            ));
        }
        let links = Self::dependency_links_in_tx(&mut tx, id).await?;
        sqlx::query("DELETE FROM tasks WHERE id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT INTO source_task_references (id, goal_id, repo_id, host, worker_id, request, cache, stale, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, 0, ?, ?)")
            .bind(id).bind(&reference.goal_id).bind(&reference.repo_id).bind(&reference.host)
            .bind(&reference.worker_id).bind(&reference.request).bind(&reference.cache)
            .bind(&task.created_at).bind(now()).execute(&mut *tx).await?;
        Self::restore_dependency_links_in_tx(&mut tx, &links).await?;
        tx.commit().await?;
        self.publish_move(id).await
    }

    /// Move source reference `id` from the worker `from_worker` of
    /// `from_host` to the worker that `to` names, in one write. The old copy
    /// is recorded as revoked until its worker cancels it. A copy of the
    /// task revoked before on the new worker is no longer due: the caller
    /// cancelled it first.
    pub async fn move_source_task(
        &self,
        id: &str,
        from_host: &str,
        from_worker: &str,
        to: &SourceTaskReference,
    ) -> Result<Task> {
        let mut tx = self.w().begin().await?;
        Self::moving_reference_in_tx(&mut tx, id, from_host, from_worker).await?;
        let ts = now();
        sqlx::query("UPDATE source_task_references SET host=?, worker_id=?, request=?, cache=?, stale=0, cancel_requested=0, retry_requested=0, dependency_failure=NULL, failure_operation_id=NULL, failure_revision=NULL, authorization_revision=NULL, progress_id=?, progress_at=?, updated_at=? WHERE id=?")
            .bind(&to.host).bind(&to.worker_id).bind(&to.request).bind(&to.cache)
            .bind(new_id()).bind(&ts).bind(&ts).bind(id).execute(&mut *tx).await?;
        Self::revoke_in_tx(&mut tx, id, from_host, from_worker).await?;
        sqlx::query(
            "DELETE FROM revoked_task_copies WHERE task_id = ? AND host = ? AND worker_id = ?",
        )
        .bind(id)
        .bind(&to.host)
        .bind(&to.worker_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        self.publish_move(id).await
    }

    /// Move source reference `id` from the worker `from_worker` of
    /// `from_host` to this daemon, in one write. The task is `pending` in
    /// its goal, or `ready` where it has none, and its next start enters the
    /// column it was in. The old copy is recorded as revoked until its
    /// worker cancels it.
    pub async fn move_source_task_here(
        &self,
        id: &str,
        from_host: &str,
        from_worker: &str,
        here: MoveHere,
    ) -> Result<Task> {
        let mut tx = self.w().begin().await?;
        let reference = Self::moving_reference_in_tx(&mut tx, id, from_host, from_worker).await?;
        let links = Self::dependency_links_in_tx(&mut tx, id).await?;
        sqlx::query("DELETE FROM source_task_references WHERE id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        let goal_less = reference.goal_id.is_empty();
        let status = if goal_less {
            TaskStatus::Ready
        } else {
            TaskStatus::Pending
        };
        sqlx::query("INSERT INTO tasks (id, goal_id, repo_id, title, description, status, branch, created_at, updated_at) VALUES (?, NULLIF(?, ''), ?, ?, ?, ?, ?, ?, ?)")
            .bind(id).bind(&reference.goal_id).bind(&reference.repo_id).bind(&here.title)
            .bind(&here.description).bind(status.as_str())
            .bind(crate::tasks::branch_name(&here.title, id))
            .bind(&reference.created_at).bind(now()).execute(&mut *tx).await?;
        if goal_less {
            if let Some(workflow) = &here.workflow {
                sqlx::query("INSERT INTO task_workflows (task_id, workflow) VALUES (?, ?)")
                    .bind(id)
                    .bind(workflow)
                    .execute(&mut *tx)
                    .await?;
            }
            for step in &here.steps {
                sqlx::query("INSERT INTO remote_task_steps (task_id, ordinal, id, title, description, skills, ranks, gate) VALUES (?, ?, ?, ?, ?, ?, ?, ?)")
                    .bind(id).bind(step.ordinal).bind(&step.id).bind(&step.title).bind(&step.description)
                    .bind(&step.skills).bind(&step.ranks).bind(&step.gate).execute(&mut *tx).await?;
            }
        }
        Self::staff_agents_in_tx(&mut tx, id, &here.agents).await?;
        Self::record_move_in_tx(&mut tx, id, here.step.as_deref()).await?;
        Self::revoke_in_tx(&mut tx, id, from_host, from_worker).await?;
        Self::restore_dependency_links_in_tx(&mut tx, &links).await?;
        tx.commit().await?;
        self.publish_move(id).await
    }

    /// The copies of moved tasks that the worker of `host` still holds.
    pub async fn revoked_task_copies(&self, host: &str) -> Result<Vec<RevokedTaskCopy>> {
        Ok(sqlx::query_as(
            "SELECT * FROM revoked_task_copies WHERE host = ? ORDER BY created_at, task_id",
        )
        .bind(host)
        .fetch_all(self.r())
        .await?)
    }

    /// Forget a revoked copy: its worker cancelled it, or holds no such task.
    pub async fn remove_revoked_task_copy(&self, copy: &RevokedTaskCopy) -> Result<()> {
        sqlx::query(
            "DELETE FROM revoked_task_copies WHERE task_id = ? AND host = ? AND worker_id = ?",
        )
        .bind(&copy.task_id)
        .bind(&copy.host)
        .bind(&copy.worker_id)
        .execute(self.w())
        .await?;
        Ok(())
    }

    /// How task `id` starts, where it moved here.
    pub async fn task_move(&self, id: &str) -> Result<Option<TaskMove>> {
        Ok(sqlx::query_as("SELECT * FROM task_moves WHERE task_id = ?")
            .bind(id)
            .fetch_optional(self.r())
            .await?)
    }

    /// The branch of moved task `id` has started afresh.
    pub async fn clear_fresh_branch(&self, id: &str) -> Result<()> {
        sqlx::query("UPDATE task_moves SET fresh_branch = 0 WHERE task_id = ?")
            .bind(id)
            .execute(self.w())
            .await?;
        Ok(())
    }

    /// Record that task `id` moved here, to start on `step`.
    pub(crate) async fn record_move_in_tx(
        tx: &mut Transaction<'_, Sqlite>,
        id: &str,
        step: Option<&str>,
    ) -> Result<()> {
        sqlx::query("INSERT INTO task_moves (task_id, step, fresh_branch) VALUES (?, ?, 1) ON CONFLICT(task_id) DO UPDATE SET step = excluded.step, fresh_branch = 1")
            .bind(id)
            .bind(step)
            .execute(&mut **tx)
            .await?;
        Ok(())
    }

    /// The reference `id` as it is now, refused where it no longer names the
    /// worker the move read, or cannot move.
    async fn moving_reference_in_tx(
        tx: &mut Transaction<'_, Sqlite>,
        id: &str,
        from_host: &str,
        from_worker: &str,
    ) -> Result<SourceTaskReference> {
        let reference: SourceTaskReference =
            sqlx::query_as("SELECT * FROM source_task_references WHERE id = ?")
                .bind(id)
                .fetch_optional(&mut **tx)
                .await?
                .ok_or_else(|| crate::not_found("task", id))?;
        if reference.host != from_host || reference.worker_id != from_worker {
            return Err(StoreError::Conflict(
                "the task moved meanwhile; read it again".into(),
            ));
        }
        if reference.cancel_requested != 0 {
            return Err(StoreError::Conflict(
                "the task is being cancelled; it cannot move".into(),
            ));
        }
        let status: String = sqlx::query_scalar("SELECT status FROM task_index WHERE id = ?")
            .bind(id)
            .fetch_one(&mut **tx)
            .await?;
        movable(&status)?;
        Ok(reference)
    }

    async fn revoke_in_tx(
        tx: &mut Transaction<'_, Sqlite>,
        id: &str,
        host: &str,
        worker_id: &str,
    ) -> Result<()> {
        sqlx::query("INSERT OR IGNORE INTO revoked_task_copies (task_id, host, worker_id, created_at) VALUES (?, ?, ?, ?)")
            .bind(id).bind(host).bind(worker_id).bind(now()).execute(&mut **tx).await?;
        Ok(())
    }

    /// Each dependency edge that names task `id`, either way round.
    async fn dependency_links_in_tx(
        tx: &mut Transaction<'_, Sqlite>,
        id: &str,
    ) -> Result<Vec<(String, String)>> {
        Ok(sqlx::query_as(
            "SELECT task_id, depends_on_task_id FROM task_dependencies WHERE task_id = ? OR depends_on_task_id = ?",
        )
        .bind(id)
        .bind(id)
        .fetch_all(&mut **tx)
        .await?)
    }

    /// Write the dependency edges that the swap of a task's record dropped.
    async fn restore_dependency_links_in_tx(
        tx: &mut Transaction<'_, Sqlite>,
        links: &[(String, String)],
    ) -> Result<()> {
        for (task, upstream) in links {
            sqlx::query(
                "INSERT OR IGNORE INTO task_dependencies (task_id, depends_on_task_id) VALUES (?, ?)",
            )
            .bind(task)
            .bind(upstream)
            .execute(&mut **tx)
            .await?;
        }
        Ok(())
    }

    /// Announce task `id` on its new host, and its goal or the attention
    /// list.
    async fn publish_move(&self, id: &str) -> Result<Task> {
        let task = self.get_task(id).await?;
        self.publish(Change::TaskUpdated {
            task: task.clone(),
            transition: None,
        });
        match &task.goal_id {
            Some(goal) => self.publish_goal_update(goal).await?,
            None => self.publish(Change::AttentionChanged),
        }
        Ok(task)
    }
}
