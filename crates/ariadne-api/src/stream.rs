//! Domain events streamed by `GET /v1/events/stream`.
//!
//! Events are *fat*: each one carries the full updated DTO so a client can
//! patch its state without a refetch. There is no replay — a client that
//! (re)connects bootstraps over REST and then follows the stream. Besides the
//! [`DomainEvent`] kinds there are two control events: `heartbeat`
//! ([`HeartbeatDto`]), which says the daemon is still there and which daemon
//! it is, and `resync` ([`ResyncDto`]), sent when a connection has lost
//! events.

use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::ai_gateways::{AiGatewayDto, DecisionModelDto};
use crate::dashboards::DashboardDto;
use crate::events::AgentEventSummaryDto;
use crate::goals::GoalDto;
use crate::hosts::HostDto;
use crate::permissions::{AiPermissionsStatusDto, LearnedPermissionDto};
use crate::plan_documents::PlanDocumentDto;
use crate::repositories::RepositoryDto;
use crate::sessions::SessionDto;
use crate::skills::SkillDto;
use crate::tasks::{TaskDto, TaskTransitionDto};
use crate::workflows::WorkflowDto;

/// Payload of `task_updated`: the task as it now stands, plus the audit row
/// when the update was a status transition.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TaskUpdatedDto {
    pub task: TaskDto,
    /// Present when this update was a status transition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition: Option<TaskTransitionDto>,
}

/// Payload of `task_branch_updated`: where a task's branch points now.
///
/// A commit in the task's worktree changes nothing in the store, so no
/// other event says the task's diff is no longer the one a client fetched.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TaskBranchDto {
    pub task_id: String,
    pub goal_id: Option<String>,
    /// The task branch whose head moved.
    pub branch: String,
    /// Full sha of the commit the branch points at now.
    pub head: String,
}

/// Payload of the deletion events: the id of the gone entity.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DeletedDto {
    pub id: String,
}

/// Payload of `task_deleted`: the id of the gone task, and its parent where
/// it was a subtask.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TaskDeletedDto {
    pub id: String,
    /// The parent of a deleted subtask. Null for a task with no parent.
    #[serde(default)]
    #[schema(required = true)]
    pub parent_id: Option<String>,
}

/// Payload of the `heartbeat` control event.
///
/// Sent when a connection opens and on every idle interval afterwards, so a
/// client can tell a live daemon from a dead one without polling, and tell a
/// restarted daemon from the one it was talking to: `started_at` changes when
/// the daemon does.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct HeartbeatDto {
    /// The daemon's version, as `GET /v1/version` reports it.
    pub version: String,
    /// When this daemon started, RFC 3339 in UTC.
    pub started_at: String,
    /// On a link stream (daemon-link), an idle heartbeat after the `link` frame
    /// carries the newest position that the host sent or left out for this
    /// stream. Absent on every other heartbeat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

/// Payload of the `link` control event of a link stream (daemon-link, "Link
/// frame of a resume").
///
/// Sent once, after the opening `heartbeat` and after the replay, if any.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct LinkDto {
    /// True where the host sent each frame after `after` again.
    pub resumed: bool,
    /// The position of the newest ring entry when the host followed the ring.
    pub cursor: String,
}

/// Payload of the `resync` control event.
///
/// Sent as the last message of a connection that fell too far behind: the
/// daemon dropped `missed` events for it and closes the stream. The client
/// must refetch its REST state before following the stream again (an
/// `EventSource` reconnects on its own).
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ResyncDto {
    /// Events this connection lost. Informational: they cannot be recovered.
    pub missed: u64,
}

/// One domain event. Serialized as `{"event": "<kind>", "data": <payload>}`;
/// on the SSE wire the kind becomes the `event:` field and the payload alone
/// the `data:` field.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(tag = "event", content = "data", rename_all = "snake_case")]
pub enum DomainEvent {
    AttentionChanged(serde_json::Value),
    GoalCreated(GoalDto),
    /// Covers status changes: approval of the plan, cancel, completion.
    GoalUpdated(GoalDto),
    /// A terminal goal was deleted, its tasks with it.
    GoalDeleted(DeletedDto),
    /// A new revision of a goal's plan document was saved (plan-documents).
    PlanDocumentUpdated(PlanDocumentDto),
    TaskCreated(TaskDto),
    /// Covers status transitions, edits, stall flags and worktree changes.
    TaskUpdated(TaskUpdatedDto),
    /// A task that ended was deleted, its sessions with it.
    TaskDeleted(TaskDeletedDto),
    /// Covers commits made in the task's worktree: the branch head moved, so
    /// the task's diff against its base is no longer the one a client holds.
    TaskBranchUpdated(TaskBranchDto),
    SessionCreated(SessionDto),
    /// Covers status changes: kill, resume, exit, activity.
    SessionUpdated(SessionDto),
    /// An agent event the ACP runtime recorded, without its payload: read the
    /// whole event from `GET /v1/events`.
    AgentEvent(AgentEventSummaryDto),
    SkillCreated(SkillDto),
    SkillUpdated(SkillDto),
    SkillDeleted(DeletedDto),
    WorkflowCreated(WorkflowDto),
    WorkflowUpdated(WorkflowDto),
    WorkflowDeleted(DeletedDto),
    DashboardCreated(DashboardDto),
    DashboardUpdated(DashboardDto),
    DashboardDeleted(DashboardDto),
    RepositoryCreated(RepositoryDto),
    RepositoryUpdated(RepositoryDto),
    RepositoryDeleted(DeletedDto),
    /// The AI permission settings or the state of its install moved
    /// (the-ai-permission-mode).
    AiPermissionsUpdated(AiPermissionsStatusDto),
    LearnedPermissionCreated(LearnedPermissionDto),
    LearnedPermissionUpdated(LearnedPermissionDto),
    LearnedPermissionDeleted(LearnedPermissionDto),
    /// The forge settings or the tunnel state moved (webhooks-and-tunnel).
    ForgeSettingsUpdated(crate::repositories::ForgeTunnelDto),
    /// The open issues of one repository moved on its forge (issues-and-goals):
    /// read them again from `GET /v1/repositories/{id}/issues`.
    IssuesChanged(IssuesChangedDto),
    /// The requests of one repository moved: on its forge, or in what
    /// Ariadne keeps of them (pull-requests). Read them again; they are the
    /// forge's.
    PullRequestsChanged(PullRequestsChangedDto),
    /// A host's status, endpoint or error changed (hosts).
    HostUpdated(HostDto),
    /// A host was removed from the settings database (hosts).
    HostDeleted(HostDto),
    /// An AI gateway was added or changed (ai-gateways).
    AiGatewayUpdated(AiGatewayDto),
    DecisionModelUpdated(DecisionModelDto),
    /// An AI gateway was removed (ai-gateways): the row that is gone.
    AiGatewayDeleted(AiGatewayDto),
    /// A source daemon pushed a new fleet state to this host (daemon-link).
    FleetUpdated(crate::fleet::FleetStateDto),
    /// An operation, the installed version or the newer version of an agent
    /// changed (agent-install).
    AcpAgentUpdated(Box<crate::agents::AcpAgentDto>),
    /// An explanation of a change started or ended (explanations).
    ExplanationUpdated(crate::explanations::ExplanationDto),
    /// The ranking of the unranked models started, got an answer or ended
    /// (models-effort-and-pins).
    ModelRankingUpdated(crate::models::ModelRankingDto),
}

/// Payload of `issues_changed`: the repository whose open issues moved.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct IssuesChangedDto {
    pub repository_id: String,
}

/// Payload of `pull_requests_changed`: the repository whose requests moved.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PullRequestsChangedDto {
    pub repository_id: String,
}

impl DomainEvent {
    /// SSE `event:` name.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::GoalCreated(_) => "goal_created",
            Self::GoalUpdated(_) => "goal_updated",
            Self::GoalDeleted(_) => "goal_deleted",
            Self::PlanDocumentUpdated(_) => "plan_document_updated",
            Self::TaskCreated(_) => "task_created",
            Self::TaskUpdated(_) => "task_updated",
            Self::TaskDeleted(_) => "task_deleted",
            Self::TaskBranchUpdated(_) => "task_branch_updated",
            Self::SessionCreated(_) => "session_created",
            Self::SessionUpdated(_) => "session_updated",
            Self::AgentEvent(_) => "agent_event",
            Self::SkillCreated(_) => "skill_created",
            Self::SkillUpdated(_) => "skill_updated",
            Self::SkillDeleted(_) => "skill_deleted",
            Self::WorkflowCreated(_) => "workflow_created",
            Self::WorkflowUpdated(_) => "workflow_updated",
            Self::WorkflowDeleted(_) => "workflow_deleted",
            Self::DashboardCreated(_) => "dashboard_created",
            Self::DashboardUpdated(_) => "dashboard_updated",
            Self::DashboardDeleted(_) => "dashboard_deleted",
            Self::RepositoryCreated(_) => "repository_created",
            Self::RepositoryUpdated(_) => "repository_updated",
            Self::RepositoryDeleted(_) => "repository_deleted",
            Self::AiPermissionsUpdated(_) => "ai_permissions_updated",
            Self::LearnedPermissionCreated(_) => "learned_permission_created",
            Self::LearnedPermissionUpdated(_) => "learned_permission_updated",
            Self::LearnedPermissionDeleted(_) => "learned_permission_deleted",
            Self::ForgeSettingsUpdated(_) => "forge_settings_updated",
            Self::IssuesChanged(_) => "issues_changed",
            Self::PullRequestsChanged(_) => "pull_requests_changed",
            Self::AttentionChanged(_) => "attention_changed",
            Self::HostUpdated(_) => "host_updated",
            Self::HostDeleted(_) => "host_deleted",
            Self::DecisionModelUpdated(_) => "decision_model_updated",
            Self::AiGatewayUpdated(_) => "ai_gateway_updated",
            Self::AiGatewayDeleted(_) => "ai_gateway_deleted",
            Self::FleetUpdated(_) => "fleet_updated",
            Self::AcpAgentUpdated(_) => "acp_agent_updated",
            Self::ExplanationUpdated(_) => "explanation_updated",
            Self::ModelRankingUpdated(_) => "model_ranking_updated",
        }
    }

    /// SSE `data:` payload — the DTO alone, without the kind wrapper.
    pub fn payload(&self) -> serde_json::Value {
        fn json<T: Serialize>(value: &T) -> serde_json::Value {
            // DTOs are plain structs: serialization cannot fail.
            serde_json::to_value(value).unwrap_or(serde_json::Value::Null)
        }
        match self {
            Self::PullRequestsChanged(p) => json(p),
            Self::ExplanationUpdated(e) => json(e),
            Self::ModelRankingUpdated(r) => json(r),
            Self::AttentionChanged(p) => p.clone(),
            Self::GoalCreated(g) | Self::GoalUpdated(g) => json(g),
            Self::GoalDeleted(d) => json(d),
            Self::PlanDocumentUpdated(p) => json(p),
            Self::TaskCreated(t) => json(t),
            Self::TaskUpdated(t) => json(t),
            Self::TaskDeleted(d) => json(d),
            Self::TaskBranchUpdated(b) => json(b),
            Self::SessionCreated(s) | Self::SessionUpdated(s) => json(s),
            Self::AgentEvent(e) => json(e),
            Self::SkillCreated(s) | Self::SkillUpdated(s) => json(s),
            Self::SkillDeleted(d) => json(d),
            Self::WorkflowCreated(w) | Self::WorkflowUpdated(w) => json(w),
            Self::WorkflowDeleted(d) => json(d),
            Self::DashboardCreated(d) | Self::DashboardUpdated(d) => json(d),
            Self::DashboardDeleted(d) => json(d),
            Self::RepositoryCreated(r) | Self::RepositoryUpdated(r) => json(r),
            Self::RepositoryDeleted(d) => json(d),
            Self::AiPermissionsUpdated(l) => json(l),
            Self::LearnedPermissionCreated(l)
            | Self::LearnedPermissionUpdated(l)
            | Self::LearnedPermissionDeleted(l) => json(l),
            Self::ForgeSettingsUpdated(t) => json(t),
            Self::IssuesChanged(i) => json(i),
            Self::HostUpdated(h) => json(h),
            Self::HostDeleted(h) => json(h),
            Self::DecisionModelUpdated(model) => json(model),
            Self::AiGatewayUpdated(g) | Self::AiGatewayDeleted(g) => json(g),
            Self::FleetUpdated(f) => json(f),
            Self::AcpAgentUpdated(a) => json(a),
        }
    }
}

/// Filters of `GET /v1/events/stream`.
#[derive(Debug, Clone, Default, Deserialize, Serialize, IntoParams)]
pub struct EventStreamQuery {
    /// Only events belonging to this goal.
    pub goal: Option<String>,
    /// Only events belonging to this task.
    pub task: Option<String>,
    /// Only events belonging to this task or to a subtask below it. Refused
    /// beside `task`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tree: Option<String>,
    /// The persistent daemon ID of a source daemon that follows this stream.
    /// The stream also carries `source_post` frames (`SourcePostDto`): the
    /// posts of worker agents to the orchestrator of that source.
    pub source: Option<String>,
    /// `v1` opens a link stream (daemon-link): only the frames of the source's
    /// tasks, each with its ring position as `id`, then a `link` frame.
    pub link: Option<String>,
    /// On a link stream, the position of the last frame the source applied.
    /// The host sends each later frame again where its ring still holds it.
    pub after: Option<String>,
}
