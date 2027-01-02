//! Repository DTOs.
//!
//! A repository is a checkout and a base branch. It also supplies the
//! workflow that a new goal runs on where its request does not name one.

use ariadne_core::{ForgeKind, Landing, PermissionMode, SpecificationTool};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct RepositoryDto {
    #[schema(default = false)]
    #[serde(default)]
    pub auto_merge: bool,
    /// The workflow a new goal runs on where its request names none, a name
    /// of the catalog (`GET /v1/workflows`).
    #[schema(example = "develop-review-merge")]
    pub default_workflow: String,
    pub id: String,
    /// Where the finished work of a task goes. A daemon of an older release
    /// sends none.
    #[schema(required = true)]
    #[serde(default)]
    pub landing: Landing,
    /// The tool of the specifications of this repository. A daemon of an
    /// older release sends none.
    #[schema(required = true)]
    #[serde(default)]
    pub specification: SpecificationTool,
    /// Absolute path of the checkout.
    pub path: String,
    pub base_branch: String,
    pub description: Option<String>,
    /// How the ACP permission requests of every session in this checkout are
    /// answered.
    pub permission_mode: PermissionMode,
    /// The forge its remote is on, or null where the checkout has no usable
    /// remote (forge-integration).
    pub forge: Option<ForgeDto>,
    pub created_at: String,
    pub updated_at: String,
}

/// Public hook status. The hook secret is never serialized.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct WebhookDto {
    pub state: String,
    pub url: Option<String>,
    pub error: Option<String>,
    pub last_delivery_at: Option<String>,
    /// Why the last fetch of the repository's requests failed, or null once
    /// one works: what says polling works, where no hook is live.
    #[serde(default)]
    pub fetch_error: Option<String>,
    /// Whether the forge refused the last hook registration for rights: the
    /// account lacks admin rights on the repository, or the forge token lacks
    /// the hook scope. The repository polls, and each timer fetch retries it.
    #[serde(default)]
    pub rights_refused: bool,
}

/// Where the webhook tunnel stands (webhooks-and-tunnel).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TunnelState {
    /// The tunnel is open, and its URL is the hooks' URL.
    Up,
    /// The tunnel should run and does not: the fetch runs on its timer.
    Down,
    /// No tunnel runs: the switch is off, `webhook_public_url` is set, or no
    /// integration is enabled.
    Off,
}

/// The forge settings and the tunnel state, as `GET /v1/forge/tunnel` and
/// `forge_settings_updated` carry them (webhooks-and-tunnel).
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ForgeTunnelDto {
    /// The switch: whether the daemon opens a tunnel.
    pub enabled: bool,
    pub state: TunnelState,
    /// The public URL while the tunnel is up.
    pub url: Option<String>,
    /// The bound webhook listener address the tunnel forwards to.
    #[schema(example = "127.0.0.1:49152")]
    pub listen: Option<String>,
    /// When the tunnel entered its state.
    pub since: String,
    /// Why the last attempt failed, while the tunnel is down.
    pub error: Option<String>,
}

/// `PUT /v1/forge/tunnel`: turn the tunnel on or off.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetTunnelRequest {
    pub enabled: bool,
}

/// The forge a repository's remote is on, and whether Ariadne works with it.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ForgeDto {
    pub webhook: WebhookDto,
    pub kind: ForgeKind,
    /// Lower-cased, like `owner` and `name`.
    #[schema(example = "github.com")]
    pub host: String,
    pub owner: String,
    pub name: String,
    /// The remote it was read off, `origin` where there is one.
    pub remote: String,
    pub enabled: bool,
    /// The account the forge CLI is signed in as, stored on enable.
    pub login: Option<String>,
    /// Whether Ariadne registers a webhook for this repository. Off, the
    /// repository polls on its timer.
    pub webhook_enabled: bool,
    /// Whole minutes between timer fetches, 1 to 60. Null means 5.
    pub poll_interval_minutes: Option<u32>,
}

/// `POST /v1/forge/detect`: the checkout to probe.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DetectForgeRequest {
    /// Absolute path of the checkout to probe.
    #[schema(example = "/home/me/dev/ariadne")]
    pub path: String,
}

/// What `POST /v1/forge/detect` answers: the forge a checkout's remote
/// names, read the same way registration reads it. Null for a checkout with
/// no usable forge remote.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ForgeDetectionDto {
    pub kind: ForgeKind,
    /// Lower-cased, like `owner` and `name`.
    #[schema(example = "github.com")]
    pub host: String,
    pub owner: String,
    pub name: String,
    /// The remote it was read off, `origin` where there is one.
    pub remote: String,
}

/// A change to the forge integration; absent fields stay unchanged.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ForgeUpdate {
    #[serde(default)]
    pub enabled: Option<bool>,
    /// Turn the webhook of this repository on or off.
    #[serde(default)]
    pub webhook: Option<bool>,
    /// Whole minutes between timer fetches, 1 to 60; null resets to the
    /// default. Absent = unchanged.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schema(value_type = Option<u32>, nullable = true)]
    pub poll_interval_minutes: Option<Option<u32>>,
}

fn present<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Option<u32>>, D::Error> {
    Option::<u32>::deserialize(d).map(Some)
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateRepositoryRequest {
    pub auto_merge: Option<bool>,
    /// The workflow a new goal in this repository runs on where its request
    /// names none. Omit for `develop-review-merge`.
    #[serde(default)]
    pub default_workflow: Option<String>,
    /// Absolute path of an existing git work tree.
    #[schema(example = "/home/me/dev/ariadne")]
    pub path: String,
    /// Omit for the repo's currently checked-out branch.
    pub base_branch: Option<String>,
    pub description: Option<String>,
    /// Omit for `auto`.
    #[serde(default)]
    pub permission_mode: Option<PermissionMode>,
    /// Omit for `merge`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<Landing>)]
    pub landing: Option<String>,
    /// Omit for `openspec`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<SpecificationTool>)]
    pub specification: Option<String>,
    /// The forge integration to set up once the remote is detected.
    #[serde(default)]
    pub forge: Option<ForgeUpdate>,
}

/// A clone of a forge repository into `~/workspace/<name>` of the daemon's
/// user, and its registration. A host takes it from the sync of a
/// repository it has no checkout of (hosts, "Clone of a missing repository").
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CloneRepositoryRequest {
    /// The Git remote URL to clone from. It must name the forge repository
    /// below, over the network: no local path or `file://` URL.
    #[schema(example = "git@github.com:acme/widgets.git")]
    pub url: String,
    /// The branch to check out and register.
    pub base_branch: String,
    /// The forge host of the repository, such as `github.com`.
    pub forge_host: String,
    pub owner: String,
    /// The repository name: the last part of the destination.
    pub name: String,
    /// `known_hosts` lines for the SSH host of `url`. Only the clone and the
    /// later fetches of its checkout trust them, through
    /// `.git/ariadne-known-hosts` and `core.sshCommand`. The daemon writes no
    /// `known_hosts` file of the user.
    #[serde(default)]
    pub known_hosts: Option<String>,
    /// Omit for `merge`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<Landing>)]
    pub landing: Option<String>,
    /// Omit for `openspec`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<SpecificationTool>)]
    pub specification: Option<String>,
}

/// Partial update; absent fields stay unchanged.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateRepositoryRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_merge: Option<bool>,
    /// Absent = unchanged.
    #[serde(default)]
    pub default_workflow: Option<String>,
    pub path: Option<String>,
    pub base_branch: Option<String>,
    /// New description, or empty to clear it. Absent = unchanged.
    pub description: Option<String>,
    /// Absent = unchanged.
    #[serde(default)]
    pub permission_mode: Option<PermissionMode>,
    /// Absent = unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<Landing>)]
    pub landing: Option<String>,
    /// Absent = unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<SpecificationTool>)]
    pub specification: Option<String>,
    /// Absent = unchanged.
    #[serde(default)]
    pub forge: Option<ForgeUpdate>,
}
