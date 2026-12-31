//! REST API data-transfer objects.
//!
//! Single source of truth for wire types: the daemon serializes them, the
//! client deserializes them, utoipa derives the OpenAPI schemas from them.

pub mod agents;
pub mod ai_gateways;
pub mod attention;
pub mod browse;
pub mod dashboards;
pub mod doctor;
pub mod error;
pub mod events;
pub mod explanations;
pub mod fleet;
pub mod goals;
pub mod hosts;
pub mod issues;
pub mod logs;
pub mod messages;
pub mod models;
pub mod permissions;
pub mod plan_documents;
pub mod prices;
pub mod pull_requests;
pub mod repositories;
pub mod sessions;
pub mod skills;
pub mod stream;
pub mod tasks;
pub mod trajectory;
pub mod usage;
pub mod workflows;

use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

/// Response of `GET /v1/health`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct HealthResponse {
    /// Always "ok" when the daemon is able to answer.
    #[schema(example = "ok")]
    pub status: String,
    /// Seconds since the daemon started.
    pub uptime_secs: u64,
    /// The process that answered. A daemon from before this field sends
    /// none: a worker update tells by it whether the service's own process
    /// answers (hosts).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    /// The latest sample of the daemon's machine (hosts). Null before the
    /// first sample, and from a daemon from before this field.
    #[serde(default)]
    pub stats: Option<hosts::HostStatsDto>,
    /// The level of each metric of `stats` against the host limits, with
    /// the settle time applied. Null where `stats` is null.
    #[serde(default)]
    pub pressure: Option<hosts::HostPressureDto>,
}

/// Response of `GET /v1/version`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct VersionResponse {
    #[schema(example = "ariadned")]
    pub name: String,
    #[schema(example = "0.1.0")]
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_repository: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_target: Option<String>,
    /// Managed binary directory on the daemon machine, if the running release matches it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_prefix: Option<String>,
}

/// Keyset pagination query parameters shared by list endpoints.
///
/// Ids are ULIDs (time-sortable), so `after=<last-seen-id>` pages forward in
/// creation order.
#[derive(Debug, Clone, Default, Deserialize, Serialize, IntoParams)]
pub struct Page {
    /// Return items with id greater than this.
    pub after: Option<String>,
    /// Max items to return (default 50, cap 200).
    pub limit: Option<i64>,
}

impl Page {
    pub fn limit(&self) -> i64 {
        self.limit.unwrap_or(50).clamp(1, 200)
    }
}

/// Header carrying the agent-session context on MCP/agent-originated calls.
pub const SESSION_HEADER: &str = "x-ariadne-session";
