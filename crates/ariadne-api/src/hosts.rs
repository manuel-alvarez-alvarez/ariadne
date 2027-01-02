//! Host DTOs (hosts).
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// How a host is reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum HostKind {
    /// The daemon answering this request.
    Local,
    /// An `http://` address or a socket path the client reaches directly.
    Direct,
    /// A daemon reached through an SSH forward.
    Ssh,
}

/// Whether a client can use a host's endpoint now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum HostStatus {
    Ready,
    Connecting,
    Down,
}

/// A host's optional colour override.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum HostColor {
    Red,
    Orange,
    Amber,
    Green,
    Teal,
    Blue,
    Violet,
    Pink,
}

/// One host a client can address: this daemon, or one the database stores.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct HostDto {
    pub name: String,
    pub color: Option<HostColor>,
    pub icon: Option<String>,
    pub kind: HostKind,
    /// The address a client on this machine uses. For an `ssh` host it is
    /// null until a forward is up.
    pub endpoint: Option<String>,
    pub status: HostStatus,
    /// Why the host is down, when it is.
    pub error: Option<String>,
    /// The far daemon's address, for an `ssh` host with one configured.
    pub remote: Option<String>,
    /// How far the host has taken this daemon's catalogs and settings.
    pub sync: HostSyncDto,
    /// The latest sample of the host's machine. Null while the host is not
    /// `ready`, and for a host whose daemon sends no stats.
    #[serde(default)]
    pub stats: Option<HostStatsDto>,
    /// The level of each metric of `stats` against the host limits. Null
    /// where `stats` is null.
    #[serde(default)]
    pub pressure: Option<HostPressureDto>,
    /// True while `pressure.level` is `hold`: the host starts no new task
    /// and no next column.
    #[serde(default)]
    pub held: bool,
    /// The metrics that hold the host, with their values, for example
    /// "memory 92 %". Null while the host is not held.
    #[serde(default)]
    pub held_reason: Option<String>,
}

/// One sample of a host's machine (hosts).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct HostStatsDto {
    /// When the sample was taken, as RFC 3339.
    pub sampled_at: String,
    /// The CPU use of all cores since the sample before, from 0 to 100.
    pub cpu_percent: f64,
    /// The 1-minute load average divided by `cores`.
    pub load_per_core: f64,
    /// The logical cores of the machine.
    pub cores: u32,
    /// The memory in use, from the available memory: `100 × (total −
    /// available) / total`.
    pub memory_used_percent: f64,
    pub memory_total_bytes: u64,
    pub memory_available_bytes: u64,
    pub swap_used_bytes: u64,
    /// The free space of the volume that holds the Ariadne home, for an
    /// unprivileged user.
    pub disk_free_bytes: u64,
    pub disk_total_bytes: u64,
}

/// The level of one metric against its limits.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum PressureLevel {
    /// Below the warn level, or no level is set.
    #[default]
    Ok,
    /// At or past the warn level.
    Warn,
    /// At or past the hold level, or not yet below it for the settle time.
    Hold,
}

/// The level of each metric of a host's stats, and the worst of them (hosts).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct HostPressureDto {
    /// The worst level of the five metrics.
    pub level: PressureLevel,
    pub cpu: PressureLevel,
    pub load: PressureLevel,
    pub memory: PressureLevel,
    pub swap: PressureLevel,
    pub disk: PressureLevel,
}

impl HostPressureDto {
    /// The names of the metrics at `hold`, with no value, for example
    /// "memory, disk". `None` where no metric is at `hold`.
    pub fn held_metrics(&self) -> Option<String> {
        let held: Vec<&str> = [
            (self.memory, "memory"),
            (self.load, "load"),
            (self.disk, "disk"),
            (self.swap, "swap"),
            (self.cpu, "cpu"),
        ]
        .into_iter()
        .filter(|(level, _)| *level == PressureLevel::Hold)
        .map(|(_, name)| name)
        .collect();
        (!held.is_empty()).then(|| held.join(", "))
    }

    /// The metrics at `hold`, each with its value in `stats`, for example
    /// "memory 92 %". `None` where no metric is at `hold`.
    pub fn held_reason(&self, stats: &HostStatsDto) -> Option<String> {
        const GB: f64 = 1024.0 * 1024.0 * 1024.0;
        let held = [
            (
                self.memory,
                format!("memory {:.0} %", stats.memory_used_percent),
            ),
            (
                self.load,
                format!("load {:.2} per core", stats.load_per_core),
            ),
            (
                self.disk,
                format!("disk {:.1} GB free", stats.disk_free_bytes as f64 / GB),
            ),
            (
                self.swap,
                format!("swap {:.1} GB used", stats.swap_used_bytes as f64 / GB),
            ),
            (self.cpu, format!("cpu {:.0} %", stats.cpu_percent)),
        ]
        .into_iter()
        .filter(|(level, _)| *level == PressureLevel::Hold)
        .map(|(_, text)| text)
        .collect::<Vec<_>>();
        (!held.is_empty()).then(|| held.join(", "))
    }
}

/// The warn and hold levels of one metric. A level that is null, or not
/// given, is not checked.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct HostLimitDto {
    pub warn: Option<f64>,
    pub hold: Option<f64>,
}

impl HostLimitDto {
    const fn levels(warn: Option<f64>, hold: Option<f64>) -> Self {
        Self { warn, hold }
    }
}

/// The one global set of host limits (hosts), in the `host_limits` section of
/// the settings file. A metric that is not given keeps its default levels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct HostLimitsDto {
    /// CPU use in %, at or over. Warn 80, hold 90.
    pub cpu_percent: HostLimitDto,
    /// The 1-minute load per logical core, at or over. No level by default:
    /// the load also counts threads that wait on the disk, so it can be high
    /// while the CPU is idle.
    pub load_per_core: HostLimitDto,
    /// Memory used in %, at or over. Warn 85, hold 95.
    pub memory_percent: HostLimitDto,
    /// Swap used in GB, over. Warn 1, no hold.
    pub swap_used_gb: HostLimitDto,
    /// Free disk in GB, under. Warn 20, hold 5.
    pub disk_free_gb: HostLimitDto,
}

impl Default for HostLimitsDto {
    fn default() -> Self {
        Self {
            cpu_percent: HostLimitDto::levels(Some(80.0), Some(90.0)),
            load_per_core: HostLimitDto::levels(None, None),
            memory_percent: HostLimitDto::levels(Some(85.0), Some(95.0)),
            swap_used_gb: HostLimitDto::levels(Some(1.0), None),
            disk_free_gb: HostLimitDto::levels(Some(20.0), Some(5.0)),
        }
    }
}

/// Whether a host holds what this daemon last pushed to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SyncState {
    /// Every local change has reached the host.
    InSync,
    /// A change waits for the host, or a push is under way.
    Pending,
    /// The last push failed. It is tried again while the host is `ready`.
    Failed,
    /// Configuration is saved and waits for an idle restart.
    PendingRestart,
}

/// The sync of one host (hosts).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct HostSyncDto {
    pub state: SyncState,
    /// Why the last push failed, when it did.
    pub error: Option<String>,
    /// The local repositories that have no checkout of the same forge
    /// repository on the host. Nothing is registered for them.
    pub missing_repositories: Vec<MissingRepositoryDto>,
    /// How many local learned permissions are not pushed, because the host
    /// has no checkout of their repository.
    pub skipped_permissions: u32,
    #[serde(default)]
    pub skipped_agents: Vec<SkippedAgentDto>,
    /// Each push that failed and is not repaired yet, and each skill warning
    /// of a host that is `in_sync`.
    #[serde(default)]
    pub problems: Vec<SyncProblemDto>,
    /// When the sync last changed to `in_sync`, as RFC 3339. Null where it
    /// never did.
    #[serde(default)]
    pub last_in_sync_at: Option<String>,
    /// When the failed pushes are next tried, as RFC 3339. Null while the
    /// state is not `failed`.
    #[serde(default)]
    pub next_retry_at: Option<String>,
}

/// What a sync problem is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SyncProblemKind {
    /// A push the host did not take.
    Failure,
    /// A push that landed with a warning, such as a skill link to a file
    /// outside the skill.
    Warning,
}

/// One problem of the sync of a host (hosts).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SyncProblemDto {
    pub kind: SyncProblemKind,
    /// What the push is about, for example `skill coding` or
    /// `repository owner/name`.
    pub item: String,
    /// What went wrong, with no item prefix.
    pub message: String,
    /// When the problem last occurred, as RFC 3339.
    pub at: String,
    /// How many pushes of the item failed in a row. A warning has 0.
    pub attempts: u32,
}

impl HostSyncDto {
    /// A sync with nothing to push and nothing missing.
    pub fn in_sync() -> Self {
        Self {
            state: SyncState::InSync,
            error: None,
            missing_repositories: Vec::new(),
            skipped_permissions: 0,
            skipped_agents: Vec::new(),
            problems: Vec::new(),
            last_in_sync_at: None,
            next_retry_at: None,
        }
    }
}

/// A local repository a host has no checkout of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct MissingRepositoryDto {
    /// The local repository's id.
    pub id: String,
    /// `owner/repo` on its forge; null for a repository with no forge.
    pub forge: Option<String>,
}

/// An SSH worker installation request. SSH uses the daemon user's keys and config.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetupRequest {
    pub ssh: String,
    pub remote: Option<String>,
    #[serde(default)]
    pub source: BinarySource,
    /// Selected registry agent IDs and forge tooling. Omission preserves binary-only setup.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<SetupTools>,
    /// Source credential references only: `codex` and `github`. Never send credential values.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub credentials: Vec<String>,
    /// Selected source repository IDs and absolute destination paths on the worker.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub repositories: std::collections::BTreeMap<String, String>,
}

/// Explicit updates use the selected worker's saved SSH connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<BinarySource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<SetupTools>,
}

/// The worker's explicit maintenance hold and drain state.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct MaintenanceDto {
    pub active: bool,
    pub ready: bool,
}

/// Binaries on the daemon machine, or assets from an explicitly selected release.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum BinarySource {
    #[default]
    Daemon,
    Local {
        cli: String,
        daemon: String,
    },
    Release {
        repository: String,
        tag: String,
    },
    /// A release upgrade of the daemon already running on a saved SSH host.
    InstalledRelease {
        repository: String,
        tag: String,
        current: String,
        prefix: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SetupState {
    Pending,
    Running,
    Incomplete,
    Failed,
    Complete,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SetupStep {
    pub name: String,
    pub complete: bool,
    pub error: Option<String>,
    /// What the step does, in plain words.
    #[serde(default)]
    #[schema(required = true)]
    pub title: String,
    /// The work the user does by hand when the step waits for it. It is the
    /// same as the `manual` of the plan item of this step.
    #[serde(default)]
    #[schema(required = true)]
    pub manual: Option<ManualAction>,
    /// Who does the step's item: `skipped` when the user skipped it, else
    /// `manual` when `manual` is set, `already_present`
    /// when the step succeeded and installed nothing, else `ariadne_installs`.
    /// Null in a response from a daemon without groups.
    #[serde(default)]
    #[schema(required = true)]
    pub group: Option<SetupGroup>,
    /// The user skipped the step after it failed. The step keeps its error
    /// and its manual action, and setup goes on past it.
    #[serde(default)]
    #[schema(required = true)]
    pub skipped: bool,
}

/// Who installs one item of a setup on the new machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SetupGroup {
    /// Ariadne installs or copies the item during setup.
    AriadneInstalls,
    /// The item is already on the new machine. Nobody installs it.
    AlreadyPresent,
    /// The user installs or signs in by hand on the new machine.
    Manual,
    /// The step failed and the user skipped it. Setup goes on without the item.
    Skipped,
}

/// Work the user does by hand on the new machine. It never holds a credential value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ManualAction {
    /// Why Ariadne cannot do this, and what to do, in plain words.
    pub reason: String,
    /// The exact command to run on the new machine, or null where no command exists.
    pub command: Option<String>,
}

/// Durable setup progress. No credential values are accepted or returned.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SetupDto {
    pub name: String,
    pub state: SetupState,
    pub steps: Vec<SetupStep>,
}

/// Which kind of saved operation a [`HostSetupDto`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SetupOperation {
    Setup,
    Update,
}

/// One saved setup or update. Credential references and values never appear.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct HostSetupDto {
    pub name: String,
    pub operation: SetupOperation,
    pub ssh: String,
    pub state: SetupState,
    pub steps: Vec<SetupStep>,
    pub tools: Option<SetupTools>,
}

/// Settings shared between machines. Worker locations never enter this payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PortableConfigDto {
    pub delete_merged_branches: bool,
    pub delete_merged_worktrees: bool,
    pub auto_switch: bool,
    pub exhausted_patterns: Vec<String>,
    pub log_filter: String,
    pub telemetry_samples_days: i64,
    pub telemetry_logs_days: i64,
    pub telemetry_rollups_days: i64,
    pub acp_registry_url: String,
    pub acp_agents: Vec<PortableAgentDto>,
    /// Only explicitly configured flags participate in synchronization.
    pub agent_flags: std::collections::BTreeMap<String, Vec<String>>,
    /// The host limits. Always sent; the defaults where left out.
    #[serde(default)]
    pub host_limits: HostLimitsDto,
    /// The most agents at work on one host for tasks and requests. 0 is no
    /// limit. Left out, each host uses half of its logical cores, and at
    /// least 2. A worker of an older version refuses the field, so it is
    /// sent only where it is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_agent_limit: Option<u32>,
    /// Whether a failed session gets an advisory diagnosis
    /// (advisory-failure-diagnosis).
    #[serde(default)]
    pub ai_failure_diagnosis: bool,
}

/// An agent command, keyed by its stable registry identifier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PortableAgentDto {
    pub id: String,
    pub command: Vec<String>,
    /// Optional icon URL configured on the agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

/// What a daemon holds of each setting a source syncs to it: a digest for
/// each item key, and one for the whole (daemon-link, "Digest route", "Digest
/// of all items").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SyncDigestDto {
    /// The format of the digests. A source that does not know it pushes
    /// everything.
    pub format: u32,
    /// The lowercase hex SHA-256 of the keys and digests in key order.
    pub digest: String,
    /// The digest of each item, by key.
    pub items: std::collections::BTreeMap<String, String>,
}

/// An agent whose command is unavailable on the worker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SkippedAgentDto {
    pub id: String,
    pub command: String,
}

/// The worker's effective live settings and pending registry changes.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ConfigSyncDto {
    pub state: SyncState,
    pub error: Option<String>,
    pub configuration: PortableConfigDto,
    #[serde(default)]
    pub skipped_agents: Vec<SkippedAgentDto>,
}

/// Programs required on the worker. Git is always required when this section is present.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetupTools {
    #[serde(default)]
    pub agents: Vec<String>,
    #[serde(default)]
    pub github: bool,
}

/// Read-only inspection needs only an account with noninteractive SSH access.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct InspectRequest {
    pub ssh: String,
}

/// A capability or prerequisite. Reports contain guidance, never command output.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SetupCheck {
    pub id: String,
    pub satisfied: bool,
    pub missing: String,
    pub resolution: String,
    pub recheck: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct InspectionDto {
    pub binaries: InspectedBinaries,
    pub target: String,
    pub checks: Vec<SetupCheck>,
    /// The installed agents that have a kind for the inspected machine.
    pub supported_agents: Vec<String>,
    pub supported_credentials: Vec<String>,
    /// The installed agents of this daemon, then its custom entries.
    #[serde(default)]
    #[schema(required = true)]
    pub agents: Vec<InspectedAgent>,
    /// Who installs GitHub CLI on the inspected machine.
    #[serde(default = "github_unknown")]
    #[schema(required = true)]
    pub github: InspectedGithub,
    /// Each sign-in that a setup request can name in `credentials`.
    #[serde(default)]
    #[schema(required = true)]
    pub sign_ins: Vec<SignIn>,
    /// What the inspected machine lacks that no selection needs: a setup can
    /// go on without it.
    #[serde(default)]
    #[schema(required = true)]
    pub warnings: Vec<String>,
}

/// The method used to install this daemon's version on the inspected machine.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum BinaryMethod {
    Release,
    SourceBuild,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct InspectedBinaries {
    pub method: BinaryMethod,
    pub version: String,
    pub tag: Option<String>,
    pub commit: Option<String>,
    pub uncommitted: bool,
}

/// One agent that setup can prepare the inspected machine for (agent-install).
/// Setup installs what the agent needs there, and the sync installs the agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct InspectedAgent {
    pub id: String,
    /// The display name.
    pub name: String,
    /// Whether this daemon can run the agent on its own machine now.
    pub on_this_machine: bool,
    /// Who installs what the agent needs on the inspected machine.
    pub group: SetupGroup,
    pub manual: Option<ManualAction>,
    /// The `id` of the `sign_ins` entry the agent uses, or null.
    pub sign_in: Option<String>,
}

/// GitHub CLI on the inspected machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct InspectedGithub {
    pub group: SetupGroup,
    pub manual: Option<ManualAction>,
}

/// The value an older daemon's inspection, which has no `github`, reads as.
fn github_unknown() -> InspectedGithub {
    InspectedGithub {
        group: SetupGroup::Manual,
        manual: None,
    }
}

/// A sign-in service. It never carries a credential value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SignIn {
    /// The reference a setup request names in `credentials`.
    pub id: String,
    pub name: String,
    /// Whether Ariadne can copy this sign-in from this machine.
    pub copy_supported: bool,
    /// The command that signs in on the new machine, or null where none exists.
    pub command: Option<String>,
}

/// One thing that a setup request causes, and who does it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct PlanItem {
    /// The name of the progress step that does the item.
    pub id: String,
    pub title: String,
    pub group: SetupGroup,
    /// What happens, in plain words.
    pub detail: String,
    /// The work by hand, for an item in the `manual` group. Null otherwise.
    pub manual: Option<ManualAction>,
}

/// Review of selected actions. Inspection and review never persist an operation.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SetupReviewDto {
    pub inspection: InspectionDto,
    pub actions: Vec<String>,
    pub prerequisites: Vec<SetupCheck>,
    pub preserved: Vec<String>,
    /// One item for each thing that the request causes, each in one group.
    #[serde(default)]
    #[schema(required = true)]
    pub plan: Vec<PlanItem>,
}
