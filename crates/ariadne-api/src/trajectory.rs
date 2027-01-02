//! A session's trajectory: its events folded into typed turns (trajectory).
//!
//! `GET /v1/sessions/{id}/trajectory` answers a [`TrajectorySnapshotDto`],
//! and `/trajectory/stream` opens on one and follows it with
//! [`TrajectoryUpdateDto`] frames. Every item names the stored event that
//! opened it, so an update finds what it changes by id.
//! `/trajectory/items/{item_id}` answers the [`ToolCallDetailDto`] of one
//! call, on demand.

use ariadne_core::{AttentionReason, Seat, SessionStatus};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::tasks::LOCAL_HOST;
use crate::usage::TokenUsageDto;

/// The lane of the session's own agent. A subagent's lane is its id.
pub const MAIN_LANE: &str = "main";

/// Query of `GET /v1/sessions/{id}/trajectory`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TrajectoryQuery {
    /// A turn id: answer the whole turns older than it, newest last.
    #[serde(default)]
    pub before: Option<String>,
    /// How many turns to answer: 20 when omitted, at most 50.
    #[serde(default)]
    pub limit: Option<u32>,
    /// A subagent id: each turn carries that subagent's steps alone.
    #[serde(default)]
    pub subagent: Option<String>,
}

/// Query of `GET /v1/sessions/{id}/trajectory/stream`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TrajectoryStreamQuery {
    /// How many turns the snapshot carries: 20 when omitted, at most 50.
    #[serde(default)]
    pub limit: Option<u32>,
}

/// Query of `GET /v1/sessions/{id}/trajectory/turns/{turn_id}/steps`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TrajectoryStepsQuery {
    /// A step id: answer the steps older than it.
    #[serde(default)]
    pub before: Option<String>,
    /// How many steps to answer: 50 when omitted, at most 200.
    #[serde(default)]
    pub limit: Option<u32>,
    /// A subagent id: page that subagent's steps in the turn.
    #[serde(default)]
    pub subagent: Option<String>,
}

/// A session's trajectory: what `GET /trajectory` answers, and the
/// `snapshot` frame of `/trajectory/stream`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct TrajectorySnapshotDto {
    /// The revision this snapshot stands at. The first update of a stream
    /// carries the next one.
    pub rev: u64,
    pub session: SessionStateDto,
    /// Oldest first.
    pub turns: Vec<TurnDto>,
    /// Whether older turns exist: `?before=<turns[0].id>` reads them.
    pub has_older: bool,
    pub subagents: Vec<SubagentStepDto>,
    pub plans: Vec<PlanDto>,
}

/// The state of the session a trajectory belongs to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct SessionStateDto {
    pub status: SessionStatus,
    pub attention_reason: Option<AttentionReason>,
    /// The agent's login methods while an ACP action is blocked.
    #[serde(default)]
    #[schema(required = true)]
    pub login: Option<SessionLoginDto>,
    /// The turn that runs now, if one does.
    pub running_turn_id: Option<String>,
    /// The title the agent gave the session, where it gave one.
    pub title: Option<String>,
    pub mode: Option<ModeStateDto>,
    pub config_options: Vec<ConfigOptionDto>,
    /// The choices of a user that the agent has not confirmed.
    #[serde(default)]
    #[schema(required = true)]
    pub choices: Vec<SessionChoiceDto>,
    /// The console messages that wait behind a turn, oldest first.
    #[serde(default)]
    #[schema(required = true)]
    pub queued: Vec<QueuedMessageDto>,
    pub context: Option<ContextWindowDto>,
    pub usage: TokenUsageDto,
    pub cost: Option<CostDto>,
    /// The slash commands the agent offers now.
    pub commands: Vec<CommandDto>,
    /// The seat the session holds; null for a session with no seat.
    #[serde(default)]
    #[schema(required = true)]
    pub seat: Option<Seat>,
    /// The workflow column the session works, where it still has one.
    #[serde(default)]
    #[schema(required = true)]
    pub step: Option<String>,
    /// The host that runs the task of the session: `local` for a session
    /// with no task, else the host name of the task (`GET /v1/hosts`).
    #[serde(default = "local_host")]
    #[schema(required = true)]
    pub host: String,
    /// The ACP agent id of the session, such as `claude-acp`.
    #[serde(default)]
    #[schema(required = true)]
    pub agent: String,
    /// The current value of the model config option, else the stored model.
    #[serde(default)]
    #[schema(required = true)]
    pub model: Option<String>,
    /// The current value of the effort config option, else the stored
    /// effort.
    #[serde(default)]
    #[schema(required = true)]
    pub effort: Option<String>,
    /// What console input with `delivery: "now"` does to a turn that runs.
    #[serde(default)]
    #[schema(required = true)]
    pub send_now: SendNow,
    /// What console input can attach for the agent.
    #[serde(default)]
    #[schema(required = true)]
    pub prompt_capabilities: PromptCapabilitiesDto,
}

/// What an agent takes in a prompt beside text and links. Both are false
/// until its launch reports them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct PromptCapabilitiesDto {
    pub image: bool,
    /// The content of a file, rather than a link to it.
    pub embedded_context: bool,
}

/// How a session takes a message that is sent now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SendNow {
    /// The running turn takes the message and goes on.
    Steer,
    /// The running turn is cancelled, and the message is the next prompt.
    #[default]
    Interrupt,
}

/// Login methods available to a blocked ACP session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct SessionLoginDto {
    pub methods: Vec<LoginMethodDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct LoginMethodDto {
    pub id: String,
    pub name: String,
    #[schema(required = true)]
    pub description: Option<String>,
    pub kind: LoginMethodKind,
    /// The command for the user to run on the session's host.
    #[schema(required = true)]
    pub command: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LoginMethodKind {
    Agent,
    Terminal,
}

/// The host of a state that names none: the daemon's own.
fn local_host() -> String {
    LOCAL_HOST.into()
}

/// A console message that waits for its turn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct QueuedMessageDto {
    pub id: String,
    pub text: String,
}

/// A mode or config option a user chose: pending until the agent confirms
/// it, or refused with the reason.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct SessionChoiceDto {
    pub id: String,
    /// The id of the config option; null for the mode.
    pub option_id: Option<String>,
    pub value: String,
    /// Why the agent refused the value; null while the choice is pending.
    pub error: Option<String>,
}

/// The session's mode and the modes the agent offers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ModeStateDto {
    pub current_id: Option<String>,
    pub available: Vec<ModeDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ModeDto {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
}

/// One ACP session config option, such as the model or the effort.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ConfigOptionDto {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    /// The ACP category, such as `model` or `thought_level`.
    pub category: Option<String>,
    pub current_value: Option<String>,
    pub values: Vec<ConfigValueDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ConfigValueDto {
    pub value: String,
    pub name: String,
    pub description: Option<String>,
}

/// The context window position the agent last reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ContextWindowDto {
    pub used: u64,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct CostDto {
    pub amount: f64,
    pub currency: String,
}

/// A slash command the agent offers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct CommandDto {
    /// The name, without its `/`.
    pub name: String,
    pub description: String,
    /// What its argument is, where the agent says.
    pub hint: Option<String>,
}

/// One turn: a prompt and everything the agent did for it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct TurnDto {
    /// The id of the stored event that opened the turn: its prompt, or the
    /// first event of a session before its first prompt.
    pub id: String,
    pub lane: String,
    /// None for the events a session has before its first prompt.
    pub prompt: Option<PromptDto>,
    pub state: TurnState,
    /// The ACP stop reason, once a `stop` ended the turn.
    pub stop_reason: Option<String>,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub activity: ActivityDto,
    /// The newest active tool in the main lane, including before the step window.
    #[serde(default)]
    pub newest_running_tool_title: Option<String>,
    /// The last steps of a running turn, oldest first. A closed turn
    /// carries none.
    pub steps: Vec<StepDto>,
    /// How many steps come before `steps`: the steps route pages them.
    pub earlier_steps: u64,
    /// What waits on a person, and the errors, whatever the state of the
    /// turn: the pending permissions and open questions the read loaded,
    /// newest first, then the newest 20 errors, newest first.
    pub attention: Vec<StepDto>,
    /// How many attention steps of the turn `attention` does not hold: the
    /// waiting steps past the read's limit, and the errors past 20. The
    /// steps route of the turn returns each of them.
    pub attention_more: u64,
    /// The warning notes and the compactions of the turn, newest first, up
    /// to 20, whatever the state of the turn. A compaction shows the status
    /// and the summary of its newest update.
    pub notices: Vec<StepDto>,
    /// How many warning notes and compactions of the turn `notices` does
    /// not hold. The steps route of the turn returns each of them.
    pub notices_more: u64,
    /// The message step that supplies the answer.
    #[serde(default)]
    #[schema(required = true)]
    pub answer_step_id: Option<String>,
    /// The last message of the session's own agent in the turn.
    pub answer: Vec<ContentBlockDto>,
    /// The lane of the turn in order, oldest first: each message, each
    /// question, and each run of the steps between them. Past the newest 20
    /// messages and questions, one leading run holds the older part.
    #[serde(default)]
    #[schema(required = true)]
    pub segments: Vec<TurnSegmentDto>,
    /// The message and question steps that `segments` names, oldest first.
    /// A `turn_upsert` carries none: they change by `item_upsert`.
    #[serde(default)]
    #[schema(required = true)]
    pub shown: Vec<StepDto>,
}

/// One entry of a turn's lane, tagged by `type`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TurnSegmentDto {
    /// A message step, by its id.
    Message { id: String },
    /// A question step, by its id.
    Question { id: String },
    /// The steps between two messages or questions.
    Run(RunSegmentDto),
}

/// A run of steps: the tool calls, thoughts, subagents, permissions, notes,
/// errors and compactions between two messages or questions. The leading
/// run of a long turn also holds its older messages and questions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct RunSegmentDto {
    /// The id of the first step of the run.
    pub id: String,
    /// The `before` cursor of the steps route that pages the run. None for
    /// the last run of the turn: the route pages it with no cursor.
    pub before: Option<String>,
    pub steps: u64,
    pub messages: u64,
    pub questions: u64,
    /// The tool calls of the run, by their status.
    pub completed: u64,
    pub failed: u64,
    pub cancelled: u64,
    pub interrupted: u64,
    /// Calls that are not done: running, or pending.
    pub running: u64,
    pub started_at: String,
    /// The time of the newest event of the run; none while the last run of
    /// a running turn goes on.
    pub ended_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PromptDto {
    pub id: String,
    /// `console` or `daemon`.
    pub source: Option<String>,
    /// The lifecycle kind of a daemon prompt, such as `agent_resume`.
    pub prompt_kind: Option<String>,
    /// The text as it was submitted, without the seat brief.
    pub text: Option<String>,
    pub content: Vec<ContentBlockDto>,
    /// The seat brief of this prompt: the one `content` carries ahead of
    /// `text`, or the one that went as the system prompt, on the first prompt
    /// of the session. Null for each other prompt.
    #[serde(default)]
    #[schema(required = true)]
    pub brief: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TurnState {
    Running,
    Completed,
    Cancelled,
    Failed,
    /// The agent went away before the turn ended.
    Interrupted,
}

/// What a turn or a subagent did, counted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ActivityDto {
    /// Tool calls and subagents.
    pub steps: u64,
    pub tool_calls: u64,
    /// The distinct paths of completed edit, delete and move calls.
    pub files_changed: u64,
    /// Failed calls.
    pub failed: u64,
    /// Cancelled calls.
    pub cancelled: u64,
    pub thoughts: u64,
    pub subagents: u64,
}

/// One step of a turn, tagged by `type`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StepDto {
    Message(MessageStepDto),
    Thought(ThoughtStepDto),
    ToolCall(ToolCallStepDto),
    Permission(PermissionStepDto),
    Question(QuestionStepDto),
    Note(NoteStepDto),
    Error(ErrorStepDto),
    Subagent(SubagentStepDto),
    Compaction(CompactionStepDto),
}

impl StepDto {
    /// The place of the step in its turn: the fold numbers the steps of a
    /// turn from 0 as they open, in every lane, so the place sorts in turn
    /// order. None from a host that does not send it.
    pub fn place(&self) -> Option<u64> {
        match self {
            Self::Message(step) => step.place,
            Self::Thought(step) => step.place,
            Self::ToolCall(step) => step.place,
            Self::Permission(step) => step.place,
            Self::Question(step) => step.place,
            Self::Note(step) => step.place,
            Self::Error(step) => step.place,
            Self::Subagent(step) => step.place,
            Self::Compaction(step) => step.place,
        }
    }

    pub fn set_place(&mut self, place: Option<u64>) {
        *self.place_slot() = place;
    }

    fn place_slot(&mut self) -> &mut Option<u64> {
        match self {
            Self::Message(step) => &mut step.place,
            Self::Thought(step) => &mut step.place,
            Self::ToolCall(step) => &mut step.place,
            Self::Permission(step) => &mut step.place,
            Self::Question(step) => &mut step.place,
            Self::Note(step) => &mut step.place,
            Self::Error(step) => &mut step.place,
            Self::Subagent(step) => &mut step.place,
            Self::Compaction(step) => &mut step.place,
        }
    }
}

/// Text the agent wrote, or a message the user sent into the running turn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct MessageStepDto {
    pub id: String,
    pub turn_id: String,
    pub lane: String,
    pub created_at: String,
    /// The place of the step in its turn (trajectory, "Place of a step").
    #[serde(default)]
    pub place: Option<u64>,
    pub content: Vec<ContentBlockDto>,
    /// Still taking text: `text_append` ops extend it.
    pub streaming: bool,
    /// The ACP `messageId`, where the agent sent one.
    pub message_id: Option<String>,
    /// `console` for a message the user sent into the running turn
    /// (acp-runtime, "Store of a steered message"). None for the agent's own
    /// text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// Text the agent thought.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ThoughtStepDto {
    pub id: String,
    pub turn_id: String,
    pub lane: String,
    pub created_at: String,
    /// The place of the step in its turn (trajectory, "Place of a step").
    #[serde(default)]
    pub place: Option<u64>,
    pub content: Vec<ContentBlockDto>,
    pub streaming: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ToolCallStepDto {
    pub id: String,
    pub turn_id: String,
    pub lane: String,
    pub created_at: String,
    /// The place of the step in its turn (trajectory, "Place of a step").
    #[serde(default)]
    pub place: Option<u64>,
    pub tool_call_id: String,
    pub title: String,
    /// The ACP kind: `read`, `edit`, `delete`, `move`, `search`, `execute`,
    /// `think`, `fetch`, `switch_mode` or `other`.
    pub kind: Option<String>,
    pub status: ToolCallStatus,
    /// The agent still writes the command of this call (trajectory, "Command
    /// that the agent still writes").
    #[serde(default)]
    pub writing_command: bool,
    /// What the call is about: the command, the path, the pattern or the URL.
    pub subject: Option<String>,
    pub locations: Vec<LocationDto>,
    /// The start of what the call gave back.
    pub preview: Option<String>,
    pub diff_stat: Option<DiffStatDto>,
    pub started_at: String,
    pub ended_at: Option<String>,
    /// The id of the permission step that asked about this call.
    pub permission: Option<String>,
    /// Grows each time the call's detail changes.
    pub detail_rev: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ToolCallStatus {
    Pending,
    Running,
    Completed,
    Failed,
    Cancelled,
    /// The turn ended, or the agent went away, before the call did.
    Interrupted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct LocationDto {
    pub path: String,
    pub line: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct DiffStatDto {
    pub files: u64,
    pub added: u64,
    pub removed: u64,
}

/// A permission the agent asked for a tool call.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PermissionStepDto {
    pub id: String,
    pub turn_id: String,
    pub lane: String,
    pub created_at: String,
    /// The place of the step in its turn (trajectory, "Place of a step").
    #[serde(default)]
    pub place: Option<u64>,
    pub tool_call_id: String,
    pub tool: PermissionToolDto,
    pub question: String,
    pub options: Vec<PermissionOptionDto>,
    pub state: PermissionState,
    pub answer: Option<PermissionAnswerDto>,
    /// Why the AI permission model had a part, where it did.
    pub ai: Option<String>,
    /// The learned rule that answered, as `command` or `family <key>`.
    pub learned: Option<String>,
    /// The subagent that asks, where one does.
    pub subagent: Option<SubagentRefDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PermissionToolDto {
    pub title: String,
    pub kind: Option<String>,
    pub subject: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PermissionOptionDto {
    pub id: String,
    pub name: String,
    /// `allow_once`, `allow_always`, `reject_once` or `reject_always`.
    pub kind: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PermissionState {
    Pending,
    Answered,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PermissionAnswerDto {
    pub option_id: Option<String>,
    /// The name of the option chosen, or `cancelled`.
    pub label: String,
    /// `console`, `ai`, `learned` or `auto`.
    pub decided_by: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SubagentRefDto {
    pub id: String,
    pub title: String,
}

/// A question the agent asked through an ACP form elicitation (acp-runtime).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct QuestionStepDto {
    pub id: String,
    pub turn_id: String,
    pub lane: String,
    pub created_at: String,
    /// The place of the step in its turn (trajectory, "Place of a step").
    #[serde(default)]
    pub place: Option<u64>,
    pub request_id: String,
    pub hint: String,
    pub question: String,
    pub options: Vec<QuestionOptionDto>,
    /// The complete requested form schema, when the host supplies it.
    #[serde(default)]
    pub form: Option<serde_json::Value>,
    /// The accepted values, keyed by field name.
    #[serde(default)]
    pub answers: Option<serde_json::Value>,
    pub recommended: Option<String>,
    pub recommendation_reason: Option<String>,
    pub state: QuestionState,
    /// The answer, once it was answered.
    pub answer: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct QuestionOptionDto {
    pub id: String,
    pub label: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum QuestionState {
    Open,
    /// The person answered with the form content.
    Answered,
    /// The person refused to answer.
    Declined,
    /// The question closed without an answer: dismissed, cancelled with its
    /// turn, or withdrawn.
    Cancelled,
}

/// A line the daemon says about the session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct NoteStepDto {
    pub id: String,
    pub turn_id: String,
    pub lane: String,
    pub created_at: String,
    /// The place of the step in its turn (trajectory, "Place of a step").
    #[serde(default)]
    pub place: Option<u64>,
    /// The kind of the event the note is about.
    pub origin: String,
    pub severity: NoteSeverity,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum NoteSeverity {
    Info,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ErrorStepDto {
    pub id: String,
    pub turn_id: String,
    pub lane: String,
    pub created_at: String,
    /// The place of the step in its turn (trajectory, "Place of a step").
    #[serde(default)]
    pub place: Option<u64>,
    pub text: String,
    /// The advisory diagnosis of the error (advisory-failure-diagnosis), once
    /// one arrived.
    pub diagnosis: Option<String>,
}

/// A subagent the agent started, in the turn of its parent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct SubagentStepDto {
    pub id: String,
    pub turn_id: String,
    pub lane: String,
    pub created_at: String,
    /// The place of the step in its turn (trajectory, "Place of a step").
    #[serde(default)]
    pub place: Option<u64>,
    pub subagent_id: String,
    pub title: String,
    pub task: Option<String>,
    /// `running`, `completed`, `failed` or `cancelled`, where the agent says.
    pub state: Option<String>,
    pub can_cancel: bool,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub activity: ActivityDto,
}

/// The agent compacting its context.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct CompactionStepDto {
    pub id: String,
    pub turn_id: String,
    pub lane: String,
    pub created_at: String,
    /// The place of the step in its turn (trajectory, "Place of a step").
    #[serde(default)]
    pub place: Option<u64>,
    pub compaction_id: String,
    pub status: CompactionStatus,
    pub summary: Vec<ContentBlockDto>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CompactionStatus {
    Running,
    Completed,
    Failed,
}

/// A plan of the agent or of a subagent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PlanDto {
    /// The id of the stored event that opened the plan.
    pub plan_id: String,
    pub variant: PlanVariant,
    pub entries: Vec<PlanEntryDto>,
    pub markdown: Option<String>,
    /// The file the plan is written in, for a `markdown` plan.
    pub path: Option<String>,
    /// The turn that last changed the plan.
    pub turn_id: Option<String>,
    pub removed: bool,
    pub updated_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PlanVariant {
    Entries,
    Markdown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PlanEntryDto {
    pub content: String,
    pub status: String,
    pub priority: Option<String>,
}

/// One ACP content block. A block with bytes carries a `blob` URL, never
/// the bytes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ContentBlockDto {
    Text {
        text: String,
    },
    Image {
        mime_type: Option<String>,
        blob: Option<String>,
        uri: Option<String>,
    },
    Audio {
        mime_type: Option<String>,
        blob: Option<String>,
    },
    Resource {
        uri: String,
        mime_type: Option<String>,
        text: Option<String>,
        blob: Option<String>,
    },
    ResourceLink {
        uri: String,
        name: String,
        title: Option<String>,
        mime_type: Option<String>,
        size: Option<u64>,
    },
}

/// One `update` frame of `/trajectory/stream`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct TrajectoryUpdateDto {
    /// One more than the revision before it.
    pub rev: u64,
    pub ops: Vec<TrajectoryOpDto>,
}

/// One change of a trajectory, tagged by `op`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum TrajectoryOpDto {
    /// A turn opened or changed. `steps` and `shown` are empty: the steps
    /// change by `item_upsert`. A closed turn drops the steps a client holds
    /// for it.
    TurnUpsert {
        turn: TurnDto,
    },
    /// A step opened or changed, in the turn and lane it names.
    ItemUpsert {
        step: StepDto,
    },
    /// Text streamed onto the end of a `message` or `thought` step.
    TextAppend {
        turn_id: String,
        item_id: String,
        text: String,
    },
    /// A step is gone.
    ItemRemove {
        turn_id: String,
        item_id: String,
    },
    PlanUpsert {
        plan: PlanDto,
    },
    SubagentUpsert {
        subagent: SubagentStepDto,
    },
    /// The session's state, whole.
    SessionPatch {
        session: SessionStateDto,
    },
}

/// One page of the steps of a turn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct TrajectoryStepsDto {
    /// Oldest first.
    pub steps: Vec<StepDto>,
    /// How many steps come before these.
    pub earlier_steps: u64,
}

/// Query of `GET /v1/sessions/{id}/trajectory/items/{item_id}`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TrajectoryItemQuery {
    /// Add the call's raw input and raw output as `raw`.
    #[serde(default)]
    pub raw: bool,
}

/// The full detail of one `tool_call` step: what
/// `GET /v1/sessions/{id}/trajectory/items/{item_id}` answers. A change of
/// the step's `detail_rev` tells a client to read it again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ToolCallDetailDto {
    /// The id of the step: the stored event that opened the call.
    pub id: String,
    pub tool_call_id: String,
    pub title: String,
    pub kind: Option<String>,
    pub status: ToolCallStatus,
    /// The `detail_rev` of the step this detail stands at.
    pub detail_rev: u64,
    pub detail: ToolDetailDto,
    /// The terminal of a call that runs in one and whose `detail` is no
    /// `command`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal: Option<CommandDetailDto>,
    /// The raw input and the raw output, only with `raw=true`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw: Option<RawToolDto>,
}

/// The detail of a call by its kind, tagged by `type`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToolDetailDto {
    /// An `execute` call.
    Command(CommandDetailDto),
    /// An `edit` call.
    Diff(DiffDetailDto),
    /// A `read` call.
    File(FileDetailDto),
    /// A `search` call.
    Search(SearchDetailDto),
    /// A `fetch` call.
    Fetch(FetchDetailDto),
    /// Every other call.
    Generic(GenericDetailDto),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct CommandDetailDto {
    /// The whole command, else the call's title.
    pub command: String,
    /// The working directory, where the input names one.
    pub cwd: Option<String>,
    /// What the command gave back, as far as it ran.
    pub output: Option<String>,
    pub exit_code: Option<i64>,
    /// The signal that ended the command, where the agent names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signal: Option<String>,
    /// The output was longer than a detail carries: `output` holds its end.
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct DiffDetailDto {
    pub files: Vec<DiffFileDto>,
}

/// The change of one file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct DiffFileDto {
    pub path: String,
    /// The text before the change: none for a new file, or where the agent
    /// sent a patch.
    pub old_text: Option<String>,
    /// The text after the change: none where the agent sent a patch.
    pub new_text: Option<String>,
    /// The change as a unified diff under its file header.
    pub unified: String,
    /// The language of the file, by its extension.
    pub language: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct FileDetailDto {
    pub path: Option<String>,
    /// The number of the first line of `text`.
    pub line: Option<u64>,
    pub language: Option<String>,
    /// The text read, without the agent's line-number prefixes.
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct SearchDetailDto {
    pub query: Option<String>,
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct FetchDetailDto {
    pub url: Option<String>,
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct GenericDetailDto {
    /// The call's content blocks. A block with bytes carries a `blob` URL.
    pub content: Vec<ContentBlockDto>,
}

/// A call's raw input and raw output, as the agent sent them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct RawToolDto {
    /// The original tool name supplied by the agent.
    pub title: Option<String>,
    pub input: Option<serde_json::Value>,
    pub output: Option<serde_json::Value>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A step and an op are tagged on the wire, so a client tells them apart
    /// by one field.
    #[test]
    fn steps_and_ops_are_tagged_on_the_wire() {
        let op = TrajectoryOpDto::TextAppend {
            turn_id: "t".into(),
            item_id: "i".into(),
            text: "more".into(),
        };
        assert_eq!(
            serde_json::to_value(&op).unwrap(),
            serde_json::json!({"op": "text_append", "turn_id": "t", "item_id": "i", "text": "more"})
        );
        let step = StepDto::Note(NoteStepDto {
            id: "n".into(),
            turn_id: "t".into(),
            lane: MAIN_LANE.into(),
            created_at: "2026-11-26T00:00:00Z".into(),
            place: None,
            origin: "session_start".into(),
            severity: NoteSeverity::Info,
            text: "session started".into(),
        });
        assert_eq!(serde_json::to_value(&step).unwrap()["type"], "note");
    }

    /// A step from a host that sends no place reads with none, and a client
    /// sees it as null.
    #[test]
    fn a_step_without_a_place_reads_with_none() {
        let mut step: StepDto = serde_json::from_value(serde_json::json!({
            "type": "error", "id": "e", "turn_id": "t", "lane": MAIN_LANE,
            "created_at": "2026-11-26T00:00:00Z", "text": "boom", "diagnosis": null
        }))
        .unwrap();
        assert_eq!(step.place(), None);
        assert_eq!(
            serde_json::to_value(&step).unwrap()["place"],
            serde_json::Value::Null
        );
        step.set_place(Some(3));
        assert_eq!(serde_json::to_value(&step).unwrap()["place"], 3);
    }
}
