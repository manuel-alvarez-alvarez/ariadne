//! Worker-owned execution context, independent of local goals.
use crate::{Change, Goal, GoalStep, NewTaskAgent, Result, Store, StoreError, Task, now};
use ariadne_core::{Actor, GoalStatus, Landing, TaskStatus, id::new_id};
use sqlx::{Sqlite, Transaction};

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct RemoteTaskContext {
    pub task_id: String,
    pub source_daemon_id: String,
    pub source_goal_id: String,
    pub source_title: String,
    pub source_description: String,
    pub workflow: String,
    pub request: String,
    pub revision: i64,
    pub authorized_revision: Option<i64>,
    /// The move that made this copy, empty where no move made it (hosts).
    #[sqlx(default)]
    pub move_id: String,
    /// The move whose revoke cancelled this copy.
    #[sqlx(default)]
    pub revoked_by: Option<String>,
    /// The parent of a subtask on its source, as JSON (hosts, "Content of a
    /// worker draft").
    #[sqlx(default)]
    pub parent: Option<String>,
}

/// The parent that a worker draft names: a task of the source, which the
/// worker has no record of.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RemoteParent {
    pub id: String,
    pub title: String,
    /// The fan-out step of the parent that the subtask belongs to.
    pub step: String,
}

impl RemoteTaskContext {
    /// The parent of the task on its source, where it is a subtask.
    pub fn parent(&self) -> Option<RemoteParent> {
        serde_json::from_str(self.parent.as_deref()?).ok()
    }
}

/// A task without a goal, as the user creates it.
#[derive(Debug, Clone)]
pub struct NewStandaloneTask {
    pub repo_id: String,
    /// Blank to take a title from the description.
    pub title: String,
    pub description: String,
    /// The workflow it runs. None = the task that an earlier release made with
    /// no workflow, whose one agent works all of it. No route makes one
    /// (workflows, "Task with no workflow").
    pub workflow: Option<String>,
    pub agents: Vec<NewTaskAgent>,
    /// The base branch the create names. None = the one of the repository.
    pub base_branch: Option<String>,
    /// The issue that the task came from.
    pub issue_url: Option<String>,
}

pub struct NewRemoteTask {
    pub id: String,
    pub repo_id: String,
    pub base_branch: Option<String>,
    pub landing: Landing,
    pub title: String,
    pub title_source: Option<String>,
    pub title_session_id: Option<String>,
    pub description: String,
    pub issue_url: Option<String>,
    pub source_daemon_id: String,
    pub source_goal_id: String,
    pub source_title: String,
    pub source_description: String,
    pub workflow: String,
    pub request: String,
    pub steps: Vec<GoalStep>,
    pub agents: Vec<NewTaskAgent>,
    /// Where the source moved the task here (hosts).
    pub moved: Option<RemoteMove>,
    /// The parent on the source, for a subtask.
    pub parent: Option<RemoteParent>,
}

/// The move that brings a task to this worker (hosts).
pub struct RemoteMove {
    /// The move, unique for each one.
    pub id: String,
    /// The column the task starts on.
    pub step: Option<String>,
    /// The branch the task works on.
    pub branch: String,
}

/// What a revoke did to a worker copy (hosts).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevokeOutcome {
    Revoked,
    Ended,
    Finished,
    Newer,
    Missing,
    Running,
    Changed,
}

fn parent_json(parent: &Option<RemoteParent>) -> Option<String> {
    parent
        .as_ref()
        .map(|parent| serde_json::to_string(parent).expect("a parent serializes"))
}

const TASK_STEPS: &str = "SELECT fan_out, parallel, COALESCE(?, '') AS goal_id, ordinal, id, title, description, skills, ranks, session, gates FROM remote_task_steps WHERE task_id = ? UNION ALL SELECT '' AS fan_out, '' AS parallel, goal_id, ordinal, id, title, description, skills, ranks, session, gates FROM goal_steps WHERE goal_id = ? AND NOT EXISTS (SELECT 1 FROM remote_task_steps WHERE task_id = ?) ORDER BY fan_out, ordinal";

/// A saved step with the fan-out step that holds it: the ids from the list of
/// the task down to that step, with `/` between them. Empty for a step of the
/// list of the task. A member of a parallel step names that step, and each
/// other step names none.
#[derive(sqlx::FromRow)]
pub(crate) struct SavedStepRow {
    pub(crate) fan_out: String,
    pub(crate) parallel: String,
    #[sqlx(flatten)]
    pub(crate) step: GoalStep,
}

/// The steps of one task from its `rows`, each fan-out step with its subflow
/// and each parallel step with its members.
pub(crate) fn step_tree(rows: Vec<SavedStepRow>) -> Vec<GoalStep> {
    type Held = std::collections::HashMap<(String, String), Vec<GoalStep>>;
    fn list(held: &mut Held, path: &str) -> Option<Vec<GoalStep>> {
        let mut steps = held.remove(&(path.to_string(), String::new()))?;
        steps.sort_by_key(|step| step.ordinal);
        for step in &mut steps {
            if let Some(mut members) = held.remove(&(path.to_string(), step.id.clone())) {
                members.sort_by_key(|member| member.ordinal);
                step.members = members;
            }
            let inner = match path {
                "" => step.id.clone(),
                _ => format!("{path}/{}", step.id),
            };
            step.subflow = list(held, &inner);
        }
        Some(steps)
    }
    let mut held = Held::default();
    for row in rows {
        held.entry((row.fan_out, row.parallel))
            .or_default()
            .push(row.step);
    }
    list(&mut held, "").unwrap_or_default()
}

impl Store {
    /// The workflow saved on a goal-less task.
    pub async fn task_workflow(&self, id: &str) -> Result<Option<String>> {
        Ok(
            sqlx::query_scalar("SELECT workflow FROM task_workflows WHERE task_id = ?")
                .bind(id)
                .fetch_optional(self.r())
                .await?,
        )
    }

    /// Whether a task has no workflow and so no column: local work that was
    /// created without one.
    pub async fn task_has_no_workflow(&self, task: &Task) -> Result<bool> {
        Ok(task.goal_id.is_none() && self.task_workflow(&task.id).await?.is_none())
    }

    /// Create local work and freeze its columns and staffing in one transaction.
    pub async fn create_standalone_task(&self, new: NewStandaloneTask) -> Result<Task> {
        self.create_standalone_task_on(new, false).await
    }

    /// Create a task as [`Store::create_standalone_task`] does, whose host
    /// the daemon chooses (hosts).
    pub async fn create_unplaced_standalone_task(&self, new: NewStandaloneTask) -> Result<Task> {
        self.create_standalone_task_on(new, true).await
    }

    async fn create_standalone_task_on(
        &self,
        new: NewStandaloneTask,
        unplaced: bool,
    ) -> Result<Task> {
        let NewStandaloneTask {
            repo_id,
            title,
            description,
            workflow,
            mut agents,
            base_branch,
            issue_url,
        } = new;
        let workflow = workflow.as_deref();
        let landing = self.get_repository(&repo_id).await?.landing();
        let (title, title_source) = crate::creation_title(&title, &description)?;
        let mut tx = self.w().begin().await?;
        let steps = Self::standalone_steps_in_tx(&mut tx, workflow, landing, &mut agents).await?;
        let id = new_id();
        let ts = now();
        sqlx::query("INSERT INTO tasks (id, goal_id, repo_id, title, description, status, branch, created_at, updated_at, title_source, base_branch, landing, issue_url) VALUES (?, NULL, ?, ?, ?, 'ready', ?, ?, ?, ?, ?, ?, ?)")
            .bind(&id).bind(&repo_id).bind(title).bind(&description)
            .bind(crate::tasks::branch_name(title, &id)).bind(&ts).bind(&ts).bind(title_source).bind(&base_branch).bind(landing.as_str()).bind(&issue_url).execute(&mut *tx).await?;
        if unplaced {
            Self::mark_unplaced_in_tx(&mut tx, &id).await?;
        }
        if let Some(workflow) = workflow {
            sqlx::query("INSERT INTO task_workflows (task_id, workflow) VALUES (?, ?)")
                .bind(&id)
                .bind(workflow)
                .execute(&mut *tx)
                .await?;
        }
        Self::save_steps_in_tx(&mut tx, &id, &steps).await?;
        Self::staff_agents_in_tx(&mut tx, &id, &agents).await?;
        tx.commit().await?;
        let task = self.get_task(&id).await?;
        self.publish(Change::TaskCreated(task.clone()));
        Ok(task)
    }

    /// Write `steps` as the saved steps of task `id`, each fan-out step with
    /// its subflow and each parallel step with its members (workflows, "Saved
    /// steps of a task").
    pub(crate) async fn save_steps_in_tx(
        tx: &mut Transaction<'_, Sqlite>,
        id: &str,
        steps: &[GoalStep],
    ) -> Result<()> {
        let mut lists = vec![(String::new(), String::new(), steps)];
        while let Some((fan_out, parallel, steps)) = lists.pop() {
            for (ordinal, step) in steps.iter().enumerate() {
                sqlx::query("INSERT INTO remote_task_steps (task_id, fan_out, parallel, ordinal, id, title, description, skills, ranks, session, gates) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)")
                    .bind(id).bind(&fan_out).bind(&parallel).bind(ordinal as i64).bind(&step.id).bind(&step.title)
                    .bind(&step.description).bind(&step.skills).bind(&step.ranks)
                    .bind(&step.session).bind(&step.gates).execute(&mut **tx).await?;
                if step.is_parallel() {
                    lists.push((fan_out.clone(), step.id.clone(), &step.members));
                }
                if let Some(subflow) = &step.subflow {
                    let inner = match fan_out.as_str() {
                        "" => step.id.clone(),
                        _ => format!("{fan_out}/{}", step.id),
                    };
                    lists.push((inner, String::new(), subflow));
                }
            }
        }
        Ok(())
    }

    /// Refuse what [`Store::create_standalone_task`] refuses of a workflow
    /// and its staffing, and write nothing: a create asks this before it makes
    /// a base branch and pushes it.
    pub async fn check_standalone_staffing(
        &self,
        workflow: Option<&str>,
        landing: Landing,
        agents: &[NewTaskAgent],
    ) -> Result<()> {
        let mut agents = agents.to_vec();
        let mut tx = self.w().begin().await?;
        let steps = Self::standalone_steps_in_tx(&mut tx, workflow, landing, &mut agents).await?;
        for agent in &agents {
            let fans_out = crate::works_fan_out(&steps, &agent.step);
            for skill in &agent.skills {
                let own = fans_out && crate::SkillSeat::of(skill) == crate::SkillSeat::Orchestrator;
                Self::check_agent_skill_in_tx(&mut tx, skill, own).await?;
            }
        }
        Ok(())
    }

    /// Resolve and validate the same workflow snapshot for local and far goal-less admission.
    pub async fn standalone_task_steps(
        &self,
        workflow: Option<&str>,
        landing: Landing,
        agents: &mut [NewTaskAgent],
    ) -> Result<Vec<GoalStep>> {
        let mut tx = self.w().begin().await?;
        Self::standalone_steps_in_tx(&mut tx, workflow, landing, agents).await
    }

    async fn standalone_steps_in_tx(
        tx: &mut Transaction<'_, Sqlite>,
        workflow: Option<&str>,
        landing: Landing,
        agents: &mut [NewTaskAgent],
    ) -> Result<Vec<GoalStep>> {
        if let Some(workflow) = workflow
            && crate::defaults::is_pr_operation_workflow(workflow)
        {
            return Err(StoreError::Invalid(format!(
                "workflow {workflow} runs a pull request operation; a goal cannot use it"
            )));
        }
        if workflow == Some(crate::defaults::GOAL_TASK_WORKFLOW) {
            return Err(StoreError::Invalid(
                "workflow plan-build is reserved for the tasks that came from goals; \
                 name another workflow"
                    .into(),
            ));
        }
        let steps: Vec<GoalStep> = match workflow {
            None => Vec::new(),
            Some(workflow) => {
                let saved: crate::Workflow =
                    sqlx::query_as("SELECT * FROM workflows WHERE name = ?")
                        .bind(workflow)
                        .fetch_optional(&mut **tx)
                        .await?
                        .ok_or_else(|| crate::not_found("workflow", workflow))?;
                saved.task_steps(&Self::workflow_catalog_in_tx(tx).await?)?
            }
        };
        Self::check_step_staffing(&steps, landing, agents, Some("active"))?;
        // An agent loads a skill once: the table refuses a second row.
        for agent in agents.iter() {
            let mut named = std::collections::HashSet::new();
            if let Some(skill) = agent.skills.iter().find(|skill| !named.insert(*skill)) {
                return Err(StoreError::Invalid(format!(
                    "an agent names the skill {skill} twice"
                )));
            }
        }
        Ok(steps)
    }

    /// The persistent identity of this database, independent of connection aliases.
    pub async fn daemon_id(&self) -> Result<String> {
        if let Some(id) = sqlx::query_scalar("SELECT id FROM daemon_identity WHERE singleton = 1")
            .fetch_optional(self.r())
            .await?
        {
            return Ok(id);
        }
        sqlx::query("INSERT OR IGNORE INTO daemon_identity (singleton, id) VALUES (1, ?)")
            .bind(new_id())
            .execute(self.w())
            .await?;
        Ok(
            sqlx::query_scalar("SELECT id FROM daemon_identity WHERE singleton = 1")
                .fetch_one(self.r())
                .await?,
        )
    }

    pub async fn remote_task_context(&self, id: &str) -> Result<Option<RemoteTaskContext>> {
        Ok(
            sqlx::query_as("SELECT * FROM remote_task_contexts WHERE task_id = ?")
                .bind(id)
                .fetch_optional(self.r())
                .await?,
        )
    }

    /// The parent on its source of each remote subtask of this worker, by the
    /// id of the subtask.
    pub async fn remote_parents(&self) -> Result<std::collections::HashMap<String, String>> {
        let rows: Vec<(String, String)> = sqlx::query_as(
            "SELECT task_id, json_extract(parent, '$.id') FROM remote_task_contexts
              WHERE parent IS NOT NULL",
        )
        .fetch_all(self.r())
        .await?;
        Ok(rows.into_iter().collect())
    }

    /// Whether `task` has a parent, here or on the source that sent it.
    pub async fn is_subtask(&self, task: &Task) -> Result<bool> {
        Ok(task.is_subtask()
            || self
                .remote_task_context(&task.id)
                .await?
                .is_some_and(|context| context.parent.is_some()))
    }

    /// Local context or a task's saved source context. This never creates a goal.
    pub async fn task_goal(&self, task: &Task) -> Result<Goal> {
        let ctx = match self.remote_task_context(&task.id).await? {
            Some(ctx) => ctx,
            None if task.goal_id.is_some() => {
                return self
                    .get_goal(task.goal_id.as_deref().expect("goal exists"))
                    .await;
            }
            None => RemoteTaskContext {
                task_id: task.id.clone(),
                source_daemon_id: String::new(),
                source_goal_id: task.id.clone(),
                source_title: task.title.clone(),
                source_description: task.description.clone(),
                workflow: self.task_workflow(&task.id).await?.unwrap_or_default(),
                request: String::new(),
                revision: 1,
                authorized_revision: Some(1),
                move_id: String::new(),
                revoked_by: None,
                parent: None,
            },
        };
        Ok(Goal {
            repository_id: task.repo_id.clone(),
            base_branch: task.base_branch.clone(),
            id: if ctx.source_goal_id.is_empty() {
                task.id.clone()
            } else {
                ctx.source_goal_id.clone()
            },
            title: if task.goal_id.is_none() {
                task.title.clone()
            } else {
                ctx.source_title
            },
            title_source: None,
            description: ctx.source_description,
            workflow: ctx.workflow,
            status: if ctx.authorized_revision.is_some() {
                GoalStatus::Active
            } else {
                GoalStatus::Planning
            }
            .as_str()
            .into(),
            orchestrated: false,
            origin_goal_id: task.goal_id.as_ref().map(|_| ctx.source_goal_id),
            model: String::new(),
            effort: None,
            issue_url: None,
            created_at: task.created_at.clone(),
            updated_at: task.updated_at.clone(),
            orchestrator_answered_failed_task_ids: None,
            orchestrator_given_up_at: None,
            orchestrator_given_up_wedged: false,
        })
    }

    pub async fn session_goal(&self, session: &crate::AgentSession) -> Result<Goal> {
        if let Some(id) = &session.task_id {
            return self.task_goal(&self.get_task(id).await?).await;
        }
        self.get_goal(session.goal_id.as_deref().unwrap_or_default())
            .await
    }

    /// The steps that `task` walks, in order: its own saved steps, or the
    /// columns of its goal. A fan-out step holds its subflow, which the task
    /// itself does not walk.
    pub async fn task_steps(&self, task: &Task) -> Result<Vec<GoalStep>> {
        let rows = sqlx::query_as(TASK_STEPS)
            .bind(&task.goal_id)
            .bind(&task.id)
            .bind(&task.goal_id)
            .bind(&task.id)
            .fetch_all(self.r())
            .await?;
        Ok(step_tree(rows))
    }

    pub(crate) async fn task_steps_in_tx(
        tx: &mut Transaction<'_, Sqlite>,
        task: &Task,
    ) -> Result<Vec<GoalStep>> {
        let rows = sqlx::query_as(TASK_STEPS)
            .bind(&task.goal_id)
            .bind(&task.id)
            .bind(&task.goal_id)
            .bind(&task.id)
            .fetch_all(&mut **tx)
            .await?;
        Ok(step_tree(rows))
    }

    /// Repeat creation without replacing an edited draft or a running task.
    pub async fn create_remote_task(&self, mut new: NewRemoteTask) -> Result<(Task, bool)> {
        self.get_repository(&new.repo_id).await?;
        let mut tx = self.w().begin().await?;
        // A copy that the source revoked before its create arrived is never
        // made (hosts).
        let generation = new
            .moved
            .as_ref()
            .map(|m| m.id.as_str())
            .unwrap_or_default();
        if sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM remote_task_revocations WHERE task_id = ? AND move_id = ?)",
        )
        .bind(&new.id)
        .bind(generation)
        .fetch_one(&mut *tx)
        .await?
        {
            return Err(StoreError::Conflict(
                "the source revoked this copy of the task; it is not made".into(),
            ));
        }
        let prior: Option<RemoteTaskContext> =
            sqlx::query_as("SELECT * FROM remote_task_contexts WHERE task_id = ?")
                .bind(&new.id)
                .fetch_optional(&mut *tx)
                .await?;
        if let Some(prior) = prior {
            // A repeated delivery answers the copy. A move answers the copy it
            // made, and replaces a copy of the same source that another move
            // or the create made.
            let same = match &new.moved {
                Some(moved) => prior.move_id == moved.id,
                None => prior.request == new.request,
            };
            if same {
                drop(tx);
                return Ok((self.get_task(&new.id).await?, false));
            }
            if new.moved.is_some() && prior.source_daemon_id == new.source_daemon_id {
                return self.replace_remote_task_in_tx(tx, prior, new).await;
            }
            return Err(StoreError::Conflict(
                "the task ID already has another creation request; edit the task instead".into(),
            ));
        }
        if sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM tasks WHERE id = ?)")
            .bind(&new.id)
            .fetch_one(&mut *tx)
            .await?
        {
            return Err(StoreError::Conflict("the task ID already exists".into()));
        }
        Self::check_step_staffing(&new.steps, new.landing, &mut new.agents, None)?;
        let ts = now();
        let move_id = new.moved.as_ref().map(|m| m.id.clone()).unwrap_or_default();
        let branch = match &new.moved {
            Some(moved) => moved.branch.clone(),
            None => crate::tasks::branch_name(&new.title, &new.id),
        };
        sqlx::query("INSERT INTO remote_task_contexts (task_id, source_daemon_id, source_goal_id, source_title, source_description, workflow, request, move_id, parent) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)")
            .bind(&new.id).bind(&new.source_daemon_id).bind(&new.source_goal_id).bind(&new.source_title)
            .bind(&new.source_description).bind(&new.workflow).bind(&new.request).bind(&move_id)
            .bind(parent_json(&new.parent))
            .execute(&mut *tx).await?;
        sqlx::query("INSERT INTO tasks (id, goal_id, repo_id, title, description, branch, created_at, updated_at, title_source, title_session_id, base_branch, landing, issue_url) VALUES (?, NULLIF(?, ''), ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)")
            .bind(&new.id).bind(&new.source_goal_id).bind(&new.repo_id).bind(&new.title).bind(&new.description)
            .bind(&branch).bind(&ts).bind(&ts).bind(&new.title_source).bind(&new.title_session_id).bind(&new.base_branch).bind(new.landing.as_str()).bind(&new.issue_url).execute(&mut *tx).await?;
        if new.source_goal_id.is_empty() && !new.workflow.is_empty() {
            sqlx::query("INSERT INTO task_workflows (task_id, workflow) VALUES (?, ?)")
                .bind(&new.id)
                .bind(&new.workflow)
                .execute(&mut *tx)
                .await?;
        }
        Self::save_steps_in_tx(&mut tx, &new.id, &new.steps).await?;
        Self::staff_agents_in_tx(&mut tx, &new.id, &new.agents).await?;
        if let Some(moved) = &new.moved {
            Self::record_move_in_tx(&mut tx, &new.id, moved.step.as_deref()).await?;
        }
        tx.commit().await?;
        let task = self.get_task(&new.id).await?;
        self.publish(Change::TaskCreated(task.clone()));
        Ok((task, true))
    }

    /// A task that moves back to this worker (hosts) replaces the copy the
    /// worker holds of it: one that is cancelled, or one that never got
    /// authorization. The copy keeps its transitions, and is a new draft on
    /// new agent rows: no session of the old copy resumes, and no launch it
    /// spent counts.
    async fn replace_remote_task_in_tx(
        &self,
        mut tx: Transaction<'_, Sqlite>,
        prior: RemoteTaskContext,
        mut new: NewRemoteTask,
    ) -> Result<(Task, bool)> {
        let task: Task = Self::fetch_by_in_tx(&mut tx, "task", "tasks", &new.id).await?;
        let replaceable = task.status() == TaskStatus::Cancelled
            || task.status() == TaskStatus::Pending && prior.authorized_revision.is_none();
        if !replaceable {
            return Err(StoreError::Conflict(format!(
                "this worker holds a {} copy of the task; the source cancels it first",
                task.status
            )));
        }
        Self::check_step_staffing(&new.steps, new.landing, &mut new.agents, None)?;
        let ts = now();
        let moved = new.moved.take().expect("a replacement is a move");
        sqlx::query("UPDATE remote_task_contexts SET source_goal_id=?, source_title=?, source_description=?, workflow=?, request=?, revision=revision+1, authorized_revision=NULL, move_id=?, parent=? WHERE task_id=?")
            .bind(&new.source_goal_id).bind(&new.source_title).bind(&new.source_description)
            .bind(&new.workflow).bind(&new.request).bind(&moved.id).bind(parent_json(&new.parent)).bind(&new.id).execute(&mut *tx).await?;
        sqlx::query("UPDATE tasks SET title=?, description=?, branch=?, status='pending', step=NULL, wait=NULL, stalled=0, merge_commit=NULL, pr_url=NULL, updated_at=?, title_source=?, title_session_id=?, base_branch=?, landing=?, issue_url=? WHERE id=?")
            .bind(&new.title).bind(&new.description).bind(&moved.branch).bind(&ts).bind(&new.title_source).bind(&new.title_session_id).bind(&new.base_branch).bind(new.landing.as_str()).bind(&new.issue_url).bind(&new.id)
            .execute(&mut *tx).await?;
        for table in [
            "remote_task_steps",
            "task_members",
            "task_workflows",
            "task_auto_retries",
        ] {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "DELETE FROM {table} WHERE task_id = ?"
            )))
            .bind(&new.id)
            .execute(&mut *tx)
            .await?;
        }
        if new.source_goal_id.is_empty() && !new.workflow.is_empty() {
            sqlx::query("INSERT INTO task_workflows (task_id, workflow) VALUES (?, ?)")
                .bind(&new.id)
                .bind(&new.workflow)
                .execute(&mut *tx)
                .await?;
        }
        Self::save_steps_in_tx(&mut tx, &new.id, &new.steps).await?;
        sqlx::query("DELETE FROM task_agents WHERE task_id = ?")
            .bind(&new.id)
            .execute(&mut *tx)
            .await?;
        Self::staff_agents_in_tx(&mut tx, &new.id, &new.agents).await?;
        Self::record_move_in_tx(&mut tx, &new.id, moved.step.as_deref()).await?;
        let transition = crate::TaskTransition {
            from_step: task.step.clone(),
            to_step: None,
            id: new_id(),
            task_id: new.id.clone(),
            from_status: task.status.clone(),
            to_status: TaskStatus::Pending.as_str().into(),
            actor: Actor::Daemon.as_str().into(),
            reason: Some("the source moved the task back to this host".into()),
            created_at: ts,
        };
        sqlx::query("INSERT INTO task_transitions (id, task_id, from_status, to_status, actor, reason, created_at, from_step, to_step) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)")
            .bind(&transition.id).bind(&transition.task_id).bind(&transition.from_status)
            .bind(&transition.to_status).bind(&transition.actor).bind(&transition.reason)
            .bind(&transition.created_at).bind(&transition.from_step).bind(&transition.to_step)
            .execute(&mut *tx).await?;
        tx.commit().await?;
        let task = self.get_task(&new.id).await?;
        self.publish(Change::TaskUpdated {
            task: task.clone(),
            transition: Some(transition),
        });
        Ok((task, true))
    }

    /// Revoke the copy of task `id` that move `move_id` made, for the move
    /// `by` (hosts): the source owns it no more. In one write the copy is
    /// cancelled, so it never starts after this. The same revoke again
    /// answers `Revoked`. A copy of another move is left as it is, and so,
    /// unless `force`, is a copy that started, has a running agent, or
    /// changed since `updated_at`. Except for such a live copy, the copy of
    /// `move_id` is recorded as revoked, also where it is not here, so a
    /// create of it that arrives late makes no copy.
    pub async fn revoke_remote_task(
        &self,
        id: &str,
        move_id: &str,
        by: &str,
        updated_at: Option<&str>,
        force: bool,
    ) -> Result<RevokeOutcome> {
        let mut tx = self.w().begin().await?;
        let ctx: Option<RemoteTaskContext> =
            sqlx::query_as("SELECT * FROM remote_task_contexts WHERE task_id = ?")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
        let outcome = match &ctx {
            None => Some(RevokeOutcome::Missing),
            Some(ctx) if ctx.move_id != move_id => Some(RevokeOutcome::Newer),
            Some(_) => None,
        };
        if let Some(outcome) = outcome {
            Self::record_revocation_in_tx(&mut tx, id, move_id).await?;
            tx.commit().await?;
            return Ok(outcome);
        }
        let ctx = ctx.expect("the copy is here");
        let task: Task = Self::fetch_by_in_tx(&mut tx, "task", "tasks", id).await?;
        let ended = match task.status() {
            TaskStatus::Cancelled if !by.is_empty() && ctx.revoked_by.as_deref() == Some(by) => {
                Some(RevokeOutcome::Revoked)
            }
            TaskStatus::Cancelled => Some(RevokeOutcome::Ended),
            TaskStatus::Finished => Some(RevokeOutcome::Finished),
            _ => None,
        };
        if let Some(outcome) = ended {
            Self::record_revocation_in_tx(&mut tx, id, move_id).await?;
            tx.commit().await?;
            return Ok(outcome);
        }
        if !force {
            let live: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM agent_sessions WHERE task_id = ? AND status IN ('starting', 'running', 'idle'))",
            )
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
            if live || task.status() == TaskStatus::InProgress {
                return Ok(RevokeOutcome::Running);
            }
            if updated_at.is_some_and(|at| at != task.updated_at) {
                return Ok(RevokeOutcome::Changed);
            }
        }
        let transition = Self::transition_in_tx(
            &mut tx,
            &task,
            TaskStatus::Cancelled,
            Actor::User,
            Some("the source moved the task to another host"),
            None,
        )
        .await?;
        sqlx::query("UPDATE remote_task_contexts SET revoked_by = ? WHERE task_id = ?")
            .bind((!by.is_empty()).then_some(by))
            .bind(id)
            .execute(&mut *tx)
            .await?;
        let ended = Self::cancel_subtasks_in_tx(
            &mut tx,
            id,
            Actor::User,
            Some("the source moved the task to another host"),
        )
        .await?;
        Self::record_revocation_in_tx(&mut tx, id, move_id).await?;
        tx.commit().await?;
        self.publish(Change::TaskUpdated {
            task: self.get_task(id).await?,
            transition: Some(transition),
        });
        self.publish_ended_subtasks(ended).await?;
        Ok(RevokeOutcome::Revoked)
    }

    /// Record that the source revoked the copy of task `id` that move
    /// `move_id` made: a create of that copy makes no copy after this.
    async fn record_revocation_in_tx(
        tx: &mut Transaction<'_, Sqlite>,
        id: &str,
        move_id: &str,
    ) -> Result<()> {
        sqlx::query(
            "INSERT OR IGNORE INTO remote_task_revocations (task_id, move_id) VALUES (?, ?)",
        )
        .bind(id)
        .bind(move_id)
        .execute(&mut **tx)
        .await?;
        Ok(())
    }

    /// Authorize revision `revision` of the copy of task `id`. Where the
    /// source names `move_id`, only the copy that move made gets it (hosts).
    pub async fn authorize_remote_task(
        &self,
        id: &str,
        revision: i64,
        move_id: Option<&str>,
    ) -> Result<Task> {
        let mut tx = self.w().begin().await?;
        let task: Task = Self::fetch_by_in_tx(&mut tx, "task", "tasks", id).await?;
        let ctx: RemoteTaskContext =
            sqlx::query_as("SELECT * FROM remote_task_contexts WHERE task_id = ?")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or_else(|| crate::not_found("remote task", id))?;
        if task.status() == TaskStatus::Cancelled {
            return Err(StoreError::Conflict(
                "a cancelled task cannot receive authorization".into(),
            ));
        }
        if move_id.is_some_and(|move_id| move_id != ctx.move_id) {
            return Err(StoreError::Conflict(
                "the authorization names another copy of the task".into(),
            ));
        }
        if ctx.authorized_revision == Some(revision) {
            drop(tx);
            return Ok(task);
        }
        if ctx.authorized_revision.is_some()
            || ctx.revision != revision
            || task.status() != TaskStatus::Pending
        {
            return Err(StoreError::Conflict(
                "authorization does not match the current draft revision".into(),
            ));
        }
        let steps = Self::task_steps_in_tx(&mut tx, &task).await?;
        let staffed: Vec<String> =
            sqlx::query_scalar("SELECT step FROM task_agents WHERE task_id = ?")
                .bind(id)
                .fetch_all(&mut *tx)
                .await?;
        if !crate::unstaffed_columns(&steps, &staffed).is_empty() {
            return Err(StoreError::Invalid(
                "staff every workflow column before authorization".into(),
            ));
        }
        sqlx::query(
            "UPDATE remote_task_contexts SET authorized_revision = revision WHERE task_id = ?",
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
        let transition = Self::transition_in_tx(
            &mut tx,
            &task,
            TaskStatus::Ready,
            Actor::Daemon,
            Some("source authorized execution"),
            None,
        )
        .await?;
        tx.commit().await?;
        let task = self.get_task(id).await?;
        self.publish(Change::TaskUpdated {
            task: task.clone(),
            transition: Some(transition),
        });
        Ok(task)
    }
}

impl Store {
    /// Fail exactly one source-observed draft revision. Replays never change a later attempt.
    pub async fn fail_remote_dependency(
        &self,
        id: &str,
        revision: i64,
        operation: &str,
        reason: &str,
    ) -> Result<Task> {
        if revision < 1
            || operation.trim().is_empty()
            || operation.len() > 128
            || reason.trim().is_empty()
        {
            return Err(StoreError::Invalid(
                "provide revision, operation_id, and dependency reason".into(),
            ));
        }
        let mut tx = self.w().begin().await?;
        let task: Task = Self::fetch_by_in_tx(&mut tx, "task", "tasks", id).await?;
        let ctx: RemoteTaskContext =
            sqlx::query_as("SELECT * FROM remote_task_contexts WHERE task_id=?")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or_else(|| crate::not_found("remote task", id))?;
        let prior: Option<(i64,String)> = sqlx::query_as("SELECT request_revision,reason FROM remote_dependency_controls WHERE task_id=? AND operation_id=?")
            .bind(id).bind(operation).fetch_optional(&mut *tx).await?;
        if let Some((prior_revision, prior_reason)) = prior {
            if prior_revision != revision || prior_reason != reason {
                return Err(StoreError::Conflict(
                    "operation_id already identifies another dependency failure".into(),
                ));
            }
            return Ok(task);
        }
        if ctx.authorized_revision.is_some()
            || ctx.revision != revision
            || task.status() != TaskStatus::Pending
        {
            return Err(StoreError::Conflict(
                "dependency failure does not match an unauthorized pending draft revision".into(),
            ));
        }
        sqlx::query("INSERT INTO remote_dependency_controls (task_id,operation_id,request_revision,reason) VALUES (?,?,?,?)")
            .bind(id).bind(operation).bind(revision).bind(reason).execute(&mut *tx).await?;
        sqlx::query("UPDATE remote_task_contexts SET revision=revision+1 WHERE task_id=?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        let transition = Self::transition_in_tx(
            &mut tx,
            &task,
            TaskStatus::Failed,
            Actor::Daemon,
            Some(reason),
            None,
        )
        .await?;
        tx.commit().await?;
        let task = self.get_task(id).await?;
        self.publish(Change::TaskUpdated {
            task: task.clone(),
            transition: Some(transition),
        });
        Ok(task)
    }

    /// Return a source-failed draft to pending without admitting execution.
    pub async fn retry_remote_dependency(
        &self,
        id: &str,
        revision: i64,
        operation: &str,
    ) -> Result<Task> {
        if revision < 1 || operation.trim().is_empty() || operation.len() > 128 {
            return Err(StoreError::Invalid(
                "provide revision and dependency operation_id".into(),
            ));
        }
        let mut tx = self.w().begin().await?;
        let task: Task = Self::fetch_by_in_tx(&mut tx, "task", "tasks", id).await?;
        let ctx: RemoteTaskContext =
            sqlx::query_as("SELECT * FROM remote_task_contexts WHERE task_id=?")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or_else(|| crate::not_found("remote task", id))?;
        let prior: Option<(i64,Option<i64>)> = sqlx::query_as("SELECT request_revision,retry_request_revision FROM remote_dependency_controls WHERE task_id=? AND operation_id=?")
            .bind(id).bind(operation).fetch_optional(&mut *tx).await?;
        let Some((failure_revision, retried)) = prior else {
            return Err(StoreError::Conflict(
                "operation_id does not identify a source dependency failure".into(),
            ));
        };
        if let Some(retried) = retried {
            if retried != revision {
                return Err(StoreError::Conflict(
                    "retry does not match the original request revision".into(),
                ));
            }
            return Ok(task);
        }
        if ctx.authorized_revision.is_some()
            || ctx.revision != revision
            || revision <= failure_revision
            || task.status() != TaskStatus::Failed
        {
            return Err(StoreError::Conflict(
                "retry does not match the current unauthorized dependency failure".into(),
            ));
        }
        // This source-only recovery is deliberately outside generic User transition permissions.
        let timestamp = now();
        let transition = crate::TaskTransition {
            id: new_id(),
            task_id: id.into(),
            from_status: "failed".into(),
            to_status: "pending".into(),
            actor: Actor::Daemon.as_str().into(),
            reason: Some("source retried dependency failure".into()),
            created_at: timestamp.clone(),
            from_step: task.step.clone(),
            to_step: None,
        };
        sqlx::query(
            "UPDATE tasks SET status='pending',step=NULL,wait=NULL,updated_at=? WHERE id=?",
        )
        .bind(timestamp)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        sqlx::query("UPDATE remote_task_contexts SET revision=revision+1 WHERE task_id=?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE remote_dependency_controls SET retry_request_revision=?,retry_revision=? WHERE task_id=? AND operation_id=?")
            .bind(revision).bind(revision+1).bind(id).bind(operation).execute(&mut *tx).await?;
        sqlx::query("INSERT INTO task_transitions (id,task_id,from_status,to_status,actor,reason,created_at,from_step,to_step) VALUES (?,?,'failed','pending','daemon',?,?,?,NULL)")
            .bind(&transition.id).bind(id).bind(&transition.reason).bind(&transition.created_at).bind(&transition.from_step).execute(&mut *tx).await?;
        tx.commit().await?;
        let task = self.get_task(id).await?;
        self.publish(Change::TaskUpdated {
            task: task.clone(),
            transition: Some(transition),
        });
        Ok(task)
    }
}
