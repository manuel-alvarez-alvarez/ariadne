//! The one AI permission settings row (the-ai-permission-mode): what the user
//! chose.

use crate::{AiPermissionSettings, Result, Store, not_found, now};

/// Every column a write may move; an absent field stays as it was.
#[derive(Debug, Clone, Default)]
pub struct AiPermissionSettingsUpdate {
    pub enabled: Option<bool>,
    pub allow_threshold: Option<f64>,
    pub deny_threshold: Option<f64>,
    /// `Some(None)` clears it.
    pub gateway: Option<Option<String>>,
    /// `Some(None)` clears it.
    pub model: Option<Option<String>>,
}

const COLUMNS: &str = "enabled, allow_threshold, deny_threshold, gateway, model, updated_at";

impl Store {
    /// The AI permission settings as they stand. The row is seeded by the migration,
    /// so every database has one.
    pub async fn ai_permission_settings(&self) -> Result<AiPermissionSettings> {
        sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM ai_permission_settings WHERE id = 1"
        )))
        .fetch_optional(self.r())
        .await?
        .ok_or_else(|| not_found("ai permission settings", "1"))
    }

    /// Move whatever `update` names, and answer the row as it now stands.
    pub async fn update_ai_permission_settings(
        &self,
        update: AiPermissionSettingsUpdate,
    ) -> Result<AiPermissionSettings> {
        sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "UPDATE ai_permission_settings SET
                 enabled = COALESCE(?, enabled),
                 allow_threshold = COALESCE(?, allow_threshold),
                 deny_threshold = COALESCE(?, deny_threshold),
                 gateway = CASE WHEN ? THEN ? ELSE gateway END,
                 model = CASE WHEN ? THEN ? ELSE model END,
                 updated_at = ?
             WHERE id = 1 RETURNING {COLUMNS}"
        )))
        .bind(update.enabled)
        .bind(update.allow_threshold)
        .bind(update.deny_threshold)
        .bind(update.gateway.is_some())
        .bind(update.gateway.flatten())
        .bind(update.model.is_some())
        .bind(update.model.flatten())
        .bind(now())
        .fetch_optional(self.w())
        .await?
        .ok_or_else(|| not_found("ai permission settings", "1"))
    }
}
