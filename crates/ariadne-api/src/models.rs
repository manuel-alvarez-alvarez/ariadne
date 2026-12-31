//! Model catalog DTOs.

use ariadne_core::models::ModelRank;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// One thing an agent can be pinned to, as served by `GET /v1/models`: a
/// registry agent on a model discovery found it offering
/// (`claude-acp:claude-opus-5`). Every entry names both halves — there
/// is no bare-agent entry, because a model is required wherever an agent is
/// pinned.
///
/// The id is what a request writes as its `model`, whole. `agent_id` is its
/// registry prefix. Discovery supplies the description and efforts.
/// The user sets the enabled flag and optional rank independently.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ModelDto {
    #[schema(example = "claude-acp:claude-opus-5")]
    pub id: String,
    /// Stable registry agent id.
    pub agent_id: String,
    /// One line about the model, which is what a picker shows beside the id.
    pub description: Option<String>,
    /// The reasoning efforts this entry can be run at, cheapest first; empty
    /// where the model takes none, or where nothing knows what it takes.
    pub efforts: Vec<EffortDto>,
    /// Whether an agent can be staffed on this entry. Every model is enabled
    /// until the user turns it off; a disabled one stays in the catalog,
    /// where it is shown as off and refused as a pin.
    pub enabled: bool,
    /// The user-set rank, or `null` when the model is unranked. A gateway
    /// row always has the rank `local`.
    pub rank: Option<ModelRank>,
    /// The AI gateway that serves the model (ai-gateways). Absent on every
    /// other row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gateway: Option<String>,
}

/// Body of `PUT /v1/models/rank`. The id can contain colons and slashes.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SetModelRankRequest {
    /// The entry, as `GET /v1/models` spells its `id`.
    pub id: String,
    /// The new rank. `null` clears it.
    pub rank: Option<ModelRank>,
}

/// Body of `PUT /v1/models/enabled`: one model of the catalog, turned on or
/// off.
///
/// The id is a field rather than a path segment because a model id carries
/// `:` and often `/` (`opencode:anthropic/claude-sonnet-4`) — which is a
/// path of its own, not a segment of one.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SetModelEnabledRequest {
    /// The entry, as `GET /v1/models` spells its `id`.
    #[schema(example = "claude-acp:claude-opus-5")]
    pub id: String,
    /// What it becomes.
    pub enabled: bool,
}

/// One reasoning effort an entry can be run at: the name it is passed by, and
/// what spending it buys.
///
/// At most one effort of a model is the `default`: what its agent runs it at
/// when a task pins no effort at all. None of them are where the agent has no
/// default to name.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct EffortDto {
    #[schema(example = "high")]
    pub id: String,
    /// What spending this effort buys, where the agent describes it. `null`
    /// where nothing knows.
    pub description: Option<String>,
    /// Whether this is what the agent runs the model at when none is passed.
    pub default: bool,
}

/// Body of `PUT /v1/models/sync`: the ranks and disabled flags another daemon
/// pushes (hosts). Unlike the two routes above, it takes an id that this
/// daemon's catalog does not carry: the entry waits for the model to appear.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SyncModelsRequest {
    pub models: Vec<SyncModelEntry>,
}

/// One model of a [`SyncModelsRequest`]. A field that is absent stays as it is.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SyncModelEntry {
    pub id: String,
    /// The new rank; `null` clears it. Absent = unchanged.
    #[serde(
        default,
        deserialize_with = "present_rank",
        skip_serializing_if = "Option::is_none"
    )]
    #[schema(value_type = Option<ModelRank>, nullable = true)]
    pub rank: Option<Option<ModelRank>>,
    /// Whether the model is on. Absent = unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
}

/// Body of `PUT /v1/models/batch`: ranks and enabled flags for several
/// models, applied together. Like the sync push it takes ids that this
/// daemon's catalog does not carry — a model only a remote host discovered.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct BatchUpdateModelsRequest {
    /// One entry per model, as `<agent>:<model>`. Must not be empty.
    pub models: Vec<SyncModelEntry>,
}

/// Answer of `PUT /v1/models/batch`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BatchUpdateModelsResponse {
    /// The resulting state of each requested model, in request order.
    pub models: Vec<UpdatedModelDto>,
}

/// The stored state of one model after a batch.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct UpdatedModelDto {
    pub id: String,
    pub enabled: bool,
    /// The user-set rank, or `null` when unranked.
    #[schema(required = true, nullable = true)]
    pub rank: Option<ModelRank>,
}

/// The ranking of the unranked models by the default decision model: how far
/// it is, or how the last one ended.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ModelRankingDto {
    /// Whether questions are still open.
    pub running: bool,
    /// How many models had no rank when it started.
    pub total: usize,
    /// How many of them have a rank now.
    pub ranked: usize,
    /// The ids of the models that got no rank: the decision model failed, did
    /// not answer in time or gave an invalid answer.
    pub failed: Vec<String>,
}

fn present_rank<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<Option<ModelRank>>, D::Error> {
    Option::<ModelRank>::deserialize(d).map(Some)
}
