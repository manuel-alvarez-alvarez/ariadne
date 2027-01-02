//! The tree of tasks: a subtask of a fan-out step, the pass of that step, and
//! its end when each subtask ended (workflows, "Pass of a fan-out step";
//! goal-and-task-lifecycle, "Parent of a task").

use std::collections::HashMap;

use ariadne_core::id::new_id;
use ariadne_core::{Actor, Landing, TaskStatus, TaskWait};
use sqlx::{Sqlite, Transaction};

use crate::task_parts::{IDS, ids_json};
use crate::{
    Change, GoalStep, NewTaskAgent, Result, SourceTaskReference, Store, StoreError, Task,
    TaskTransition, not_found, now,
};

/// A subtask, as its create names it. The parent gives the repository, the
/// base and the steps.
#[derive(Debug, Clone)]
pub struct NewSubtask {
    pub parent_id: String,
    /// The fan-out step of the parent. None = the step that the parent is on.
    pub parent_step: Option<String>,
    pub title: String,
    pub description: String,
    /// One agent for each step of the subflow that takes one.
    pub agents: Vec<NewTaskAgent>,
    /// Other subtasks of the same parent.
    pub depends_on: Vec<String>,
    /// Whether the daemon chooses its host when it can start (hosts,
    /// "Placement of a subtask").
    pub unplaced: bool,
}

/// How many subtasks a fan-out step of a task has, and how many of them ended.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct SubtaskCount {
    /// The id of the fan-out step.
    pub step: String,
    pub all: i64,
    /// Those that are `finished` or `cancelled`.
    pub done: i64,
    pub failed: i64,
}

/// A failed subtask that the agent of its fan-out step has still to hear of.
#[derive(Debug, Clone)]
pub struct SubtaskFailure {
    pub subtask: Task,
    /// What the one message of this failure is known by: the transition that
    /// failed the subtask, or the report that did for a far one.
    pub transition: String,
    pub reason: Option<String>,
}

/// The fan-out step `named` of `steps`, or the one that `parent` is on where
/// the create names none. Refused where the parent is not in progress on it.
pub(crate) fn fan_out_step<'a>(
    parent: &Task,
    steps: &'a [GoalStep],
    named: Option<&str>,
) -> Result<&'a GoalStep> {
    if !steps.iter().any(GoalStep::fans_out) {
        return Err(StoreError::Invalid(format!(
            "task {} has no step with a subflow, so it takes no subtask",
            parent.id
        )));
    }
    let on = parent.step.as_deref();
    let wanted = named.or(on).unwrap_or_default();
    let step = steps.iter().find(|s| s.id == wanted && s.fans_out());
    let place = match (parent.status(), on) {
        (TaskStatus::InProgress, Some(on)) => format!("on the step {on}"),
        (status, _) => status.as_str().to_string(),
    };
    match step {
        Some(step) if parent.status() == TaskStatus::InProgress && on == Some(&step.id) => Ok(step),
        Some(step) => Err(StoreError::Conflict(format!(
            "task {} is {place}; a subtask of {} needs its parent in progress on that step",
            parent.id, step.id
        ))),
        None if named.is_some() => Err(StoreError::Invalid(format!(
            "{wanted} is no step with a subflow of task {}",
            parent.id
        ))),
        None => Err(StoreError::Conflict(format!(
            "task {} is {place}, which has no subflow; a subtask needs its parent in progress \
             on a step with a subflow",
            parent.id
        ))),
    }
}

impl Store {
    /// The parent of a new subtask, the fan-out step that the subtask belongs
    /// to, and the steps of its subflow. Refused as [`Store::create_subtask`]
    /// refuses them.
    pub async fn subtask_place(
        &self,
        parent_id: &str,
        parent_step: Option<&str>,
    ) -> Result<(Task, GoalStep)> {
        let parent: Task = self.fetch_by("task", "tasks", "id", parent_id).await?;
        let steps = self.task_steps(&parent).await?;
        let step = fan_out_step(&parent, &steps, parent_step)?.clone();
        Ok((parent, step))
    }

    /// The workflow name and the steps that a subtask of fan-out step `step`
    /// of `parent` gets, for its draft on another host. Refused where `agents`
    /// do not staff them.
    pub async fn subtask_steps(
        &self,
        parent: &Task,
        step: &GoalStep,
        agents: &mut [NewTaskAgent],
    ) -> Result<(String, Vec<GoalStep>)> {
        let subflow = step.subflow.clone().unwrap_or_default();
        Self::check_step_staffing(&subflow, Landing::Merge, agents, Some("a subtask"))?;
        let workflow = self.task_workflow(&parent.id).await?.unwrap_or_default();
        Ok((format!("{workflow}/{}", step.id), subflow))
    }

    /// Create a subtask of a fan-out step of its parent, `pending`, with the
    /// subflow of that step as its own steps (goal-and-task-lifecycle,
    /// "Creation of a subtask", "Steps of a subtask"). It starts after the
    /// pass of the step.
    pub async fn create_subtask(&self, new: NewSubtask) -> Result<Task> {
        let NewSubtask {
            parent_id,
            parent_step,
            title,
            description,
            mut agents,
            depends_on,
            unplaced,
        } = new;
        let title = title.trim();
        if title.is_empty() {
            return Err(StoreError::Invalid("a subtask needs a title".into()));
        }
        let mut tx = self.w().begin().await?;
        // Read in the write transaction: the end of the step and this create
        // are then one after the other (workflows, "End of a fan-out step in
        // one transaction").
        let parent: Task = Self::fetch_by_in_tx(&mut tx, "task", "tasks", &parent_id).await?;
        let steps = Self::task_steps_in_tx(&mut tx, &parent).await?;
        let step = fan_out_step(&parent, &steps, parent_step.as_deref())?;
        let subflow = step.subflow.clone().unwrap_or_default();
        // A subtask lands by a squash merge, whatever its repository says.
        let landing = Landing::Merge;
        Self::check_step_staffing(&subflow, landing, &mut agents, Some("a subtask"))?;
        for agent in &agents {
            let mut named = std::collections::HashSet::new();
            if let Some(skill) = agent.skills.iter().find(|skill| !named.insert(*skill)) {
                return Err(StoreError::Invalid(format!(
                    "an agent names the skill {skill} twice"
                )));
            }
        }
        let workflow: Option<String> =
            sqlx::query_scalar("SELECT workflow FROM task_workflows WHERE task_id = ?")
                .bind(&parent.id)
                .fetch_optional(&mut *tx)
                .await?;
        let workflow = format!("{}/{}", workflow.unwrap_or_default(), step.id);
        let id = new_id();
        let ts = now();
        sqlx::query(
            "INSERT INTO tasks (id, goal_id, repo_id, title, description, status, branch,
                                created_at, updated_at, landing, parent_id, parent_step,
                                subtask_ordinal)
             VALUES (?1, NULL, ?2, ?3, ?4, 'pending', ?5, ?6, ?6, ?7, ?8, ?9,
                     (SELECT COALESCE(MAX(subtask_ordinal), -1) + 1 FROM task_index
                       WHERE parent_id = ?8))",
        )
        .bind(&id)
        .bind(&parent.repo_id)
        .bind(title)
        .bind(&description)
        .bind(crate::tasks::branch_name(title, &id))
        .bind(&ts)
        .bind(landing.as_str())
        .bind(&parent.id)
        .bind(&step.id)
        .execute(&mut *tx)
        .await?;
        if unplaced {
            Self::mark_unplaced_in_tx(&mut tx, &id).await?;
        }
        sqlx::query("INSERT INTO task_workflows (task_id, workflow) VALUES (?, ?)")
            .bind(&id)
            .bind(&workflow)
            .execute(&mut *tx)
            .await?;
        Self::save_steps_in_tx(&mut tx, &id, &subflow).await?;
        Self::staff_agents_in_tx(&mut tx, &id, &agents).await?;
        if !depends_on.is_empty() {
            Self::insert_dependencies(
                &mut tx,
                crate::tasks::DependencyScope::Parent(&parent.id),
                &id,
                &depends_on,
            )
            .await?;
        }
        tx.commit().await?;
        let task = self.get_task(&id).await?;
        self.publish(Change::TaskCreated(task.clone()));
        Ok(task)
    }

    /// The subtasks of task `parent_id`, in the order of their creation.
    pub async fn subtasks(&self, parent_id: &str) -> Result<Vec<Task>> {
        Ok(sqlx::query_as(
            "SELECT * FROM task_index WHERE parent_id = ? ORDER BY subtask_ordinal, id",
        )
        .bind(parent_id)
        .fetch_all(self.r())
        .await?)
    }

    /// The task `id` and each task below it, at each depth, the task first.
    pub async fn tree_task_ids(&self, id: &str) -> Result<Vec<String>> {
        Ok(sqlx::query_scalar(TREE_IDS)
            .bind(id)
            .fetch_all(self.r())
            .await?)
    }

    /// The task with no parent above task `id`: the task itself where it has
    /// none.
    pub async fn top_task_id(&self, id: &str) -> Result<String> {
        let top: Option<String> = sqlx::query_scalar(
            "WITH RECURSIVE up(id, parent_id) AS (
                 SELECT id, parent_id FROM task_index WHERE id = ?
                 UNION ALL
                 SELECT t.id, t.parent_id FROM tasks t JOIN up ON t.id = up.parent_id
                 UNION ALL
                 SELECT r.id, r.parent_id FROM source_task_references r
                   JOIN up ON r.id = up.parent_id)
             SELECT id FROM up WHERE parent_id IS NULL",
        )
        .bind(id)
        .fetch_optional(self.r())
        .await?;
        Ok(top.unwrap_or_else(|| id.to_string()))
    }

    /// The counts of the subtasks of each task in `tasks`, by task id, one
    /// entry for each fan-out step of the task in the order of its steps.
    pub async fn subtask_counts(
        &self,
        tasks: &[Task],
        steps: &HashMap<String, Vec<GoalStep>>,
    ) -> Result<HashMap<String, Vec<SubtaskCount>>> {
        if tasks.is_empty() {
            return Ok(HashMap::new());
        }
        #[derive(sqlx::FromRow)]
        struct Counted {
            parent_id: String,
            #[sqlx(flatten)]
            count: SubtaskCount,
        }
        let rows: Vec<Counted> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT parent_id, parent_step AS step, COUNT(*) AS \"all\",
                    COALESCE(SUM(status IN ('finished', 'cancelled')), 0) AS done,
                    COALESCE(SUM(status = 'failed'), 0) AS failed
               FROM task_index WHERE parent_id IN ({IDS}) GROUP BY parent_id, parent_step"
        )))
        .bind(ids_json(tasks.iter().map(|task| task.id.as_str())))
        .fetch_all(self.r())
        .await?;
        let mut counted: HashMap<(String, String), SubtaskCount> = rows
            .into_iter()
            .map(|row| ((row.parent_id, row.count.step.clone()), row.count))
            .collect();
        Ok(steps
            .iter()
            .filter_map(|(task_id, steps)| {
                let counts: Vec<SubtaskCount> = steps
                    .iter()
                    .filter(|step| step.fans_out())
                    .map(|step| {
                        counted
                            .remove(&(task_id.clone(), step.id.clone()))
                            .unwrap_or_else(|| SubtaskCount {
                                step: step.id.clone(),
                                all: 0,
                                done: 0,
                                failed: 0,
                            })
                    })
                    .collect();
                (!counts.is_empty()).then(|| (task_id.clone(), counts))
            })
            .collect())
    }

    /// The agent of fan-out step `step` passed it with `report`: the task
    /// stays on the step and waits for its subtasks, which can start. Where
    /// each subtask of the step ended already, or the step has none, the step
    /// ends in the same transaction (workflows, "Pass of a fan-out step", "End
    /// of a fan-out step").
    pub async fn pass_fan_out_step(&self, task_id: &str, step: &str, report: &str) -> Result<Task> {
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
        let pass = Self::pass_in_tx(&mut tx, &task, step, Actor::Agent, report).await?;
        let end = Self::end_fan_out_in_tx(&mut tx, task_id).await?;
        tx.commit().await?;
        self.publish_moves(task_id, [Some(pass), end]).await
    }

    /// Write the pass of fan-out step `step` of `task`, and start its wait for
    /// the subtasks. The checks are the caller's.
    pub(crate) async fn pass_in_tx(
        tx: &mut Transaction<'_, Sqlite>,
        task: &Task,
        step: &str,
        actor: Actor,
        reason: &str,
    ) -> Result<TaskTransition> {
        let pass = Self::step_transition_in_tx(tx, task, step, actor, reason, None).await?;
        // A subtask that is failed at a pass is told at that pass, also
        // where an earlier wait told it.
        sqlx::query(
            "DELETE FROM subtask_failure_notices WHERE transition_id IN (
                 SELECT tr.id FROM task_transitions tr JOIN tasks t ON t.id = tr.task_id
                  WHERE t.parent_id = ? AND t.parent_step = ?)",
        )
        .bind(&task.id)
        .bind(step)
        .execute(&mut **tx)
        .await?;
        sqlx::query(
            "UPDATE source_task_references SET told = NULL WHERE parent_id = ? AND parent_step = ?",
        )
        .bind(&task.id)
        .bind(step)
        .execute(&mut **tx)
        .await?;
        sqlx::query("UPDATE tasks SET wait = ? WHERE id = ?")
            .bind(TaskWait::Subtasks.as_str())
            .bind(&task.id)
            .execute(&mut **tx)
            .await?;
        Ok(pass)
    }

    /// Move task `task_id` out of the fan-out step that it waits on, where
    /// each subtask of that step is `finished` or `cancelled`: to the next
    /// step, or to `finished` from the last one. The check and the move are
    /// one write transaction. None where the task does not wait for its
    /// subtasks, or where one of them has still to end.
    pub async fn end_fan_out_step(&self, task_id: &str) -> Result<Option<Task>> {
        let mut tx = self.w().begin().await?;
        let end = Self::end_fan_out_in_tx(&mut tx, task_id).await?;
        tx.commit().await?;
        match end {
            Some(end) => Ok(Some(self.publish_moves(task_id, [Some(end), None]).await?)),
            None => Ok(None),
        }
    }

    pub(crate) async fn end_fan_out_in_tx(
        tx: &mut Transaction<'_, Sqlite>,
        task_id: &str,
    ) -> Result<Option<TaskTransition>> {
        let task: Task = Self::fetch_by_in_tx(tx, "task", "tasks", task_id).await?;
        let Some(step) = task.step.clone() else {
            return Ok(None);
        };
        if task.status() != TaskStatus::InProgress || !task.waits_for_subtasks() {
            return Ok(None);
        }
        let subtasks: Vec<(String, String)> = sqlx::query_as(
            "SELECT title, status FROM task_index WHERE parent_id = ? AND parent_step = ?
              ORDER BY subtask_ordinal, id",
        )
        .bind(task_id)
        .bind(&step)
        .fetch_all(&mut **tx)
        .await?;
        let ended = |status: &str| {
            status == TaskStatus::Finished.as_str() || status == TaskStatus::Cancelled.as_str()
        };
        if !subtasks.iter().all(|(_, status)| ended(status)) {
            return Ok(None);
        }
        // What the next step must read: the report of the last completion of
        // the step by its agent, then one line for each subtask.
        let report: Option<String> = sqlx::query_scalar(
            "SELECT reason FROM task_transitions
              WHERE task_id = ?1 AND actor = 'agent' AND from_step = ?2 AND to_step = ?2
                AND from_status = 'in_progress' AND to_status = 'in_progress'
              ORDER BY id DESC LIMIT 1",
        )
        .bind(task_id)
        .bind(&step)
        .fetch_optional(&mut **tx)
        .await?
        .flatten();
        let lines: Vec<String> = subtasks
            .iter()
            .map(|(title, status)| format!("{title}: {status}"))
            .collect();
        let reason = [report.unwrap_or_default(), lines.join("\n")]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        let steps = Self::task_steps_in_tx(tx, &task).await?;
        let at = steps
            .iter()
            .position(|s| s.id == step)
            .ok_or_else(|| StoreError::Conflict("the task has no current column".into()))?;
        let end = match steps.get(at + 1) {
            Some(next) => {
                Self::step_transition_in_tx(tx, &task, &next.id, Actor::Daemon, &reason, None)
                    .await?
            }
            None => {
                Self::transition_in_tx(
                    tx,
                    &task,
                    TaskStatus::Finished,
                    Actor::Daemon,
                    Some(&reason),
                    None,
                )
                .await?
            }
        };
        Ok(Some(end))
    }

    /// Announce the moves of task `task_id` in the order they were written,
    /// and answer the task as it stands.
    pub(crate) async fn publish_moves(
        &self,
        task_id: &str,
        moves: [Option<TaskTransition>; 2],
    ) -> Result<Task> {
        let task = self.get_task(task_id).await?;
        for transition in moves.into_iter().flatten() {
            self.publish(Change::TaskUpdated {
                task: task.clone(),
                transition: Some(transition),
            });
        }
        Ok(task)
    }

    /// Each `failed` subtask of the step that `parent` waits on whose failure
    /// the agent of that step has not heard of, in the order of their creation
    /// (workflows, "Failed subtask of a fan-out step"). Empty where the task
    /// does not wait for its subtasks.
    pub async fn untold_subtask_failures(&self, parent: &Task) -> Result<Vec<SubtaskFailure>> {
        let Some(step) = parent
            .step
            .as_deref()
            .filter(|_| parent.waits_for_subtasks())
        else {
            return Ok(Vec::new());
        };
        let failed: Vec<Task> = sqlx::query_as(
            "SELECT * FROM task_index WHERE parent_id = ? AND parent_step = ? AND status = 'failed'
              ORDER BY subtask_ordinal, id",
        )
        .bind(&parent.id)
        .bind(step)
        .fetch_all(self.r())
        .await?;
        let mut untold = Vec::new();
        for subtask in failed {
            if let Some(reference) = self.source_task_reference(&subtask.id).await? {
                let failure = reference.failure_key();
                if reference.told.as_deref() != Some(&failure) {
                    let cache: serde_json::Value = serde_json::from_str(&reference.cache)
                        .map_err(|e| StoreError::Invalid(e.to_string()))?;
                    untold.push(SubtaskFailure {
                        reason: reference
                            .dependency_failure
                            .clone()
                            .or_else(|| cache["reason"].as_str().map(str::to_owned)),
                        subtask,
                        transition: failure,
                    });
                }
                continue;
            }
            let failure: Option<(String, Option<String>)> = sqlx::query_as(
                "SELECT tr.id, tr.reason FROM task_transitions tr
                  WHERE tr.task_id = ? AND tr.to_status = 'failed'
                    AND NOT EXISTS (SELECT 1 FROM subtask_failure_notices n
                                     WHERE n.transition_id = tr.id)
                  ORDER BY tr.id DESC LIMIT 1",
            )
            .bind(&subtask.id)
            .fetch_optional(self.r())
            .await?;
            // Only the failure that stands counts: an older one was answered
            // by the retry that came after it.
            let latest: Option<String> = self
                .latest_transition_to(&subtask.id, TaskStatus::Failed)
                .await?;
            if let Some((transition, reason)) = failure
                && latest.as_deref() == Some(&transition)
            {
                untold.push(SubtaskFailure {
                    subtask,
                    transition,
                    reason,
                });
            }
        }
        Ok(untold)
    }

    /// Mark the failures `transitions` as told, and answer those that this
    /// call claimed: a failure is one message.
    pub async fn claim_subtask_failures(&self, transitions: &[String]) -> Result<Vec<String>> {
        let mut claimed = Vec::new();
        let ts = now();
        for transition in transitions {
            if let Some(far) = far_notice(transition) {
                if self.claim_far_notice(far, transition).await? {
                    claimed.push(transition.clone());
                }
                continue;
            }
            let rows = sqlx::query(
                "INSERT OR IGNORE INTO subtask_failure_notices (transition_id, told_at)
                 VALUES (?, ?)",
            )
            .bind(transition)
            .bind(&ts)
            .execute(self.w())
            .await?
            .rows_affected();
            if rows > 0 {
                claimed.push(transition.clone());
            }
        }
        Ok(claimed)
    }

    /// Give back the claims of a message that did not reach its agent.
    pub async fn release_subtask_failures(&self, transitions: &[String]) -> Result<()> {
        for transition in transitions {
            if let Some(far) = far_notice(transition) {
                self.release_far_notice(far, transition).await?;
                continue;
            }
            sqlx::query("DELETE FROM subtask_failure_notices WHERE transition_id = ?")
                .bind(transition)
                .execute(self.w())
                .await?;
        }
        Ok(())
    }

    /// Whether the failure `transition` of a subtask was told to the agent of
    /// its fan-out step.
    pub async fn subtask_failure_told(&self, transition: &str) -> Result<bool> {
        if let Some(far) = far_notice(transition) {
            return Ok(sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM source_task_references WHERE id = ? AND told = ?)",
            )
            .bind(far)
            .bind(transition)
            .fetch_one(self.r())
            .await?);
        }
        Ok(sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM subtask_failure_notices WHERE transition_id = ?)",
        )
        .bind(transition)
        .fetch_one(self.r())
        .await?)
    }

    /// Each far subtask of the step that `parent` waits on whose squash the
    /// worktree of `parent` could not take, and that the agent of the step has
    /// not heard of (hosts, "News of a blocked merge"). The reason is the one
    /// of the last try.
    pub async fn untold_blocked_landings(&self, parent: &Task) -> Result<Vec<SubtaskFailure>> {
        let Some(step) = parent
            .step
            .as_deref()
            .filter(|_| parent.waits_for_subtasks())
        else {
            return Ok(Vec::new());
        };
        let mut untold = Vec::new();
        for reference in self.far_subtasks(&parent.id).await? {
            let Some(reason) = reference.landing_hold.clone().filter(|r| !r.is_empty()) else {
                continue;
            };
            let key = reference.notice_key("landing");
            if reference.parent_step.as_deref() != Some(step)
                || reference.cancel_requested != 0
                || reference.told.as_deref() == Some(&key)
            {
                continue;
            }
            untold.push(SubtaskFailure {
                subtask: self.get_task(&reference.id).await?,
                transition: key,
                reason: Some(reason),
            });
        }
        Ok(untold)
    }

    /// Mark `key` as told of far subtask `id`. Answers whether this call did
    /// it: one notice is one message.
    async fn claim_far_notice(&self, id: &str, key: &str) -> Result<bool> {
        Ok(sqlx::query(
            "UPDATE source_task_references SET told = ?1 WHERE id = ?2 AND told IS NOT ?1",
        )
        .bind(key)
        .bind(id)
        .execute(self.w())
        .await?
        .rows_affected()
            > 0)
    }

    /// Give back the claim of `key`, which did not reach its agent.
    async fn release_far_notice(&self, id: &str, key: &str) -> Result<()> {
        sqlx::query("UPDATE source_task_references SET told = NULL WHERE id = ? AND told = ?")
            .bind(id)
            .bind(key)
            .execute(self.w())
            .await?;
        Ok(())
    }

    /// Record that the orchestrator of task `task_id` could not start while
    /// the task waited for its subtasks (scheduler-attention-and-watchdogs,
    /// "Given-up orchestrator of a waiting task").
    pub async fn set_task_orchestrator_given_up(&self, task_id: &str) -> Result<()> {
        let rows = sqlx::query(
            "INSERT OR IGNORE INTO task_orchestrator_give_ups (task_id, given_up_at)
             VALUES (?, ?)",
        )
        .bind(task_id)
        .bind(now())
        .execute(self.w())
        .await?
        .rows_affected();
        if rows > 0 {
            self.publish(Change::AttentionChanged);
        }
        Ok(())
    }

    /// Take the give-up mark of task `task_id` down: its orchestrator runs.
    pub async fn clear_task_orchestrator_given_up(&self, task_id: &str) -> Result<()> {
        let rows = sqlx::query("DELETE FROM task_orchestrator_give_ups WHERE task_id = ?")
            .bind(task_id)
            .execute(self.w())
            .await?
            .rows_affected();
        if rows > 0 {
            self.publish(Change::AttentionChanged);
        }
        Ok(())
    }

    /// When the orchestrator of task `task_id` was given up on, if it was.
    pub async fn task_orchestrator_given_up(&self, task_id: &str) -> Result<Option<String>> {
        Ok(sqlx::query_scalar(
            "SELECT given_up_at FROM task_orchestrator_give_ups WHERE task_id = ?",
        )
        .bind(task_id)
        .fetch_optional(self.r())
        .await?)
    }

    /// The task ids that have a give-up mark.
    pub async fn tasks_with_orchestrator_given_up(&self) -> Result<Vec<String>> {
        Ok(
            sqlx::query_scalar("SELECT task_id FROM task_orchestrator_give_ups ORDER BY task_id")
                .fetch_all(self.r())
                .await?,
        )
    }

    /// The parent of `task`, where it is a subtask.
    pub async fn parent_of(&self, task: &Task) -> Result<Option<Task>> {
        match &task.parent_id {
            Some(parent) => match self.get_task(parent).await {
                Ok(parent) => Ok(Some(parent)),
                Err(StoreError::NotFound { .. }) => Err(not_found("task", parent)),
                Err(error) => Err(error),
            },
            None => Ok(None),
        }
    }
}

/// The far subtask that a notice key names, where the key is one of
/// [`SourceTaskReference::notice_key`]. The key of a local failure is the id
/// of its transition alone.
fn far_notice(key: &str) -> Option<&str> {
    key.split_once('/').map(|(id, _)| id)
}

impl SourceTaskReference {
    /// The key of the notice `of` this far subtask in its present status.
    fn notice_key(&self, of: &str) -> String {
        format!(
            "{}/{of}/{}",
            self.id,
            self.progress_id.as_deref().unwrap_or_default()
        )
    }

    /// The key of the failure of this far subtask: the report of its worker,
    /// or the failure that this daemon gave it for a dependency.
    fn failure_key(&self) -> String {
        match &self.failure_operation_id {
            Some(operation) => format!("{}/failed/{operation}", self.id),
            None => self.notice_key("failed"),
        }
    }
}

/// The filter of a list by the tree of one task: it binds the id of that
/// task.
pub(crate) const IN_TREE: &str = " AND task_id IN (WITH RECURSIVE tree(id) AS (
    SELECT ?
    UNION ALL
    SELECT t.id FROM tasks t JOIN tree ON t.parent_id = tree.id
    UNION ALL
    SELECT r.id FROM source_task_references r JOIN tree ON r.parent_id = tree.id)
 SELECT id FROM tree)";

/// The ids of a task and of each task below it, on this daemon or far. Binds
/// the id of the task.
pub(crate) const TREE_IDS: &str = "WITH RECURSIVE tree(id) AS (
    SELECT ?
    UNION ALL
    SELECT t.id FROM tasks t JOIN tree ON t.parent_id = tree.id
    UNION ALL
    SELECT r.id FROM source_task_references r JOIN tree ON r.parent_id = tree.id)
 SELECT id FROM tree";
