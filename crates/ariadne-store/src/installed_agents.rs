//! The registry agents that Ariadne installed (agent-install), one row for
//! each.

use std::collections::HashSet;

use crate::{InstalledAgent, Result, Store, now};

impl Store {
    /// Each installed agent, by id.
    pub async fn installed_agents(&self) -> Result<Vec<InstalledAgent>> {
        Ok(sqlx::query_as("SELECT * FROM installed_agents ORDER BY id")
            .fetch_all(self.r())
            .await?)
    }

    pub async fn installed_agent(&self, id: &str) -> Result<Option<InstalledAgent>> {
        Ok(
            sqlx::query_as("SELECT * FROM installed_agents WHERE id = ?")
                .bind(id)
                .fetch_optional(self.r())
                .await?,
        )
    }

    /// Write the record of one agent, in place of its older one. The store
    /// stamps `installed_at`.
    pub async fn put_installed_agent(&self, agent: &InstalledAgent) -> Result<()> {
        sqlx::query(
            "INSERT INTO installed_agents
                 (id, version, kind, entry, program, args, env, installed_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (id) DO UPDATE SET version = excluded.version,
                                           kind = excluded.kind,
                                           entry = excluded.entry,
                                           program = excluded.program,
                                           args = excluded.args,
                                           env = excluded.env,
                                           installed_at = excluded.installed_at",
        )
        .bind(&agent.id)
        .bind(&agent.version)
        .bind(&agent.kind)
        .bind(&agent.entry)
        .bind(&agent.program)
        .bind(&agent.args)
        .bind(&agent.env)
        .bind(now())
        .execute(self.w())
        .await?;
        Ok(())
    }

    /// Remove the record of one agent, and its kept catalog where
    /// `with_catalog` says that the catalog is the agent's own.
    pub async fn delete_installed_agent(&self, id: &str, with_catalog: bool) -> Result<()> {
        let mut tx = self.w().begin().await?;
        sqlx::query("DELETE FROM installed_agents WHERE id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        if with_catalog {
            sqlx::query("DELETE FROM acp_catalogs WHERE agent_id = ?")
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// The agent that each unfinished goal and task pins. A failed task can
    /// be retried, so it is unfinished while its goal is.
    pub async fn pinned_agents(&self) -> Result<HashSet<String>> {
        let models: Vec<String> = sqlx::query_scalar(
            "SELECT model FROM goals WHERE status IN ('planning', 'active')
             UNION
             SELECT a.model FROM task_agents a
               JOIN tasks t ON t.id = a.task_id
               LEFT JOIN goals g ON g.id = t.goal_id
              WHERE t.status NOT IN ('finished', 'cancelled')
                AND (g.id IS NULL OR g.status IN ('planning', 'active'))",
        )
        .fetch_all(self.r())
        .await?;
        Ok(models
            .iter()
            .map(|model| ariadne_core::models::agent_of(model).to_string())
            .collect())
    }

    /// The version that the process of this session runs, or None for a
    /// custom agent. Each launch writes it.
    pub async fn set_session_agent_version(&self, id: &str, version: Option<&str>) -> Result<()> {
        sqlx::query("UPDATE agent_sessions SET agent_version = ? WHERE id = ?")
            .bind(version)
            .bind(id)
            .execute(self.w())
            .await?;
        Ok(())
    }

    /// The JSON of the last set of agents that a source sent, or None where
    /// this daemon has none.
    pub async fn synced_agent_set(&self) -> Result<Option<String>> {
        Ok(sqlx::query_scalar("SELECT agents FROM synced_agent_set")
            .fetch_optional(self.r())
            .await?)
    }

    /// Keep `agents` as the only set. The store stamps `accepted_at`.
    pub async fn put_synced_agent_set(&self, agents: &str) -> Result<()> {
        sqlx::query(
            "INSERT INTO synced_agent_set (id, agents, accepted_at) VALUES (1, ?, ?)
             ON CONFLICT (id) DO UPDATE SET agents = excluded.agents,
                                           accepted_at = excluded.accepted_at",
        )
        .bind(agents)
        .bind(now())
        .execute(self.w())
        .await?;
        Ok(())
    }

    pub async fn delete_synced_agent_set(&self) -> Result<()> {
        sqlx::query("DELETE FROM synced_agent_set")
            .execute(self.w())
            .await?;
        Ok(())
    }
}
