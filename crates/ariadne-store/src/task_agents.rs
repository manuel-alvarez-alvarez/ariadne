//! The agents staffed on a task.
//!
//! An agent has no identity of its own: it is a model of a registry agent,
//! an effort, a brief and a set of skills. Its column says only where in the
//! task's workflow it works — which is what the scheduler and the launcher
//! need to know and the whole of what they need.

use std::collections::HashMap;

use ariadne_core::id::new_id;
use sqlx::{Sqlite, Transaction};

use crate::task_parts::IDS;
use crate::{AgentPin, Result, Skill, SkillSeat, Store, StoreError, TaskAgent};

/// One agent to staff on a task, as the orchestrator describes it.
#[derive(Debug, Clone)]
pub struct NewTaskAgent {
    /// The id of the workflow column this agent works, one of the task's
    /// columns. A task takes one agent per column.
    pub step: String,
    /// The skills this agent loads, in the order they reach it. An agent with
    /// none takes its column's.
    pub skills: Vec<String>,
    /// What it runs on: its model, `<agent>:<model>`, and the effort where
    /// one was chosen.
    pub pin: AgentPin,
    /// What the orchestrator tells this agent beyond the task itself.
    pub brief: Option<String>,
}

impl NewTaskAgent {
    /// An agent on column `step` on the named skills, on `pin`.
    pub fn new(
        step: impl Into<String>,
        skills: impl IntoIterator<Item = impl Into<String>>,
        pin: AgentPin,
    ) -> Self {
        Self {
            step: step.into(),
            skills: skills.into_iter().map(Into::into).collect(),
            pin,
            brief: None,
        }
    }
}

/// Why the agent of a workflow column cannot load the skill `name`, or None
/// where its seat lets it. The seat is a fact of the name, so the refusal
/// reads it the same way the launcher does, and no schema has to know it.
pub fn skill_seat_refusal(name: &str) -> Option<String> {
    match SkillSeat::of(name) {
        SkillSeat::Orchestrator => Some(format!(
            "skill {name} is the orchestrator's; only the agent of a step with a subflow \
             can load it"
        )),
        SkillSeat::PullRequest => Some(format!(
            "skill {name} is loaded by Ariadne itself, where a request is reviewed; \
             staff it on no task agent"
        )),
        SkillSeat::Explainer => Some(format!(
            "skill {name} is loaded by Ariadne itself, where a change is explained; \
             staff it on no task agent"
        )),
        SkillSeat::Task => None,
    }
}

/// What a staffing on the skill `name` is refused with, where the catalog
/// has none of that name.
pub fn no_skill(name: &str) -> String {
    format!("no skill is called {name}")
}

impl Store {
    /// Write a task's agents, in the order they were given, inside the
    /// transaction that creates or re-staffs the task.
    ///
    /// The skills are written by name, checked by hand against the catalog
    /// rather than by a foreign key the schema no longer carries (a skill
    /// deleted after its task ended must stay nameable by the row that
    /// already staffed it), so an agent still cannot be staffed on a skill
    /// nothing ships or the user never wrote.
    pub(crate) async fn staff_agents_in_tx(
        tx: &mut Transaction<'_, Sqlite>,
        task_id: &str,
        agents: &[NewTaskAgent],
    ) -> Result<()> {
        for (ordinal, agent) in agents.iter().enumerate() {
            let id = new_id();
            let (model, effort) = AgentPin::columns(&agent.pin);
            sqlx::query(
                "INSERT INTO task_agents (id, task_id, step, ordinal, model, effort, brief)
                 VALUES (?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(&id)
            .bind(task_id)
            .bind(&agent.step)
            .bind(ordinal as i64)
            .bind(&model)
            .bind(&effort)
            .bind(&agent.brief)
            .execute(&mut **tx)
            .await?;
            Self::write_agent_skills_in_tx(tx, &id, &agent.skills).await?;
        }
        Ok(())
    }

    /// Staff a task again, column by column, keeping the row of an agent
    /// already on its column: its sessions and its usage name
    /// that row, and an edit that staffs a column the task lacked is no
    /// reason to lose them. Where two rows sit on one column — a database
    /// from before workflows put every reviewer on `review` (0023) — the
    /// first keeps the column and the others' sessions move to
    /// it before they go. A column the new staffing leaves out loses its
    /// agent only while nothing names it; one with sessions
    /// behind it is refused, since dropping it would drop them.
    pub(crate) async fn restaff_agents_in_tx(
        tx: &mut Transaction<'_, Sqlite>,
        task_id: &str,
        agents: &[NewTaskAgent],
    ) -> Result<()> {
        let existing: Vec<(String, String)> =
            sqlx::query_as("SELECT id, step FROM task_agents WHERE task_id = ? ORDER BY ordinal")
                .bind(task_id)
                .fetch_all(&mut **tx)
                .await?;
        let mut kept: Vec<(String, String)> = Vec::new();
        for (id, step) in &existing {
            let wanted = agents.iter().any(|agent| agent.step == *step);
            match kept.iter().find(|(_, kept_step)| kept_step == step) {
                Some((keeper, _)) if wanted => {
                    Self::move_agent_history_in_tx(tx, id, keeper).await?;
                    sqlx::query("DELETE FROM task_agents WHERE id = ?")
                        .bind(id)
                        .execute(&mut **tx)
                        .await?;
                }
                _ if wanted => kept.push((id.clone(), step.clone())),
                _ => {
                    if Self::agent_has_history_in_tx(tx, id).await? {
                        return Err(StoreError::Conflict(format!(
                            "column {step} has sessions behind it; staff it again \
                             rather than leave it out"
                        )));
                    }
                    sqlx::query("DELETE FROM task_agents WHERE id = ?")
                        .bind(id)
                        .execute(&mut **tx)
                        .await?;
                }
            }
        }
        // The ordinals are reassigned from the new list; they are unique per
        // task, so the rows that stay step out of the way first.
        sqlx::query("UPDATE task_agents SET ordinal = -1 - ordinal WHERE task_id = ?")
            .bind(task_id)
            .execute(&mut **tx)
            .await?;
        for (ordinal, agent) in agents.iter().enumerate() {
            let (model, effort) = AgentPin::columns(&agent.pin);
            match kept.iter().find(|(_, step)| *step == agent.step) {
                Some((id, _)) => {
                    sqlx::query(
                        "UPDATE task_agents SET ordinal = ?, model = ?, effort = ?, brief = ?
                         WHERE id = ?",
                    )
                    .bind(ordinal as i64)
                    .bind(&model)
                    .bind(&effort)
                    .bind(&agent.brief)
                    .bind(id)
                    .execute(&mut **tx)
                    .await?;
                    sqlx::query("DELETE FROM task_agent_skills WHERE agent_id = ?")
                        .bind(id)
                        .execute(&mut **tx)
                        .await?;
                    Self::write_agent_skills_in_tx(tx, id, &agent.skills).await?;
                }
                None => {
                    let id = new_id();
                    sqlx::query(
                        "INSERT INTO task_agents (id, task_id, step, ordinal, model, effort, brief)
                         VALUES (?, ?, ?, ?, ?, ?, ?)",
                    )
                    .bind(&id)
                    .bind(task_id)
                    .bind(&agent.step)
                    .bind(ordinal as i64)
                    .bind(&model)
                    .bind(&effort)
                    .bind(&agent.brief)
                    .execute(&mut **tx)
                    .await?;
                    Self::write_agent_skills_in_tx(tx, &id, &agent.skills).await?;
                }
            }
        }
        Ok(())
    }

    /// Whether a session names this agent.
    async fn agent_has_history_in_tx(
        tx: &mut Transaction<'_, Sqlite>,
        agent_id: &str,
    ) -> Result<bool> {
        let named: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM agent_sessions WHERE task_agent_id = ?")
                .bind(agent_id)
                .fetch_one(&mut **tx)
                .await?;
        Ok(named > 0)
    }

    /// Hand one agent's sessions to another of the same column.
    async fn move_agent_history_in_tx(
        tx: &mut Transaction<'_, Sqlite>,
        from: &str,
        to: &str,
    ) -> Result<()> {
        sqlx::query("UPDATE agent_sessions SET task_agent_id = ? WHERE task_agent_id = ?")
            .bind(to)
            .bind(from)
            .execute(&mut **tx)
            .await?;
        Ok(())
    }

    /// Refuse a skill that a task agent cannot load: one of another seat,
    /// unless that seat is the agent's `own`, or one that the catalog lacks.
    /// The agent that reviews a request owns `pr-reviewer`, and the agent of a
    /// fan-out step owns `orchestration` (skills-and-staffed-agents, "Refused
    /// skills of a task agent").
    pub(crate) async fn check_agent_skill_in_tx(
        tx: &mut Transaction<'_, Sqlite>,
        name: &str,
        own: bool,
    ) -> Result<()> {
        if !own && let Some(why) = skill_seat_refusal(name) {
            return Err(StoreError::Conflict(why));
        }
        // `skill_name` carries no foreign key (the agent of an ended task may
        // keep naming a skill already deleted), so a fresh staffing checks the
        // catalog itself rather than letting the database enforce it.
        let exists: Option<String> = sqlx::query_scalar("SELECT name FROM skills WHERE name = ?")
            .bind(name)
            .fetch_optional(&mut **tx)
            .await?;
        if exists.is_none() {
            return Err(StoreError::Conflict(no_skill(name)));
        }
        Ok(())
    }

    async fn write_agent_skills_in_tx(
        tx: &mut Transaction<'_, Sqlite>,
        agent_id: &str,
        skills: &[String],
    ) -> Result<()> {
        // The task of a review operation staffs `pr-reviewer` on its one
        // agent (reviewing-a-request); no other task does.
        let operation: Option<String> = sqlx::query_scalar(
            "SELECT p.operation FROM task_agents a
               JOIN task_pull_requests p ON p.task_id = a.task_id
              WHERE a.id = ?",
        )
        .bind(agent_id)
        .fetch_optional(&mut **tx)
        .await?
        .flatten();
        // Every staffing is written here, so each one gets the skill of the
        // specification tool by the same rule.
        let tool: String = sqlx::query_scalar(
            "SELECT r.specification FROM task_agents a
               JOIN tasks t ON t.id = a.task_id
               JOIN repositories r ON r.id = t.repo_id
              WHERE a.id = ?",
        )
        .bind(agent_id)
        .fetch_one(&mut **tx)
        .await?;
        // The agent of a fan-out step works its own column, or one that runs
        // in its session. Its saved steps are written before its staffing.
        let fans_out: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM task_agents a
               JOIN remote_task_steps s ON s.task_id = a.task_id AND s.fan_out = ''
                AND (s.id = a.step OR s.session = a.step)
              WHERE a.id = ? AND EXISTS (SELECT 1 FROM remote_task_steps f
                     WHERE f.task_id = s.task_id AND f.fan_out = s.id))",
        )
        .bind(agent_id)
        .fetch_one(&mut **tx)
        .await?;
        let added = crate::defaults::specification_tool_skill(skills, &tool);
        let names = skills.iter().map(String::as_str).chain(added);
        for (ordinal, name) in names.enumerate() {
            let own = match SkillSeat::of(name) {
                // `pr-reviewer` is the daemon's own, loaded onto a review
                // session (reviewing-a-request).
                SkillSeat::PullRequest => {
                    name == crate::defaults::PR_REVIEWER_SKILL
                        && operation.as_deref() == Some("review")
                }
                SkillSeat::Orchestrator => fans_out,
                SkillSeat::Task | SkillSeat::Explainer => false,
            };
            Self::check_agent_skill_in_tx(tx, name, own).await?;
            sqlx::query(
                "INSERT INTO task_agent_skills (agent_id, skill_name, ordinal) VALUES (?, ?, ?)",
            )
            .bind(agent_id)
            .bind(name)
            .bind(ordinal as i64)
            .execute(&mut **tx)
            .await?;
        }
        Ok(())
    }

    /// Every agent of a task, in the order the orchestrator listed them.
    pub async fn list_task_agents(&self, task_id: &str) -> Result<Vec<TaskAgent>> {
        Ok(
            sqlx::query_as("SELECT * FROM task_agents WHERE task_id = ? ORDER BY ordinal")
                .bind(task_id)
                .fetch_all(self.r())
                .await?,
        )
    }

    pub async fn get_task_agent(&self, id: &str) -> Result<TaskAgent> {
        self.fetch_by("task agent", "task_agents", "id", id).await
    }

    /// The skills an agent loads, in the order they reach it.
    pub async fn agent_skills(&self, agent_id: &str) -> Result<Vec<Skill>> {
        Ok(sqlx::query_as(
            "SELECT s.* FROM skills s
             JOIN task_agent_skills a ON a.skill_name = s.name
             WHERE a.agent_id = ? ORDER BY a.ordinal",
        )
        .bind(agent_id)
        .fetch_all(self.r())
        .await?)
    }

    /// The skill names of each agent that is staffed on one of the tasks in
    /// `task_ids`, a JSON array, or has a session on one, which is every agent
    /// their usage names. In the order [`Store::agent_skills`] answers them,
    /// with no skill document read.
    pub(crate) async fn skill_names_of_tasks(
        &self,
        task_ids: &str,
    ) -> Result<HashMap<String, Vec<String>>> {
        let rows: Vec<(String, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT a.agent_id, s.name FROM task_agent_skills a
               JOIN skills s ON s.name = a.skill_name
              WHERE a.agent_id IN (SELECT id FROM task_agents WHERE task_id IN ({IDS}))
                 OR a.agent_id IN (SELECT task_agent_id FROM agent_sessions
                                    WHERE task_id IN ({IDS}))
              ORDER BY a.agent_id, a.ordinal"
        )))
        .bind(task_ids)
        .bind(task_ids)
        .fetch_all(self.r())
        .await?;
        let mut names: HashMap<String, Vec<String>> = HashMap::new();
        for (agent_id, name) in rows {
            names.entry(agent_id).or_default().push(name);
        }
        Ok(names)
    }

    /// Move an agent onto another model and effort. What the user chose
    /// replaces what the orchestrator sized.
    pub async fn set_agent_pin(&self, agent_id: &str, pin: &AgentPin) -> Result<TaskAgent> {
        self.get_task_agent(agent_id).await?;
        let (model, effort) = AgentPin::columns(pin);
        sqlx::query("UPDATE task_agents SET model = ?, effort = ? WHERE id = ?")
            .bind(&model)
            .bind(&effort)
            .bind(agent_id)
            .execute(self.w())
            .await?;
        self.get_task_agent(agent_id).await
    }

    /// Replace the skills an agent loads. The list is written whole: a skill
    /// left out is one the agent no longer loads.
    pub async fn set_agent_skills(&self, agent_id: &str, skills: &[String]) -> Result<()> {
        self.get_task_agent(agent_id).await?;
        let mut tx = self.w().begin().await?;
        sqlx::query("DELETE FROM task_agent_skills WHERE agent_id = ?")
            .bind(agent_id)
            .execute(&mut *tx)
            .await?;
        Self::write_agent_skills_in_tx(&mut tx, agent_id, skills).await?;
        tx.commit().await?;
        Ok(())
    }
}
