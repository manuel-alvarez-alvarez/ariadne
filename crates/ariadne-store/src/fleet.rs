//! What the fleet state reads from the store, and its revision (daemon-link,
//! part C).
use crate::{Goal, Result, Store, Task};

/// The open goals of this daemon and their tasks, newest change first.
#[derive(Debug, Clone, Default)]
pub struct FleetWork {
    pub goals: Vec<Goal>,
    pub tasks: Vec<Task>,
    /// True where a goal or a task was left out for the limit.
    pub truncated: bool,
}

impl Store {
    /// The goals that are `planning` or `active`, and each task of those
    /// goals and each task with no goal that has not ended: at most
    /// `max_goals` goals and `max_tasks` tasks, the ones that changed last:
    /// a goal by its creation or its latest move to another status, a task by its creation or its latest move
    /// to another status. The answer is sorted by id.
    pub async fn fleet_work(&self, max_goals: usize, max_tasks: usize) -> Result<FleetWork> {
        let mut goals: Vec<Goal> = sqlx::query_as(
            "SELECT * FROM goals WHERE status IN ('planning', 'active')
             ORDER BY COALESCE(fleet_changed_at, updated_at) DESC, id DESC LIMIT ?",
        )
        .bind(max_goals as i64 + 1)
        .fetch_all(self.r())
        .await?;
        let mut tasks: Vec<Task> = sqlx::query_as(
            "SELECT * FROM task_index
             WHERE goal_id IN (SELECT id FROM goals WHERE status IN ('planning', 'active'))
                OR (goal_id IS NULL AND status NOT IN ('finished', 'cancelled'))
             ORDER BY CASE
                 WHEN EXISTS (SELECT 1 FROM tasks x WHERE x.id = task_index.id)
                 THEN MAX(created_at, COALESCE(
                     (SELECT MAX(t.created_at) FROM task_transitions t
                      WHERE t.task_id = task_index.id), created_at))
                 ELSE COALESCE((SELECT COALESCE(r.fleet_changed_at, r.created_at)
                                FROM source_task_references r
                                WHERE r.id = task_index.id), updated_at) END DESC, id DESC LIMIT ?",
        )
        .bind(max_tasks as i64 + 1)
        .fetch_all(self.r())
        .await?;
        let truncated = goals.len() > max_goals || tasks.len() > max_tasks;
        goals.truncate(max_goals);
        tasks.truncate(max_tasks);
        // The order of the answer is the order of the ids, so a change of
        // a field the fleet state does not hold never moves an entry.
        goals.sort_by(|a, b| a.id.cmp(&b.id));
        tasks.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(FleetWork {
            goals,
            tasks,
            truncated,
        })
    }

    /// The revision of the fleet state with this `content` (a serialized
    /// form of everything the state holds but its revision and receiver).
    /// The same content as the last one keeps its revision. Another content
    /// takes the next one, and the store keeps it before the caller pushes.
    pub async fn fleet_revision(&self, content: &str) -> Result<u64> {
        // Makes the identity row, which the update below needs.
        self.daemon_id().await?;
        let mut tx = self.w().begin().await?;
        let (revision, last): (i64, String) = sqlx::query_as(
            "SELECT fleet_revision, fleet_content FROM daemon_identity WHERE singleton = 1",
        )
        .fetch_one(&mut *tx)
        .await?;
        if last == content {
            return Ok(revision as u64);
        }
        sqlx::query(
            "UPDATE daemon_identity SET fleet_revision = ?, fleet_content = ? WHERE singleton = 1",
        )
        .bind(revision + 1)
        .bind(content)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(revision as u64 + 1)
    }
}
