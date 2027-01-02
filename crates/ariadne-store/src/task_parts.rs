//! Everything a task is read with beside its own row, for many tasks at once.
//!
//! A task as the API answers it carries its agents and their skills, what each
//! spent, its live sessions, its dependencies and its columns. Read task by
//! task, that is more than ten queries for each row of the task list. Read
//! here, it is a fixed handful of queries whatever the number of tasks, as
//! [`Store::goal_parts`] does for goals.

use std::collections::{HashMap, HashSet};

use crate::remote_tasks::{SavedStepRow, step_tree};
use crate::sessions::LIVE_STATUSES;
use crate::{
    AgentUsage, GoalStep, RemoteTaskContext, Result, SourceTaskReference, Store, Task, TaskAgent,
    TaskPullRequest,
};

/// The ids a query is narrowed to, bound as one JSON array that
/// `json_each` reads back.
pub(crate) const IDS: &str = "SELECT value FROM json_each(?)";

/// The ids in the form [`IDS`] reads.
pub(crate) fn ids_json<'a>(ids: impl IntoIterator<Item = &'a str>) -> String {
    serde_json::Value::from(ids.into_iter().collect::<Vec<_>>()).to_string()
}

/// The agents of one task and what they spent.
#[derive(Debug, Clone, Default)]
pub struct TaskParts {
    pub task_id: String,
    /// The agents staffed on the task in column order, each with the names
    /// of the skills it loads, in the order they are listed to it.
    pub agents: Vec<(TaskAgent, Vec<String>)>,
    /// As [`Store::task_usage`] answers it.
    pub usage: Vec<AgentUsage>,
    /// The skills of an agent in `usage` that is not in `agents`.
    pub unstaffed_skills: HashMap<String, Vec<String>>,
}

/// What [`Store::task_list_parts`] read, keyed by task id. A task with nothing
/// in one of the maps has nothing of that kind.
#[derive(Debug, Default)]
pub struct TaskListParts {
    /// The tasks the daemon has still to choose a host for (hosts).
    pub unplaced: HashSet<String>,
    /// The tasks another host runs.
    pub references: HashMap<String, SourceTaskReference>,
    /// As [`Store::list_task_dependencies`] answers it.
    pub depends_on: HashMap<String, Vec<String>>,
    /// As [`Store::task_base_branch`] answers it.
    pub base_branches: HashMap<String, String>,
    /// As [`Store::task_stacked_on`] answers it.
    pub stacked_on: HashMap<String, Vec<String>>,
    /// The agents and the spend of every task asked for.
    pub staffing: HashMap<String, TaskParts>,
    /// The live sessions of each task's agents, each as the agent id and the
    /// session id, ordered by session id.
    pub live_sessions: HashMap<String, Vec<(String, String)>>,
    /// As [`Store::task_pull_request`] answers it.
    pub pull_requests: HashMap<String, TaskPullRequest>,
    /// As [`Store::remote_task_context`] answers it.
    pub remote_contexts: HashMap<String, RemoteTaskContext>,
    /// As [`Store::task_workflow`] answers it.
    pub workflows: HashMap<String, String>,
    /// As [`Store::task_steps`] answers it, for each task in `workflows`.
    pub steps: HashMap<String, Vec<GoalStep>>,
    /// The members of the parallel step that each task is on.
    pub members: HashMap<String, Vec<crate::TaskMember>>,
    /// The subtasks of each fan-out step, counted, for each task that has
    /// such a step.
    pub subtasks: HashMap<String, Vec<crate::SubtaskCount>>,
    /// What each task and the subtasks below it spent. A task whose tree
    /// spent nothing has no entry.
    pub tree_usage: HashMap<String, ariadne_core::TokenUsage>,
}

/// A column saved on a task of its own, under the id of that task.
#[derive(sqlx::FromRow)]
struct SavedStep {
    task_id: String,
    #[sqlx(flatten)]
    row: SavedStepRow,
}

impl Store {
    /// The [`TaskParts`] of every task in `task_ids`, in three queries.
    pub(crate) async fn task_staffing(
        &self,
        task_ids: &[&str],
    ) -> Result<HashMap<String, TaskParts>> {
        let ids = ids_json(task_ids.iter().copied());
        let agents: Vec<TaskAgent> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT * FROM task_agents WHERE task_id IN ({IDS}) ORDER BY task_id, ordinal"
        )))
        .bind(&ids)
        .fetch_all(self.r())
        .await?;
        let skills = self.skill_names_of_tasks(&ids).await?;
        let mut spent = self.usage_of_tasks(&ids).await?;
        let skills_of = |agent_id: &str| skills.get(agent_id).cloned().unwrap_or_default();

        let mut parts: HashMap<String, TaskParts> = task_ids
            .iter()
            .map(|id| {
                let part = TaskParts {
                    task_id: id.to_string(),
                    usage: spent.remove(*id).unwrap_or_default(),
                    ..Default::default()
                };
                (id.to_string(), part)
            })
            .collect();
        for agent in agents {
            if let Some(part) = parts.get_mut(&agent.task_id) {
                let skills = skills_of(&agent.id);
                part.agents.push((agent, skills));
            }
        }
        for part in parts.values_mut() {
            part.unstaffed_skills = part
                .usage
                .iter()
                .filter(|spent| part.agents.iter().all(|(a, _)| a.id != spent.agent_id))
                .map(|spent| (spent.agent_id.clone(), skills_of(&spent.agent_id)))
                .collect();
        }
        Ok(parts)
    }

    /// Read [`TaskListParts`] for every task in `tasks`, in a number of
    /// queries that does not change with the number of tasks.
    pub async fn task_list_parts(&self, tasks: &[Task]) -> Result<TaskListParts> {
        let task_ids: Vec<&str> = tasks.iter().map(|task| task.id.as_str()).collect();
        let ids = ids_json(task_ids.iter().copied());

        // Read before the references: a task that gets a far host meanwhile
        // then reads as one with no host yet, never as a task of this daemon.
        let unplaced: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT task_id FROM unplaced_tasks WHERE task_id IN ({IDS})"
        )))
        .bind(&ids)
        .fetch_all(self.r())
        .await?;

        let references: Vec<SourceTaskReference> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT * FROM source_task_references WHERE id IN ({IDS})"
        )))
        .bind(&ids)
        .fetch_all(self.r())
        .await?;

        let base_branches = self.task_base_branches(&task_ids).await?;

        let depends_on = self
            .pairs(
                format!(
                    "SELECT task_id, depends_on_task_id FROM task_dependencies
                      WHERE task_id IN ({IDS}) ORDER BY task_id, depends_on_task_id"
                ),
                &ids,
            )
            .await?;

        let stacked_on = self
            .pairs(
                format!(
                    "SELECT s.task_id, dep.id FROM task_stacked_starts s
                       JOIN task_index dep ON dep.id = s.depends_on_task_id
                      WHERE s.task_id IN ({IDS}) AND dep.status <> 'finished'
                      ORDER BY s.task_id, dep.id"
                ),
                &ids,
            )
            .await?;

        let staffing = self.task_staffing(&task_ids).await?;

        let sessions: Vec<(String, String, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT task_id, task_agent_id, id FROM agent_sessions
                  WHERE task_id IN ({IDS}) AND task_agent_id IS NOT NULL{LIVE_STATUSES}
                  ORDER BY id"
        )))
        .bind(&ids)
        .fetch_all(self.r())
        .await?;
        let mut live_sessions: HashMap<String, Vec<(String, String)>> = HashMap::new();
        for (task_id, agent_id, session_id) in sessions {
            live_sessions
                .entry(task_id)
                .or_default()
                .push((agent_id, session_id));
        }

        let pull_requests: Vec<TaskPullRequest> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT * FROM task_pull_requests WHERE task_id IN ({IDS})"
        )))
        .bind(&ids)
        .fetch_all(self.r())
        .await?;

        let remote_contexts: Vec<RemoteTaskContext> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT * FROM remote_task_contexts WHERE task_id IN ({IDS})"
        )))
        .bind(&ids)
        .fetch_all(self.r())
        .await?;

        let workflows: HashMap<String, String> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT task_id, workflow FROM task_workflows WHERE task_id IN ({IDS})"
        )))
        .bind(&ids)
        .fetch_all(self.r())
        .await?
        .into_iter()
        .collect();

        let saved: Vec<SavedStep> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT task_id, fan_out, parallel, '' AS goal_id, ordinal, id, title, description, skills,
                    ranks, session, gates
               FROM remote_task_steps WHERE task_id IN ({IDS}) ORDER BY task_id, ordinal"
        )))
        .bind(&ids)
        .fetch_all(self.r())
        .await?;
        let mut saved_rows: HashMap<String, Vec<SavedStepRow>> = HashMap::new();
        for SavedStep { task_id, row } in saved {
            saved_rows.entry(task_id).or_default().push(row);
        }
        let saved_steps: HashMap<String, Vec<GoalStep>> = saved_rows
            .into_iter()
            .map(|(task_id, rows)| (task_id, step_tree(rows)))
            .collect();
        let goal_ids = ids_json(tasks.iter().filter_map(|task| task.goal_id.as_deref()));
        let goal_columns: Vec<GoalStep> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT * FROM goal_steps WHERE goal_id IN ({IDS}) ORDER BY goal_id, ordinal"
        )))
        .bind(&goal_ids)
        .fetch_all(self.r())
        .await?;
        let mut goal_steps: HashMap<String, Vec<GoalStep>> = HashMap::new();
        for step in goal_columns {
            goal_steps
                .entry(step.goal_id.clone())
                .or_default()
                .push(step);
        }
        // A task's own columns come before those of its goal.
        let steps: HashMap<String, Vec<GoalStep>> = tasks
            .iter()
            .filter(|task| workflows.contains_key(&task.id))
            .filter_map(|task| {
                let of_goal = || goal_steps.get(task.goal_id.as_deref()?);
                let steps = saved_steps.get(&task.id).or_else(of_goal)?;
                Some((task.id.clone(), steps.clone()))
            })
            .collect();

        let members = self.members_of_tasks(&task_ids).await?;
        let subtasks = self.subtask_counts(tasks, &steps).await?;
        let tree_usage = self.usage_of_trees(&ids).await?;

        Ok(TaskListParts {
            members,
            subtasks,
            tree_usage,
            unplaced: unplaced.into_iter().collect(),
            references: references.into_iter().map(|r| (r.id.clone(), r)).collect(),
            base_branches,
            depends_on,
            stacked_on,
            staffing,
            live_sessions,
            pull_requests: pull_requests
                .into_iter()
                .map(|link| (link.task_id.clone(), link))
                .collect(),
            remote_contexts: remote_contexts
                .into_iter()
                .map(|context| (context.task_id.clone(), context))
                .collect(),
            workflows,
            steps,
        })
    }

    /// The second column of each row of `sql`, listed under its first one.
    async fn pairs(&self, sql: String, ids: &str) -> Result<HashMap<String, Vec<String>>> {
        let rows: Vec<(String, String)> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(ids)
            .fetch_all(self.r())
            .await?;
        let mut listed: HashMap<String, Vec<String>> = HashMap::new();
        for (key, value) in rows {
            listed.entry(key).or_default().push(value);
        }
        Ok(listed)
    }
}
