//! Task DTOs.

use ariadne_core::workflow::StepGate;
use ariadne_core::{Landing, MemberStatus, TaskStatus, TaskWait};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::usage::TokenUsageDto;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TaskDto {
    /// Present for worker-owned remote tasks. Null for local and legacy tasks.
    #[serde(default)]
    pub execution_context: Option<TaskExecutionContext>,
    /// The column of its workflow that the task is in while it is
    /// `in_progress`; null before its first column and once it has ended.
    pub step: Option<String>,
    pub id: String,
    /// What a source of the release before reads as the goal of the task. Only
    /// the report of a task that such a source sent has it
    /// (http-api-event-stream-and-usage, "Report of a far task between two
    /// releases").
    #[serde(default, rename = "goal_id", skip_serializing_if = "Option::is_none")]
    #[schema(ignore)]
    pub older_source_goal: Option<String>,
    /// The id of the task that this subtask belongs to. Null for a task with
    /// no parent.
    #[serde(default)]
    #[schema(required = true)]
    pub parent_id: Option<String>,
    /// The title of the parent as the source sent it, for a subtask that this
    /// daemon runs for another one: the parent is a task of the source. Null
    /// for each other task, whose parent a client reads by its id. A daemon of
    /// the release before sends none.
    #[serde(default)]
    #[schema(example = "Add search")]
    pub parent_title: Option<String>,
    /// The fan-out step of the parent that the subtask belongs to. Null for
    /// a task with no parent.
    #[serde(default)]
    #[schema(required = true)]
    pub parent_step: Option<String>,
    /// One entry for each fan-out step of the task, in the order of its
    /// steps. Empty for a task with no fan-out step.
    #[serde(default)]
    #[schema(required = true)]
    pub subtasks: Vec<SubtaskCountDto>,
    #[serde(default)]
    pub workflow: Option<String>,
    #[serde(default)]
    pub steps: Vec<crate::workflows::WorkflowStepDto>,
    /// The pull request operation the task runs (reviewing-a-request,
    /// babysitting-a-request-by-hand), or null for an ordinary task. Such a
    /// task has no parent.
    #[serde(default)]
    pub operation: Option<ariadne_core::workflow::PrOperation>,
    /// Id of the repository the task works in.
    pub repo_id: String,
    pub title: String,
    /// Where the title came from when the user omitted it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_source: Option<String>,
    /// The first agent session of a provisionally titled standalone task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_session_id: Option<String>,
    pub description: String,
    /// The issue that the task came from. Null for a task that came from none,
    /// and for each subtask.
    #[serde(default)]
    #[schema(required = true, example = "https://github.com/acme/widgets/issues/12")]
    pub issue_url: Option<String>,
    pub status: TaskStatus,
    /// The agents staffed on the task, one per column of its workflow, in the
    /// order that the create listed them. What each one can
    /// do is the skills it carries.
    pub agents: Vec<TaskAgentDto>,
    /// Ids of tasks that must finish before this one starts.
    pub depends_on: Vec<String>,
    /// Ids of the dependencies the task started on, before they finished
    /// (goal-and-task-lifecycle, "Stacked upstreams of a task"), that have not
    /// finished yet. Empty for every other task, and once every one of them has
    /// finished.
    #[serde(default)]
    pub stacked_on: Vec<String>,
    /// The branch every column works on, in the one worktree the task has.
    pub branch: String,
    /// The base in effect, which the branch starts from and lands on: the
    /// branch of the parent, or the base branch named at the create, else the
    /// base branch of the repository as it stands now. Empty only from a daemon of an older release, which sends none.
    #[serde(default)]
    #[schema(required = true, example = "main")]
    pub base_branch: String,
    /// How the task lands, fixed at its creation: `merge` for a squash merge
    /// onto its base, `pr` for a request into it.
    #[serde(default)]
    #[schema(required = true)]
    pub landing: Landing,
    /// What the task waits for on its step, after the agent of the step
    /// passed it: `approval` for the approval of the user. The task is
    /// `in_progress` meanwhile. Null otherwise.
    #[serde(default)]
    #[schema(required = true)]
    pub wait: Option<TaskWait>,
    /// The members of the parallel step that the task is on, in the order of
    /// its list, each with its state. Empty on each other step.
    #[serde(default)]
    #[schema(required = true)]
    pub members: Vec<TaskMemberDto>,
    pub worktree_path: Option<String>,
    /// Set when the agent went idle without advancing the task.
    pub stalled: bool,
    /// The commit the task landed as, where its last column reported one.
    pub merge_commit: Option<String>,
    /// URL of the pull or merge request the task's landing step opened,
    /// once it has; null for a task landed directly. On a review or babysit task
    /// (one with an `operation`) that opened none, the request it works on, in
    /// the response only.
    pub pr_url: Option<String>,
    /// Why a `failed` or `cancelled` task ended — an agent's own `fail_task`
    /// reason, a dependency that never landed, a cancelled parent. For a task
    /// that has not ended, why it waits to start or to start its next
    /// column, for example "Waiting: host malvarez is over capacity (memory
    /// 92 %)" (hosts). While `wait` is `approval`, the report of the agent
    /// that passed the step. Null otherwise, and for an ending nobody gave a
    /// reason for.
    pub reason: Option<String>,
    /// What the agents of this task have spent between them.
    pub usage: TaskUsageDto,
    /// The usage of the task and of each subtask below it, at each depth.
    /// Equal to the total of `usage` for a task with no subtask.
    #[serde(default)]
    #[schema(required = true)]
    pub tree_usage: TokenUsageDto,
    pub created_at: String,
    pub updated_at: String,
    /// The host the task runs on: `local` for a task on this
    /// daemon, else the name of a host (`GET /v1/hosts`).
    #[serde(default = "local_host")]
    #[schema(example = "local")]
    pub host: String,
    /// The durable id of the daemon that runs the task: this daemon's own id
    /// for local work, else the id of the worker, as its
    /// `execution_owner` and `/v1/remote-tasks/protocol` give it.
    #[serde(default)]
    pub host_daemon_id: String,
    /// True while source progress is stale after host or event-stream loss.
    /// The source keeps the last acknowledged worker state.
    /// Direct local and worker reads retain their established semantics.
    #[serde(default)]
    pub host_unreachable: bool,
    /// True while the daemon has still to choose the host of a task that
    /// names none. It chooses when the task can start, and `host` is `local`
    /// until then.
    #[serde(default)]
    pub host_pending: bool,
}

/// One member of the parallel step that a task is on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct TaskMemberDto {
    #[schema(example = "review-code")]
    pub id: String,
    pub title: String,
    pub status: MemberStatus,
    /// What its agent passed it or failed it with. Null while it runs.
    pub report: Option<String>,
}

/// The subtasks of one fan-out step of a task, counted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SubtaskCountDto {
    /// The id of the fan-out step.
    #[schema(example = "plan")]
    pub step: String,
    /// The number of the subtasks of the step.
    pub all: u64,
    /// Those that are `finished` or `cancelled`.
    pub done: u64,
    /// Those that are `failed`.
    pub failed: u64,
}

/// The host of a task that names none: this daemon.
pub(crate) fn local_host() -> String {
    LOCAL_HOST.into()
}

/// The name of this daemon as a task's host.
pub const LOCAL_HOST: &str = "local";

/// What a task cost, by who spent it: one entry per agent that has a session
/// on the task, and the total of every session on it.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
pub struct TaskUsageDto {
    /// Every session on the task summed, whatever its column.
    pub total: TokenUsageDto,
    /// One entry per agent that has a session on the task, every run of it
    /// summed, in column order. An agent whose session has yet to report
    /// anything is listed with zeros; one that has never been spawned is not
    /// listed at all.
    #[serde(default)]
    #[schema(required = true)]
    pub agents: Vec<AgentUsageDto>,
}

/// What one staffed agent spent on a task, named the way a reader addresses
/// it: an agent has no name of its own, so its column and its skills are what
/// identify it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct AgentUsageDto {
    /// The column the agent works; null for an agent the task no longer
    /// staffs.
    pub step: Option<String>,
    pub agent_id: String,
    /// The skills the agent loads; empty only if the agent is gone.
    pub skills: Vec<String>,
    pub usage: TokenUsageDto,
}

/// One agent staffed on a task: the column it works, what it knows, and what
/// it runs on.
///
/// The agent has no identity of its own. `step` says only which column of
/// the workflow it works; the skills are what it can do. What it runs on was
/// sized by the orchestrator when it staffed the task, or chosen by the user
/// since — either way it is what this agent runs on, and nothing behind it
/// changes that.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TaskAgentDto {
    /// The id of the workflow column this agent works; empty for the agent
    /// of a task with no workflow.
    pub step: String,
    pub id: String,
    /// The skills this agent loads, in the order they reach it.
    #[schema(example = json!(["coding", "documentation"]))]
    pub skills: Vec<String>,
    /// What this agent runs on, `<agent>:<model>`.
    #[schema(example = "codex-acp:o3")]
    pub model: String,
    /// The reasoning effort that model is run at. None = whatever the agent
    /// runs it at on its own.
    #[schema(example = "high")]
    pub effort: Option<String>,
    /// What the orchestrator told this agent beyond the task itself. None =
    /// the task is the whole of it.
    pub brief: Option<String>,
    /// This agent's live session, the id `POST /v1/sessions/{id}/switch`
    /// takes. None while it carries no live session.
    pub session_id: Option<String>,
}

/// One agent to staff on a task: the column it works, the skills it loads,
/// and what it is to run on.
///
/// The model is written `<agent>:<model>`: the id of an agent in the ACP
/// registry, and after the `:` one model of it. Both halves are required — a
/// model is required, and no agent default stands in for one — and a string
/// naming no registry agent is refused: nothing here derives one from the
/// other.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AgentAssignment {
    /// The id of the workflow column this agent works, one of the task's
    /// columns. A task takes one agent per column, and a column named twice
    /// is refused. Omitted only for the one agent of a task with no workflow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<String>,
    /// The names of the skills this agent loads, in the order they reach it.
    /// Omitted or empty = the column's own skills, or none for a task with
    /// no workflow. A name no skill answers
    /// to is refused.
    #[serde(default)]
    #[schema(example = json!(["coding", "documentation"]))]
    pub skills: Vec<String>,
    /// What this agent runs on, `<agent>:<model>`. Required; the empty
    /// string and the word "default" are refused.
    #[schema(example = "codex-acp:o3")]
    pub model: String,
    /// The reasoning effort to run that model at, one of the efforts
    /// `GET /v1/models` lists for it; anything else is refused. Omitted (or
    /// "default") = whatever the agent runs the model at.
    #[serde(default)]
    #[schema(example = "high")]
    pub effort: Option<String>,
    /// What to tell this agent beyond the task itself. Omitted = the task is
    /// the whole of it.
    #[serde(default)]
    pub brief: Option<String>,
}

impl AgentAssignment {
    /// An agent on column `step`, on the named skills, on `model`.
    pub fn new(
        step: impl Into<String>,
        skills: impl IntoIterator<Item = impl Into<String>>,
        model: impl Into<String>,
    ) -> Self {
        Self {
            step: Some(step.into()),
            skills: skills.into_iter().map(Into::into).collect(),
            model: model.into(),
            effort: None,
            brief: None,
        }
    }
}

/// Replace a provisional title with the owning agent's title.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetTitleRequest {
    pub title: String,
}

/// Body of `POST /v1/tasks/{id}/move`: the host a task with no running agent
/// moves to (hosts).
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct MoveTaskRequest {
    /// `local` for this daemon, else a `ready` host of `GET /v1/hosts`.
    /// Omitted = the daemon places the task on the best eligible host other
    /// than the one it is on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(example = "worker")]
    pub host: Option<String>,
}

/// Partial update; only allowed while the task is pending, ready or failed.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateTaskRequest {
    /// The whole staffing, replaced: every column is staffed afresh, with
    /// the skills and the model it names. The way to staff a column a task
    /// lacks before it is retried.
    pub agents: Option<Vec<AgentAssignment>>,
    pub title: Option<String>,
    pub description: Option<String>,
    /// The whole dependency list, replaced.
    pub depends_on: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TransitionRequest {
    pub to: TaskStatus,
    pub reason: Option<String>,
    /// The commit the task landed as, where `to` is `finished` and a column
    /// reported one.
    pub merge_commit: Option<String>,
}

/// The agent of a landing step asking the daemon to open the pull or merge
/// request its task lands by. The daemon runs the forge's own CLI, so this
/// carries only what the agent cannot read off the task or the repository
/// itself.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct OpenPullRequestRequest {
    /// Titled by the repository's own commit conventions.
    pub title: String,
    /// Filled from the repository's own request template.
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TaskTransitionDto {
    /// The column the task left, where the move crossed columns.
    pub from_step: Option<String>,
    /// The column the task entered.
    pub to_step: Option<String>,
    pub id: String,
    pub from_status: String,
    pub to_status: String,
    pub actor: String,
    pub reason: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize, IntoParams)]
pub struct TaskListQuery {
    /// List each tree whose task with no parent is pending, ready or in
    /// progress, with each subtask of it, ended ones too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub live: bool,
    /// List the tasks with no parent.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub top: bool,
    /// List the subtasks of this task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// List this task and each subtask below it, at each depth.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tree: Option<String>,
    /// Filter by status.
    pub status: Option<TaskStatus>,
    /// The task that runs this far task of another daemon (hosts), in whatever
    /// status: one task at most.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin_task_id: Option<String>,
    /// Max tasks in the page (default 50, cap 200).
    pub limit: Option<usize>,
    /// The `next_cursor` of the page before this one; opaque.
    pub cursor: Option<String>,
}

impl TaskListQuery {
    pub fn limit(&self) -> usize {
        self.limit.unwrap_or(50).clamp(1, 200)
    }
}

/// One row of `GET /v1/tasks`: what a list, the board and the CLI table show
/// of a task. `GET /v1/tasks/{id}` gives the rest: the description, the
/// agents and what each one spent. A row leaves out each field that is null,
/// false or empty.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TaskRowDto {
    pub id: String,
    /// The parent of a subtask (`TaskDto.parent_id`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    /// The fan-out step of a subtask (`TaskDto.parent_step`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_step: Option<String>,
    /// The subtasks of each fan-out step, counted (`TaskDto.subtasks`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subtasks: Vec<SubtaskCountDto>,
    pub title: String,
    pub status: TaskStatus,
    /// The column the task is in while it is `in_progress`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<String>,
    /// The columns of the task (`TaskDto.steps`), in short.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<TaskRowStepDto>,
    /// What the one agent of a task with no workflow runs on. Absent for a
    /// task with columns, whose agents only `GET /v1/tasks/{id}` gives.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<TaskRowAgentDto>,
    /// The agent went idle without advancing the task.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stalled: bool,
    /// An agent of the task has a live session.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub running: bool,
    /// Why the task ended, or why it waits (`TaskDto.reason`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub branch: String,
    /// How the task lands (`TaskDto.landing`).
    #[serde(default)]
    #[schema(required = true)]
    pub landing: Landing,
    /// What the task waits for on its step (`TaskDto.wait`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait: Option<TaskWait>,
    /// The members of the parallel step that the task is on
    /// (`TaskDto.members`), with no report.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<TaskRowMemberDto>,
    /// The pull or merge request of the task (`TaskDto.pr_url`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pr_url: Option<String>,
    /// The pull request operation of a review or babysit task
    /// (`TaskDto.operation`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation: Option<ariadne_core::workflow::PrOperation>,
    /// Ids of tasks that must finish before this one starts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub depends_on: Vec<String>,
    /// Ids of the unfinished dependencies the task started on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stacked_on: Vec<String>,
    /// What the agents of this task have spent between them.
    pub usage: TokenUsageDto,
    /// The usage of the task and of each subtask below it
    /// (`TaskDto.tree_usage`). A row of a task with no subtask leaves it out:
    /// it is equal to `usage`, and a page of rows stays small.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tree_usage: Option<TokenUsageDto>,
    pub created_at: String,
    pub updated_at: String,
    /// The latest RFC 3339 activity of a session of this task, ended sessions included.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_activity_at: Option<String>,
    /// The host the task runs on; absent for `local`.
    #[serde(default = "local_host", skip_serializing_if = "is_local_host")]
    #[schema(example = "worker")]
    pub host: String,
    /// The durable id of the daemon that runs the task; absent for the daemon
    /// that answers the page, whose id is `TaskPageDto.daemon_id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_daemon_id: Option<String>,
    /// The source progress is stale after a loss of the host.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub host_unreachable: bool,
    /// The daemon has still to choose the host.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub host_pending: bool,
    /// Whose task this is, for a task that a worker runs for another daemon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub execution_context: Option<TaskRowContext>,
}

fn is_local_host(host: &str) -> bool {
    host == LOCAL_HOST
}

/// One column of a [`TaskRowDto`].
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TaskRowStepDto {
    pub id: String,
    pub title: String,
    /// A daemon of the release before gives none: it has agent steps alone.
    #[serde(default)]
    #[schema(required = true)]
    pub form: crate::workflows::StepForm,
    /// The column whose session this one shares.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// The gates of the column, in the order of the document.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gates: Vec<StepGate>,
    /// The members of a parallel step, in the order of its list.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<TaskRowStepMemberDto>,
}

/// One member of a parallel step of a task, in a list.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TaskRowStepMemberDto {
    pub id: String,
    pub title: String,
}

/// One member of the parallel step that a task is on, in a list.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TaskRowMemberDto {
    pub id: String,
    pub title: String,
    pub status: MemberStatus,
}

/// What the one agent of a task with no workflow runs on.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TaskRowAgentDto {
    /// `<agent>:<model>`.
    #[schema(example = "codex-acp:o3")]
    pub model: String,
    /// Absent where the agent runs the model at its own effort.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
}

/// The part of [`TaskExecutionContext`] that a list reads.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TaskRowContext {
    /// Persistent daemon ID of the worker that owns execution.
    pub execution_owner: String,
    /// The parent on the source. Absent for a task with no parent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_parent: Option<RemoteTaskParent>,
    /// The daemon that the task belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_daemon_id: Option<String>,
}

impl RemoteTaskProtocol {
    /// Whether the worker reads the landing of a draft.
    pub fn takes_tree(&self) -> bool {
        self.capabilities.iter().any(|c| c == TASK_TREE)
    }
}

impl TaskRowDto {
    /// The row of `task` in a page that the daemon `daemon_id` answers.
    pub fn of(task: TaskDto, daemon_id: &str) -> Self {
        Self {
            running: task.agents.iter().any(|agent| agent.session_id.is_some()),
            agent: task
                .agents
                .into_iter()
                .find(|agent| agent.step.is_empty())
                .map(|agent| TaskRowAgentDto {
                    model: agent.model,
                    effort: agent.effort,
                }),
            steps: task
                .steps
                .into_iter()
                .map(|step| TaskRowStepDto {
                    id: step.id,
                    title: step.title,
                    form: step.form,
                    session: step.session,
                    gates: step.gates,
                    members: step
                        .members
                        .into_iter()
                        .flatten()
                        .map(|member| TaskRowStepMemberDto {
                            id: member.id,
                            title: member.title,
                        })
                        .collect(),
                })
                .collect(),
            members: task
                .members
                .into_iter()
                .map(|member| TaskRowMemberDto {
                    id: member.id,
                    title: member.title,
                    status: member.status,
                })
                .collect(),
            usage: task.usage.total,
            tree_usage: (!task.subtasks.is_empty()).then_some(task.tree_usage),
            parent_id: task.parent_id,
            parent_step: task.parent_step,
            subtasks: task.subtasks,
            host_daemon_id: Some(task.host_daemon_id).filter(|id| id != daemon_id),
            execution_context: task.execution_context.map(|context| TaskRowContext {
                execution_owner: context.execution_owner,
                source_parent: context.source_parent,
                source_daemon_id: context.source_daemon_id,
            }),
            id: task.id,
            title: task.title,
            status: task.status,
            step: task.step,
            stalled: task.stalled,
            reason: task.reason,
            branch: task.branch,
            landing: task.landing,
            wait: task.wait,
            pr_url: task.pr_url,
            operation: task.operation,
            depends_on: task.depends_on,
            stacked_on: task.stacked_on,
            created_at: task.created_at,
            updated_at: task.updated_at,
            last_activity_at: None,
            host: task.host,
            host_unreachable: task.host_unreachable,
            host_pending: task.host_pending,
        }
    }
}

/// One page of `GET /v1/tasks`, newest task first.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TaskPageDto {
    pub tasks: Vec<TaskRowDto>,
    /// The durable id of the daemon that answers: the `host_daemon_id` of
    /// each row that names none.
    pub daemon_id: String,
    /// The `cursor` that continues after this page; null on the last one.
    pub next_cursor: Option<String>,
    /// How many tasks the filters leave, over every page.
    pub total: usize,
}

/// Body of `POST /v1/tasks/{id}/step/complete`: the current column's agent
/// hands the task to the next column, or finishes it from the last one.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CompleteStepRequest {
    /// What the next column's agent is briefed with.
    pub reason: String,
    /// The commit the task landed as, which the `merged` gate checks, and the
    /// `landed` gate of a task that lands by a squash merge.
    pub merge_commit: Option<String>,
    /// The task has nothing to land: its work is on the base branch
    /// already. The column's gate then passes only where the task branch
    /// holds no commit past the base and the worktree is clean.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_change: bool,
}

/// Body of `POST /v1/tasks/{id}/step/fail`: the current column's agent hands
/// the task back to the previous column, or fails it from the first one.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct FailStepRequest {
    /// What the previous column's agent is told to fix.
    pub reason: String,
}

/// Body of `POST /v1/tasks/{id}/approve`: the user approves the step that the
/// task waits on.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ApproveStepRequest {
    /// What the next step's agent reads after the report of this step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Body of `POST /v1/tasks/{id}/send-back`: the user sends back the step that
/// the task waits on.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SendBackRequest {
    /// What the agent that gets the work back must change. A blank one is
    /// refused.
    #[serde(default)]
    #[schema(required = true)]
    pub note: String,
}

/// Saved workflow columns; catalog edits do not change these columns.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskWorkflowContext {
    pub name: String,
    pub steps: Vec<crate::workflows::WorkflowStepDto>,
}

/// Worker context sufficient for task inspection with no task for the parent.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TaskExecutionContext {
    /// The parent on the source. Null for a task with no parent.
    #[serde(default)]
    #[schema(required = true)]
    pub source_parent: Option<RemoteTaskParent>,
    /// The goal that a source of the release before named in its draft, as it
    /// sent it: that source checks it on each report
    /// (http-api-event-stream-and-usage, "Report of a far task between two
    /// releases"). Absent for each other task.
    #[serde(
        default,
        rename = "source_goal",
        skip_serializing_if = "Option::is_none"
    )]
    #[schema(ignore)]
    pub older_source_goal: Option<serde_json::Value>,
    /// The persistent daemon ID of the source. A connection alias or a tunnel
    /// address is no identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_daemon_id: Option<String>,
    /// Persistent daemon ID of the worker that owns execution.
    pub execution_owner: String,
    pub workflow: TaskWorkflowContext,
    /// Draft edits advance this revision. Authorization must name this revision.
    pub revision: i64,
    pub authorized: bool,
    /// The source-authorized revision. It remains stable through task retries.
    pub authorized_revision: Option<i64>,
    /// The move that made this copy, empty where no move made it (hosts).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub move_id: String,
}

/// The error code of a worker that a draft does not name: it makes no copy of
/// the task (hosts, "Create draft at another worker").
pub const ANOTHER_WORKER: &str = "another_worker";

/// Repeatable creation of a blocked worker draft. Use PATCH /v1/tasks/{id} to edit it.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateRemoteTaskRequest {
    pub repo_id: String,
    /// The named base to fetch on the worker. None uses its repository base.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_branch: Option<String>,
    /// How the task lands. A source of an older release names none, and a
    /// worker with `task-tree-v1` refuses a new draft of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub landing: Option<Landing>,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_source: Option<String>,
    /// The first agent session of a provisionally titled standalone task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_session_id: Option<String>,
    #[serde(default)]
    pub description: String,
    /// The issue that the task came from. Needs `task-tree-v1`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue_url: Option<String>,
    /// The goal of a source of the release before. A new draft of such a source
    /// is refused, and the repeated create of an older one still reads (hosts,
    /// "Draft of a source of an older release").
    #[serde(
        default,
        rename = "source_goal",
        skip_serializing_if = "Option::is_none"
    )]
    #[schema(ignore)]
    pub older_source_goal: Option<serde_json::Value>,
    /// The persistent daemon ID of the source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_daemon_id: Option<String>,
    pub workflow: TaskWorkflowContext,
    pub agents: Vec<AgentAssignment>,
    /// Set where the source moved the task here from another host (hosts).
    /// It replaces a copy of the same task that this worker cancelled, or
    /// that it never got authorization for. Needs `task-moves-v1`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved: Option<RemoteTaskMove>,
    /// The parent on the source, for a subtask alone. The worker holds no
    /// task for it. Needs `task-tree-v1`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<RemoteTaskParent>,
    /// The daemon ID of the worker that the source sends the draft of a
    /// create to. Another worker behind the endpoint refuses it with `409`
    /// and makes no copy. A move names its worker in `moved`. Needs
    /// `task-tree-v1`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_id: Option<String>,
}

/// The parent of a far subtask, a task of the source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RemoteTaskParent {
    pub id: String,
    pub title: String,
    /// The fan-out step of the parent that the subtask belongs to.
    pub step: String,
}

/// How a moved task starts on its new host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RemoteTaskMove {
    /// The move, unique for each one. A revoke names it, so it reaches only
    /// the copy this move made.
    pub id: String,
    /// The column the task was in on its old host. It starts on this column,
    /// not on the first one. Null = the first column.
    #[serde(default)]
    pub step: Option<String>,
    /// The branch the task works on. It keeps it on every host, also after a
    /// rename.
    pub branch: String,
    /// The daemon ID of the worker the source sends the draft to. Another
    /// worker behind the endpoint refuses it with `409` and makes no copy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_id: Option<String>,
}

/// Body of `POST /v1/remote-tasks/{id}/revoke`: the source no longer owns
/// the copy that move `move_id` made (hosts).
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RevokeRemoteTaskRequest {
    /// The move that made the copy, empty for a copy that no move made.
    #[serde(default)]
    pub move_id: String,
    /// The move that revokes the copy. The same revoke again answers
    /// `revoked`, so a source that lost the answer can ask again.
    #[serde(default)]
    pub by: String,
    /// The copy's `updated_at` as the source last read it. A copy that
    /// changed since, by an edit or a new status, is left as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
    /// Cancel the copy also where it started. Without it, a copy that
    /// started or has a running agent is left as it is.
    #[serde(default)]
    pub force: bool,
    /// The daemon ID of the worker the source revokes the copy on. Another
    /// worker behind the same endpoint refuses the revoke with `409`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_id: Option<String>,
}

/// What a revoke did to the copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RevokeOutcome {
    /// The copy is cancelled now, and cannot start.
    Revoked,
    /// The copy was cancelled before.
    Ended,
    /// The copy finished.
    Finished,
    /// The worker holds a later copy, which the revoke leaves as it is.
    Newer,
    /// The worker holds no copy of the task.
    Missing,
    /// The copy started, or its agent runs. It is left as it is.
    Running,
    /// The copy changed since the source read it. It is left as it is.
    Changed,
}

/// Answer of `POST /v1/remote-tasks/{id}/revoke`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct RevokeRemoteTaskResponse {
    pub outcome: RevokeOutcome,
    /// The daemon ID of the worker that answered.
    #[serde(default)]
    pub worker_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AuthorizeRemoteTaskRequest {
    pub revision: i64,
    /// The move that made the copy the source authorizes (hosts). A worker
    /// refuses the authorization of another copy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub move_id: Option<String>,
}

/// Explicit protocol negotiation, independent of application version.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct RemoteTaskProtocol {
    /// Negotiated optional operations. New source references require source-dependency-controls-v1.
    #[serde(default)]
    pub capabilities: Vec<String>,
    pub protocol: String,
    pub daemon_id: String,
}

/// Fail one unauthorized draft revision after a source dependency failure.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct FailRemoteDependencyRequest {
    pub revision: i64,
    pub operation_id: String,
    pub reason: String,
}

/// Retry the identified dependency failure into a newer blocked draft revision.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RetryRemoteDependencyRequest {
    pub revision: i64,
    pub operation_id: String,
}

/// Both fenced source dependency operations are required for new source references.
pub const SOURCE_DEPENDENCY_CONTROLS: &str = "source-dependency-controls-v1";

/// A worker takes a moved task, `CreateRemoteTaskRequest.moved`, and revokes
/// a copy with `POST /v1/remote-tasks/{id}/revoke` (hosts).
pub const TASK_MOVES: &str = "task-moves-v1";

/// A worker takes and fetches the named base of a remote draft.
pub const NAMED_BASE: &str = "named-base-v1";

/// The worker accepts title provenance for standalone tasks.
pub const TASK_TITLES: &str = "task-titles-v1";

/// A worker takes the saved steps, the landing and the parent of a task. A host
/// that lacks it is a host of the release before: it gets no workflow, neither
/// repository option and no default workflow (hosts).
pub const TASK_TREE: &str = "task-tree-v1";

/// The filtered, resumable event stream and the batched read (daemon-link, part
/// A).
pub const LINK_STREAM: &str = "link-stream-v1";

/// The most ids that one `POST /v1/remote-tasks/read` takes (daemon-link, "Size
/// of the batched read").
pub const READ_BATCH: usize = 500;

/// Body of `POST /v1/remote-tasks/read`: the tasks a source reads again.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadRemoteTasksRequest {
    /// 500 ids at most.
    pub ids: Vec<String>,
}

/// Answer of `POST /v1/remote-tasks/read`, in the order of the ids asked.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ReadRemoteTasksResponse {
    pub tasks: Vec<TaskDto>,
    /// The ids that name no task on this daemon.
    pub missing: Vec<String>,
}

/// Create user-owned local work with its own saved columns.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateStandaloneTaskRequest {
    /// Omit or leave blank to start with a title from the description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default)]
    pub description: String,
    /// The repository of the task. Required for a task with no parent. A
    /// subtask works in the repository of its parent, and a create that
    /// names one beside `parent_id` is refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo_id: Option<String>,
    /// The task that this one is a subtask of. The parent is `in_progress`
    /// on a fan-out step; the subtask runs the subflow of that step, lands
    /// by `merge` on the branch of the parent, and takes no `workflow`,
    /// `repo_id`, `base_branch` or `issue_url` of its own. Its title is
    /// required.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    /// The fan-out step of the parent that the subtask belongs to. Omitted
    /// = the step that the parent is on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_step: Option<String>,
    /// Ids of the subtasks of the same parent that must finish before this
    /// one starts. Only a subtask takes dependencies here.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub depends_on: Vec<String>,
    /// The workflow the task runs. Omitted or null = the default workflow of
    /// the repository. It cannot change once the task is created.
    #[serde(default)]
    pub workflow: Option<String>,
    /// The issue that the task comes from. Its first agent is told to close it
    /// with the landing. A subtask takes none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(example = "https://github.com/acme/widgets/issues/12")]
    pub issue_url: Option<String>,
    /// One agent for each step and each member of the workflow that takes one.
    /// A step with a `session` takes none, and so do the steps of a subflow.
    pub agents: Vec<AgentAssignment>,
    /// The host to run the task on: `local` for this daemon, else a `ready`
    /// host of `GET /v1/hosts`. Omitted = the daemon places the task on the
    /// best eligible host when the task can start. A task whose workflow has a
    /// step with a `subflow` then runs on this daemon, and each of its
    /// subtasks is placed. With a host, the whole tree runs on that host: a
    /// subtask of a task on a far host names no other one.
    pub host: Option<String>,
    /// The branch the task starts from and lands on, one that the checkout
    /// has. Omitted or null = the base branch of the repository, as it is at
    /// each use. It cannot change once the task is created.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(example = "release/2.1")]
    pub base_branch: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::TaskDto;

    /// A report of a daemon of the release before has no base, and the goal
    /// that it names is read past.
    #[test]
    fn a_task_of_an_older_daemon_is_read() {
        let task: TaskDto = serde_json::from_value(serde_json::json!({
            "id": "task", "goal_id": "goal", "repo_id": "repo", "title": "Search",
            "description": "", "status": "pending", "step": null, "agents": [],
            "depends_on": [], "branch": "search", "worktree_path": null, "stalled": false,
            "merge_commit": null, "pr_url": null, "reason": null,
            "usage": {"total": {"input_tokens": 0, "cached_input_tokens": 0, "output_tokens": 0},
                      "agents": []},
            "created_at": "then", "updated_at": "then",
        }))
        .unwrap();
        assert_eq!(task.base_branch, "");
        assert_eq!((task.parent_id, task.parent_title), (None, None));
        assert_eq!(task.older_source_goal.as_deref(), Some("goal"));
    }
}
