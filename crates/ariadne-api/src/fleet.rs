//! The fleet state: what a source daemon tells each host about its hosts,
//! goals and tasks (daemon-link, part C).
use ariadne_core::{GoalStatus, TaskStatus};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::hosts::{HostColor, HostKind, HostStatus, PressureLevel, SyncState};

/// The capability of `GET /v1/remote-tasks/protocol` of a host that takes
/// `PUT /v1/fleet`.
pub const FLEET_STATE: &str = "fleet-state-v1";

/// The source daemon that pushed a fleet state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct FleetSourceDto {
    pub daemon_id: String,
    pub version: String,
}

/// One host as the source sees it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct FleetHostDto {
    pub name: String,
    pub kind: HostKind,
    pub status: HostStatus,
    pub color: Option<HostColor>,
    pub icon: Option<String>,
    pub held: bool,
    pub held_reason: Option<String>,
    /// The worst pressure level, or null while the host reports none.
    pub pressure: Option<PressureLevel>,
    pub sync_state: SyncState,
}

/// One open goal of the source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct FleetGoalDto {
    pub id: String,
    pub title: String,
    pub status: GoalStatus,
}

/// One task of the source, and the host that runs it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct FleetTaskDto {
    pub id: String,
    pub goal_id: Option<String>,
    pub title: String,
    pub status: TaskStatus,
    /// The host that runs the task as the source names it: `local` for the
    /// source.
    pub host: String,
}

/// The whole fleet state of one source, read-only on the host.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct FleetStateDto {
    pub source: FleetSourceDto,
    /// Grows by one with each new content of the source, and survives its
    /// restart: a newer state has a higher revision.
    pub revision: u64,
    /// The name that the source gives the receiving host.
    pub you: String,
    pub hosts: Vec<FleetHostDto>,
    pub goals: Vec<FleetGoalDto>,
    pub tasks: Vec<FleetTaskDto>,
    /// True where a goal or a task was left out for the size limit.
    pub truncated: bool,
}

/// A fleet state with the time at which the host received it. The source
/// does not send `received_at`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ReceivedFleetStateDto {
    #[serde(flatten)]
    pub state: FleetStateDto,
    /// When the host received this revision, as RFC 3339.
    pub received_at: String,
}

/// The answer of `GET /v1/fleet`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct FleetStatesResponse {
    /// One state for each source daemon, sorted by its daemon ID.
    pub states: Vec<ReceivedFleetStateDto>,
}
