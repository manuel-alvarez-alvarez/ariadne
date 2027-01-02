//! The members of a parallel step: their state at the last entry of a task
//! into the step, and the call that ends the step (workflows, "Entry into a
//! parallel step", "End of a parallel step").

use std::collections::HashMap;

use ariadne_core::{Actor, MemberStatus, TaskStatus};
use sqlx::{Sqlite, Transaction};

use crate::task_parts::{IDS, ids_json};
use crate::{Change, Result, Store, StoreError, Task, failure_target, now};

/// One member of the parallel step that a task is on.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct TaskMember {
    pub task_id: String,
    pub id: String,
    pub title: String,
    /// As [`MemberStatus`] spells it. Read through [`TaskMember::status`].
    status: String,
    /// What its agent passed it or failed it with. None while it runs.
    pub report: Option<String>,
}

impl TaskMember {
    pub fn status(&self) -> MemberStatus {
        self.status.parse().unwrap_or(MemberStatus::Running)
    }

    /// Whether its agent still works.
    pub fn runs(&self) -> bool {
        self.status() == MemberStatus::Running
    }
}

/// The key of the briefing of `member` for the entry `transition` into its
/// parallel step: each member owns a delivery mark (workflows, "Delivery mark
/// of an entry").
pub fn member_entry(transition: &str, member: &str) -> String {
    format!("{transition}/{member}")
}

/// The transition and the member of a key of [`member_entry`]. None for the
/// key of each other entry, which is the transition alone.
pub(crate) fn entry_of_member(key: &str) -> Option<(&str, &str)> {
    key.split_once('/')
}

impl Store {
    /// Start each member of `step` again where it is a parallel step. The
    /// members of the step that the task leaves go: each entry writes them.
    pub(crate) async fn enter_members_in_tx(
        tx: &mut Transaction<'_, Sqlite>,
        task_id: &str,
        step: &str,
    ) -> Result<()> {
        sqlx::query("DELETE FROM task_members WHERE task_id = ?")
            .bind(task_id)
            .execute(&mut **tx)
            .await?;
        sqlx::query(
            "INSERT INTO task_members (task_id, step, member, ordinal)
             SELECT task_id, parallel, id, ordinal FROM remote_task_steps
              WHERE task_id = ? AND fan_out = '' AND parallel = ? AND parallel <> ''",
        )
        .bind(task_id)
        .bind(step)
        .execute(&mut **tx)
        .await?;
        Ok(())
    }

    /// The members of the parallel step that task `task_id` is on, in the
    /// order of its list. Empty on each other step.
    pub async fn task_members(&self, task_id: &str) -> Result<Vec<TaskMember>> {
        let mut members = self.members_of_tasks(&[task_id]).await?;
        Ok(members.remove(task_id).unwrap_or_default())
    }

    /// As [`Store::task_members`], for each task in `task_ids` that is on a
    /// parallel step.
    pub(crate) async fn members_of_tasks(
        &self,
        task_ids: &[&str],
    ) -> Result<HashMap<String, Vec<TaskMember>>> {
        let rows: Vec<TaskMember> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{MEMBERS} WHERE m.task_id IN ({IDS}) ORDER BY m.task_id, m.ordinal"
        )))
        .bind(ids_json(task_ids.iter().copied()))
        .fetch_all(self.r())
        .await?;
        let mut members: HashMap<String, Vec<TaskMember>> = HashMap::new();
        for member in rows {
            members
                .entry(member.task_id.clone())
                .or_default()
                .push(member);
        }
        Ok(members)
    }

    /// The agent of `member` ends it with `report`, as `to`. While another
    /// member runs, the task stays on `step` with no transition. The last call
    /// ends the step in the same transaction: the task moves to the next step,
    /// or finishes, where each member completed, and else to the failure
    /// target, or fails (workflows, "End of a parallel step", "Record of a
    /// parallel step").
    pub async fn end_member(
        &self,
        task_id: &str,
        step: &str,
        member: &str,
        to: MemberStatus,
        report: &str,
    ) -> Result<Task> {
        let mut tx = self.w().begin().await?;
        let task: Task = Self::fetch_by_in_tx(&mut tx, "task", "tasks", task_id).await?;
        let lost = || StoreError::Conflict("the column no longer owns this step call".into());
        if task.status() != TaskStatus::InProgress || task.step.as_deref() != Some(step) {
            return Err(lost());
        }
        let ended = sqlx::query(
            "UPDATE task_members SET status = ?, report = ?
              WHERE task_id = ? AND step = ? AND member = ? AND status = 'running'",
        )
        .bind(to.as_str())
        .bind(report)
        .bind(task_id)
        .bind(step)
        .bind(member)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        let members: Vec<TaskMember> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{MEMBERS} WHERE m.task_id = ? ORDER BY m.ordinal"
        )))
        .bind(task_id)
        .fetch_all(&mut *tx)
        .await?;
        if ended == 0 {
            return Err(match members.iter().find(|m| m.id == member) {
                Some(ended) => StoreError::Conflict(format!(
                    "member {member} of the column {step} is {} already",
                    ended.status().as_str()
                )),
                None => lost(),
            });
        }
        if members.iter().any(TaskMember::runs) {
            sqlx::query("UPDATE tasks SET updated_at = ? WHERE id = ?")
                .bind(now())
                .bind(task_id)
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
            self.publish_task_update(task_id, 1).await?;
            return self.get_task(task_id).await;
        }
        let failed = |m: &&TaskMember| m.status() == MemberStatus::Failed;
        let any_failed = members.iter().any(|m| failed(&m));
        let reason = members
            .iter()
            .filter(|m| !any_failed || failed(m))
            .map(|m| format!("{}:\n{}", m.id, m.report.as_deref().unwrap_or_default()))
            .collect::<Vec<_>>()
            .join("\n\n");
        let steps = Self::task_steps_in_tx(&mut tx, &task).await?;
        let at = steps.iter().position(|s| s.id == step).ok_or_else(lost)?;
        let (target, end) = match any_failed {
            true => (failure_target(&steps, at), TaskStatus::Failed),
            false => (steps.get(at + 1), TaskStatus::Finished),
        };
        let transition = match target {
            Some(target) => {
                Self::step_transition_in_tx(&mut tx, &task, &target.id, Actor::Agent, &reason, None)
                    .await?
            }
            None => {
                Self::transition_in_tx(&mut tx, &task, end, Actor::Agent, Some(&reason), None)
                    .await?
            }
        };
        tx.commit().await?;
        let task = self.get_task(task_id).await?;
        self.publish(Change::TaskUpdated {
            task: task.clone(),
            transition: Some(transition),
        });
        Ok(task)
    }

    pub(crate) async fn member_briefed(&self, transition: &str, member: &str) -> Result<bool> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM task_members m
               JOIN task_transitions tr ON tr.task_id = m.task_id
              WHERE tr.id = ? AND m.member = ? AND m.briefed_at IS NOT NULL)",
        )
        .bind(transition)
        .bind(member)
        .fetch_one(self.r())
        .await?)
    }

    /// Claim the briefing of `member` for the entry `transition`, while the
    /// entry is the last one of the task and the member runs.
    pub(crate) async fn claim_member_in_tx(
        tx: &mut Transaction<'_, Sqlite>,
        transition: &str,
        member: &str,
    ) -> Result<bool> {
        let claimed = sqlx::query(
            "UPDATE task_members SET briefed_at = ?1
              WHERE member = ?3 AND briefed_at IS NULL AND status = 'running'
                AND task_id = (SELECT tr.task_id FROM task_transitions tr
                                 JOIN tasks t ON t.id = tr.task_id
                                WHERE tr.id = ?2 AND t.status = 'in_progress'
                                  AND t.step IS tr.to_step
                                  AND tr.id = (SELECT MAX(id) FROM task_transitions
                                                WHERE task_id = tr.task_id))",
        )
        .bind(now())
        .bind(transition)
        .bind(member)
        .execute(&mut **tx)
        .await?
        .rows_affected();
        Ok(claimed > 0)
    }

    /// Give back the claim of a briefing of `member` that was not written. A
    /// later entry wrote the members again, and keeps its own marks.
    pub(crate) async fn release_member_briefing(
        &self,
        transition: &str,
        member: &str,
    ) -> Result<()> {
        sqlx::query(
            "UPDATE task_members SET briefed_at = NULL
              WHERE member = ?2
                AND task_id = (SELECT tr.task_id FROM task_transitions tr
                                WHERE tr.id = ?1
                                  AND tr.id = (SELECT MAX(id) FROM task_transitions
                                                WHERE task_id = tr.task_id))",
        )
        .bind(transition)
        .bind(member)
        .execute(self.w())
        .await?;
        Ok(())
    }
}

/// The members of the step that each task is on, each with its title.
const MEMBERS: &str = "SELECT m.task_id, m.member AS id, s.title, m.status, m.report
  FROM task_members m
  JOIN tasks t ON t.id = m.task_id AND t.step = m.step
  JOIN remote_task_steps s ON s.task_id = m.task_id AND s.fan_out = ''
   AND s.parallel = m.step AND s.id = m.member";
