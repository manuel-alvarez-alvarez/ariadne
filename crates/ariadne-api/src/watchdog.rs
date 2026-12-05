//! Watchdog wire contracts (042).
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct IncidentDto {
    pub id: String,
    pub kind: String,
    pub subject: serde_json::Value,
    pub fold_key: String,
    pub count: i64,
    pub first_seen_at: String,
    pub last_seen_at: String,
    pub evidence: serde_json::Value,
    pub state: String,
    pub disposition: Option<String>,
    pub deadline_at: String,
    pub told_at: Option<String>,
    pub with_user_at: Option<String>,
    pub closed_at: Option<String>,
    pub close_reason: Option<String>,
    pub answered_by: Option<String>,
    pub summary: Option<String>,
    pub required_action: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ActionDto {
    pub id: String,
    pub incident_id: Option<String>,
    pub action: String,
    pub subject: serde_json::Value,
    pub arguments: serde_json::Value,
    pub outcome: String,
    pub reason: Option<String>,
    pub at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct NotesDto {
    pub body: String,
    pub updated_at: String,
    pub updated_by: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct MuteDto {
    pub id: String,
    pub location: String,
    pub reason: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct WatchdogDto {
    pub enabled: bool,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// Seconds a task may wait on a held host before the daemon records
    /// `task_held_wait`. A daemon older than the key sends none, and reads
    /// as the default.
    #[serde(default = "default_held_wait_secs")]
    pub held_wait_secs: i64,
    pub state: String,
    pub session_id: Option<String>,
    pub open_incidents: i64,
}
/// The default of `held_wait_secs`: ten minutes (042 rule 106).
pub const DEFAULT_HELD_WAIT_SECS: i64 = 600;
fn default_held_wait_secs() -> i64 {
    DEFAULT_HELD_WAIT_SECS
}
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
pub struct UpdateWatchdogRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Omit to keep the effort; null selects the model's automatic effort.
    #[serde(
        default,
        deserialize_with = "present_effort",
        skip_serializing_if = "Option::is_none"
    )]
    #[schema(value_type = Option<String>, nullable = true)]
    pub effort: Option<Option<String>>,
    /// Seconds a task may wait on a held host, from 60 to 86400.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub held_wait_secs: Option<i64>,
}

fn present_effort<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(d).map(Some)
}
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct WriteNotesRequest {
    pub body: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct IncidentsResponse {
    pub incidents: Vec<IncidentDto>,
}
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct IncidentDetailDto {
    #[serde(flatten)]
    pub incident: IncidentDto,
    pub actions: Vec<ActionDto>,
}
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct MutesResponse {
    pub mutes: Vec<MuteDto>,
}
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
pub struct IncidentQuery {
    pub state: Option<String>,
    pub kind: Option<String>,
    pub limit: Option<i64>,
}

/// The session evidence available to the watchdog, without the full transcript.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct WatchdogSessionDto {
    pub id: String,
    pub seat: Option<ariadne_core::Seat>,
    pub status: ariadne_core::SessionStatus,
    pub model: String,
    pub goal_id: Option<String>,
    pub task_id: Option<String>,
    pub step: Option<String>,
    pub attention_reason: Option<ariadne_core::AttentionReason>,
    pub last_activity_at: Option<String>,
    pub context_used: Option<u64>,
    pub context_size: Option<u64>,
    /// At most 2,000 characters, enclosed in an untrusted data fence.
    pub last_turn: String,
}
