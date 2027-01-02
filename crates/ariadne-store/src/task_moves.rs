//! A task that moves to another host (hosts): the swap of its record, the
//! copies the source no longer owns, and how it starts on its new host.
//!
//! A move of a source reference runs in three writes. [`Store::begin_source_move`]
//! marks the reference: from then on no worker answer is cached on it and no
//! authorization is claimed for it. The daemon revokes the old copy on its
//! worker. Then one swap write records the new owner and ends the mark, or
//! [`Store::end_source_move`] ends the mark of a move that did not finish.
//! The mark holds the move's plan, so the follower of the old host finishes
//! or ends a move whose revoke answer was lost, also after a daemon stop.
//! A move records the draft it sends before it sends it
//! ([`Store::record_move_draft`]), so a draft that no swap takes is
//! cancelled, also after a daemon stop.
use ariadne_core::{TaskStatus, id::new_id};
use sqlx::{Sqlite, Transaction};

use crate::{
    Change, GoalStep, NewTaskAgent, Result, SourceTaskReference, Store, StoreError, Task, now,
};

/// How a task that moved here starts (hosts).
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

/// A copy of a task that the source no longer owns (hosts): the copy a move
/// left on its old worker, or the draft of a move that did not finish.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct RevokedTaskCopy {
    pub task_id: String,
    pub host: String,
    pub worker_id: String,
    /// The move that made the copy, empty for a copy that no move made.
    pub move_id: String,
    pub created_at: String,
    /// 1 while the move that sent this draft runs.
    pub deciding: i64,
}

impl RevokedTaskCopy {
    pub fn new(task_id: &str, host: &str, worker_id: &str, move_id: &str) -> Self {
        Self {
            task_id: task_id.into(),
            host: host.into(),
            worker_id: worker_id.into(),
            move_id: move_id.into(),
            created_at: now(),
            deciding: 0,
        }
    }
}

/// A task that moves from a worker to this daemon.
pub struct MoveHere {
    pub title: String,
    pub title_source: Option<String>,
    pub title_session_id: Option<String>,
    pub description: String,
    /// The issue that the task came from.
    pub issue_url: Option<String>,
    /// The branch the task works on, kept on every host.
    pub branch: String,
    pub agents: Vec<NewTaskAgent>,
    /// The workflow of a task of no goal. A goal task takes its goal's.
    pub workflow: Option<String>,
    /// The columns of a task of no goal.
    pub steps: Vec<GoalStep>,
    /// The column the task starts on.
    pub step: Option<String>,
}

/// The state of a task that a move read before it sent anything. The swap
/// refuses a task that changed since: an edit, a start, a new status.
pub struct MoveSnapshot {
    pub status: String,
    pub updated_at: String,
}

impl MoveSnapshot {
    /// The state of `task` as it was read.
    pub fn of(task: &Task) -> Self {
        Self {
            status: task.status.clone(),
            updated_at: task.updated_at.clone(),
        }
    }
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

fn changed() -> StoreError {
    StoreError::Conflict("the task changed during the move; read it again".into())
}

impl Store {
    /// Move local task `id` to a worker, as `reference`, in one write. The
    /// task keeps its id, goal and dependencies. Its local record, with its
    /// sessions and transitions, goes. Refused where the task changed since
    /// `snapshot`, or has a running agent. The draft of the move is the
    /// worker's copy now, so its revoked record goes.
    pub async fn move_local_task_to_source(
        &self,
        id: &str,
        snapshot: &MoveSnapshot,
        reference: SourceTaskReference,
    ) -> Result<Task> {
        let mut tx = self.w().begin().await?;
        let task: Task = Self::fetch_by_in_tx(&mut tx, "task", "tasks", id).await?;
        movable(&task.status)?;
        if task.status != snapshot.status || task.updated_at != snapshot.updated_at {
            return Err(changed());
        }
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
        // The worker of a task with a subtask has no record of that subtask
        // (hosts, "Other refused moves").
        if sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM task_index WHERE parent_id = ?)",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?
        {
            return Err(StoreError::Conflict(
                "the task has subtasks; it cannot move".into(),
            ));
        }
        let links = Self::dependency_links_in_tx(&mut tx, id).await?;
        let starts = Self::stacked_start_links_in_tx(&mut tx, id).await?;
        let started: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM task_first_starts WHERE task_id = ?)")
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
        sqlx::query("DELETE FROM tasks WHERE id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT INTO source_task_references (id, goal_id, repo_id, host, worker_id, request, cache, stale, move_id, start_step, created_at, updated_at, base_branch, landing, parent_id, parent_step, subtask_ordinal) VALUES (?, ?, ?, ?, ?, ?, ?, 0, ?, ?, ?, ?, ?, ?, ?, ?, ?)")
            .bind(id).bind(&reference.goal_id).bind(&reference.repo_id).bind(&reference.host)
            .bind(&reference.worker_id).bind(&reference.request).bind(&reference.cache)
            .bind(&reference.move_id).bind(&reference.start_step)
            .bind(&task.created_at).bind(now()).bind(&reference.base_branch).bind(&task.landing)
            .bind(&task.parent_id).bind(&task.parent_step).bind(task.subtask_ordinal).execute(&mut *tx).await?;
        Self::forget_copy_in_tx(
            &mut tx,
            id,
            &reference.host,
            &reference.worker_id,
            &reference.move_id,
        )
        .await?;
        Self::restore_dependency_links_in_tx(&mut tx, &links).await?;
        Self::restore_stacked_start_links_in_tx(&mut tx, &starts).await?;
        if started {
            sqlx::query("INSERT OR IGNORE INTO task_first_starts (task_id) VALUES (?)")
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        self.publish_move(id).await
    }

    /// Mark source reference `id` as moving by `move_id`, with the move's
    /// `plan`. Refused where it no longer names the worker `from_worker` of
    /// `from_host`, where it cannot move, or where it changed since `cache`
    /// was read. While marked, no worker answer is cached on it and no
    /// authorization is claimed for it. Answers the reference as the mark
    /// found it: its authorization claim is the one the move must respect.
    pub async fn begin_source_move(
        &self,
        id: &str,
        from_host: &str,
        from_worker: &str,
        cache: &str,
        move_id: &str,
        plan: &str,
    ) -> Result<SourceTaskReference> {
        let mut tx = self.w().begin().await?;
        let mut reference =
            Self::moving_reference_in_tx(&mut tx, id, from_host, from_worker).await?;
        if reference.moving.is_some() {
            return Err(StoreError::Conflict(
                "the task is moving already; read it again".into(),
            ));
        }
        if reference.cache != cache {
            return Err(changed());
        }
        sqlx::query("UPDATE source_task_references SET moving = ?, move_plan = ? WHERE id = ?")
            .bind(move_id)
            .bind(plan)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        reference.moving = Some(move_id.into());
        reference.move_plan = Some(plan.into());
        Ok(reference)
    }

    /// End the mark of move `move_id` on reference `id`, which did not
    /// finish. The reference stays with its worker.
    pub async fn end_source_move(&self, id: &str, move_id: &str) -> Result<()> {
        let n = sqlx::query(
            "UPDATE source_task_references SET moving = NULL, move_plan = NULL, move_waits = 0 WHERE id = ? AND moving = ?",
        )
        .bind(id)
        .bind(move_id)
        .execute(self.w())
        .await?
        .rows_affected();
        if n != 0 {
            self.publish(Change::TaskUpdated {
                task: self.get_task(id).await?,
                transition: None,
            });
        }
        Ok(())
    }

    /// The references of `host` whose move waits for the host: their
    /// follower finishes or ends each move, by its plan.
    pub async fn waiting_source_moves(&self, host: &str) -> Result<Vec<SourceTaskReference>> {
        Ok(sqlx::query_as(
            "SELECT * FROM source_task_references WHERE host = ? AND moving IS NOT NULL AND move_waits <> 0 ORDER BY id",
        )
        .bind(host)
        .fetch_all(self.r())
        .await?)
    }

    /// Leave move `move_id` of reference `id` to the follower of the old
    /// host, which finishes or ends it when the host answers, and announce
    /// the task so the follower acts.
    pub async fn leave_move_to_host(&self, id: &str, move_id: &str) -> Result<()> {
        sqlx::query("UPDATE source_task_references SET move_waits = 1 WHERE id = ? AND moving = ?")
            .bind(id)
            .bind(move_id)
            .execute(self.w())
            .await?;
        self.publish(Change::TaskUpdated {
            task: self.get_task(id).await?,
            transition: None,
        });
        Ok(())
    }

    /// End the moves that a daemon stop ended. The draft of a local move, or of
    /// an approval of a plan (plan-documents), is given up: neither one ever
    /// finishes. A move of a source reference keeps its mark and its draft, and
    /// waits for the follower of its old host, which finishes or ends it by its
    /// plan.
    pub async fn end_unfinished_moves(&self) -> Result<()> {
        let mut tx = self.w().begin().await?;
        sqlx::query("UPDATE source_task_references SET move_waits = 1 WHERE moving IS NOT NULL")
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE revoked_task_copies SET deciding = 0 WHERE deciding <> 0 AND NOT EXISTS (SELECT 1 FROM source_task_references r WHERE r.id = revoked_task_copies.task_id AND r.moving = revoked_task_copies.move_id)")
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Move source reference `id`, marked by move `to.move_id`, to the
    /// worker that `to` names, in one write. The old copy is recorded as
    /// revoked, unless its worker `revoked` it already. The draft of the move
    /// is the worker's copy now, so its revoked record goes.
    pub async fn move_source_task(
        &self,
        id: &str,
        from_host: &str,
        from_worker: &str,
        to: &SourceTaskReference,
        revoked: bool,
    ) -> Result<Task> {
        let mut tx = self.w().begin().await?;
        let reference =
            Self::marked_reference_in_tx(&mut tx, id, from_host, from_worker, &to.move_id).await?;
        let ts = now();
        sqlx::query("UPDATE source_task_references SET host=?, worker_id=?, request=?, cache=?, stale=0, cancel_requested=0, retry_requested=0, dependency_failure=NULL, failure_operation_id=NULL, failure_revision=NULL, authorization_revision=NULL, progress_id=?, progress_at=?, updated_at=?, move_id=?, start_step=?, landing_hold=NULL, told=NULL, moving=NULL, move_plan=NULL, move_waits=0 WHERE id=?")
            .bind(&to.host).bind(&to.worker_id).bind(&to.request).bind(&to.cache)
            .bind(new_id()).bind(&ts).bind(&ts).bind(&to.move_id).bind(&to.start_step)
            .bind(id).execute(&mut *tx).await?;
        if !revoked {
            Self::revoke_in_tx(&mut tx, &reference).await?;
        }
        Self::forget_copy_in_tx(&mut tx, id, &to.host, &to.worker_id, &to.move_id).await?;
        tx.commit().await?;
        self.publish_revoked(revoked);
        self.publish_move(id).await
    }

    /// Move source reference `id`, marked by move `move_id`, from the worker
    /// `from_worker` of `from_host` to this daemon, in one write. The task is
    /// `pending` in its goal, or `ready` where it has none, and its next
    /// start enters `here.step`. The old copy is recorded as revoked, unless
    /// its worker `revoked` it already.
    pub async fn move_source_task_here(
        &self,
        id: &str,
        from_host: &str,
        from_worker: &str,
        move_id: &str,
        here: MoveHere,
        revoked: bool,
    ) -> Result<Task> {
        let mut tx = self.w().begin().await?;
        let reference =
            Self::marked_reference_in_tx(&mut tx, id, from_host, from_worker, move_id).await?;
        let links = Self::dependency_links_in_tx(&mut tx, id).await?;
        let starts = Self::stacked_start_links_in_tx(&mut tx, id).await?;
        let started: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM task_first_starts WHERE task_id = ?)")
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
        sqlx::query("DELETE FROM source_task_references WHERE id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        let goal_less = reference.goal_id.is_empty();
        // A subtask waits for its parent, and its base is the branch of that
        // parent (hosts, "Status after a move").
        let subtask = reference.parent_id.is_some();
        let status = if goal_less && !subtask {
            TaskStatus::Ready
        } else {
            TaskStatus::Pending
        };
        sqlx::query("INSERT INTO tasks (id, goal_id, repo_id, title, description, status, branch, created_at, updated_at, title_source, title_session_id, base_branch, landing, parent_id, parent_step, subtask_ordinal, issue_url) VALUES (?, NULLIF(?, ''), ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)")
            .bind(id).bind(&reference.goal_id).bind(&reference.repo_id).bind(&here.title)
            .bind(&here.description).bind(status.as_str()).bind(&here.branch)
            .bind(&reference.created_at).bind(now()).bind(&here.title_source).bind(&here.title_session_id)
            .bind(reference.base_branch.as_deref().filter(|_| goal_less && !subtask)).bind(&reference.landing)
            .bind(&reference.parent_id).bind(&reference.parent_step).bind(reference.subtask_ordinal).bind(&here.issue_url).execute(&mut *tx).await?;
        if goal_less {
            if let Some(workflow) = &here.workflow {
                sqlx::query("INSERT INTO task_workflows (task_id, workflow) VALUES (?, ?)")
                    .bind(id)
                    .bind(workflow)
                    .execute(&mut *tx)
                    .await?;
            }
            Self::save_steps_in_tx(&mut tx, id, &here.steps).await?;
        }
        Self::staff_agents_in_tx(&mut tx, id, &here.agents).await?;
        Self::record_move_in_tx(&mut tx, id, here.step.as_deref()).await?;
        if !revoked {
            Self::revoke_in_tx(&mut tx, &reference).await?;
        }
        Self::restore_dependency_links_in_tx(&mut tx, &links).await?;
        Self::restore_stacked_start_links_in_tx(&mut tx, &starts).await?;
        if started {
            sqlx::query("INSERT OR IGNORE INTO task_first_starts (task_id) VALUES (?)")
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        self.publish_revoked(revoked);
        self.publish_move(id).await
    }

    /// Wake the followers of the hosts where a swap recorded the old copy as
    /// revoked: the follower of its host revokes it.
    fn publish_revoked(&self, revoked: bool) {
        if !revoked {
            self.publish(Change::AttentionChanged);
        }
    }

    /// Record the draft that a move or an approval of a plan (plan-documents)
    /// sends, before it sends it. It is not cancelled while that runs: the
    /// write that takes the draft forgets it, and one that does not finish
    /// gives it up with [`Self::abandon_move_draft`].
    pub async fn record_move_draft(&self, copy: &RevokedTaskCopy) -> Result<()> {
        sqlx::query("INSERT INTO revoked_task_copies (task_id, host, worker_id, move_id, created_at, deciding) VALUES (?, ?, ?, ?, ?, 1) ON CONFLICT DO UPDATE SET deciding = 1")
            .bind(&copy.task_id).bind(&copy.host).bind(&copy.worker_id).bind(&copy.move_id)
            .bind(&copy.created_at).execute(self.w()).await?;
        Ok(())
    }

    /// The move or the approval that sent `copy` did not finish: the draft is due for cancel,
    /// and the followers of the hosts are woken to revoke it.
    pub async fn abandon_move_draft(&self, copy: &RevokedTaskCopy) -> Result<()> {
        sqlx::query("UPDATE revoked_task_copies SET deciding = 0 WHERE task_id = ? AND host = ? AND worker_id = ? AND move_id = ?")
            .bind(&copy.task_id).bind(&copy.host).bind(&copy.worker_id).bind(&copy.move_id)
            .execute(self.w()).await?;
        self.publish(Change::AttentionChanged);
        Ok(())
    }

    /// The copies that the source does not own and that the worker of
    /// `host` still holds. A copy that the current reference names is the
    /// source's own again, and is not one.
    pub async fn revoked_task_copies(&self, host: &str) -> Result<Vec<RevokedTaskCopy>> {
        Ok(sqlx::query_as(
            "SELECT c.* FROM revoked_task_copies c WHERE c.host = ? AND c.deciding = 0 AND NOT EXISTS (SELECT 1 FROM source_task_references r WHERE r.id = c.task_id AND r.host = c.host AND r.worker_id = c.worker_id AND r.move_id = c.move_id) ORDER BY c.created_at, c.task_id",
        )
        .bind(host)
        .fetch_all(self.r())
        .await?)
    }

    /// The copies of task `id` that the source does not own, on any host
    /// name: a worker under two names holds the copies of both.
    pub async fn revoked_copies_of_task(&self, id: &str) -> Result<Vec<RevokedTaskCopy>> {
        Ok(sqlx::query_as(
            "SELECT c.* FROM revoked_task_copies c WHERE c.task_id = ? AND c.deciding = 0 AND NOT EXISTS (SELECT 1 FROM source_task_references r WHERE r.id = c.task_id AND r.host = c.host AND r.worker_id = c.worker_id AND r.move_id = c.move_id) ORDER BY c.created_at",
        )
        .bind(id)
        .fetch_all(self.r())
        .await?)
    }

    /// Forget a revoked copy: its worker cancelled it, holds a later copy,
    /// or holds no such task.
    pub async fn remove_revoked_task_copy(&self, copy: &RevokedTaskCopy) -> Result<()> {
        let mut tx = self.w().begin().await?;
        Self::forget_copy_in_tx(
            &mut tx,
            &copy.task_id,
            &copy.host,
            &copy.worker_id,
            &copy.move_id,
        )
        .await?;
        tx.commit().await?;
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
        // The worker made the tree below it (hosts, "Other refused moves").
        if sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM task_index WHERE parent_id = ?)",
        )
        .bind(id)
        .fetch_one(&mut **tx)
        .await?
        {
            return Err(StoreError::Conflict(
                "the task has subtasks; it cannot move".into(),
            ));
        }
        Ok(reference)
    }

    /// [`Self::moving_reference_in_tx`], also refused where move `move_id`
    /// no longer marks the reference.
    async fn marked_reference_in_tx(
        tx: &mut Transaction<'_, Sqlite>,
        id: &str,
        from_host: &str,
        from_worker: &str,
        move_id: &str,
    ) -> Result<SourceTaskReference> {
        let reference = Self::moving_reference_in_tx(tx, id, from_host, from_worker).await?;
        if reference.moving.as_deref() != Some(move_id) {
            return Err(StoreError::Conflict(
                "the move no longer holds the task; read it again".into(),
            ));
        }
        Ok(reference)
    }

    /// Record the copy that `reference` names as revoked.
    async fn revoke_in_tx(
        tx: &mut Transaction<'_, Sqlite>,
        reference: &SourceTaskReference,
    ) -> Result<()> {
        sqlx::query("INSERT OR IGNORE INTO revoked_task_copies (task_id, host, worker_id, move_id, created_at) VALUES (?, ?, ?, ?, ?)")
            .bind(&reference.id).bind(&reference.host).bind(&reference.worker_id)
            .bind(&reference.move_id).bind(now()).execute(&mut **tx).await?;
        Ok(())
    }

    pub(crate) async fn forget_copy_in_tx(
        tx: &mut Transaction<'_, Sqlite>,
        id: &str,
        host: &str,
        worker_id: &str,
        move_id: &str,
    ) -> Result<()> {
        sqlx::query("DELETE FROM revoked_task_copies WHERE task_id = ? AND host = ? AND worker_id = ? AND move_id = ?")
            .bind(id).bind(host).bind(worker_id).bind(move_id).execute(&mut **tx).await?;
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

    /// Each stacked start record that names task `id`, either way round.
    async fn stacked_start_links_in_tx(
        tx: &mut Transaction<'_, Sqlite>,
        id: &str,
    ) -> Result<Vec<(String, String)>> {
        Ok(sqlx::query_as(
            "SELECT task_id, depends_on_task_id FROM task_stacked_starts WHERE task_id = ? OR depends_on_task_id = ?",
        )
        .bind(id)
        .bind(id)
        .fetch_all(&mut **tx)
        .await?)
    }

    /// Write the stacked start records that the swap of a task's record
    /// dropped.
    async fn restore_stacked_start_links_in_tx(
        tx: &mut Transaction<'_, Sqlite>,
        links: &[(String, String)],
    ) -> Result<()> {
        for (task, upstream) in links {
            sqlx::query(
                "INSERT OR IGNORE INTO task_stacked_starts (task_id, depends_on_task_id) VALUES (?, ?)",
            )
            .bind(task)
            .bind(upstream)
            .execute(&mut **tx)
            .await?;
        }
        Ok(())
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
