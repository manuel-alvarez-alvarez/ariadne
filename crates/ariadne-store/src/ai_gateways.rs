//! The OpenAI-compatible AI gateways the user registered (ai-gateways).
use crate::{Result, Store, StoreError, not_found, now};

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct StoredAiGateway {
    pub name: String,
    /// With no trailing slash.
    pub base_url: String,
    pub api_key: Option<String>,
    /// The models the user selected as coding models, in order.
    #[sqlx(json)]
    pub coding_models: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl Store {
    pub async fn list_ai_gateways(&self) -> Result<Vec<StoredAiGateway>> {
        Ok(sqlx::query_as("SELECT * FROM ai_gateways ORDER BY name")
            .fetch_all(self.r())
            .await?)
    }

    pub async fn get_ai_gateway(&self, name: &str) -> Result<StoredAiGateway> {
        sqlx::query_as("SELECT * FROM ai_gateways WHERE name=?")
            .bind(name)
            .fetch_optional(self.r())
            .await?
            .ok_or_else(|| not_found("AI gateway", name))
    }

    /// Add a gateway. An empty key is no key.
    pub async fn create_ai_gateway(
        &self,
        name: &str,
        base_url: &str,
        api_key: Option<&str>,
    ) -> Result<StoredAiGateway> {
        let ts = now();
        sqlx::query_as("INSERT INTO ai_gateways(name, base_url, api_key, created_at, updated_at) VALUES(?,?,NULLIF(?,''),?,?) RETURNING *")
            .bind(name)
            .bind(base_url)
            .bind(api_key)
            .bind(&ts)
            .bind(&ts)
            .fetch_one(self.w())
            .await
            .map_err(|error| match error {
                sqlx::Error::Database(ref cause) if cause.is_unique_violation() => {
                    StoreError::Conflict(format!("AI gateway name already exists: {name}"))
                }
                other => StoreError::Db(other),
            })
    }

    /// Write the address and the key, and add the row where it is absent.
    /// `None` keeps the stored key, and an empty key clears it. The coding
    /// models stay.
    pub async fn update_ai_gateway(
        &self,
        name: &str,
        base_url: &str,
        api_key: Option<&str>,
    ) -> Result<StoredAiGateway> {
        let ts = now();
        Ok(sqlx::query_as("INSERT INTO ai_gateways(name, base_url, api_key, created_at, updated_at) VALUES(?1,?2,NULLIF(?3,''),?4,?4) ON CONFLICT(name) DO UPDATE SET base_url=excluded.base_url, api_key=NULLIF(COALESCE(?3, api_key),''), updated_at=excluded.updated_at RETURNING *")
            .bind(name)
            .bind(base_url)
            .bind(api_key)
            .bind(&ts)
            .fetch_one(self.w())
            .await?)
    }

    /// Replace the coding models of a gateway, in this order.
    pub async fn set_ai_gateway_coding_models(
        &self,
        name: &str,
        models: &[String],
    ) -> Result<StoredAiGateway> {
        sqlx::query_as(
            "UPDATE ai_gateways SET coding_models=?, updated_at=? WHERE name=? RETURNING *",
        )
        .bind(serde_json::json!(models).to_string())
        .bind(now())
        .bind(name)
        .fetch_optional(self.w())
        .await?
        .ok_or_else(|| not_found("AI gateway", name))
    }

    /// Remove a gateway, and answer the row that is gone.
    pub async fn delete_ai_gateway(&self, name: &str) -> Result<StoredAiGateway> {
        sqlx::query_as("DELETE FROM ai_gateways WHERE name=? RETURNING *")
            .bind(name)
            .fetch_optional(self.w())
            .await?
            .ok_or_else(|| not_found("AI gateway", name))
    }
}

impl Store {
    /// The daemon's one default decision model, as (gateway name, model id).
    pub async fn default_decision_model(&self) -> Result<Option<(String, String)>> {
        Ok(
            sqlx::query_as("SELECT gateway, model FROM default_decision_model WHERE id = 1")
                .fetch_optional(self.r())
                .await?,
        )
    }

    /// Replace the default, or clear it. A gateway deletion leaves it intact.
    pub async fn set_default_decision_model(&self, pair: Option<(&str, &str)>) -> Result<()> {
        if let Some((gateway, model)) = pair {
            sqlx::query(
                "INSERT INTO default_decision_model (id, gateway, model) VALUES (1, ?, ?)
                 ON CONFLICT (id) DO UPDATE SET gateway = excluded.gateway, model = excluded.model",
            )
            .bind(gateway)
            .bind(model)
            .execute(self.w())
            .await?;
        } else {
            sqlx::query("DELETE FROM default_decision_model WHERE id = 1")
                .execute(self.w())
                .await?;
        }
        Ok(())
    }
}
