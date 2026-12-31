//! AI gateway DTOs (ai-gateways).
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// One OpenAI-compatible AI gateway. The key itself never leaves the daemon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct AiGatewayDto {
    pub name: String,
    /// The address the API paths are added to, with no trailing slash.
    pub base_url: String,
    /// Whether the gateway has a key.
    pub api_key_set: bool,
    /// The ids of the models selected as coding models, in stored order.
    #[serde(default)]
    #[schema(required = true)]
    pub coding_models: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// Body of `POST /v1/ai-gateways`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateAiGatewayRequest {
    /// Letters, digits, `-` and `_`.
    pub name: String,
    /// An `http` or `https` URL, for example `http://127.0.0.1:8000/v1`.
    pub base_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
}

/// Body of `PUT /v1/ai-gateways/{name}`: the whole row.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateAiGatewayRequest {
    pub base_url: String,
    /// Absent keeps the stored key. An empty string clears it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
}

/// Body of `PUT /v1/ai-gateways/{name}/coding-models`: the whole list.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetCodingModelsRequest {
    pub models: Vec<String>,
    /// Store the list without a read of the gateway. A daemon sets it on the
    /// list that it pushes to its hosts, because it checked the list itself.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub synced: bool,
}

/// One model a gateway lists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct AiGatewayModelDto {
    pub id: String,
    /// The gateway's own `model_type`; null where it gives none.
    #[schema(required = true)]
    pub model_type: Option<String>,
    /// Whether `model_type` is `decision`.
    pub decision: bool,
    /// Every other field the gateway gives the model, as it gives it.
    #[serde(default)]
    #[schema(required = true)]
    pub details: BTreeMap<String, serde_json::Value>,
}

/// Body of `GET /v1/ai-gateways/{name}/models`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AiGatewayModelsResponse {
    pub items: Vec<AiGatewayModelDto>,
}

/// Default decision model. Both fields are null when no default is set.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DecisionModelDto {
    #[serde(deserialize_with = "Deserialize::deserialize")]
    #[schema(required = true)]
    pub gateway: Option<String>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    #[schema(required = true)]
    pub model: Option<String>,
}

impl From<Option<(String, String)>> for DecisionModelDto {
    fn from(pair: Option<(String, String)>) -> Self {
        match pair {
            Some((gateway, model)) => Self {
                gateway: Some(gateway),
                model: Some(model),
            },
            None => Self::default(),
        }
    }
}
