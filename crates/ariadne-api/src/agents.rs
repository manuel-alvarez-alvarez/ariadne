//! ACP agent registry and agent configuration DTOs.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// One ACP agent known to the daemon and its latest discovery result.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AcpAgentDto {
    /// Stable id used as the model-id prefix.
    pub id: String,
    /// Program followed by its arguments. Empty for an agent that is not
    /// installed.
    pub command: Vec<String>,
    /// Where the entry came from.
    pub source: AcpAgentSource,
    pub status: AcpAgentStatus,
    pub capabilities: AcpCapabilitiesDto,
    /// One flag for every optional capability that is absent.
    pub degraded: Vec<AcpDegradation>,
    /// Why discovery rejected this agent.
    pub rejection_reason: Option<String>,
    /// The URL of the agent's icon: set on the `[[acp_agents]]` config entry,
    /// else taken from the ACP registry index for its id, or null where
    /// neither names one.
    pub icon: Option<String>,
    /// The name of the index entry, else the id.
    #[serde(default)]
    pub name: String,
    /// The description of the index entry, or null.
    pub description: Option<String>,
    /// How this machine installs the agent, or null where it cannot.
    pub kind: Option<AgentInstallKind>,
    /// The version of the index, or null.
    pub index_version: Option<String>,
    /// What Ariadne installed, or null.
    pub install: Option<AgentInstallDto>,
    /// The version of the index where it is newer than the installed one.
    pub upgrade_version: Option<String>,
    /// True when an unfinished goal or task pins a model of the agent.
    #[serde(default)]
    pub pinned: bool,
    /// The install or upgrade that runs, or that failed last.
    pub operation: Option<AgentOperationDto>,
}

/// How a registry agent installs: a build of its own, an npm package or a
/// Python package.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AgentInstallKind {
    Binary,
    Npx,
    Uvx,
}

impl AgentInstallKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Binary => "binary",
            Self::Npx => "npx",
            Self::Uvx => "uvx",
        }
    }
}

/// The installed version of a registry agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct AgentInstallDto {
    pub version: String,
    pub kind: AgentInstallKind,
    pub installed_at: String,
}

/// One install or upgrade of an agent. A success clears it. A failure stays
/// until the next operation of the agent or the next daemon start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct AgentOperationDto {
    pub action: AgentOperationAction,
    /// The version that the operation installs.
    pub version: String,
    pub state: AgentOperationState,
    pub phase: AgentOperationPhase,
    /// The bytes of the archive so far, or null outside an archive download.
    pub received_bytes: Option<u64>,
    /// The length of the archive, or null where the server gives none.
    pub total_bytes: Option<u64>,
    /// Why the operation failed.
    pub error: Option<String>,
    pub started_at: String,
    pub finished_at: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AgentOperationAction {
    Install,
    Upgrade,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AgentOperationState {
    Running,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AgentOperationPhase {
    Downloading,
    Installing,
    Probing,
}

/// Body of `PUT /v1/acp-agents/installed`: every agent that the source
/// installed, at the version that each host installs too.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct AgentSetDto {
    pub agents: Vec<AgentSetEntryDto>,
}

/// One agent of the set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct AgentSetEntryDto {
    pub id: String,
    pub version: String,
    /// The entry of the ACP registry index at this version, with the
    /// distributions of all platforms.
    #[schema(value_type = Object)]
    pub entry: serde_json::Value,
}

/// How far a host is with the set that it took last. Empty where it has none.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct AgentSetStatusDto {
    /// Each agent of the set, then each removal that waits.
    pub agents: Vec<AgentSetRowDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct AgentSetRowDto {
    pub id: String,
    /// The version of the set, or the installed one of a removal.
    pub version: String,
    pub state: AgentSetState,
    /// Why the agent is `blocked` or `failed`.
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AgentSetState {
    /// The version of the set is installed.
    Installed,
    /// An `[[acp_agents]]` entry of the host holds the id.
    Custom,
    /// The work runs, or waits to run.
    Pending,
    /// The removal waits for a live session of the agent.
    Removing,
    /// The host has no build of the agent, or not its package runner.
    Blocked,
    /// The install or the upgrade failed.
    Failed,
}

/// Where one registry entry came from: an agent of the ACP registry index,
/// or an `[[acp_agents]]` entry of the daemon config.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AcpAgentSource {
    Registry,
    Config,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AcpAgentStatus {
    Ready,
    Rejected,
    /// An agent of the index that Ariadne did not install.
    NotInstalled,
}

/// Required and optional ACP capabilities measured by discovery.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
pub struct AcpCapabilitiesDto {
    pub stdio: bool,
    pub protocol_v1: bool,
    pub session_new: bool,
    pub model: bool,
    pub thought_level: bool,
    pub session_load: bool,
}

/// An optional ACP capability missing from an otherwise usable agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AcpDegradation {
    NoEfforts,
    NoRestartResume,
}

/// How one registry agent is launched, shared by every session that runs on
/// it.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AgentConfigDto {
    /// The id of the agent in the ACP registry (`GET /v1/acp-agents`).
    pub agent_id: String,
    /// Argv flags appended to the agent's registry command on every spawn and
    /// resume.
    pub extra_flags: Vec<String>,
    /// What Ariadne ships for this agent: what restoring the defaults writes
    /// back — a client resets by sending these back as `extra_flags`. An ACP
    /// agent ships with no flags, so this is empty.
    pub default_flags: Vec<String>,
}

/// Body of `PUT /v1/agents/{id}`: the whole new flag list, empty included.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateAgentConfigRequest {
    pub extra_flags: Vec<String>,
}
