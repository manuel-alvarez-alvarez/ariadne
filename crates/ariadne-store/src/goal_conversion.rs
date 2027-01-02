//! The half of the conversion of goals that SQL cannot do: the new task for
//! each goal that was in planning (goal-and-task-lifecycle, "New task for a
//! goal in planning"). Migration 0084 makes each goal a task, and records the
//! goals that still need this one.

use ariadne_core::Landing;
use sqlx::{Sqlite, Transaction};

use crate::defaults::DEFAULT_WORKFLOW;
use crate::{AgentPin, NewTaskAgent, Result, Store, StoreError, Task, Workflow, now};

#[derive(sqlx::FromRow)]
struct Replacement {
    /// The cancelled task that the goal became, which has the id of the goal.
    goal_id: String,
    /// The id of the new task, which the reasons of the cancelled ones name.
    task_id: String,
    model: String,
    effort: Option<String>,
}

impl Store {
    /// Make the new task of each goal that the upgrade found in planning, and
    /// remove its record in the same transaction, so no open makes a second
    /// one. The table of the records goes with the last one. Run after the
    /// workflows are seeded: the task runs on `specification`.
    pub(crate) async fn replace_planned_goals(&self) -> Result<()> {
        let recorded: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name = 'goal_replacements')",
        )
        .fetch_one(self.w())
        .await?;
        if !recorded {
            return Ok(());
        }
        let due: Vec<Replacement> =
            sqlx::query_as("SELECT * FROM goal_replacements ORDER BY goal_id")
                .fetch_all(self.w())
                .await?;
        let mut left = false;
        for replacement in due {
            let mut tx = self.w().begin().await?;
            match Self::replace_planned_goal_in_tx(&mut tx, &replacement).await {
                Ok(()) => tx.commit().await?,
                // A document of the user that cannot run. The record stays,
                // and the open after its repair makes the task.
                Err(StoreError::Invalid(_)) => {
                    tx.rollback().await?;
                    left = true;
                }
                Err(error) => return Err(error),
            }
        }
        if !left {
            sqlx::query("DROP TABLE goal_replacements")
                .execute(self.w())
                .await?;
        }
        Ok(())
    }

    async fn replace_planned_goal_in_tx(
        tx: &mut Transaction<'_, Sqlite>,
        replacement: &Replacement,
    ) -> Result<()> {
        let goal: Task = Self::fetch_by_in_tx(tx, "task", "tasks", &replacement.goal_id).await?;
        let workflow: Workflow = sqlx::query_as("SELECT * FROM workflows WHERE name = ?")
            .bind(DEFAULT_WORKFLOW)
            .fetch_one(&mut **tx)
            .await?;
        let steps = workflow.task_steps(&Self::workflow_catalog_in_tx(tx).await?)?;
        let landing: Landing = goal.landing();
        let pin = AgentPin {
            model: replacement.model.clone(),
            effort: replacement.effort.clone(),
        };
        let agents = crate::agent_parts(&steps)
            .filter(|step| step.session.is_none())
            .map(|step| {
                let skills = crate::staffed_skills(&steps, step, landing, Vec::new())?;
                Ok(NewTaskAgent::new(&step.id, skills, pin.clone()))
            })
            .collect::<Result<Vec<_>>>()?;
        let id = &replacement.task_id;
        sqlx::query(
            "INSERT INTO tasks (id, repo_id, title, description, status, branch,
                                created_at, updated_at, title_source, base_branch, landing,
                                issue_url)
             VALUES (?1, ?2, ?3, ?4, 'ready', ?5, ?6, ?6, ?7, ?8, ?9, ?10)",
        )
        .bind(id)
        .bind(&goal.repo_id)
        .bind(&goal.title)
        .bind(&goal.description)
        .bind(crate::tasks::branch_name(&goal.title, id))
        .bind(now())
        .bind(&goal.title_source)
        .bind(&goal.base_branch)
        .bind(landing.as_str())
        .bind(&goal.issue_url)
        .execute(&mut **tx)
        .await?;
        sqlx::query("INSERT INTO task_workflows (task_id, workflow) VALUES (?, ?)")
            .bind(id)
            .bind(DEFAULT_WORKFLOW)
            .execute(&mut **tx)
            .await?;
        Self::save_steps_in_tx(tx, id, &steps).await?;
        Self::staff_agents_in_tx(tx, id, &agents).await?;
        sqlx::query("DELETE FROM goal_replacements WHERE goal_id = ?")
            .bind(&replacement.goal_id)
            .execute(&mut **tx)
            .await?;
        Ok(())
    }
}
