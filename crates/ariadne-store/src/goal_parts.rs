//! Everything a goal is read with beside its own row, for many goals at once.
//!
//! A goal as the API answers it carries its repositories, its columns, what
//! each seat spent, and what every agent of every task spent. Read goal by
//! goal and task by task, that is hundreds of queries for a list of goals,
//! each a round trip to the database thread, and a busy machine makes every
//! round trip slow. Read here, it is a fixed handful of queries whatever the
//! number of goals, tasks and agents.

use std::collections::HashMap;

use ariadne_core::Seat;

use crate::task_parts::{IDS, ids_json};
use crate::usage::{SUMS, UsageRow};
use crate::{AgentUsage, GoalStep, Result, SeatUsage, Store, TaskParts};

/// What [`Store::goal_parts`] read, keyed by goal id. A goal with nothing in
/// one of the maps has nothing of that kind.
#[derive(Debug, Default)]
pub struct GoalParts {
    /// The ids of the repositories each goal references, in the order
    /// [`Store::list_goal_repositories`] answers them.
    pub repository_ids: HashMap<String, Vec<String>>,
    /// The columns of each goal, as [`Store::goal_steps`] answers them.
    pub steps: HashMap<String, Vec<GoalStep>>,
    /// What each goal spent, one entry per seat that has a session on it —
    /// its orchestrator, and the agents of every column of its tasks —
    /// ordered by seat. Outer-joined like [`Store::task_usage`], and for the
    /// same reason.
    pub seats: HashMap<String, Vec<SeatUsage>>,
    /// The tasks of each goal, ordered by id like [`Store::list_tasks`].
    pub tasks: HashMap<String, Vec<TaskParts>>,
}

impl Store {
    /// Read [`GoalParts`] for every goal in `goal_ids`, in eight queries.
    pub async fn goal_parts(&self, goal_ids: &[String]) -> Result<GoalParts> {
        if goal_ids.is_empty() {
            return Ok(GoalParts::default());
        }
        let ids = ids_json(goal_ids.iter().map(String::as_str));

        let pairs: Vec<(String, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT gr.goal_id, r.id FROM goal_repositories gr
               JOIN repositories r ON r.id = gr.repository_id
              WHERE gr.goal_id IN ({IDS})
              ORDER BY gr.goal_id, r.path, r.base_branch"
        )))
        .bind(&ids)
        .fetch_all(self.r())
        .await?;
        let mut parts = GoalParts::default();
        for (goal_id, repository_id) in pairs {
            parts
                .repository_ids
                .entry(goal_id)
                .or_default()
                .push(repository_id);
        }

        let steps: Vec<GoalStep> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT * FROM goal_steps WHERE goal_id IN ({IDS}) ORDER BY goal_id, ordinal"
        )))
        .bind(&ids)
        .fetch_all(self.r())
        .await?;
        for step in steps {
            parts
                .steps
                .entry(step.goal_id.clone())
                .or_default()
                .push(step);
        }

        let seats: Vec<SeatRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT s.goal_id, s.seat, {SUMS}
               FROM agent_sessions s
          LEFT JOIN session_usage u ON u.session_id = s.id
              WHERE s.goal_id IN ({IDS})
           GROUP BY s.goal_id, s.seat
           ORDER BY s.goal_id, s.seat"
        )))
        .bind(&ids)
        .fetch_all(self.r())
        .await?;
        for row in seats {
            parts.seats.entry(row.goal_id).or_default().push(SeatUsage {
                seat: row.seat.parse::<Seat>().expect("valid seat in db"),
                usage: row.usage.into(),
            });
        }

        let tasks: Vec<(String, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT id, goal_id FROM tasks WHERE goal_id IN ({IDS}) ORDER BY id"
        )))
        .bind(&ids)
        .fetch_all(self.r())
        .await?;

        let mut staffing = self
            .task_staffing(&tasks.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>())
            .await?;
        for (task_id, goal_id) in tasks {
            if let Some(task) = staffing.remove(&task_id) {
                parts.tasks.entry(goal_id).or_default().push(task);
            }
        }
        let references: Vec<crate::SourceTaskReference> = sqlx::query_as(sqlx::AssertSqlSafe(
            format!("SELECT * FROM source_task_references WHERE goal_id IN ({IDS}) ORDER BY id"),
        ))
        .bind(&ids)
        .fetch_all(self.r())
        .await?;
        for reference in references {
            let cache: serde_json::Value = serde_json::from_str(&reference.cache)
                .map_err(|e| crate::StoreError::Invalid(e.to_string()))?;
            let token_usage = |value: &serde_json::Value| ariadne_core::TokenUsage {
                input_tokens: value["input_tokens"].as_u64().unwrap_or_default(),
                cached_input_tokens: value["cached_input_tokens"].as_u64().unwrap_or_default(),
                cache_write_input_tokens: value["cache_write_input_tokens"]
                    .as_u64()
                    .unwrap_or_default(),
                output_tokens: value["output_tokens"].as_u64().unwrap_or_default(),
                cost_usd: value["cost_usd"].as_f64(),
                cost_estimated: value["cost_estimated"].as_bool().unwrap_or_default(),
            };
            parts
                .seats
                .entry(reference.goal_id.clone())
                .or_default()
                .push(SeatUsage {
                    seat: Seat::Agent,
                    usage: token_usage(&cache["usage"]["total"]),
                });
            let agents = reference
                .cached_agents()?
                .into_iter()
                .map(|agent| {
                    let skills = cache["agents"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .find(|a| a["id"].as_str() == Some(&agent.id))
                        .and_then(|a| a["skills"].as_array())
                        .into_iter()
                        .flatten()
                        .filter_map(|s| s.as_str().map(str::to_owned))
                        .collect();
                    (agent, skills)
                })
                .collect();
            let usage = cache["usage"]["agents"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|a| {
                    a["agent_id"].as_str().map(|id| AgentUsage {
                        agent_id: id.into(),
                        usage: token_usage(&a["usage"]),
                    })
                })
                .collect();
            let unstaffed_skills = cache["usage"]["agents"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|a| {
                    a["agent_id"].as_str().map(|id| {
                        (
                            id.to_owned(),
                            a["skills"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(|s| s.as_str().map(str::to_owned))
                                .collect(),
                        )
                    })
                })
                .collect();
            parts
                .tasks
                .entry(reference.goal_id)
                .or_default()
                .push(TaskParts {
                    task_id: reference.id,
                    agents,
                    usage,
                    unstaffed_skills,
                });
        }
        Ok(parts)
    }
}

/// A grouped row of a goal: the seat that spent it, and the sums.
#[derive(sqlx::FromRow)]
struct SeatRow {
    goal_id: String,
    seat: String,
    #[sqlx(flatten)]
    usage: UsageRow,
}
