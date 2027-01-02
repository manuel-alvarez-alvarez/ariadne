//! Token-usage DTOs: the counters every entity that spends tokens is read
//! with.
//!
//! One shape, wherever it appears — a session's own, a task's column agents,
//! a tree of tasks — so a reader that can render one can render all
//! of them.

use ariadne_core::TokenUsage;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// Tokens spent, as the agents' own transcripts report them, and their cost.
///
/// A counter is always present and always a number: nothing reported is zero,
/// not null. Only the cost can be null.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct TokenUsageDto {
    /// Prompt tokens, cache reads and cache writes included.
    pub input_tokens: u64,
    /// The subset of `input_tokens` served from the prompt cache, so never
    /// added to it.
    pub cached_input_tokens: u64,
    /// The subset of `input_tokens` written to the prompt cache, so never
    /// added to it. No cache read is counted here.
    #[serde(default)]
    #[schema(required = true)]
    pub cache_write_input_tokens: u64,
    /// Completion tokens, thinking and reasoning included.
    pub output_tokens: u64,
    /// The cost in USD: what the agent reported, else what the tokens cost at
    /// the prices of the time. Null where no part has a cost; a total adds
    /// only the parts that have one.
    #[serde(default)]
    #[schema(required = true)]
    pub cost_usd: Option<f64>,
    /// Whether a part of `cost_usd` was computed after the fact, for usage
    /// from before the daemon kept costs.
    #[serde(default)]
    #[schema(required = true)]
    pub cost_estimated: bool,
}

impl From<TokenUsage> for TokenUsageDto {
    fn from(usage: TokenUsage) -> Self {
        Self {
            input_tokens: usage.input_tokens,
            cached_input_tokens: usage.cached_input_tokens,
            cache_write_input_tokens: usage.cache_write_input_tokens,
            output_tokens: usage.output_tokens,
            cost_usd: usage.cost_usd,
            cost_estimated: usage.cost_estimated,
        }
    }
}
