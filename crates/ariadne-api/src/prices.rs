//! The token prices of the models of claude, codex and antigravity.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// Response of `GET /v1/prices`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PriceTableDto {
    /// When models.dev was last fetched with success. Null where it never
    /// was.
    #[serde(default)]
    pub fetched_at: Option<String>,
    /// One row for each model, sorted by provider and then by model.
    pub prices: Vec<ModelPriceDto>,
}

/// The price of one model, in USD for each million tokens.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ModelPriceDto {
    /// The provider on models.dev: `anthropic`, `openai` or `google`.
    pub provider: String,
    pub model: String,
    /// Prompt tokens that no cache served.
    pub input: f64,
    /// Prompt tokens that the cache served.
    pub cache_read: f64,
    /// Prompt tokens written to the cache.
    pub cache_write: f64,
    pub output: f64,
    pub source: PriceSource,
}

/// Where the row of a price comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PriceSource {
    /// The snapshot that the daemon ships.
    Snapshot,
    /// A fetch of models.dev.
    Fetch,
}
