//! The wait of a task for the user at a step with the `approved` gate, and
//! the two answers that end it (workflows, "Wait for the approval").

use ariadne_core::{Actor, TaskStatus, TaskWait};

use crate::{Change, Result, Store, StoreError, Task, TaskStep, TaskTransition};

/// How the completion that a task waits on passed the gate of its step, for
/// the second check of that gate at the approval.
#[derive(Debug, Clone, Default, PartialEq, Eq, sqlx::FromRow)]
pub struct PassedCompletion {
    pub no_change: bool,
    /// The commit that the agent named, which the task takes where the
    /// approval finishes it.
    pub merge_commit: Option<String>,
}

/// The step that a failure of step `at` goes to (workflows, "Failure target
/// of a step"): the nearest step above it that is no parallel step. None where
/// the step has no agent step above it.
pub fn failure_target(steps: &[TaskStep], at: usize) -> Option<&TaskStep> {
    steps
        .get(..at)?
        .iter()
        .rev()
        .find(|step| !step.is_parallel())
}

impl Store {
    /// The agent of `step` passed it, and the task waits there for the user.
    /// Refused where the step no longer owns the call.
    pub async fn wait_for_approval(
        &self,
        task_id: &str,
        step: &str,
        report: &str,
        passed: &PassedCompletion,
    ) -> Result<Task> {
        let mut tx = self.w().begin().await?;
        let task: Task = Self::fetch_by_in_tx(&mut tx, "task", "tasks", task_id).await?;
        if task.status() != TaskStatus::InProgress
            || task.wait.is_some()
            || task.step.as_deref() != Some(step)
        {
            return Err(StoreError::Conflict(
                "the column no longer owns this step call".into(),
            ));
        }
        let transition =
            Self::step_transition_in_tx(&mut tx, &task, step, Actor::Agent, report, None).await?;
        sqlx::query("UPDATE tasks SET wait = ? WHERE id = ?")
            .bind(TaskWait::Approval.as_str())
            .bind(task_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT INTO task_completions (task_id, no_change, merge_commit) VALUES (?, ?, ?)
             ON CONFLICT (task_id) DO UPDATE
                SET no_change = excluded.no_change, merge_commit = excluded.merge_commit",
        )
        .bind(task_id)
        .bind(passed.no_change)
        .bind(&passed.merge_commit)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        self.publish_step(task_id, transition).await
    }

    /// The completion that the task waits on: its transition, and how it
    /// passed its gate. A conflict where the task waits for no approval.
    pub async fn passed_completion(
        &self,
        task_id: &str,
    ) -> Result<(TaskTransition, PassedCompletion)> {
        let mut tx = self.r().begin().await?;
        let task: Task = Self::fetch_by_in_tx(&mut tx, "task", "tasks", task_id).await?;
        let completion = Self::completion_in_tx(&mut tx, &task).await?;
        let passed = sqlx::query_as(
            "SELECT no_change, merge_commit FROM task_completions WHERE task_id = ?",
        )
        .bind(task_id)
        .fetch_one(&mut *tx)
        .await?;
        Ok((completion, passed))
    }

    /// The user approves the step that the task waits on: the task moves to
    /// the next step, or finishes from the last one (workflows, "Approval of a
    /// step"). `completion` is the transition whose gate the caller checked
    /// again: a later one is a conflict.
    pub async fn approve_step(
        &self,
        task_id: &str,
        completion: &str,
        merge_commit: Option<&str>,
        note: Option<&str>,
    ) -> Result<Task> {
        let mut tx = self.w().begin().await?;
        let task: Task = Self::fetch_by_in_tx(&mut tx, "task", "tasks", task_id).await?;
        let completed = Self::completion_in_tx(&mut tx, &task).await?;
        if completed.id != completion {
            return Err(StoreError::Conflict(
                "the task waits on a later report; read it again".into(),
            ));
        }
        let report = completed.reason.unwrap_or_default();
        let reason = match note {
            Some(note) => format!("{report}\n\n{note}"),
            None => report,
        };
        let steps = Self::task_steps_in_tx(&mut tx, &task).await?;
        let at = Self::current_step(&task, &steps)?;
        // The approval of a fan-out step passes it: the task stays on the
        // step and waits for its subtasks (workflows, "Pass of a fan-out
        // step").
        if steps[at].fans_out() {
            let pass =
                Self::pass_in_tx(&mut tx, &task, &steps[at].id, Actor::User, &reason).await?;
            let end = Self::end_fan_out_in_tx(&mut tx, task_id).await?;
            tx.commit().await?;
            return self.publish_moves(task_id, [Some(pass), end]).await;
        }
        let transition = match steps.get(at + 1) {
            Some(next) => {
                Self::step_transition_in_tx(&mut tx, &task, &next.id, Actor::User, &reason, None)
                    .await?
            }
            None => {
                Self::transition_in_tx(
                    &mut tx,
                    &task,
                    TaskStatus::Finished,
                    Actor::User,
                    Some(&reason),
                    merge_commit,
                )
                .await?
            }
        };
        tx.commit().await?;
        self.publish_step(task_id, transition).await
    }

    /// The user sends back the step that the task waits on, with a note. The
    /// task moves to the failure target of the step, and the step runs again
    /// where it has none (workflows, "Send back of a step").
    pub async fn send_step_back(&self, task_id: &str, note: &str) -> Result<Task> {
        let mut tx = self.w().begin().await?;
        let task: Task = Self::fetch_by_in_tx(&mut tx, "task", "tasks", task_id).await?;
        Self::completion_in_tx(&mut tx, &task).await?;
        let steps = Self::task_steps_in_tx(&mut tx, &task).await?;
        let at = Self::current_step(&task, &steps)?;
        let target = failure_target(&steps, at).unwrap_or(&steps[at]);
        let transition =
            Self::step_transition_in_tx(&mut tx, &task, &target.id, Actor::User, note, None)
                .await?;
        tx.commit().await?;
        self.publish_step(task_id, transition).await
    }

    /// The report of each task in `tasks` that waits for its approval, by task
    /// id: what the agent of its step passed the step with.
    pub async fn approval_reports(
        &self,
        tasks: &[Task],
    ) -> Result<std::collections::HashMap<String, String>> {
        let waiting: Vec<&str> = tasks
            .iter()
            .filter(|task| task.waits_for_approval())
            .map(|task| task.id.as_str())
            .collect();
        if waiting.is_empty() {
            return Ok(Default::default());
        }
        let rows: Vec<(String, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT task_id, COALESCE(reason, '') FROM task_transitions
              WHERE id IN (SELECT MAX(id) FROM task_transitions
                            WHERE task_id IN ({}) GROUP BY task_id)",
            crate::task_parts::IDS
        )))
        .bind(crate::task_parts::ids_json(waiting))
        .fetch_all(self.r())
        .await?;
        Ok(rows.into_iter().collect())
    }

    /// The transition that started the wait of `task`: the last one, because
    /// nothing else moves a task that waits.
    async fn completion_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        task: &Task,
    ) -> Result<TaskTransition> {
        if task.status() != TaskStatus::InProgress || !task.waits_for_approval() {
            return Err(StoreError::Conflict(
                "the task waits for no approval".into(),
            ));
        }
        Ok(sqlx::query_as(
            "SELECT * FROM task_transitions WHERE task_id = ? ORDER BY id DESC LIMIT 1",
        )
        .bind(&task.id)
        .fetch_one(&mut **tx)
        .await?)
    }

    fn current_step(task: &Task, steps: &[TaskStep]) -> Result<usize> {
        steps
            .iter()
            .position(|step| Some(&step.id) == task.step.as_ref())
            .ok_or_else(|| StoreError::Conflict("the task has no current column".into()))
    }

    async fn publish_step(&self, task_id: &str, transition: TaskTransition) -> Result<Task> {
        let task = self.get_task(task_id).await?;
        self.publish(Change::TaskUpdated {
            task: task.clone(),
            transition: Some(transition),
        });
        Ok(task)
    }
}
