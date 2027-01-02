/**
 * Friendly aliases for the schemas in the generated `schema.d.ts`.
 *
 * Import DTOs from here rather than reaching into `components["schemas"][...]`
 * everywhere; the generated file stays the single source of truth.
 */

import type { components } from "./schema"

export type { components, operations, paths } from "./schema"

type Schemas = components["schemas"]

export type GoalDto = Schemas["GoalDto"]
export type IssueDto = Schemas["IssueDto"]
export type GoalUsage = Schemas["GoalUsageDto"]
export type GoalStatus = Schemas["GoalStatus"]
export type CreateGoalRequest = Schemas["CreateGoalRequest"]

export type RepositoryDto = Schemas["RepositoryDto"]
export type CreateRepositoryRequest = Schemas["CreateRepositoryRequest"]
export type UpdateRepositoryRequest = Schemas["UpdateRepositoryRequest"]
export type ForgeDto = Schemas["ForgeDto"]
export type ForgeTunnelDto = Schemas["ForgeTunnelDto"]
export type SetTunnelRequest = Schemas["SetTunnelRequest"]
export type ForgeDetectionDto = Schemas["ForgeDetectionDto"]
export type DetectForgeRequest = Schemas["DetectForgeRequest"]
export type PermissionMode = Schemas["PermissionMode"]
export type Landing = Schemas["Landing"]
export type SpecificationTool = Schemas["SpecificationTool"]

export type TaskDto = Schemas["TaskDto"]
export type TaskPageDto = Schemas["TaskPageDto"]
export type TaskRowDto = Schemas["TaskRowDto"]
export type AgentAssignment = Schemas["AgentAssignment"]
export type TaskUsage = Schemas["TaskUsageDto"]
export type TaskStatus = Schemas["TaskStatus"]
export type TaskTransitionDto = Schemas["TaskTransitionDto"]
export type CreateTaskRequest = Schemas["CreateTaskRequest"]
export type CreateStandaloneTaskRequest = Schemas["CreateStandaloneTaskRequest"]
export type UpdateTaskRequest = Schemas["UpdateTaskRequest"]

export type SessionDto = Schemas["SessionDto"]
export type SessionStatus = Schemas["SessionStatus"]
export type AttentionReason = Schemas["AttentionReason"]
/** A row of a sessions list: `title` is only on the listing, not on an event. */
export type SessionRowDto = Schemas["SessionDto"] & { title?: string | null }
export type SessionEntryDto = Schemas["SessionEntryDto"]
export type SwitchSessionRequest = Schemas["SwitchSessionRequest"]

export type AttentionListDto = Schemas["AttentionListDto"]
export type AttentionItemDto = Schemas["AttentionItemDto"]
export type AttentionCause = Schemas["AttentionCause"]

/**
 * What one agent spent — the same three counters wherever they are read: a
 * session's own, each half of a task's {@link TaskUsage}, each seat of a
 * goal's {@link GoalUsage}.
 */
export type TokenUsage = Schemas["TokenUsageDto"]

export type SkillDto = Schemas["SkillDto"]
export type SkillScope = Schemas["SkillScope"]
export type CreateSkillRequest = Schemas["CreateSkillRequest"]
export type UpdateSkillRequest = Schemas["UpdateSkillRequest"]
export type WorkflowDto = Schemas["WorkflowDto"]
export type WorkflowStepDto = Schemas["WorkflowStepDto"]
export type WorkflowEntryDto = Schemas["WorkflowEntryDto"]
export type WorkflowIncludeDto = Schemas["WorkflowIncludeDto"]
export type WorkflowMemberDto = Schemas["WorkflowMemberDto"]
export type ParsedWorkflowDto = Schemas["ParsedWorkflowDto"]
export type CreateWorkflowRequest = Schemas["CreateWorkflowRequest"]
export type UpdateWorkflowRequest = Schemas["UpdateWorkflowRequest"]
export type Seat = Schemas["Seat"]
export type ModelDto = Schemas["ModelDto"]
export type ModelRank = Schemas["ModelRank"]
export type EffortDto = Schemas["EffortDto"]
export type SetModelEnabledRequest = Schemas["SetModelEnabledRequest"]
export type SetModelRankRequest = Schemas["SetModelRankRequest"]
export type SyncModelEntry = Schemas["SyncModelEntry"]

export type AgentConfigDto = Schemas["AgentConfigDto"]
export type AcpAgentDto = Schemas["AcpAgentDto"]

export type LogLineDto = Schemas["LogLineDto"]

export type AgentEventDto = Schemas["AgentEventDto"]
export type ResyncDto = Schemas["ResyncDto"]
export type HeartbeatDto = Schemas["HeartbeatDto"]
export type HostDto = Schemas["HostDto"]
export type HostStatsDto = Schemas["HostStatsDto"]
export type PressureLevel = Schemas["PressureLevel"]
export type CreateHost = Schemas["CreateHost"]
export type PatchHost = Schemas["PatchHost"]

export type AiPermissionsStatusDto = Schemas["AiPermissionsStatusDto"]
export type UpdateAiPermissionsRequest = Schemas["UpdateAiPermissionsRequest"]
export type TestAiPermissionRequest = Schemas["TestAiPermissionRequest"]
export type TestAiPermissionResponse = Schemas["TestAiPermissionResponse"]

export type LearnedPermissionDto = Schemas["LearnedPermissionDto"]
export type UpdateLearnedPermissionRequest = Schemas["UpdateLearnedPermissionRequest"]

export type DecisionModelDto = Schemas["DecisionModelDto"]
export type AiGatewayDto = Schemas["AiGatewayDto"]
export type CreateAiGatewayRequest = Schemas["CreateAiGatewayRequest"]
export type UpdateAiGatewayRequest = Schemas["UpdateAiGatewayRequest"]
export type AiGatewayModelDto = Schemas["AiGatewayModelDto"]

export type DashboardDto = Schemas["DashboardDto"]
export type CreateDashboardRequest = Schemas["CreateDashboardRequest"]

/**
 * Every domain event carried by `GET /v1/events/stream`, as a tagged union.
 *
 * This stays a tagged union so the event dispatcher is exhaustive.
 */
export type DomainEvent = Schemas["DomainEvent"]
/** `"goal_updated" | "task_updated" | ...` */
export type DomainEventKind = DomainEvent["event"]

export type PullRequestDto = components["schemas"]["PullRequestDto"]
/** One comment of a request on its forge, with the thread it is of. */
export type PullRequestCommentDto = Schemas["PullRequestCommentDto"]

/** One file of a task's or a request's change (the worktree browser). */
export type TreeEntryDto = Schemas["TreeEntryDto"]

/** The walkthrough of a change an explainer session submits (explanations). */
export type PlanDocumentDto = Schemas["PlanDocumentDto"]
export type ExplanationDto = Schemas["ExplanationDto"]
export type StartExplanationRequest = Schemas["StartExplanationRequest"]

export type QueuedMessageDto = Schemas["QueuedMessageDto"]
export type InputAttachment = Schemas["InputAttachment"]
export type QuestionDto = Schemas["QuestionDto"]

/**
 * A session folded into turns by the daemon (trajectory): the snapshot, its updates and their
 * parts.
 */
export type TrajectorySnapshotDto = Schemas["TrajectorySnapshotDto"]
export type TrajectoryUpdateDto = Schemas["TrajectoryUpdateDto"]
export type TrajectoryStepsDto = Schemas["TrajectoryStepsDto"]
export type TurnDto = Schemas["TurnDto"]
export type StepDto = Schemas["StepDto"]
export type ContentBlockDto = Schemas["ContentBlockDto"]
