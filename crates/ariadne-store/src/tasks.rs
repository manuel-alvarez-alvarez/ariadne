//! Task repository: creation, dependency management, the column moves of a
//! stepped task, and the single transactional entry point for status
//! transitions.

use std::collections::{HashMap, HashSet};

use ariadne_core::id::new_id;
use ariadne_core::workflow::StepGate;
use ariadne_core::{
    Actor, AttentionReason, GoalStatus, Landing, TaskStatus, TransitionError, check_transition,
};

use crate::query::Filtered;
use crate::task_parts::{IDS, ids_json};
use crate::{
    Change, Goal, GoalStep, NewTaskAgent, Result, Store, StoreError, Task, TaskAgent,
    TaskTransition, not_found, now,
};

#[derive(Debug, Clone)]
pub struct NewTask {
    pub goal_id: String,
    pub repo_id: String,
    pub title: String,
    pub description: String,
    /// The agents to staff: one per column of the goal's workflow. What each
    /// one can do is the skills it carries, or its column's where it carries
    /// none.
    pub agents: Vec<NewTaskAgent>,
    pub depends_on: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct TaskUpdate {
    /// The whole staffing, replaced: every column is staffed afresh, with
    /// the skills and the pin the caller gave it. Only a task that is not
    /// running can be edited at all, so no live agent session is replaced.
    pub agents: Option<Vec<NewTaskAgent>>,
    pub title: Option<String>,
    pub description: Option<String>,
    /// The whole dependency set, replaced in the transaction of the edit: a
    /// set that the store refuses saves no other field. A set equal to the
    /// stored one changes nothing, so an edit of a failed task can send it.
    pub depends_on: Option<Vec<String>>,
}

/// The tasks that a task can depend on: those of its goal, or the subtasks of
/// its parent (goal-and-task-lifecycle, "Dependencies of a subtask").
#[derive(Debug, Clone, Copy)]
pub(crate) enum DependencyScope<'a> {
    Goal(&'a str),
    Parent(&'a str),
}

#[derive(Debug, Clone, Default)]
pub struct TaskFilter {
    pub goal_id: Option<String>,
    pub status: Option<TaskStatus>,
}

/// How much of the title a branch name keeps, in characters. Long enough for
/// a sentence of title, short enough that the name still reads at a glance in
/// a `git branch` listing or on a pull request.
const SLUG_MAX: usize = 40;

/// How much of the task id rides at the end of a branch name. Six characters
/// of a ULID's random tail: enough that two tasks with the same title never
/// share a branch, short enough to read out.
const ID_TAIL: usize = 6;

/// The branch a task is created on: a slug of its title, then the tail of its
/// id — `fix-the-merging-briefing-real-fetch-r9jr7c`. The branch is what shows
/// on a published request, so it names the change and nothing else: no prefix,
/// no `ariadne` anywhere in it.
///
/// Only ASCII letters and digits survive, which keeps the result a valid git
/// ref (`git check-ref-format --branch`) whatever the title was. A title with
/// nothing to slug falls back to `task-<tail>`.
pub fn branch_name(title: &str, id: &str) -> String {
    let tail = id_tail(id);
    let slug = slug(title);
    let head = if slug.is_empty() { "task" } else { &slug };
    if tail.is_empty() {
        head.to_string()
    } else {
        format!("{head}-{tail}")
    }
}

/// The last [`ID_TAIL`] characters of an id, in the lowercase alphanumeric
/// form a branch name can carry.
fn id_tail(id: &str) -> String {
    let id: String = id
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    id[id.len().saturating_sub(ID_TAIL)..].to_string()
}

/// A title as lowercase kebab-case, clipped to [`SLUG_MAX`] characters on a
/// word boundary where there is one to clip on.
fn slug(title: &str) -> String {
    let mut slug = String::with_capacity(title.len());
    for ch in title.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            // Every run of anything else collapses into one separator, and a
            // leading one never starts the slug.
            slug.push('-');
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }

    if slug.len() <= SLUG_MAX {
        return slug;
    }
    // The slug is pure ASCII, so the budget is a byte index. Cutting there can
    // land mid-word: back off to the last separator before it. A first word
    // longer than the budget has none to back off to and is cut where it falls.
    let cut = if slug.as_bytes()[SLUG_MAX] == b'-' {
        SLUG_MAX
    } else {
        slug[..SLUG_MAX].rfind('-').unwrap_or(SLUG_MAX)
    };
    slug.truncate(cut);
    slug
}

/// Each part of `steps` that one agent works, in column order: each agent step,
/// and each member of a parallel step in the place of that step (workflows,
/// "One agent for each column").
pub fn agent_parts(steps: &[GoalStep]) -> impl Iterator<Item = &GoalStep> {
    steps.iter().flat_map(|step| match step.is_parallel() {
        true => step.members.iter().collect(),
        false => vec![step],
    })
}

/// The columns and the members of `steps` that no agent of `agents` works, in
/// column order: what a plan cannot start with, and what a retry cannot start
/// without. A column that names another in `session:` runs in that column's
/// session and takes no agent of its own (workflows).
pub fn unstaffed_columns<'a>(steps: &'a [GoalStep], staffed: &[String]) -> Vec<&'a str> {
    agent_parts(steps)
        .filter(|step| step.session.is_none() && !staffed.contains(&step.id))
        .map(|step| step.id.as_str())
        .collect()
}

/// The column or the member of `steps` that an agent on `column` works, or why
/// no agent can be staffed on it.
pub fn staffable_column<'a>(
    steps: &'a [GoalStep],
    column: &str,
) -> std::result::Result<&'a GoalStep, String> {
    let ids = |parts: Vec<&GoalStep>| {
        let ids: Vec<&str> = parts.iter().map(|part| part.id.as_str()).collect();
        ids.join(", ")
    };
    if let Some(step) = steps.iter().find(|s| s.id == column && s.is_parallel()) {
        return Err(format!(
            "column {column} is a parallel step and takes no agent; staff each of its members: {}",
            ids(step.members.iter().collect())
        ));
    }
    let step = agent_parts(steps).find(|s| s.id == column).ok_or_else(|| {
        format!(
            "the agent names an unknown column {column}; the columns are {}",
            ids(agent_parts(steps).collect())
        )
    })?;
    match &step.session {
        Some(owner) => Err(format!(
            "column {column} runs in the session of column {owner} and takes no agent; \
             staff column {owner} only"
        )),
        None => Ok(step),
    }
}

/// The subtasks that the cancel of a task ended.
#[derive(Debug, Default)]
pub(crate) struct EndedSubtasks {
    /// The transition of each one of this daemon.
    here: Vec<crate::TaskTransition>,
    /// The id of each far one, whose worker gets the cancel.
    far: Vec<String>,
}

/// The skills that the agent of column `step` loads: the ones it is `named`,
/// or else the ones of its column. The agent works each column that runs in
/// its session, so it holds the skills of those columns too, after its own
/// (workflows). A column with the `landed` gate adds the skill of `landing`,
/// after the skills of that column (workflows, "Skill of a landing step").
pub fn staffed_skills(
    steps: &[GoalStep],
    step: &GoalStep,
    landing: Landing,
    named: Vec<String>,
) -> Result<Vec<String>> {
    let skills_of = |step: &GoalStep| -> Result<Vec<String>> {
        serde_json::from_str(&step.skills).map_err(|_| {
            StoreError::Invalid(format!("column {} has an invalid skills list", step.id))
        })
    };
    let mut skills = match named.is_empty() {
        true => skills_of(step)?,
        false => named,
    };
    let mut add = |skill: String| {
        if !skills.contains(&skill) {
            skills.push(skill);
        }
    };
    let lands = |step: &GoalStep| step.has_gate(StepGate::Landed);
    let landing_skill = crate::defaults::landing_skill(landing);
    if lands(step) {
        add(landing_skill.into());
    }
    for shared in steps
        .iter()
        .filter(|s| s.session.as_deref() == Some(step.id.as_str()))
    {
        for skill in skills_of(shared)? {
            add(skill);
        }
        if lands(shared) {
            add(landing_skill.into());
        }
    }
    Ok(skills)
}

/// Whether the agent of column `column` works a fan-out step: its own column,
/// or one that runs in its session. Such an agent has the orchestrator seat
/// (skills-and-staffed-agents, "The five seats").
pub fn works_fan_out(steps: &[GoalStep], column: &str) -> bool {
    steps
        .iter()
        .any(|s| s.fans_out() && (s.id == column || s.session.as_deref() == Some(column)))
}

/// The column whose agent works `step` (workflows): the column its `session:`
/// key names, else `step` itself. A step that is no column of `steps` is its
/// own.
pub fn agent_column<'a>(steps: &'a [GoalStep], step: &'a str) -> &'a str {
    steps
        .iter()
        .find(|s| s.id == step)
        .and_then(|s| s.session.as_deref())
        .unwrap_or(step)
}

impl Store {
    /// Whether the prompt for this column entry has reached its agent. The
    /// entry into a parallel step has one key for each member (see
    /// [`crate::member_entry`]).
    pub async fn step_briefed(&self, transition: &str) -> Result<bool> {
        if let Some((transition, member)) = crate::members::entry_of_member(transition) {
            return self.member_briefed(transition, member).await;
        }
        Ok(sqlx::query_scalar(
            "SELECT step_briefed_at IS NOT NULL FROM task_transitions WHERE id = ?",
        )
        .bind(transition)
        .fetch_one(self.r())
        .await?)
    }

    /// Claim a column entry only while it is still current.
    pub async fn claim_step_briefing(&self, transition: &str) -> Result<bool> {
        Ok(self
            .claim_agent_step_briefing(transition, None)
            .await?
            .is_some())
    }

    /// Claim the entry and, for the first briefing of a provisionally titled
    /// standalone task, its naming instruction. None means the entry was
    /// stale or its briefing was already claimed.
    pub async fn claim_agent_step_briefing(
        &self,
        transition: &str,
        session: Option<&str>,
    ) -> Result<Option<bool>> {
        let mut tx = self.w().begin().await?;
        if let Some((transition, member)) = crate::members::entry_of_member(transition) {
            let claimed = Self::claim_member_in_tx(&mut tx, transition, member).await?;
            tx.commit().await?;
            return Ok(claimed.then_some(false));
        }
        let task: Option<String> = sqlx::query_scalar("UPDATE task_transitions SET step_briefed_at = ? WHERE id = ? AND step_briefed_at IS NULL AND id = (SELECT tr.id FROM task_transitions tr WHERE tr.task_id = task_transitions.task_id ORDER BY tr.id DESC LIMIT 1) AND EXISTS (SELECT 1 FROM tasks t WHERE t.id = task_transitions.task_id AND t.status = 'in_progress' AND t.wait IS NULL AND t.step IS task_transitions.to_step) RETURNING task_id")
            .bind(now()).bind(transition).fetch_optional(&mut *tx).await?;
        let Some(task) = task else {
            return Ok(None);
        };
        let naming = if let Some(session) = session {
            sqlx::query("UPDATE tasks SET title_session_id=? WHERE id=? AND goal_id IS NULL AND title_source='daemon' AND title_session_id IS NULL")
                .bind(session).bind(task).execute(&mut *tx).await?.rows_affected() != 0
        } else {
            false
        };
        tx.commit().await?;
        Ok(Some(naming))
    }

    /// An unwritten prompt gives its claims back for the next launch.
    pub async fn release_step_briefing(
        &self,
        transition: &str,
        naming_session: Option<&str>,
    ) -> Result<()> {
        if let Some((transition, member)) = crate::members::entry_of_member(transition) {
            return self.release_member_briefing(transition, member).await;
        }
        let mut tx = self.w().begin().await?;
        if let Some(session) = naming_session {
            sqlx::query("UPDATE tasks SET title_session_id=NULL WHERE id=(SELECT task_id FROM task_transitions WHERE id=?) AND title_session_id=? AND title_source='daemon'")
                .bind(transition).bind(session).execute(&mut *tx).await?;
        }
        sqlx::query("UPDATE task_transitions SET step_briefed_at = NULL WHERE id = ?")
            .bind(transition)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Check a staffing against the goal's columns: every agent names a
    /// column of the workflow, no column is staffed twice, and an agent with
    /// no skills of its own inherits its column's. While the goal is still
    /// being planned a column may be left unstaffed: the approval of the plan
    /// is where a missing column is named ([`unstaffed_columns`]). Once the goal runs, a task is runnable
    /// the moment it is written or edited, so a column nobody staffs is
    /// refused here by name.
    async fn check_workflow_staffing(
        &self,
        goal: &Goal,
        landing: Landing,
        agents: &mut [NewTaskAgent],
    ) -> Result<()> {
        let steps = self.goal_steps(&goal.id).await?;
        Self::check_step_staffing(
            &steps,
            landing,
            agents,
            (goal.status() != GoalStatus::Planning).then_some(goal.status.as_str()),
        )
    }

    pub(crate) fn check_step_staffing(
        steps: &[GoalStep],
        landing: Landing,
        agents: &mut [NewTaskAgent],
        status: Option<&str>,
    ) -> Result<()> {
        // A task with no workflow has no column: one agent works all of it.
        if steps.is_empty() {
            return match agents {
                [agent] if agent.step.is_empty() => Ok(()),
                _ => Err(StoreError::Invalid(
                    "a task with no workflow takes exactly one agent with no step".into(),
                )),
            };
        }
        let mut staffed = HashSet::new();
        for agent in agents.iter_mut() {
            let step = staffable_column(steps, &agent.step).map_err(StoreError::Invalid)?;
            if !staffed.insert(step.id.clone()) {
                return Err(StoreError::Invalid(format!(
                    "column {} is staffed twice",
                    step.id
                )));
            }
            agent.skills = staffed_skills(steps, step, landing, std::mem::take(&mut agent.skills))?;
        }
        if let Some(status) = status {
            let staffed: Vec<String> = staffed.into_iter().collect();
            let missing = unstaffed_columns(steps, &staffed);
            if !missing.is_empty() {
                let owner = match status.strip_prefix("a ") {
                    Some(_) => format!("{status} starts with its whole staffing"),
                    None => format!("the goal is {status}"),
                };
                return Err(StoreError::Invalid(format!(
                    "{owner}, so every column needs an agent; none staffs {}",
                    missing.join(", ")
                )));
            }
        }
        Ok(())
    }

    /// The columns of a task's workflow that no agent of the task works, in
    /// column order. Empty for a task that can start.
    pub async fn unstaffed_columns(&self, task: &Task) -> Result<Vec<String>> {
        if let Some(reference) = self.source_task_reference(&task.id).await? {
            let cached: serde_json::Value = serde_json::from_str(&reference.cache)
                .map_err(|e| StoreError::Invalid(e.to_string()))?;
            if reference.request.is_some() {
                return Err(StoreError::Conflict(
                    "worker creation is not acknowledged".into(),
                ));
            }
            let staffed: Vec<String> = cached["agents"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|a| a["step"].as_str().map(str::to_owned))
                .collect();
            let steps = self
                .goal_steps(task.goal_id.as_deref().unwrap_or_default())
                .await?;
            return Ok(unstaffed_columns(&steps, &staffed)
                .into_iter()
                .map(str::to_owned)
                .collect());
        }
        let steps = self.task_steps(task).await?;
        let staffed: Vec<String> = self
            .list_task_agents(&task.id)
            .await?
            .into_iter()
            .map(|agent| agent.step)
            .collect();
        Ok(unstaffed_columns(&steps, &staffed)
            .into_iter()
            .map(str::to_string)
            .collect())
    }

    /// The agent that works the task's current column (workflows): the agent of
    /// the column its `session:` key names, else the column's own agent. The
    /// one agent of a task with no workflow works it whole. None while the
    /// task is in no column, or where no agent staffs it.
    pub async fn current_column_agent(&self, task: &Task) -> Result<Option<TaskAgent>> {
        let steps = self.task_steps(task).await?;
        let column = agent_column(&steps, task.step.as_deref().unwrap_or_default());
        Ok(self
            .list_task_agents(&task.id)
            .await?
            .into_iter()
            .find(|agent| agent.step == column))
    }

    /// Each agent that works where the task is now, each with the part of the
    /// step that it works: the agent of each member that still runs on a
    /// parallel step, and [`Store::current_column_agent`] on each other one.
    pub async fn current_agents(&self, task: &Task) -> Result<Vec<TaskAgent>> {
        let steps = self.task_steps(task).await?;
        let on = task.step.as_deref().unwrap_or_default();
        if !steps.iter().any(|step| step.id == on && step.is_parallel()) {
            return Ok(self.current_column_agent(task).await?.into_iter().collect());
        }
        let members = self.task_members(&task.id).await?;
        let agents = self.list_task_agents(&task.id).await?;
        Ok(members
            .iter()
            .filter(|member| member.runs())
            .filter_map(|member| agents.iter().find(|agent| agent.step == member.id))
            .cloned()
            .collect())
    }

    /// Start or retry at the first column, with the status and audit in one write.
    pub async fn start_first_step(&self, task_id: &str) -> Result<Task> {
        self.start_first_step_in_conflict(task_id, &[]).await
    }

    /// End the task only if the column whose gate was checked still owns it.
    pub async fn end_step(
        &self,
        task_id: &str,
        from_step: Option<&str>,
        to: TaskStatus,
        reason: &str,
        merge_commit: Option<&str>,
    ) -> Result<Task> {
        let mut tx = self.w().begin().await?;
        let task: Task = Self::fetch_by_in_tx(&mut tx, "task", "tasks", task_id).await?;
        // A task that waits for its subtasks takes the failure of its step
        // alone (workflows, "Step calls during the wait for subtasks").
        if task.status() != TaskStatus::InProgress
            || task.waits_for_approval()
            || (task.waits_for_subtasks() && to != TaskStatus::Failed)
            || task.step.as_deref() != from_step
            || !matches!(to, TaskStatus::Finished | TaskStatus::Failed)
        {
            return Err(StoreError::Conflict(
                "the column no longer owns this step call".into(),
            ));
        }
        let transition =
            Self::transition_in_tx(&mut tx, &task, to, Actor::Agent, Some(reason), merge_commit)
                .await?;
        tx.commit().await?;
        let task = self.get_task(task_id).await?;
        self.publish(Change::TaskUpdated {
            task: task.clone(),
            transition: Some(transition),
        });
        Ok(task)
    }

    /// Finish the final request column after its agent fell quiet on the merge.
    pub async fn end_step_by_daemon(
        &self,
        task_id: &str,
        from_step: &str,
        reason: &str,
        merge_commit: &str,
    ) -> Result<Task> {
        let mut tx = self.w().begin().await?;
        let task: Task = Self::fetch_by_in_tx(&mut tx, "task", "tasks", task_id).await?;
        if task.status() != TaskStatus::InProgress || task.step.as_deref() != Some(from_step) {
            return Err(StoreError::Conflict(
                "the column no longer owns this step call".into(),
            ));
        }
        let transition = Self::transition_in_tx(
            &mut tx,
            &task,
            TaskStatus::Finished,
            Actor::Daemon,
            Some(reason),
            Some(merge_commit),
        )
        .await?;
        tx.commit().await?;
        let task = self.get_task(task_id).await?;
        self.publish(Change::TaskUpdated {
            task: task.clone(),
            transition: Some(transition),
        });
        Ok(task)
    }

    /// Move to the next column, or back to the failure target of the current
    /// one, without changing the task status.
    ///
    /// `merge_commit` carries the request column's own verified commit
    /// forward, where the request column is not the last one: a later
    /// column's own completion has none of its own to give the task when it
    /// finishes, and cleanup leaves no branch for the diff route to read
    /// instead.
    pub async fn move_step(
        &self,
        task_id: &str,
        to_step: &str,
        actor: Actor,
        reason: &str,
        merge_commit: Option<&str>,
    ) -> Result<Task> {
        let mut tx = self.w().begin().await?;
        let task: Task = Self::fetch_by_in_tx(&mut tx, "task", "tasks", task_id).await?;
        if task.status() != TaskStatus::InProgress
            || task.waits_for_approval()
            || !matches!(actor, Actor::Agent | Actor::Daemon)
            || reason.trim().is_empty()
        {
            return Err(StoreError::Conflict(
                "only a working agent or the daemon can move a step with a reason".into(),
            ));
        }
        let steps = Self::task_steps_in_tx(&mut tx, &task).await?;
        let place = |id: &str| steps.iter().position(|step| step.id == id);
        let from = task.step.as_deref().and_then(place);
        let to = place(to_step);
        match (from, to) {
            // The daemon ends the step of a task that waits for its subtasks,
            // and the agent of the step can only send the work back.
            (Some(from), Some(to)) if task.waits_for_subtasks() && to >= from => {
                return Err(StoreError::Conflict(
                    "the task waits for its subtasks; the daemon ends the step".into(),
                ));
            }
            (Some(from), Some(to)) => {
                let back = crate::failure_target(&steps, from).and_then(|step| place(&step.id));
                ariadne_core::state_machine::check_step_move(from, to, steps.len(), back)
                    .map_err(|e| StoreError::Conflict(e.into()))?
            }
            _ => {
                return Err(StoreError::Invalid(
                    "the task names an unknown column".into(),
                ));
            }
        }
        let transition =
            Self::step_transition_in_tx(&mut tx, &task, to_step, actor, reason, merge_commit)
                .await?;
        tx.commit().await?;
        let task = self.get_task(task_id).await?;
        self.publish(Change::TaskUpdated {
            task: task.clone(),
            transition: Some(transition),
        });
        Ok(task)
    }

    /// Put a task in progress on column `to_step`, which ends what it waits
    /// for, and write the move. The checks are the caller's.
    pub(crate) async fn step_transition_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        task: &Task,
        to_step: &str,
        actor: Actor,
        reason: &str,
        merge_commit: Option<&str>,
    ) -> Result<TaskTransition> {
        let transition = TaskTransition {
            id: new_id(),
            task_id: task.id.clone(),
            from_status: task.status.clone(),
            to_status: task.status.clone(),
            actor: actor.as_str().into(),
            reason: Some(reason.into()),
            from_step: task.step.clone(),
            to_step: Some(to_step.into()),
            created_at: now(),
        };
        sqlx::query(
            "UPDATE tasks SET step = ?, wait = NULL, merge_commit = COALESCE(?, merge_commit),
                              updated_at = ?
             WHERE id = ?",
        )
        .bind(to_step)
        .bind(merge_commit)
        .bind(&transition.created_at)
        .bind(&task.id)
        .execute(&mut **tx)
        .await?;
        sqlx::query("INSERT INTO task_transitions (id, task_id, from_status, to_status, actor, reason, from_step, to_step, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)")
            .bind(&transition.id).bind(&task.id).bind(&transition.from_status).bind(&transition.to_status)
            .bind(&transition.actor).bind(reason).bind(&transition.from_step).bind(to_step).bind(&transition.created_at)
            .execute(&mut **tx).await?;
        Self::enter_members_in_tx(tx, &task.id, to_step).await?;
        Ok(transition)
    }

    /// Create a task in `pending`. Checks the staffing against the goal's
    /// columns, and checks that the dependencies belong to the same goal and
    /// are acyclic.
    ///
    /// Nothing caps how many tasks a goal takes: how a goal breaks down is
    /// what the orchestrator settles with the user before it writes any of
    /// them (planning-a-goal), and a number the store enforced afterwards could
    /// only refuse a plan they had already agreed.
    pub async fn create_task(&self, new: NewTask) -> Result<Task> {
        self.create_task_on(new, None, None, false).await
    }

    /// Create a task as [`Store::create_task`] does, whose host the daemon
    /// chooses when the task can start (hosts).
    pub async fn create_unplaced_task(&self, new: NewTask) -> Result<Task> {
        self.create_task_on(new, None, None, true).await
    }

    /// Whether the daemon has still to choose the host of task `id` (hosts).
    pub async fn task_unplaced(&self, id: &str) -> Result<bool> {
        Ok(
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM unplaced_tasks WHERE task_id = ?)")
                .bind(id)
                .fetch_one(self.r())
                .await?,
        )
    }

    /// Give unplaced task `id` this daemon as its host (hosts). Refused where
    /// the task has its host, or changed since `snapshot` was read.
    pub async fn place_task_here(&self, id: &str, snapshot: &crate::MoveSnapshot) -> Result<Task> {
        let placed = sqlx::query(
            "DELETE FROM unplaced_tasks WHERE task_id = ?1 AND EXISTS \
             (SELECT 1 FROM tasks WHERE id = ?1 AND status = ?2 AND updated_at = ?3)",
        )
        .bind(id)
        .bind(&snapshot.status)
        .bind(&snapshot.updated_at)
        .execute(self.w())
        .await?
        .rows_affected();
        if placed == 0 {
            return Err(StoreError::Conflict(
                "the task changed while its host was chosen; read it again".into(),
            ));
        }
        let task = self.get_task(id).await?;
        self.publish(Change::TaskUpdated {
            task: task.clone(),
            transition: None,
        });
        Ok(task)
    }

    /// Create a far task: a task that runs on `host`, not on this daemon
    /// (hosts). It is stored as [`Store::create_task`] stores a task, with the
    /// name of its host.
    pub async fn create_far_task(&self, new: NewTask, host: &str) -> Result<Task> {
        self.create_task_on(new, Some(host), None, false).await
    }

    /// Create the task of a linked goal that runs the far task
    /// `origin_task_id` of the goal's daemon (hosts). The daemon holds one task
    /// for each origin task, in whatever goal and status: a repeated create
    /// answers the task it already holds, and `false`. A linked goal that is
    /// not `active` takes no new task: the create is a conflict.
    pub async fn create_linked_task(
        &self,
        new: NewTask,
        origin_task_id: &str,
    ) -> Result<(Task, bool)> {
        if let Some(task) = self.linked_task_of(origin_task_id).await? {
            return Ok((task, false));
        }
        match self
            .create_task_on(new, None, Some(origin_task_id), false)
            .await
        {
            Ok(task) => Ok((task, true)),
            // Two creates raced: the other one holds the task.
            Err(StoreError::Db(sqlx::Error::Database(db))) if db.is_unique_violation() => self
                .linked_task_of(origin_task_id)
                .await?
                .map(|task| (task, false))
                .ok_or_else(|| not_found("task", origin_task_id)),
            Err(error) => Err(error),
        }
    }

    /// The task that runs the far task `origin_task_id` of another daemon,
    /// in whatever goal and status (hosts).
    pub async fn linked_task_of(&self, origin_task_id: &str) -> Result<Option<Task>> {
        Ok(
            sqlx::query_as::<_, Task>("SELECT * FROM tasks WHERE origin_task_id = ?")
                .bind(origin_task_id)
                .fetch_optional(self.r())
                .await?,
        )
    }

    async fn create_task_on(
        &self,
        mut new: NewTask,
        host: Option<&str>,
        origin_task_id: Option<&str>,
        unplaced: bool,
    ) -> Result<Task> {
        let goal = self.get_goal(&new.goal_id).await?;
        let landing = self.get_repository(&new.repo_id).await?.landing();
        self.check_workflow_staffing(&goal, landing, &mut new.agents)
            .await?;
        if origin_task_id.is_none() {
            Self::check_goal_repository(&goal, &new.repo_id)?;
        }

        let id = new_id();
        let mut tx = self.w().begin().await?;
        // A linked goal that ended takes no new task: checked in the write
        // transaction, so a goal that ends at the same time cannot let one in.
        // A repeated create of a task it holds is answered before this.
        if origin_task_id.is_some() {
            let status: String = sqlx::query_scalar("SELECT status FROM goals WHERE id = ?")
                .bind(&goal.id)
                .fetch_one(&mut *tx)
                .await?;
            if status != GoalStatus::Active.as_str() {
                return Err(StoreError::Conflict(format!(
                    "the linked goal {} is {status}; it takes no more tasks",
                    goal.id
                )));
            }
        }
        Self::insert_task_in_tx(&mut tx, &id, &new, landing, host, origin_task_id, unplaced)
            .await?;

        if !new.depends_on.is_empty() {
            let scope = DependencyScope::Goal(&goal.id);
            Self::insert_dependencies(&mut tx, scope, &id, &new.depends_on).await?;
        }

        tx.commit().await?;
        let task = self.get_task(&id).await?;
        self.publish(Change::TaskCreated(task.clone()));
        Ok(task)
    }

    /// Refuse a repository that differs from the goal's repository.
    pub(crate) fn check_goal_repository(goal: &Goal, repo_id: &str) -> Result<()> {
        if goal.repository_id != repo_id {
            return Err(StoreError::Invalid(format!(
                "repo {repo_id} does not belong to goal {}",
                goal.id
            )));
        }
        Ok(())
    }

    /// Write a new `pending` task of a goal with its agents. Its dependencies
    /// are the caller's to write.
    pub(crate) async fn insert_task_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        id: &str,
        new: &NewTask,
        landing: Landing,
        host: Option<&str>,
        origin_task_id: Option<&str>,
        unplaced: bool,
    ) -> Result<()> {
        let ts = now();
        sqlx::query(
            "INSERT INTO tasks (id, goal_id, repo_id, title, description, status, branch,
                                created_at, updated_at, host, origin_task_id, landing)
             VALUES (?, ?, ?, ?, ?, 'pending', ?, ?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(&new.goal_id)
        .bind(&new.repo_id)
        .bind(&new.title)
        .bind(&new.description)
        .bind(branch_name(&new.title, id))
        .bind(&ts)
        .bind(&ts)
        .bind(host)
        .bind(origin_task_id)
        .bind(landing.as_str())
        .execute(&mut **tx)
        .await?;

        if unplaced {
            Self::mark_unplaced_in_tx(tx, id).await?;
        }
        Self::staff_agents_in_tx(tx, id, &new.agents).await?;
        Ok(())
    }

    pub(crate) async fn mark_unplaced_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        id: &str,
    ) -> Result<()> {
        sqlx::query("INSERT INTO unplaced_tasks (task_id) VALUES (?)")
            .bind(id)
            .execute(&mut **tx)
            .await?;
        Ok(())
    }

    /// Replace the dependency set of a task (orchestrator, pre-start only).
    pub async fn set_task_dependencies(&self, task_id: &str, depends_on: &[String]) -> Result<()> {
        let mut tx = self.w().begin().await?;
        // Status is validated on the row inside the write transaction: a check
        // against the read pool could be stale by the time we hold the lock.
        let task: Task = Self::fetch_by_in_tx(&mut tx, "task", "task_index", task_id).await?;
        let transition = Self::replace_dependencies_in_tx(&mut tx, &task, depends_on).await?;
        tx.commit().await?;
        let task = self.get_task(task_id).await?;
        self.publish(Change::TaskUpdated { task, transition });
        Ok(())
    }

    /// Replace the dependency set of `task` in the write transaction of the
    /// caller. The move of a ready task back to pending is its to publish.
    async fn replace_dependencies_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        task: &Task,
        depends_on: &[String],
    ) -> Result<Option<TaskTransition>> {
        let task_id = task.id.as_str();
        let authorizing: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM source_task_references r WHERE r.id=? AND (r.authorization_revision IS NOT NULL OR r.dependency_failure IS NOT NULL OR r.cancel_requested<>0 OR (r.parent_id IS NULL AND NOT EXISTS(SELECT 1 FROM goals g WHERE g.id=r.goal_id AND g.status IN ('planning','active')))))").bind(task_id).fetch_one(&mut **tx).await?;
        if authorizing {
            return Err(StoreError::Conflict(
                "dependencies cannot change after authorization or source cancellation".into(),
            ));
        }
        if task.goal_id.is_none() && task.parent_id.is_none() && !depends_on.is_empty() {
            return Err(StoreError::Invalid(
                "a task with no goal and no parent takes no dependencies".into(),
            ));
        }
        if !depends_on.is_empty()
            && sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS(SELECT 1 FROM remote_task_contexts WHERE task_id = ?)",
            )
            .bind(task_id)
            .fetch_one(&mut **tx)
            .await?
        {
            return Err(StoreError::Invalid(
                "remote task dependencies belong to the source daemon".into(),
            ));
        }
        if !matches!(task.status(), TaskStatus::Pending | TaskStatus::Ready) {
            return Err(StoreError::Conflict(format!(
                "dependencies can only change while pending/ready, task is {}",
                task.status
            )));
        }
        sqlx::query("DELETE FROM task_dependencies WHERE task_id = ?")
            .bind(task_id)
            .execute(&mut **tx)
            .await?;
        let scope = match &task.parent_id {
            Some(parent) => DependencyScope::Parent(parent),
            None => DependencyScope::Goal(task.goal_id.as_deref().unwrap_or_default()),
        };
        Self::insert_dependencies(tx, scope, task_id, depends_on).await?;
        // A task that was already ready may need to wait again.
        Ok(
            if task.status() == TaskStatus::Ready && !depends_on.is_empty() && task.host.is_none() {
                Some(
                    Self::transition_in_tx(
                        tx,
                        task,
                        TaskStatus::Pending,
                        Actor::Orchestrator,
                        Some("dependencies changed"),
                        None,
                    )
                    .await?,
                )
            } else {
                None
            },
        )
    }

    /// Validate deps exist, belong to `scope`, and introduce no cycle;
    /// insert them.
    pub(crate) async fn insert_dependencies(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        scope: DependencyScope<'_>,
        task_id: &str,
        depends_on: &[String],
    ) -> Result<()> {
        for dep in depends_on {
            if dep == task_id {
                return Err(StoreError::Invalid("a task cannot depend on itself".into()));
            }
            let dep_of: Option<(Option<String>, Option<String>)> =
                sqlx::query_as("SELECT goal_id, parent_id FROM task_index WHERE id = ?")
                    .bind(dep)
                    .fetch_optional(&mut **tx)
                    .await?;
            let Some((dep_goal, dep_parent)) = dep_of else {
                return Err(not_found("task", dep));
            };
            match scope {
                DependencyScope::Goal(goal_id) if dep_goal.as_deref() != Some(goal_id) => {
                    return Err(StoreError::Invalid(format!(
                        "dependency {dep} belongs to a different goal"
                    )));
                }
                DependencyScope::Parent(parent) if dep_parent.as_deref() != Some(parent) => {
                    return Err(StoreError::Invalid(format!(
                        "dependency {dep} is no subtask of the same parent"
                    )));
                }
                _ => {}
            }
        }

        // Cycle check over existing edges plus the new ones.
        let (column, owner) = match scope {
            DependencyScope::Goal(goal_id) => ("goal_id", goal_id),
            DependencyScope::Parent(parent) => ("parent_id", parent),
        };
        let rows: Vec<(String, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT td.task_id, td.depends_on_task_id FROM task_dependencies td
             JOIN task_index t ON t.id = td.task_id WHERE t.{column} = ?"
        )))
        .bind(owner)
        .fetch_all(&mut **tx)
        .await?;
        let mut edges: HashMap<&str, Vec<&str>> = HashMap::new();
        for (from, to) in &rows {
            edges.entry(from.as_str()).or_default().push(to.as_str());
        }
        for dep in depends_on {
            edges.entry(task_id).or_default().push(dep.as_str());
        }
        // DFS from task_id: reaching task_id again means a cycle.
        let mut stack: Vec<&str> = edges.get(task_id).cloned().unwrap_or_default();
        let mut seen: HashSet<&str> = HashSet::new();
        while let Some(node) = stack.pop() {
            if node == task_id {
                return Err(StoreError::Invalid("dependency cycle detected".into()));
            }
            if seen.insert(node)
                && let Some(next) = edges.get(node)
            {
                stack.extend(next.iter().copied());
            }
        }

        for dep in depends_on {
            sqlx::query("INSERT OR IGNORE INTO task_dependencies (task_id, depends_on_task_id) VALUES (?, ?)")
                .bind(task_id)
                .bind(dep)
                .execute(&mut **tx)
                .await?;
        }
        Ok(())
    }

    pub async fn get_task(&self, id: &str) -> Result<Task> {
        self.fetch_by("task", "task_index", "id", id).await
    }

    /// The rows of the tasks in `ids`, in one query. A task that is gone has
    /// none.
    pub async fn tasks_by_id(&self, ids: &[&str]) -> Result<Vec<Task>> {
        Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT * FROM task_index WHERE id IN ({IDS})"
        )))
        .bind(ids_json(ids.iter().copied()))
        .fetch_all(self.r())
        .await?)
    }

    /// Latest recorded session activity for the task IDs on a list page.
    /// Use the task ID index for each lookup and order by the normalized instant.
    pub async fn task_session_activity(&self, tasks: &[Task]) -> Result<HashMap<String, String>> {
        if tasks.is_empty() {
            return Ok(HashMap::new());
        }
        let rows: Vec<(String, Option<String>)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT page.value, (
                 SELECT last_activity_at FROM agent_sessions
                 WHERE task_id = page.value AND last_activity_at IS NOT NULL AND activity_key <> ''
                 ORDER BY activity_key DESC LIMIT 1
             )
             FROM ({IDS}) page"
        )))
        .bind(ids_json(tasks.iter().map(|task| task.id.as_str())))
        .fetch_all(self.r())
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|(id, at)| Some((id, at?)))
            .collect())
    }

    pub async fn list_tasks(&self, filter: TaskFilter) -> Result<Vec<Task>> {
        Filtered::new("task_index")
            .maybe(" AND goal_id = ?", filter.goal_id)
            .maybe(" AND status = ?", filter.status.map(|s| s.as_str()))
            .fetch(self, " ORDER BY id", &[])
            .await
    }

    /// How many tasks of this daemon run on each host or are free to start
    /// there (hosts), by host name, with `local` for its own. A `pending` task
    /// counts only where its goal is active and every dependency finished: a
    /// far task stays `pending` until its worker takes the authorization. A
    /// subtask counts as `pending` only where its parent lets it start, and a
    /// task that waits for its subtasks or for an approval is not one. A
    /// task with no host yet is not one, and neither is a task that another
    /// daemon sent here, as a worker draft or in a linked goal, or a subtask
    /// that this daemon made for such a task.
    pub async fn active_tasks_by_host(&self) -> Result<HashMap<String, u64>> {
        let rows: Vec<(String, i64)> = sqlx::query_as(
            "WITH RECURSIVE sent(id) AS ( \
               SELECT task_id FROM remote_task_contexts \
               UNION ALL \
               SELECT s.id FROM tasks s JOIN sent ON s.parent_id = sent.id) \
             SELECT COALESCE(t.host, 'local'), COUNT(*) FROM task_index t \
             WHERE ((t.status IN ('ready', 'in_progress') AND t.wait IS NULL) OR (t.status = 'pending' \
               AND (t.parent_id IS NULL OR EXISTS (SELECT 1 FROM task_index p WHERE p.id = t.parent_id \
                 AND p.status = 'in_progress' AND p.step = t.parent_step AND p.wait = 'subtasks')) \
               AND NOT EXISTS (SELECT 1 FROM goals g WHERE g.id = t.goal_id AND g.status <> 'active') \
               AND NOT EXISTS (SELECT 1 FROM task_dependencies td \
                 JOIN task_index dep ON dep.id = td.depends_on_task_id \
                 WHERE td.task_id = t.id AND dep.status <> 'finished'))) \
             AND NOT EXISTS (SELECT 1 FROM unplaced_tasks u WHERE u.task_id = t.id) \
             AND t.origin_task_id IS NULL \
             AND t.id NOT IN (SELECT id FROM sent) \
             GROUP BY 1",
        )
        .fetch_all(self.r())
        .await?;
        Ok(rows
            .into_iter()
            .map(|(host, count)| (host, count.unsigned_abs()))
            .collect())
    }

    /// Edit a task that is not running: one that is pending or ready, or one
    /// that failed and waits for a retry — which is when a column the task
    /// lacks an agent on is staffed.
    pub async fn update_task(&self, id: &str, mut update: TaskUpdate) -> Result<Task> {
        let mut tx = self.w().begin().await?;
        // Status is validated on the row inside the write transaction: a check
        // against the read pool could be stale by the time we hold the lock.
        let task: Task = Self::fetch_by_in_tx(&mut tx, "task", "tasks", id).await?;
        if !matches!(
            task.status(),
            TaskStatus::Pending | TaskStatus::Ready | TaskStatus::Failed
        ) {
            return Err(StoreError::Conflict(format!(
                "task can only be edited while pending, ready or failed, it is {}",
                task.status
            )));
        }
        if let Some(agents) = &mut update.agents {
            // Re-staffing is the whole staffing again, column by column: an
            // agent already on a column keeps its row — and with it the
            // sessions and usage that name it — on the skills and
            // the pin the edit gives it; a column staffed for the first time
            // gets a new row, and a column the edit leaves out loses its
            // agent. The task is not running, so no live agent session is
            // replaced by this; a failed task's next run starts on the new
            // staffing.
            let steps = Self::task_steps_in_tx(&mut tx, &task).await?;
            let draft: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM remote_task_contexts WHERE task_id = ? AND authorized_revision IS NULL)").bind(id).fetch_one(&mut *tx).await?;
            let goal = self.task_goal(&task).await?;
            let status =
                (!draft && goal.status() != GoalStatus::Planning).then_some(goal.status.as_str());
            Self::check_step_staffing(&steps, task.landing(), agents, status)?;
            Self::restaff_agents_in_tx(&mut tx, id, agents).await?;
        }
        // The dependencies change with the fields or not at all: a refused
        // set leaves the title, the description and the staffing as they were.
        let mut transition = None;
        if let Some(depends_on) = &update.depends_on {
            let mut stored: Vec<String> = sqlx::query_scalar(
                "SELECT depends_on_task_id FROM task_dependencies WHERE task_id = ?",
            )
            .bind(id)
            .fetch_all(&mut *tx)
            .await?;
            let mut wanted = depends_on.clone();
            stored.sort();
            wanted.sort();
            wanted.dedup();
            if stored != wanted {
                transition = Self::replace_dependencies_in_tx(&mut tx, &task, depends_on).await?;
            }
        }
        sqlx::query("UPDATE remote_task_contexts SET revision = revision + 1 WHERE task_id = ? AND authorized_revision IS NULL").bind(id).execute(&mut *tx).await?;
        // An edit of the task takes the scheduled retry away: the person who
        // edited it decides when it runs again.
        sqlx::query("DELETE FROM task_auto_retries WHERE task_id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        let (title, title_source, title_session_id) = match update.title {
            Some(title) => (title, None, None),
            None => (task.title, task.title_source, task.title_session_id),
        };
        let description = update.description.unwrap_or(task.description);
        sqlx::query(
            "UPDATE tasks SET title = ?, description = ?, updated_at = ?, title_source = ?,
                 title_session_id = ?
             WHERE id = ?",
        )
        .bind(&title)
        .bind(&description)
        .bind(now())
        .bind(title_source)
        .bind(title_session_id)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        let task = self.get_task(id).await?;
        self.publish(Change::TaskUpdated {
            task: task.clone(),
            transition,
        });
        Ok(task)
    }

    /// Replace the daemon title once without changing the branch.
    pub async fn set_task_title(&self, id: &str, title: &str) -> Result<Task> {
        let n = sqlx::query("UPDATE tasks SET title=?, title_source='agent', updated_at=? WHERE id=? AND goal_id IS NULL AND title_source='daemon'")
            .bind(title).bind(now()).bind(id).execute(self.w()).await?.rows_affected();
        let task = self.get_task(id).await?;
        if n == 0 {
            return Err(crate::titles::title_refusal(task.title_source.as_deref()));
        }
        self.publish(Change::TaskUpdated {
            task: task.clone(),
            transition: None,
        });
        Ok(task)
    }

    /// The one and only way to change a task's status.
    ///
    /// Validates against the core state machine, applies side-column updates
    /// (the merge commit) and writes the audit row — all in one transaction.
    pub async fn transition_task(
        &self,
        id: &str,
        to: TaskStatus,
        actor: Actor,
        reason: Option<&str>,
        merge_commit: Option<&str>,
    ) -> Result<Task> {
        if self.source_task_reference(id).await?.is_some() {
            if to == TaskStatus::Cancelled && matches!(actor, Actor::User | Actor::Orchestrator) {
                return self.request_source_cancel(id).await;
            }
            return Err(StoreError::Conflict(
                "remote transitions require the worker acknowledgment".into(),
            ));
        }
        let mut tx = self.w().begin().await?;
        let task: Task = Self::fetch_by_in_tx(&mut tx, "task", "tasks", id).await?;
        // The user finishes a task by the approval of its last step alone.
        if (task.status(), to, actor) == (TaskStatus::InProgress, TaskStatus::Finished, Actor::User)
        {
            return Err(StoreError::Transition(TransitionError::Forbidden {
                from: task.status(),
                to,
                actor,
            }));
        }
        let transition =
            Self::transition_in_tx(&mut tx, &task, to, actor, reason, merge_commit).await?;
        let ended = match to {
            TaskStatus::Cancelled => {
                Self::cancel_subtasks_in_tx(&mut tx, &task.id, actor, reason).await?
            }
            _ => EndedSubtasks::default(),
        };
        tx.commit().await?;
        let task = self.get_task(id).await?;
        self.publish(Change::TaskUpdated {
            task: task.clone(),
            transition: Some(transition),
        });
        self.publish_ended_subtasks(ended).await?;
        Ok(task)
    }

    /// Cancel each subtask of task `id` that has not ended, down the tree,
    /// with its reason (goal-and-task-lifecycle, "Cancellation of a task with
    /// subtasks").
    pub(crate) async fn cancel_subtasks_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        id: &str,
        actor: Actor,
        reason: Option<&str>,
    ) -> Result<EndedSubtasks> {
        let mut ended = EndedSubtasks::default();
        let mut parents = vec![id.to_string()];
        while let Some(parent) = parents.pop() {
            // The worker of a far subtask gets the cancel when it answers
            // (hosts, "Cancellation of a parent with far subtasks").
            ended.far.extend(
                sqlx::query_scalar::<_, String>(
                    "UPDATE source_task_references SET cancel_requested = 1
                      WHERE parent_id = ? AND cancel_requested = 0
                        AND id IN (SELECT id FROM task_index
                                    WHERE status NOT IN ('finished', 'cancelled'))
                     RETURNING id",
                )
                .bind(&parent)
                .fetch_all(&mut **tx)
                .await?,
            );
            let subtasks: Vec<Task> = sqlx::query_as(
                "SELECT * FROM tasks WHERE parent_id = ?
                    AND status NOT IN ('finished', 'cancelled')
                  ORDER BY subtask_ordinal, id",
            )
            .bind(&parent)
            .fetch_all(&mut **tx)
            .await?;
            for subtask in subtasks {
                let cancelled = Self::transition_in_tx(
                    tx,
                    &subtask,
                    TaskStatus::Cancelled,
                    actor,
                    reason,
                    None,
                )
                .await?;
                parents.push(subtask.id.clone());
                ended.here.push(cancelled);
            }
        }
        Ok(ended)
    }

    /// Publish what [`Self::cancel_subtasks_in_tx`] ended, once it is
    /// committed.
    pub(crate) async fn publish_ended_subtasks(&self, ended: EndedSubtasks) -> Result<()> {
        for cancelled in ended.here {
            self.publish(Change::TaskUpdated {
                task: self.get_task(&cancelled.task_id).await?,
                transition: Some(cancelled),
            });
        }
        for id in ended.far {
            self.publish(Change::TaskUpdated {
                task: self.get_task(&id).await?,
                transition: None,
            });
        }
        Ok(())
    }

    /// Change a task status at a supplied time. Integration tests use this to
    /// prove elapsed status time without depending on a wall clock.
    pub async fn transition_task_at(
        &self,
        id: &str,
        to: TaskStatus,
        actor: Actor,
        reason: Option<&str>,
        merge_commit: Option<&str>,
        at: &str,
    ) -> Result<Task> {
        let mut tx = self.w().begin().await?;
        let task: Task = Self::fetch_by_in_tx(&mut tx, "task", "tasks", id).await?;
        let transition =
            Self::transition_in_tx_at(&mut tx, &task, to, actor, reason, merge_commit, Some(at))
                .await?;
        tx.commit().await?;
        let task = self.get_task(id).await?;
        self.publish(Change::TaskUpdated {
            task: task.clone(),
            transition: Some(transition),
        });
        Ok(task)
    }

    /// Validate against the state machine, apply the status change with its
    /// side-column updates, and write the audit row — the shared body of every
    /// status change, inside the caller's transaction. Returns the audit row
    /// so callers can attach it to the change notification.
    pub(crate) async fn transition_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        task: &Task,
        to: TaskStatus,
        actor: Actor,
        reason: Option<&str>,
        merge_commit: Option<&str>,
    ) -> Result<TaskTransition> {
        Self::transition_in_tx_at(tx, task, to, actor, reason, merge_commit, None).await
    }

    async fn transition_in_tx_at(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        task: &Task,
        to: TaskStatus,
        actor: Actor,
        reason: Option<&str>,
        merge_commit: Option<&str>,
        at: Option<&str>,
    ) -> Result<TaskTransition> {
        if matches!(to, TaskStatus::Ready | TaskStatus::InProgress) && sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM remote_task_contexts WHERE task_id = ? AND authorized_revision IS NULL)").bind(&task.id).fetch_one(&mut **tx).await? {
            return Err(StoreError::Conflict("the source has not authorized this draft".into()));
        }
        let from = task.status();
        check_transition(from, to, actor)?;
        let timestamp = at.map(str::to_string).unwrap_or_else(now);

        // A task starting, or starting again, enters its first column; one
        // retried waits in no column until it does; every other move keeps
        // the column it is in.
        // A task that moved here enters the column it was in on its old
        // host once (hosts).
        let first_step: Option<String> =
            if to == TaskStatus::InProgress && from == TaskStatus::Ready {
                let steps = Self::task_steps_in_tx(tx, task).await?;
                let moved: Option<String> =
                    sqlx::query_scalar("SELECT step FROM task_moves WHERE task_id = ?")
                        .bind(&task.id)
                        .fetch_optional(&mut **tx)
                        .await?
                        .flatten();
                if moved.is_some() {
                    sqlx::query("UPDATE task_moves SET step = NULL WHERE task_id = ?")
                        .bind(&task.id)
                        .execute(&mut **tx)
                        .await?;
                }
                moved
                    .filter(|moved| steps.iter().any(|step| &step.id == moved))
                    .or_else(|| steps.first().map(|step| step.id.clone()))
            } else {
                None
            };
        let to_step = if to == TaskStatus::Ready && from == TaskStatus::Failed {
            None
        } else {
            first_step.or_else(|| task.step.clone())
        };
        // The stall is not reset here: it belongs to the agent that stopped
        // working and comes down when that agent's own flag does
        // (`sync_task_stall`).
        sqlx::query(
            "UPDATE tasks SET status = ?, merge_commit = COALESCE(?, merge_commit),
                              updated_at = ?, step = ?, wait = NULL
             WHERE id = ?",
        )
        .bind(to.as_str())
        .bind(merge_commit)
        .bind(&timestamp)
        .bind(&to_step)
        .bind(&task.id)
        .execute(&mut **tx)
        .await?;

        // The first start records the unfinished dependencies it starts on.
        // The marker outlives the transitions, which a move drops.
        if to == TaskStatus::InProgress && from == TaskStatus::Ready {
            sqlx::query(
                "INSERT OR IGNORE INTO task_stacked_starts (task_id, depends_on_task_id)
                 SELECT ?1, dep.id FROM task_dependencies td
                 JOIN task_index dep ON dep.id = td.depends_on_task_id
                 WHERE td.task_id = ?1 AND dep.status <> 'finished'
                   AND NOT EXISTS (SELECT 1 FROM task_first_starts WHERE task_id = ?1)",
            )
            .bind(&task.id)
            .execute(&mut **tx)
            .await?;
            sqlx::query("INSERT OR IGNORE INTO task_first_starts (task_id) VALUES (?)")
                .bind(&task.id)
                .execute(&mut **tx)
                .await?;
        }
        let transition = TaskTransition {
            from_step: task.step.clone(),
            to_step,
            id: new_id(),
            task_id: task.id.clone(),
            from_status: from.as_str().to_string(),
            to_status: to.as_str().to_string(),
            actor: actor.as_str().to_string(),
            reason: reason.map(str::to_string),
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
        .execute(&mut **tx)
        .await?;
        if to == TaskStatus::InProgress
            && let Some(step) = &transition.to_step
        {
            Self::enter_members_in_tx(tx, &task.id, step).await?;
        }

        // Any move but the daemon's own retry of a failed task ends the
        // automatic retries: a person retried or cancelled it, or it finished.
        if matches!(to, TaskStatus::Cancelled | TaskStatus::Finished)
            || (to == TaskStatus::Ready && actor != Actor::Daemon)
        {
            sqlx::query("DELETE FROM task_auto_retries WHERE task_id = ?")
                .bind(&task.id)
                .execute(&mut **tx)
                .await?;
        }

        Ok(transition)
    }

    pub async fn list_task_transitions(&self, task_id: &str) -> Result<Vec<TaskTransition>> {
        Ok(sqlx::query_as::<_, TaskTransition>(
            "SELECT * FROM task_transitions WHERE task_id = ? ORDER BY id",
        )
        .bind(task_id)
        .fetch_all(self.r())
        .await?)
    }

    /// Why a task that ended without finishing ended: the reason on the
    /// transition that put it into `failed` or `cancelled`.
    ///
    /// The status is the fact and the transition is the words, so this is
    /// where the two are put back together — what an agent's `fail_task`
    /// said, what a dependency that never landed said, what cancelled the
    /// goal. Read off the audit row that recorded it rather than kept in a
    /// column of its own, which would be a second copy to drift.
    ///
    /// `None` for a task that has not ended that way, and for one that ended
    /// with nothing said.
    pub async fn ended_reason(&self, task: &Task) -> Result<Option<String>> {
        let status = task.status();
        if !matches!(status, TaskStatus::Failed | TaskStatus::Cancelled) {
            return Ok(None);
        }
        Ok(sqlx::query_scalar::<_, Option<String>>(
            "SELECT reason FROM task_transitions
              WHERE task_id = ? AND to_status = ?
              ORDER BY id DESC LIMIT 1",
        )
        .bind(&task.id)
        .bind(status.as_str())
        .fetch_optional(self.r())
        .await?
        .flatten())
    }

    /// [`Store::ended_reason`] of each task in `tasks` that has one, by task
    /// id, in one query.
    pub async fn ended_reasons(&self, tasks: &[Task]) -> Result<HashMap<String, String>> {
        let ended: HashMap<&str, TaskStatus> = tasks
            .iter()
            .filter(|task| matches!(task.status(), TaskStatus::Failed | TaskStatus::Cancelled))
            .map(|task| (task.id.as_str(), task.status()))
            .collect();
        let rows: Vec<(String, String, Option<String>)> =
            sqlx::query_as(sqlx::AssertSqlSafe(format!(
                "SELECT task_id, to_status, reason FROM task_transitions
                  WHERE task_id IN ({IDS}) AND to_status IN ('failed', 'cancelled')
                  ORDER BY task_id, id"
            )))
            .bind(ids_json(ended.keys().copied()))
            .fetch_all(self.r())
            .await?;
        // The last move into the status the task has now decides.
        let mut reasons = HashMap::new();
        for (task_id, to_status, reason) in rows {
            if ended
                .get(task_id.as_str())
                .is_some_and(|status| status.as_str() == to_status)
            {
                match reason {
                    Some(reason) => reasons.insert(task_id, reason),
                    None => reasons.remove(&task_id),
                };
            }
        }
        Ok(reasons)
    }

    /// Keep why the scheduler holds `task_id` back, or clear it with `None`,
    /// and announce the task where that changed. Nothing is written to the
    /// database: the scheduler sets it on each pass that holds the task.
    pub async fn set_task_wait(&self, task_id: &str, reason: Option<&str>) -> Result<()> {
        let changed = {
            let mut waits = self.task_waits.lock().unwrap();
            match reason {
                Some(reason) => {
                    waits
                        .insert(task_id.to_string(), reason.to_string())
                        .as_deref()
                        != Some(reason)
                }
                None => waits.remove(task_id).is_some(),
            }
        };
        if changed {
            let task = self.get_task(task_id).await?;
            self.publish(Change::TaskUpdated {
                task,
                transition: None,
            });
        }
        Ok(())
    }

    /// Why the scheduler holds `task` back, while it has not ended.
    pub fn task_wait(&self, task: &Task) -> Option<String> {
        if task.status().is_terminal() {
            return None;
        }
        self.task_waits.lock().unwrap().get(&task.id).cloned()
    }

    /// The id of the transition that most recently moved `task_id` to
    /// `status`: a stable identifier for *that occurrence* of the status,
    /// unlike `Task::updated_at`, which a metadata edit — `update_task`
    /// allows one on a `failed` task — moves for a reason that has nothing
    /// to do with the failure itself. `None` where the task never made
    /// that transition.
    pub async fn latest_transition_to(
        &self,
        task_id: &str,
        status: TaskStatus,
    ) -> Result<Option<String>> {
        Ok(self
            .latest_transition_to_with_time(task_id, status)
            .await?
            .map(|(id, _)| id))
    }

    /// [`Self::latest_transition_to`], with the transition's own
    /// `created_at` beside its id: the moment this occurrence of the
    /// status actually happened, unlike `Task::updated_at`, which a later
    /// metadata edit moves for a reason that has nothing to do with it.
    pub async fn latest_transition_to_with_time(
        &self,
        task_id: &str,
        status: TaskStatus,
    ) -> Result<Option<(String, String)>> {
        if let Some(reference) = self.source_task_reference(task_id).await? {
            let cached: serde_json::Value = serde_json::from_str(&reference.cache)
                .map_err(|e| StoreError::Invalid(e.to_string()))?;
            return Ok((cached["status"].as_str() == Some(status.as_str()))
                .then(|| reference.progress_id.zip(reference.progress_at))
                .flatten());
        }
        Ok(sqlx::query_as(
            "SELECT id, created_at FROM task_transitions
              WHERE task_id = ? AND to_status = ?
              ORDER BY id DESC LIMIT 1",
        )
        .bind(task_id)
        .bind(status.as_str())
        .fetch_optional(self.r())
        .await?)
    }

    pub async fn list_task_dependencies(&self, task_id: &str) -> Result<Vec<String>> {
        Ok(sqlx::query_scalar(
            "SELECT depends_on_task_id FROM task_dependencies WHERE task_id = ? ORDER BY depends_on_task_id",
        )
        .bind(task_id)
        .fetch_all(self.r())
        .await?)
    }

    /// The ids of the tasks that depend on `task_id`, in id order. A join
    /// with `task_index` would make SQLite read the whole view.
    pub async fn task_dependents(&self, task_id: &str) -> Result<Vec<String>> {
        Ok(sqlx::query_scalar(
            "SELECT task_id FROM task_dependencies WHERE depends_on_task_id = ? ORDER BY task_id",
        )
        .bind(task_id)
        .fetch_all(self.r())
        .await?)
    }

    /// True when every dependency of the task is finished.
    pub async fn task_dependencies_merged(&self, task_id: &str) -> Result<bool> {
        let unmerged: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM task_dependencies td
             JOIN task_index dep ON dep.id = td.depends_on_task_id
             WHERE td.task_id = ? AND dep.status <> 'finished'",
        )
        .bind(task_id)
        .fetch_one(self.r())
        .await?;
        Ok(unmerged == 0)
    }

    /// The dependencies of the task that have not finished, in id order.
    pub async fn task_dependencies_unfinished(&self, task_id: &str) -> Result<Vec<Task>> {
        Ok(sqlx::query_as::<_, Task>(
            "SELECT dep.* FROM task_dependencies td
             JOIN task_index dep ON dep.id = td.depends_on_task_id
             WHERE td.task_id = ? AND dep.status <> 'finished'
             ORDER BY dep.id",
        )
        .bind(task_id)
        .fetch_all(self.r())
        .await?)
    }

    /// True when the task first started before one of its dependencies
    /// finished: it started on that dependency's branch
    /// (goal-and-task-lifecycle, "Branch of a stacked task"), so its branch
    /// holds commits the base branch holds only once squashed.
    pub async fn task_started_stacked(&self, task_id: &str) -> Result<bool> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM task_dependencies td
               JOIN task_index dep ON dep.id = td.depends_on_task_id
               WHERE td.task_id = ?1
                 AND (SELECT MIN(id) FROM task_transitions
                       WHERE task_id = ?1 AND from_status = 'ready'
                         AND to_status = 'in_progress') IS NOT NULL
                 AND (dep.status <> 'finished'
                      OR (SELECT MAX(id) FROM task_transitions
                           WHERE task_id = dep.id AND to_status = 'finished')
                         > (SELECT MIN(id) FROM task_transitions
                             WHERE task_id = ?1 AND from_status = 'ready'
                               AND to_status = 'in_progress')))",
        )
        .bind(task_id)
        .fetch_one(self.r())
        .await?)
    }

    /// The ids of the dependencies the task first started on that have not
    /// finished, in id order: empty for a task that has not started, and
    /// once every one of them has finished (goal-and-task-lifecycle, "Stacked
    /// upstreams of a task"). A retry that replaces the dependencies leaves
    /// them as they were at the start.
    pub async fn task_stacked_on(&self, task_id: &str) -> Result<Vec<String>> {
        Ok(sqlx::query_scalar(
            "SELECT dep.id FROM task_stacked_starts s
             JOIN task_index dep ON dep.id = s.depends_on_task_id
             WHERE s.task_id = ? AND dep.status <> 'finished'
             ORDER BY dep.id",
        )
        .bind(task_id)
        .fetch_all(self.r())
        .await?)
    }

    /// The tasks that first started on this task, unfinished at that start.
    pub async fn started_dependents(&self, task_id: &str) -> Result<Vec<Task>> {
        Ok(sqlx::query_as::<_, Task>(
            "SELECT t.* FROM task_stacked_starts s
             JOIN task_index t ON t.id = s.task_id
             WHERE s.depends_on_task_id = ?
             ORDER BY t.id",
        )
        .bind(task_id)
        .fetch_all(self.r())
        .await?)
    }

    /// The first dependency of the task that ended without finishing —
    /// `failed` or `cancelled` — if there is one.
    ///
    /// Such a dependency is never going to finish, so the task behind it is
    /// never going to start: the scheduler reads this to end it rather than
    /// leave it waiting for ever. `None` while every dependency can still get
    /// there, finished ones included.
    pub async fn task_dependencies_blocked(&self, task_id: &str) -> Result<Option<Task>> {
        Ok(sqlx::query_as::<_, Task>(
            "SELECT dep.* FROM task_dependencies td
             JOIN task_index dep ON dep.id = td.depends_on_task_id
             WHERE td.task_id = ? AND dep.status IN ('failed', 'cancelled')
               AND NOT EXISTS (SELECT 1 FROM task_auto_retries r WHERE r.task_id = dep.id AND r.due_at IS NOT NULL)
             ORDER BY dep.id
             LIMIT 1",
        )
        .bind(task_id)
        .fetch_optional(self.r())
        .await?)
    }

    pub async fn set_task_worktree(
        &self,
        task_id: &str,
        worktree_path: Option<&str>,
    ) -> Result<()> {
        let n = sqlx::query("UPDATE tasks SET worktree_path = ?, updated_at = ? WHERE id = ?")
            .bind(worktree_path)
            .bind(now())
            .bind(task_id)
            .execute(self.w())
            .await?
            .rows_affected();
        self.publish_task_update(task_id, n).await
    }

    /// Record the pull or merge request a task was opened as.
    ///
    /// The URL is the whole of it: the daemon opens the request once and
    /// answers it on every later call, and the URL is what the UI and the
    /// CLI show.
    pub async fn set_task_pull_request(&self, task_id: &str, url: &str) -> Result<()> {
        let n = sqlx::query("UPDATE tasks SET pr_url = ?, updated_at = ? WHERE id = ?")
            .bind(url)
            .bind(now())
            .bind(task_id)
            .execute(self.w())
            .await?
            .rows_affected();
        self.publish_task_update(task_id, n).await
    }

    /// Forget the request a task was opened as: a task retried after its
    /// request was closed unmerged would otherwise show the user a request
    /// nobody will merge.
    pub async fn clear_task_pull_request(&self, task_id: &str) -> Result<()> {
        let n = sqlx::query(
            "UPDATE tasks SET pr_url = NULL, updated_at = ?
             WHERE id = ? AND pr_url IS NOT NULL",
        )
        .bind(now())
        .bind(task_id)
        .execute(self.w())
        .await?
        .rows_affected();
        self.publish_task_update(task_id, n).await
    }

    /// Bring a task's stall into line with what its agents' own flags say.
    ///
    /// A stalled task *is* a task whose agent stopped working: one condition,
    /// decided by the session's attention. The task's column is this
    /// projection of it, written by every write that can change what a
    /// session's attention says and by nothing else, so the two cannot drift
    /// apart. An orchestrator's session has no task to project onto and
    /// carries its stall on its own row alone.
    pub(crate) async fn sync_task_stall(&self, session_id: &str) -> Result<()> {
        let task_id: Option<String> =
            sqlx::query_scalar("SELECT task_id FROM agent_sessions WHERE id = ?")
                .bind(session_id)
                .fetch_optional(self.r())
                .await?
                .flatten();
        let Some(task_id) = task_id else {
            return Ok(());
        };
        let stalled: bool = sqlx::query_scalar(
            "SELECT EXISTS (
                 SELECT 1 FROM agent_sessions WHERE task_id = ? AND attention_reason = ?
             )",
        )
        .bind(&task_id)
        .bind(AttentionReason::Stalled.as_str())
        .fetch_one(self.r())
        .await?;
        // Only a change is written, so that a task nobody's stall moved is
        // neither restamped nor announced to the watchers of its row.
        let n = sqlx::query(
            "UPDATE tasks SET stalled = ?, updated_at = ? WHERE id = ? AND stalled <> ?",
        )
        .bind(stalled as i64)
        .bind(now())
        .bind(&task_id)
        .bind(stalled as i64)
        .execute(self.w())
        .await?
        .rows_affected();
        self.publish_task_update(&task_id, n).await
    }

    /// Announce a non-transitional task write, unless it matched no row.
    pub(crate) async fn publish_task_update(
        &self,
        task_id: &str,
        rows_affected: u64,
    ) -> Result<()> {
        if rows_affected > 0 {
            let task = self.get_task(task_id).await?;
            self.publish(Change::TaskUpdated {
                task,
                transition: None,
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    const ID: &str = "01m0sktv47w6b8ze6xf4r9jr7c";

    #[test]
    fn branch_is_the_title_slugged_and_the_id_tail() {
        assert_eq!(
            branch_name("Fix the merging briefing: real fetch/rebase", ID),
            // 45 characters of slug is over the budget, and cutting at 40
            // would land inside `rebase`, so the whole word goes.
            "fix-the-merging-briefing-real-fetch-r9jr7c"
        );
        assert_eq!(
            branch_name("Add a health check", ID),
            "add-a-health-check-r9jr7c"
        );
    }

    #[test]
    fn branch_collapses_everything_that_is_not_a_letter_or_a_digit() {
        assert_eq!(
            branch_name(r#"Don't break "feat/x"... v1.2"#, ID),
            "don-t-break-feat-x-v1-2-r9jr7c"
        );
        assert_eq!(branch_name("  padded  ", ID), "padded-r9jr7c");
        assert_eq!(
            branch_name("-leading and trailing-", ID),
            "leading-and-trailing-r9jr7c"
        );
        assert_eq!(branch_name("Grüße, cafétería", ID), "gr-e-caf-ter-a-r9jr7c");
    }

    #[test]
    fn branch_falls_back_to_the_id_when_the_title_slugs_to_nothing() {
        for title in ["", "   ", "!!!", "修复登录", "—"] {
            assert_eq!(branch_name(title, ID), "task-r9jr7c", "title {title:?}");
        }
    }

    #[test]
    fn branch_clips_a_long_title_on_a_word_boundary() {
        // Exactly the budget: nothing to clip.
        let forty = "aaaa-bbbb-cccc-dddd-eeee-ffff-gggg-hhhhh";
        assert_eq!(forty.len(), SLUG_MAX);
        assert_eq!(slug(forty), forty);
        // Over the budget, but the character at it is a separator: the words
        // inside the budget are whole already, so none of them goes.
        assert_eq!(slug(&format!("{forty}-iiii")), forty);
        // A word straddling the budget goes entirely.
        assert_eq!(
            slug("aaaa bbbb cccc dddd eeee ffff gggg hhhh iiii"),
            "aaaa-bbbb-cccc-dddd-eeee-ffff-gggg-hhhh"
        );
        // A single word with no boundary to back off to is cut where it falls.
        let long = "x".repeat(60);
        assert_eq!(slug(&long), "x".repeat(40));
        assert_eq!(branch_name(&long, ID), format!("{}-r9jr7c", "x".repeat(40)));
    }

    /// Whatever the title, git must take the name: the store hands it straight
    /// to `git worktree add -b`, and a rejected ref would fail the task.
    #[test]
    fn every_branch_name_is_a_valid_git_ref() {
        let titles = [
            "Fix the merging briefing: real fetch/rebase",
            "",
            "   ",
            "!!!",
            "修复登录",
            "-leading dash",
            "trailing dash-",
            "...dots... and .lock",
            "refs/heads/main",
            "a//b",
            "feature@{upstream}",
            "back\\slash and ~tilde^ and :colon",
            "question? star* bracket[",
            "line\nbreak\tand\ttabs",
            "@",
            "HEAD",
            &"x".repeat(200),
        ];
        for title in titles {
            let branch = branch_name(title, ID);
            let checked = Command::new("git")
                .args(["check-ref-format", "--branch", &branch])
                .output()
                .expect("git must be on PATH to check ref formats");
            assert!(
                checked.status.success(),
                "git rejected {branch:?} from title {title:?}"
            );
        }
    }

    /// The columns nobody staffs are named in column order, and a task with
    /// an agent on every column has none to name.
    #[test]
    fn unstaffed_columns_are_named_in_column_order() {
        let step = |ordinal: i64, id: &str| GoalStep {
            goal_id: "01goal".into(),
            ordinal,
            id: id.into(),
            title: id.into(),
            description: String::new(),
            skills: "[]".into(),
            ranks: "[]".into(),
            session: None,
            gates: "[]".into(),
            subflow: None,
            members: Vec::new(),
        };
        let steps = [step(0, "develop"), step(1, "review"), step(2, "pr")];
        assert_eq!(
            unstaffed_columns(&steps, &["review".to_string()]),
            ["develop", "pr"]
        );
        assert!(
            unstaffed_columns(
                &steps,
                &[
                    "pr".to_string(),
                    "develop".to_string(),
                    "review".to_string()
                ]
            )
            .is_empty()
        );
        // A column with `session:` takes no agent, so it is never unstaffed,
        // and the column it names works it (workflows).
        let mut shared = steps.clone();
        shared[1].session = Some("develop".into());
        assert_eq!(unstaffed_columns(&shared, &["pr".to_string()]), ["develop"]);
        assert!(unstaffed_columns(&shared, &["develop".to_string(), "pr".to_string()]).is_empty());
        assert_eq!(agent_column(&shared, "review"), "develop");
        assert_eq!(agent_column(&shared, "pr"), "pr");
        assert_eq!(agent_column(&shared, ""), "");
    }
}
