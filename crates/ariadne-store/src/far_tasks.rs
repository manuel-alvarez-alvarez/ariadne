//! The far tasks of a goal (hosts): tasks that run on another host. The goal's
//! daemon keeps each one in its own task list, with its host, the linked goal
//! on that host and the task there, and mirrors what the host reports of it.

use ariadne_core::id::new_id;
use ariadne_core::{Actor, GoalStatus, TaskStatus};

use crate::{Change, Result, Store, Task, TaskTransition, now};

/// What the host reports of a far task: the fields its goal's daemon mirrors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FarTaskState {
    pub status: TaskStatus,
    pub step: Option<String>,
    pub branch: String,
    pub pr_url: Option<String>,
    pub merge_commit: Option<String>,
    /// Why a `failed` or `cancelled` task ended, as the host gives it.
    pub reason: Option<String>,
}

impl Store {
    /// The far tasks on `host` whose goal is not over, and those that are
    /// subtasks, oldest first. A subtask that ended with its parent still owes
    /// its host the cancel.
    pub async fn list_far_tasks(&self, host: &str) -> Result<Vec<Task>> {
        Ok(sqlx::query_as::<_, Task>(
            "SELECT * FROM tasks WHERE host = ?
               AND (parent_id IS NOT NULL
                    OR goal_id IN (SELECT id FROM goals WHERE status IN ('planning', 'active')))
             ORDER BY id",
        )
        .bind(host)
        .fetch_all(self.r())
        .await?)
    }

    /// The hosts other than `local` of the tasks and source references of
    /// goal `goal_id` (daemon-link, "Dispatch of a goal event").
    pub async fn far_hosts_of_goal(&self, goal_id: &str) -> Result<Vec<String>> {
        Ok(sqlx::query_scalar(
            "SELECT host FROM tasks WHERE goal_id = ? AND host <> 'local'
             UNION SELECT host FROM source_task_references WHERE goal_id = ?",
        )
        .bind(goal_id)
        .bind(goal_id)
        .fetch_all(self.r())
        .await?)
    }

    /// The tasks on a host other than `local` that depend on `task_id`, and
    /// the host of each (daemon-link, "Dispatch of a task event").
    pub async fn far_dependents(&self, task_id: &str) -> Result<Vec<(String, String)>> {
        Ok(sqlx::query_as(
            "SELECT t.id, t.host FROM task_dependencies d
               JOIN task_index t ON t.id = d.task_id
             WHERE d.depends_on_task_id = ? AND t.host <> 'local'",
        )
        .bind(task_id)
        .fetch_all(self.r())
        .await?)
    }

    /// The far subtasks of task `task_id`, and the host of each (daemon-link,
    /// "Dispatch of an event of a parent").
    pub async fn far_subtask_hosts(&self, task_id: &str) -> Result<Vec<(String, String)>> {
        Ok(sqlx::query_as(
            "SELECT id, host FROM source_task_references WHERE parent_id = ? ORDER BY id",
        )
        .bind(task_id)
        .fetch_all(self.r())
        .await?)
    }

    /// The far tasks that went to `host`, whatever their goal and status,
    /// oldest first: what the goal's daemon reads again on the host's next
    /// `ready`.
    pub async fn list_sent_far_tasks(&self, host: &str) -> Result<Vec<Task>> {
        Ok(sqlx::query_as::<_, Task>(
            "SELECT * FROM tasks WHERE host = ? AND far_task_id IS NOT NULL ORDER BY id",
        )
        .bind(host)
        .fetch_all(self.r())
        .await?)
    }

    /// The far task that `host` knows as `far_task_id`, if there is one.
    pub async fn far_task_by_far_id(&self, host: &str, far_task_id: &str) -> Result<Option<Task>> {
        Ok(
            sqlx::query_as::<_, Task>(
                "SELECT * FROM task_index WHERE host = ? AND far_task_id = ?",
            )
            .bind(host)
            .bind(far_task_id)
            .fetch_optional(self.r())
            .await?,
        )
    }

    /// Record the linked goal and the task that the host made of a far task.
    pub async fn set_far_task(
        &self,
        task_id: &str,
        far_goal_id: &str,
        far_task_id: &str,
    ) -> Result<()> {
        let n = sqlx::query(
            "UPDATE tasks SET far_goal_id = ?, far_task_id = ?, updated_at = ? WHERE id = ?",
        )
        .bind(far_goal_id)
        .bind(far_task_id)
        .bind(now())
        .bind(task_id)
        .execute(self.w())
        .await?
        .rows_affected();
        self.publish_task_update(task_id, n).await
    }

    /// Set `host_unreachable` on each far task of `host`, whatever its goal.
    /// Only a task that changes is written and announced.
    pub async fn set_host_unreachable(&self, host: &str, unreachable: bool) -> Result<()> {
        self.set_host_unreachable_except(host, unreachable, &[])
            .await
    }

    /// [`Store::set_host_unreachable`], except for the tasks in `except`,
    /// which keep their flag: a link stream that caught up leaves stale the
    /// tasks whose frames it holds for a replay (daemon-link, "Holds from
    /// frames during the batched read").
    pub async fn set_host_unreachable_except(
        &self,
        host: &str,
        unreachable: bool,
        except: &[String],
    ) -> Result<()> {
        self.source_tasks_unreachable(host, unreachable).await?;
        let flag = i64::from(unreachable);
        let except = serde_json::to_string(except).expect("ids serialize");
        let changed: Vec<String> = sqlx::query_scalar(
            "UPDATE tasks SET host_unreachable = ?, updated_at = ?
             WHERE host = ? AND host_unreachable <> ?
               AND id NOT IN (SELECT value FROM json_each(?))
             RETURNING id",
        )
        .bind(flag)
        .bind(now())
        .bind(host)
        .bind(flag)
        .bind(except)
        .fetch_all(self.w())
        .await?;
        for id in changed {
            self.publish_task_update(&id, 1).await?;
        }
        Ok(())
    }

    /// Mark one far task stale or fresh.
    pub async fn set_far_task_unreachable(&self, task_id: &str, unreachable: bool) -> Result<()> {
        let flag = i64::from(unreachable);
        let changed: Option<String> = sqlx::query_scalar(
            "UPDATE tasks SET host_unreachable = ?, updated_at = ?
             WHERE id = ? AND host_unreachable <> ?
             RETURNING id",
        )
        .bind(flag)
        .bind(now())
        .bind(task_id)
        .bind(flag)
        .fetch_optional(self.w())
        .await?;
        if let Some(id) = changed {
            self.publish_task_update(&id, 1).await?;
        }
        Ok(())
    }

    /// Record that the host has no task for legacy far task `task_id` any
    /// more: its status there has ended, and no cancel is due (daemon-link,
    /// "Decision from the source store"). A snapshot no newer than the last one
    /// written, a frame that came late or again, writes nothing over it; a
    /// newer one still writes.
    pub async fn far_task_gone(&self, task_id: &str) -> Result<()> {
        sqlx::query(
            "INSERT INTO far_task_versions (task_id, host_updated_at, host_status)
             VALUES (?, '', 'gone')
             ON CONFLICT (task_id) DO UPDATE SET host_status = 'gone'",
        )
        .bind(task_id)
        .execute(self.w())
        .await?;
        Ok(())
    }

    /// Write what the host reports of a far task, and clear its
    /// `host_unreachable`. A change of status writes a transition by the
    /// daemon with the host's reason. The host's own state machine has
    /// checked the move, so this one checks nothing. Answers whether the
    /// status changed. Nothing is written or announced when nothing changed.
    ///
    /// A far task whose state is final here is never written: one that is
    /// `finished` or `cancelled`, and one whose goal is over. So a host that
    /// goes on with a task cancelled here cannot undo the cancellation.
    /// Write what the host reports of a far task. Where `fresh`, the task is
    /// no longer `host_unreachable`. A link stream that catches up writes
    /// with `fresh` false: the task stays stale until the catch-up ends
    /// (daemon-link, "Unreachable flag after a resume"). `version` is the
    /// host's `updated_at` of the snapshot: one older than the newest written
    /// writes nothing, in the same transaction as the check (daemon-link,
    /// "Older snapshot after the batched read").
    pub async fn mirror_far_task(
        &self,
        task_id: &str,
        state: &FarTaskState,
        fresh: bool,
        version: Option<&str>,
    ) -> Result<bool> {
        self.mirror_far_task_mapped(task_id, state, fresh, version, None)
            .await
    }

    /// Record the answer of the send of legacy far task `task_id`: the
    /// goal and the task the host made, and its snapshot, in one
    /// transaction. No reader sees the one without the other, and a send
    /// cut off between them leaves neither (daemon-link).
    pub async fn record_far_task(
        &self,
        task_id: &str,
        far_goal_id: &str,
        far_task_id: &str,
        state: &FarTaskState,
        version: &str,
    ) -> Result<bool> {
        self.mirror_far_task_mapped(
            task_id,
            state,
            false,
            Some(version),
            Some((far_goal_id, far_task_id)),
        )
        .await
    }

    async fn mirror_far_task_mapped(
        &self,
        task_id: &str,
        state: &FarTaskState,
        fresh: bool,
        version: Option<&str>,
        mapping: Option<(&str, &str)>,
    ) -> Result<bool> {
        // One writer at a time: each wait goes in after its commit, in the
        // order of the commits.
        let _order = self.far_mirrors.lock().await;
        let mut tx = self.w().begin().await?;
        let task: Task = Self::fetch_by_in_tx(&mut tx, "task", "tasks", task_id).await?;
        // Only a far task takes what a host reports. A task that moved to
        // this daemon while the report was on its way takes nothing (hosts).
        if task.host.is_none() {
            return Ok(false);
        }
        let mapped = mapping.is_some();
        if let Some((far_goal_id, far_task_id)) = mapping {
            sqlx::query(
                "UPDATE tasks SET far_goal_id = ?, far_task_id = ?, updated_at = ? WHERE id = ?",
            )
            .bind(far_goal_id)
            .bind(far_task_id)
            .bind(now())
            .bind(task_id)
            .execute(&mut *tx)
            .await?;
        }
        if let Some(version) = version {
            let newest: Option<(String, String)> = sqlx::query_as(
                "SELECT host_updated_at, host_status FROM far_task_versions WHERE task_id = ?",
            )
            .bind(task_id)
            .fetch_optional(&mut *tx)
            .await?;
            // Older than the newest written; or, where the host has no such
            // task any more, no newer than the last one it had.
            if newest.is_some_and(|(newest, status)| {
                newest.as_str() > version || (status == "gone" && newest.as_str() >= version)
            }) {
                // The mapping, if any, holds all the same.
                if mapped {
                    tx.commit().await?;
                    self.publish_wait(task_id, true).await?;
                }
                return Ok(false);
            }
            sqlx::query(
                "INSERT INTO far_task_versions (task_id, host_updated_at, host_status)
                 VALUES (?, ?, ?)
                 ON CONFLICT (task_id) DO UPDATE SET
                   host_updated_at = excluded.host_updated_at,
                   host_status = excluded.host_status",
            )
            .bind(task_id)
            .bind(version)
            .bind(state.status.as_str())
            .execute(&mut *tx)
            .await?;
        }
        // What the worker says holds the task back, kept or cleared with each
        // snapshot that passes the check, also one that leaves the status as
        // it was. It goes in once the snapshot is committed: an older or a
        // failed snapshot never writes it.
        let wait = (!state.status.is_terminal())
            .then_some(state.reason.as_deref())
            .flatten();
        let over: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM goals WHERE id = ? AND status IN ('completed', 'cancelled'))",
        )
        .bind(&task.goal_id)
        .fetch_one(&mut *tx)
        .await?;
        if over || ended(&task) {
            // The state stays final, but a fresh snapshot makes it fresh.
            let cleared = fresh && task.is_host_unreachable();
            if cleared {
                sqlx::query("UPDATE tasks SET host_unreachable = 0, updated_at = ? WHERE id = ?")
                    .bind(now())
                    .bind(task_id)
                    .execute(&mut *tx)
                    .await?;
            }
            tx.commit().await?;
            let waits = self.apply_wait(task_id, wait) || cleared || mapped;
            self.publish_wait(task_id, waits).await?;
            return Ok(false);
        }
        let moved = task.status() != state.status;
        if !moved
            && task.step == state.step
            && task.branch == state.branch
            && task.pr_url == state.pr_url
            && task.merge_commit == state.merge_commit
            && !(fresh && task.is_host_unreachable())
        {
            tx.commit().await?;
            let waits = self.apply_wait(task_id, wait) || mapped;
            self.publish_wait(task_id, waits).await?;
            return Ok(false);
        }
        let timestamp = now();
        sqlx::query(
            "UPDATE tasks SET status = ?, step = ?, branch = ?, pr_url = ?, merge_commit = ?,
                              host_unreachable = CASE WHEN ? THEN 0 ELSE host_unreachable END,
                              updated_at = ?
             WHERE id = ?",
        )
        .bind(state.status.as_str())
        .bind(&state.step)
        .bind(&state.branch)
        .bind(&state.pr_url)
        .bind(&state.merge_commit)
        .bind(fresh)
        .bind(&timestamp)
        .bind(task_id)
        .execute(&mut *tx)
        .await?;
        let transition = if moved {
            let transition = TaskTransition {
                from_step: task.step.clone(),
                to_step: state.step.clone(),
                id: new_id(),
                task_id: task.id.clone(),
                from_status: task.status.clone(),
                to_status: state.status.as_str().to_string(),
                actor: Actor::Daemon.as_str().to_string(),
                reason: state.reason.clone(),
                created_at: timestamp,
            };
            sqlx::query(
                "INSERT INTO task_transitions (id, task_id, from_status, to_status, actor, reason, created_at, from_step, to_step)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(&transition.id)
            .bind(&transition.task_id)
            .bind(&transition.from_status)
            .bind(&transition.to_status)
            .bind(&transition.actor)
            .bind(&transition.reason)
            .bind(&transition.created_at)
            .bind(&transition.from_step)
            .bind(&transition.to_step)
            .execute(&mut *tx)
            .await?;
            Some(transition)
        } else {
            None
        };
        tx.commit().await?;
        self.apply_wait(task_id, wait);
        let task = self.get_task(task_id).await?;
        self.publish(Change::TaskUpdated { task, transition });
        Ok(moved)
    }

    /// Keep `wait` as why `task_id` waits. Whether it changed.
    fn apply_wait(&self, task_id: &str, wait: Option<&str>) -> bool {
        let mut waits = self.task_waits.lock().unwrap();
        match wait {
            Some(wait) => {
                waits
                    .insert(task_id.to_string(), wait.to_string())
                    .as_deref()
                    != Some(wait)
            }
            None => waits.remove(task_id).is_some(),
        }
    }

    /// The status the host gave in the newest snapshot written of legacy far
    /// task `task_id`, if one was written with its version (daemon-link,
    /// "Decision from the source store").
    pub async fn far_task_host_status(&self, task_id: &str) -> Result<Option<TaskStatus>> {
        let status: Option<String> =
            sqlx::query_scalar("SELECT host_status FROM far_task_versions WHERE task_id = ?")
                .bind(task_id)
                .fetch_optional(self.r())
                .await?;
        Ok(status.and_then(|status| match status.as_str() {
            "gone" => Some(TaskStatus::Cancelled),
            status => status.parse().ok(),
        }))
    }

    /// Publish a task whose wait alone changed.
    async fn publish_wait(&self, task_id: &str, changed: bool) -> Result<()> {
        if changed {
            let task = self.get_task(task_id).await?;
            self.publish(Change::TaskUpdated {
                task,
                transition: None,
            });
        }
        Ok(())
    }
}

/// Whether the state of far task `task` is final on this daemon: it is
/// `finished` or `cancelled`, or its goal is over. A subtask of a parent that
/// ended has ended too.
pub fn is_final(task: &Task, goal: Option<&crate::Goal>) -> bool {
    ended(task)
        || goal.is_some_and(|goal| {
            matches!(goal.status(), GoalStatus::Completed | GoalStatus::Cancelled)
        })
}

fn ended(task: &Task) -> bool {
    matches!(task.status(), TaskStatus::Finished | TaskStatus::Cancelled)
}
