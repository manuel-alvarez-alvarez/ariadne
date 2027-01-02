//! Row types. Enum-typed columns are stored as TEXT and surfaced as `String`;
//! [`enum_columns`] below is where each of them is read back as its
//! `ariadne-core` enum.

use std::str::FromStr;

use ariadne_core::plan_document::{PlanDocumentAuthor, PlanProblem};
use ariadne_core::workflow::StepGate;
use ariadne_core::{
    Actor, AttentionReason, ForgeKind, GoalStatus, Landing, PermissionMode, Seat, SessionStatus,
    SkillScope, SpecificationTool, TaskStatus, TaskWait,
};

use crate::defaults::{
    EXPLAINER_SKILL, ORCHESTRATION_SKILL, PR_REVIEWER_SKILL, default_dashboard_document,
    default_skill_document, default_skill_scope, default_workflow_document, skill_summary,
};

/// The typed reading of a TEXT column that holds a core enum. The accessor
/// and the column share a name; brackets mark a nullable column, which reads
/// back as `Option`.
///
/// A spelling the enum does not know is a schema violation rather than an
/// input error — nothing outside this crate writes these columns — so it
/// panics instead of widening every caller's error type.
macro_rules! enum_columns {
    ($($entity:ident { $($name:ident: $ty:tt),+ $(,)? })+) => {
        $(impl $entity {
            $(enum_columns!(@one $name: $ty);)+
        })+
    };
    (@one $name:ident: [$ty:ty]) => {
        pub fn $name(&self) -> Option<$ty> {
            self.$name.as_deref().map(|v| {
                <$ty>::from_str(v)
                    .unwrap_or_else(|_| panic!(concat!("invalid ", stringify!($name), " in db")))
            })
        }
    };
    (@one $name:ident: $ty:ty) => {
        pub fn $name(&self) -> $ty {
            <$ty>::from_str(&self.$name)
                .unwrap_or_else(|_| panic!(concat!("invalid ", stringify!($name), " in db")))
        }
    };
}

enum_columns! {
    Goal { status: GoalStatus }
    Task {
        status: TaskStatus,
        landing: Landing,
        wait: [TaskWait],
    }
    ForgeIntegration { kind: ForgeKind }
    Repository {
        landing: Landing,
        specification: SpecificationTool,
    }
    AgentSession {
        seat: [Seat],
        status: SessionStatus,
        attention_reason: [AttentionReason],
    }
}

/// A skill: one document that tells a generic agent how to do one kind of
/// work. Its name is its identity — an agent loads it by name — and the
/// document is the whole `SKILL.md`, frontmatter included.
///
/// A `NULL` document is a built-in still on the text Ariadne ships, which is
/// why rewording a shipped skill reaches every database without a migration.
/// A skill the user wrote has no default behind it and carries its own text.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Skill {
    pub name: String,
    /// The document set on this skill, or NULL while a built-in runs on the
    /// text Ariadne ships. Read through [`Skill::document_text`].
    pub document: Option<String>,
    pub builtin: i64,
    pub created_at: String,
    pub updated_at: String,
    /// The scope of a skill of the user's own, as [`SkillScope`] spells it,
    /// or NULL where none was named. Read through [`Skill::scope`].
    pub scope: Option<String>,
}

impl Skill {
    /// What the skill is for: the scope of the catalog for a shipped one.
    pub fn scope(&self) -> Option<SkillScope> {
        match self.is_builtin() {
            true => default_skill_scope(&self.name),
            false => self.scope.as_deref().and_then(|scope| scope.parse().ok()),
        }
    }

    /// Whether Ariadne ships this skill, and so whether it has a default to
    /// be reset to and refuses deletion.
    pub fn is_builtin(&self) -> bool {
        self.builtin != 0
    }

    /// The document an agent loading this skill reads: the one set on it, or
    /// the text Ariadne ships under its name.
    ///
    /// The empty string is unreachable through the store — the schema refuses
    /// a non-built-in with no document, and a built-in always has one to fall
    /// back on — and is here so that a row written by a future build that this
    /// one no longer ships reads as an empty skill rather than a panic.
    pub fn document_text(&self) -> &str {
        self.document
            .as_deref()
            .or_else(|| default_skill_document(&self.name))
            .unwrap_or("")
    }

    /// Whether [`Skill::document_text`] is the shipped text rather than one
    /// somebody wrote.
    pub fn document_is_default(&self) -> bool {
        self.document.is_none()
    }

    /// The one line the index in an agent's system prompt carries: the
    /// `description` of the document's frontmatter, or the name where the
    /// document names none.
    pub fn summary(&self) -> &str {
        skill_summary(self.document_text()).unwrap_or(&self.name)
    }

    /// The seat this skill serves, read off the name and stored nowhere:
    /// `orchestration` is the orchestrator's own playbook, `pr-reviewer` is
    /// loaded by the daemon itself for a review session, `explainer` for an
    /// explanation, and every other skill is a task agent's to be staffed on,
    /// `pr-babysit` included.
    pub fn seat(&self) -> SkillSeat {
        SkillSeat::of(&self.name)
    }
}

/// One saved revision of the plan document of a goal (plan-documents).
#[derive(Debug, Clone)]
pub struct PlanDocument {
    pub goal_id: String,
    /// Counts from 1 for each goal.
    pub revision: i64,
    pub author: PlanDocumentAuthor,
    pub text: String,
    /// What the check of the save found, in the order of the lines.
    pub problems: Vec<PlanProblem>,
    /// The revision that the user approved, whichever one this is.
    pub approved_revision: Option<i64>,
    /// The highest revision before this one saved by the other author, or
    /// none where the other author saved none before it.
    pub other_author_revision: Option<i64>,
}

/// Where a skill's work sits: the orchestrator's seat, a task agent's, a
/// pull request's, or an explainer's.
///
/// A skill's seat is a fact of its name, not of any row — which is what lets
/// the shipped playbook stay a skill like the rest, resettable and editable,
/// without a column saying whose it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillSeat {
    /// Loaded by every orchestrator session, staffable on nothing.
    Orchestrator,
    /// Staffed on the agent of a workflow column.
    Task,
    /// A skill of a pull request: `pr-reviewer` is loaded by the daemon
    /// onto the session that reviews a request (reviewing-a-request) and staffs
    /// no task agent but a review operation's.
    PullRequest,
    /// Loaded by the daemon onto each explainer session (explanations),
    /// staffable on nothing.
    Explainer,
}

impl SkillSeat {
    /// The seat of the skill called `name`.
    pub fn of(name: &str) -> Self {
        match name {
            ORCHESTRATION_SKILL => Self::Orchestrator,
            PR_REVIEWER_SKILL => Self::PullRequest,
            EXPLAINER_SKILL => Self::Explainer,
            _ => Self::Task,
        }
    }
}

/// A workflow: an ordered list of steps that a task walks. Its name is its identity, and the document is the whole
/// of the syntax `ariadne_core::workflow::parse` reads.
///
/// A `NULL` document is a built-in still on the text Ariadne ships, the same
/// way a [`Skill`]'s is.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Workflow {
    pub name: String,
    /// The document set on this workflow, or NULL while a built-in runs on
    /// the text Ariadne ships. Read through [`Workflow::document_text`].
    pub document: Option<String>,
    pub builtin: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Dashboard {
    pub name: String,
    pub document: Option<String>,
    pub builtin: i64,
    pub created_at: String,
    pub updated_at: String,
}
impl Dashboard {
    pub fn is_builtin(&self) -> bool {
        self.builtin != 0
    }
    pub fn document_text(&self) -> &str {
        self.document
            .as_deref()
            .or_else(|| default_dashboard_document(&self.name))
            .unwrap_or("")
    }
    pub fn document_is_default(&self) -> bool {
        self.document.is_none()
    }
}

impl Workflow {
    /// Whether Ariadne ships this workflow, and so whether it has a default
    /// to be reset to and refuses deletion.
    pub fn is_builtin(&self) -> bool {
        self.builtin != 0
    }

    /// The document that stages an agent: the one set on it, or the text
    /// Ariadne ships under its name.
    pub fn document_text(&self) -> &str {
        self.document
            .as_deref()
            .or_else(|| default_workflow_document(&self.name))
            .unwrap_or("")
    }

    /// Whether [`Workflow::document_text`] is the shipped text rather than
    /// one somebody wrote.
    pub fn document_is_default(&self) -> bool {
        self.document.is_none()
    }

    /// What [`Workflow::document_text`] parses into, or why it does not parse.
    ///
    /// Each save proved its document, but the upgrade to YAML leaves a stored
    /// document that it cannot convert (workflows, "Stored document that the
    /// conversion cannot read").
    pub fn parsed(
        &self,
    ) -> Result<ariadne_core::workflow::Workflow, ariadne_core::workflow::WorkflowParseError> {
        ariadne_core::workflow::parse(self.document_text())
    }
}

/// The flags one registry agent is launched with, shared by every session
/// that runs on it. A row exists only once somebody has set flags; an agent
/// with none is launched with its registry command alone.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct AgentConfig {
    /// The id of the agent in the ACP registry.
    pub agent_id: String,
    /// JSON array of argv strings.
    pub extra_flags: String,
    pub updated_at: String,
}

impl AgentConfig {
    pub fn extra_flags(&self) -> Vec<String> {
        serde_json::from_str(&self.extra_flags).unwrap_or_default()
    }
}

/// The catalog discovery last read from one registry agent, and the command
/// and version it was read from.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct AcpCatalog {
    /// The id of the agent in the ACP registry.
    pub agent_id: String,
    /// JSON array of argv strings.
    pub command: String,
    pub version: String,
    /// JSON, opaque to the store: discovery writes it and reads it back.
    pub catalog: String,
    pub read_at: String,
}

impl AcpCatalog {
    pub fn command(&self) -> Vec<String> {
        serde_json::from_str(&self.command).unwrap_or_default()
    }
}

/// The last accepted index download and its source.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct AcpRegistryIndex {
    pub url: String,
    pub document: String,
    pub fetched_at: String,
}

/// The fetches of the model prices (model-prices). The document and its time
/// are absent before the first good fetch.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct KeptModelPrices {
    pub attempted_at: String,
    pub document: Option<String>,
    pub fetched_at: Option<String>,
}

/// One registry agent that Ariadne installed (agent-install).
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct InstalledAgent {
    /// The id of the agent in the ACP registry.
    pub id: String,
    pub version: String,
    /// `binary`, `npx` or `uvx`.
    pub kind: String,
    /// The JSON of the index entry, with the distributions of all platforms.
    pub entry: String,
    /// The program path, relative to the version directory.
    pub program: String,
    /// JSON array of the arguments.
    pub args: String,
    /// JSON object of the environment.
    pub env: String,
    pub installed_at: String,
}

impl InstalledAgent {
    pub fn args(&self) -> Vec<String> {
        serde_json::from_str(&self.args).unwrap_or_default()
    }

    pub fn env(&self) -> std::collections::BTreeMap<String, String> {
        serde_json::from_str(&self.env).unwrap_or_default()
    }
}

/// The one forge settings row (webhooks-and-tunnel).
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct ForgeSettings {
    /// Whether the daemon opens a tunnel to the webhook listener.
    pub tunnel_enabled: bool,
    /// The smee.io channel the tunnel listens on; None until the first tunnel.
    pub tunnel_channel: Option<String>,
    pub updated_at: String,
}

/// The one AI permission settings row (the-ai-permission-mode).
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct AiPermissionSettings {
    pub enabled: bool,
    /// Danger at or below this value is allowed, 0 to 1.
    pub allow_threshold: f64,
    /// Danger at or above this value is denied, 0 to 1.
    pub deny_threshold: f64,
    /// The name of the AI gateway to ask (ai-gateways). It can name one that is
    /// gone.
    pub gateway: Option<String>,
    /// The id of the decision model on that gateway.
    pub model: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct LearnedPermission {
    pub id: String,
    pub repository_id: String,
    pub tool_name: String,
    /// The normalized input the row answers for.
    pub key: String,
    /// `once`, `command` or `family`.
    pub level: String,
    /// The command family, else the tool name.
    pub family: String,
    /// The derived risk tags of the request, as a JSON array.
    pub risk_tags: String,
    /// `repository` or `all`.
    pub scope: String,
    /// The ACP `toolCall` as JSON, its `rawInput` with sorted keys.
    pub tool_call: String,
    /// The ACP `options` as JSON.
    pub options: String,
    pub selected_option: String,
    /// The repository permission mode at the time of the decision.
    pub target: String,
    /// The model decision as JSON, when the model was called.
    pub output: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// A git repository registered once, globally, and named by id from there on.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Repository {
    pub auto_merge: bool,
    /// The workflow a new goal runs on where its request names none
    /// (workflows): a name of the catalog.
    pub default_workflow: String,
    pub id: String,
    /// As [`Landing`] spells it. Read through [`Repository::landing`].
    pub landing: String,
    /// As [`SpecificationTool`] spells it. Read through
    /// [`Repository::specification`].
    pub specification: String,
    /// Absolute path of the checkout.
    pub path: String,
    pub base_branch: String,
    pub description: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    /// How the ACP permission requests of its sessions are answered, as
    /// [`PermissionMode`] spells it. Read through
    /// [`Repository::permission_mode`].
    pub permission_mode: String,
    /// The forge its remote is on, where it has a usable one
    /// (forge-integration). Not a column: every read of a repository through
    /// the store fills it.
    #[sqlx(skip)]
    pub forge: Option<ForgeIntegration>,
}

/// The forge a repository's remote is on, and whether Ariadne works with it
/// (forge-integration). `host`, `owner` and `name` are lower-cased.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct ForgeIntegration {
    pub repository_id: String,
    /// As [`ForgeKind`] spells it. Read through [`ForgeIntegration::kind`].
    pub kind: String,
    pub host: String,
    pub owner: String,
    pub name: String,
    /// The name of the remote it was read off, `origin` where there is one.
    pub remote: String,
    pub enabled: bool,
    /// The account the forge CLI is signed in as, stored on enable.
    pub login: Option<String>,
    pub webhook_id: Option<i64>,
    pub webhook_secret: Option<String>,
    pub webhook_url: Option<String>,
    pub webhook_state: String,
    pub webhook_error: Option<String>,
    pub webhook_last_delivery_at: Option<String>,
    /// Why the last fetch of its requests failed; None once one succeeds.
    pub fetch_error: Option<String>,
    /// Whether Ariadne registers a hook for this repository. Off, it polls.
    pub webhook_enabled: bool,
    /// Whole minutes between timer fetches, 1 to 60; None means the default.
    pub poll_interval_minutes: Option<i64>,
    /// Whether the forge refused the last hook registration for rights:
    /// timer fetches retry it while this holds.
    pub webhook_rights_refused: bool,
    pub detected_at: String,
    pub updated_at: String,
}

impl Repository {
    /// How the ACP permission requests of its sessions are answered. A row
    /// written by a future build that spells it some other way reads as
    /// `ask`, the one mode that approves nothing on its own.
    pub fn permission_mode(&self) -> PermissionMode {
        self.permission_mode.parse().unwrap_or(PermissionMode::Ask)
    }
}

/// The model, and optionally the effort, that a goal's orchestrator or one
/// of a task's agents runs on.
///
/// The model is `<agent>:<model>` (`ariadne_core::models::ModelRef`): the id
/// of an agent in the ACP registry, and a model of it. It is required — no
/// agent default stands in for one. Only the effort may be left out, which
/// runs the model at whatever the agent runs it at. There is nothing behind a
/// pin to fall back to: what the orchestrator sized the agent at, or what the
/// user chose instead, is the whole of the answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentPin {
    pub model: String,
    /// None = whatever the agent runs that model at.
    pub effort: Option<String>,
}

impl AgentPin {
    /// The `(model, effort)` a row is written with.
    pub(crate) fn columns(pin: &AgentPin) -> (String, Option<String>) {
        (pin.model.clone(), pin.effort.clone())
    }
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Goal {
    pub repository_id: String,
    /// The base branch its create named, which never changes. None = the
    /// base branch of its repository. Read through [`Goal::base_in_effect`].
    pub base_branch: Option<String>,
    /// The workflow every task of this goal runs on (workflows): a name of the
    /// catalog, whose columns the goal snapshotted into its `goal_steps` when
    /// it was created. Read with [`crate::Store::goal_steps`].
    pub workflow: String,
    pub id: String,
    pub title: String,
    pub title_source: Option<String>,
    pub description: String,
    pub issue_url: Option<String>,
    pub status: String,
    /// Whether this goal has an orchestrator for its lifetime.
    pub orchestrated: bool,
    /// The goal on the daemon that supplies tasks to this linked goal.
    pub origin_goal_id: Option<String>,
    /// Model this goal's orchestrator runs on, `<agent>:<model>`.
    pub model: String,
    /// Effort that model is run at. None = whatever the agent runs it at.
    pub effort: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    /// The goal's failed and stalled task ids, each with the id of the
    /// `task_transitions` row that moved it to `failed` when the
    /// orchestrator's own `session/prompt` turn confirmed it (a JSON
    /// array of `[id, transition id]` pairs). See
    /// [`crate::Store::confirm_goal_orchestrator_answered`].
    pub orchestrator_answered_failed_task_ids: Option<String>,
    /// When `scheduler::goals::orchestrator_could_not_start` gave up on
    /// this goal's orchestrator, distinct from the `disconnected` flag a
    /// mere crash raises. `None` while automatic recovery still owns it.
    pub orchestrator_given_up_at: Option<String>,
    /// Whether that give-up was the watchdog's own exhausted-relaunch
    /// decision (`scheduler::quiet::relaunch_wedged`, a session that
    /// started and then stopped answering) rather than
    /// `orchestrator_could_not_start`'s (one that never got off the
    /// ground). Meaningless while `orchestrator_given_up_at` is `None`.
    pub orchestrator_given_up_wedged: bool,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Task {
    /// The column the task is in while it is `in_progress`; None before its
    /// first column and once it has ended.
    pub step: Option<String>,
    pub id: String,
    pub goal_id: Option<String>,
    pub repo_id: String,
    pub title: String,
    pub title_source: Option<String>,
    pub title_session_id: Option<String>,
    pub description: String,
    pub status: String,
    pub branch: String,
    /// The base branch the create of a goal-less task named, which never
    /// changes. None = the base of its goal or of its repository. Read
    /// through [`crate::Store::task_base_branch`].
    pub base_branch: Option<String>,
    pub worktree_path: Option<String>,
    pub stalled: i64,
    /// The commit the task landed as, where its last column reported one.
    pub merge_commit: Option<String>,
    /// URL of the pull or merge request this task's landing step opened, once
    /// it has. None for a task landed directly.
    pub pr_url: Option<String>,
    /// How the task lands, fixed at its creation, as [`Landing`] spells it.
    /// Read through [`Task::landing`].
    pub landing: String,
    /// What the task waits for on its step, after the agent passed it, as
    /// [`TaskWait`] spells it. Read through [`Task::wait`].
    pub wait: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    /// The host a far task runs on (hosts). None for a task on this daemon.
    pub host: Option<String>,
    /// The linked goal on the host, once the far task is sent there.
    pub far_goal_id: Option<String>,
    /// The task on the host, once the far task is sent there.
    pub far_task_id: Option<String>,
    /// 1 while the host of a far task is not `ready`.
    pub host_unreachable: i64,
    /// On a linked goal, the id of the far task on the goal's daemon that
    /// this task runs.
    pub origin_task_id: Option<String>,
    /// The task that this one is a subtask of. None for a task with no
    /// parent.
    pub parent_id: Option<String>,
    /// The fan-out step of the parent that the subtask belongs to.
    pub parent_step: Option<String>,
    /// The place of the subtask among the subtasks of its parent, in the
    /// order of their creation.
    pub subtask_ordinal: Option<i64>,
    /// The issue that a task with no parent came from (issues-and-goals,
    /// "Issue URL of a task").
    pub issue_url: Option<String>,
}

impl Task {
    /// Whether the agent of its fan-out step passed it, and the task waits
    /// for the end of each subtask of that step (workflows, "Pass of a
    /// fan-out step").
    pub fn waits_for_subtasks(&self) -> bool {
        self.wait() == Some(TaskWait::Subtasks)
    }

    /// Whether the task is a subtask of another one.
    pub fn is_subtask(&self) -> bool {
        self.parent_id.is_some()
    }

    /// The gate that `step` of this task checks before an approval: a `landed`
    /// gate is the one of the landing of the task (workflows, "Rules of a
    /// landing step"). None where the step has no such gate, or one that this
    /// release does not know.
    pub fn gate_of(&self, step: &GoalStep) -> Option<StepGate> {
        let gate = step
            .gates()
            .ok()?
            .into_iter()
            .find(|gate| *gate != StepGate::Approved)?;
        Some(gate.for_landing(self.landing()))
    }

    /// Whether the agent of its step passed it, and the task waits for the
    /// user to approve it or to send it back (workflows, "Wait for the
    /// approval").
    pub fn waits_for_approval(&self) -> bool {
        self.wait() == Some(TaskWait::Approval)
    }

    /// Whether `step` of this task keeps a request until it merges.
    pub fn keeps_request(&self, step: &GoalStep) -> bool {
        self.gate_of(step) == Some(StepGate::RequestMerged)
    }

    pub fn is_stalled(&self) -> bool {
        self.stalled != 0
    }

    /// Whether the task runs on another host.
    pub fn is_far(&self) -> bool {
        self.host.is_some()
    }

    /// Whether the host of a far task is not `ready`.
    pub fn is_host_unreachable(&self) -> bool {
        self.host_unreachable != 0
    }
}

/// One agent staffed on a task: the column it works, what it runs on, what
/// it was told, and — through [`crate::Store::agent_skills`] — what it knows.
///
/// The agent has no identity of its own. `step` says only which column of the
/// task's workflow it works, which is what the scheduler and the launcher
/// need; everything about the work itself comes from its skills.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct TaskAgent {
    /// The id of the column this agent works, one of the task's goal's
    /// `goal_steps`.
    pub step: String,
    pub id: String,
    pub task_id: String,
    /// The order the orchestrator listed this agent in, 0-based.
    pub ordinal: i64,
    /// Model it runs on, `<agent>:<model>`.
    pub model: String,
    /// Effort that model is run at. None = whatever the agent runs it at.
    pub effort: Option<String>,
    /// What the orchestrator told this agent beyond the task itself, where it
    /// had anything to add. None = the task is the whole of it.
    pub brief: Option<String>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct AgentSession {
    /// The location that owns the current agent process.
    pub place: Option<String>,
    pub id: String,
    pub goal_id: Option<String>,
    pub task_id: Option<String>,
    pub seat: Option<String>,
    /// The staffed agent this session runs, or None for an orchestrator,
    /// which no task staffs.
    pub task_agent_id: Option<String>,
    /// Model this session runs on, `<agent>:<model>`. Taken from the pin its
    /// seat carries — the goal for an orchestrator, the staffed agent
    /// otherwise — when the session is created, and never rewritten, so no
    /// later edit moves a running conversation onto another model.
    pub model: String,
    /// Effort this session's model is run at, copied off the same pin as
    /// `model` and never rewritten either. None = the agent's own.
    pub effort: Option<String>,
    pub internal_session_id: Option<String>,
    pub worktree_path: Option<String>,
    pub status: String,
    /// Why this session needs the user's attention, if it does. Orthogonal to
    /// `status`: an agent blocked on a permission prompt is still running.
    pub attention_reason: Option<String>,
    /// When the current `attention_reason` was first raised.
    pub attention_since: Option<String>,
    pub last_activity_at: Option<String>,
    /// The latest context window position this agent reported. Both fields
    /// stay absent until it sends a usage update.
    pub context_used: Option<i64>,
    pub context_size: Option<i64>,
    /// When this session's agent process was last started. Every launch moves
    /// it, so it dates the run the session is in rather than the row.
    pub launched_at: Option<String>,
    /// Which launch that is: a fresh id per agent process, carried by the
    /// process itself (`ARIADNE_LAUNCH_ID`) so that what it reports can be
    /// told from what the process it replaced is still reporting. None where
    /// the session has never been launched.
    pub launch_id: Option<String>,
    pub created_at: String,
    pub ended_at: Option<String>,
    /// The session this one replaced on its seat, when a switch started it:
    /// the same seat on another pin, in a new conversation.
    pub switched_from: Option<String>,
    /// The pull request this session watches (pull-requests), or None for a
    /// session of a goal, a task or nothing at all. A pull request session has
    /// no goal, no task and no staffed agent.
    pub pull_request_id: Option<String>,
    /// The version of the installed agent that this session's process runs
    /// (agent-install). None for a custom agent.
    pub agent_version: Option<String>,
}

impl AgentSession {
    /// Whether this is the session of a step agent of a task: one on the
    /// `agent` seat, or the agent of a fan-out step, which has the
    /// `orchestrator` seat on its task (workflows, "Subflow of a fan-out
    /// step").
    pub fn is_step_agent(&self) -> bool {
        match self.seat() {
            Some(Seat::Agent) => true,
            Some(Seat::Orchestrator) => self.orchestrates_task(),
            _ => false,
        }
    }

    /// Whether this is the session of the orchestrator of a task: the agent
    /// of a fan-out step. The orchestrator of a goal has no task.
    pub fn orchestrates_task(&self) -> bool {
        self.seat() == Some(Seat::Orchestrator) && self.task_id.is_some()
    }

    /// Whether this session has said anything since the launch it is in.
    ///
    /// `last_activity_at` is stamped by what the agent reports and by the
    /// restart that puts a row back on its feet, so it is only news where it
    /// is later than the launch itself: an agent is heard from when it
    /// reports, and a revival is not the agent.
    pub fn heard_from(&self) -> bool {
        let stamped = |at: Option<&str>| {
            at.and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok())
                .map(|at| at.with_timezone(&chrono::Utc))
        };
        let Some(launched) = stamped(self.launched_at.as_deref()) else {
            return false;
        };
        stamped(self.last_activity_at.as_deref()).is_some_and(|heard| heard > launched)
    }

    /// Whether this session came up and died without ever being heard from.
    ///
    /// The launch worked and the agent did not: an agent that refuses the
    /// protocol, a model it will not take, a folder it will not open, a
    /// conversation it will not reopen. What tells it from a session that
    /// ended having done its work is that nothing was ever reported under
    /// this launch, and from one still starting that it is over.
    pub fn died_on_arrival(&self) -> bool {
        self.launched_at.is_some() && !self.status().is_live() && !self.heard_from()
    }
}

/// One explanation of a change (explanations): of a task's where `task_id` is
/// set, else of a pull request's.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Explanation {
    pub id: String,
    pub task_id: Option<String>,
    pub pull_request_id: Option<String>,
    pub session_id: String,
    /// The model and the effort it ran on; no effort is the agent's own.
    pub model: String,
    pub effort: Option<String>,
    /// The two commits of the change at the start.
    pub base_sha: String,
    pub head_sha: String,
    /// `running`, `done` or `failed`.
    pub status: String,
    /// The submitted steps, a JSON array; empty until it is `done`.
    pub steps: String,
    /// Why it failed.
    pub error: Option<String>,
    /// Its place in the order the user asked in; the highest was asked last.
    pub asked: i64,
    pub created_at: String,
    pub ended_at: Option<String>,
}

impl Explanation {
    pub fn is_running(&self) -> bool {
        self.status == "running"
    }

    /// What it is of. The schema holds exactly one of the two ids.
    pub fn subject(&self) -> crate::ExplanationSubject {
        match &self.task_id {
            Some(id) => crate::ExplanationSubject::Task(id.clone()),
            None => crate::ExplanationSubject::PullRequest(
                self.pull_request_id.clone().unwrap_or_default(),
            ),
        }
    }
}

/// One reported event. `payload` is the JSON it carries, as it was reported:
/// the row it is read from holds that text packed, and `store::events` is the
/// one place that packs and unpacks it.
#[derive(Debug, Clone)]
pub struct AgentEvent {
    pub id: String,
    pub session_id: Option<String>,
    pub task_id: Option<String>,
    pub kind: String,
    pub payload: String,
    pub created_at: String,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct TaskTransition {
    pub from_step: Option<String>,
    pub to_step: Option<String>,
    pub id: String,
    pub task_id: String,
    pub from_status: String,
    pub to_status: String,
    pub actor: String,
    pub reason: Option<String>,
    pub created_at: String,
}

impl TaskTransition {
    /// Whether the move entered column `step`, so that its agent works there.
    /// The completion that starts the wait for an approval names the step
    /// twice and enters nothing (workflows, "Record of an approval").
    pub fn enters(&self, step: &str) -> bool {
        self.to_status == TaskStatus::InProgress.as_str()
            && self.to_step.as_deref() == Some(step)
            && !(self.actor == Actor::Agent.as_str() && self.from_step == self.to_step)
    }
}

/// A pull request Ariadne works on (pull-requests), as the database keeps it:
/// the daemon's own bookkeeping of it, and nothing the forge holds. A row
/// exists while Ariadne works on the request — the request a task opened, one
/// that asks for the user's review, or one of the user's they asked Ariadne to
/// review — and goes once the request merged or closed and its work was taken
/// down. What the request says — its title, its branches, its checks, its
/// comments — is read off the forge on every fetch and held in memory alone
/// ([`PullRequestLive`]).
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct PullRequestRow {
    pub id: String,
    pub repository_id: String,
    pub number: i64,
    pub url: String,
    /// `author` for a request of the user's, `reviewer` for another author's.
    pub role: String,
    /// The task that opened the request: the agent of its landing step keeps
    /// it (workflows).
    pub origin_task_id: Option<String>,

    /// The names of the failed checks the request's session was told of.
    pub told_checks: String,
    /// Whether the session was told the head is behind its base.
    pub told_behind_base: bool,
    pub told_conflicts: bool,
    /// The review decision and the state the session was last told; None
    /// is the baseline of a fresh row, `none` and `open`.
    pub told_review_decision: Option<String>,
    pub told_state: Option<String>,
    /// The rolled-up check state the session was last told; None is the
    /// baseline of a fresh row, `none`.
    pub told_check_state: Option<String>,
    /// When the session was last handed news: the claim of its prompt.
    pub news_told_at: Option<String>,
    /// The head a reviewer session last posted a review on
    /// (reviewing-a-request).
    pub reviewed_sha: Option<String>,
    /// The head the request's session was last told of (reviewing-a-request).
    pub told_head_sha: Option<String>,
    pub told_keeper_head_sha: Option<String>,
    /// Whether the user asked Ariadne to review a request of their own
    /// (reviewing-a-request): a review session runs on it while it is open.
    pub review_asked: bool,
    /// The forge id of the one summary comment an Ariadne review keeps on
    /// the request, edited on every round (reviewing-a-request); None before
    /// its first.
    pub summary_comment_id: Option<String>,
    /// The pin the user picked for the review they asked of a request of
    /// their own (reviewing-a-request); None where nobody asked.
    pub review_model: Option<String>,
    pub review_effort: Option<String>,
    /// The skills the user picked for that review beside `pr-reviewer`, as a
    /// JSON list.
    #[sqlx(rename = "review_skills")]
    pub review_skills_json: String,
    pub created_at: String,
    pub updated_at: String,
    /// When automatic recovery gave up on this request's reviewer session.
    /// `None` while automatic recovery still owns that seat.
    pub reviewer_given_up_at: Option<String>,
    /// Whether that give-up was the watchdog's own exhausted-relaunch
    /// decision rather than `start_pull_request_session`'s own
    /// spawn-retry exhaustion — the same distinction, for the same
    /// reason, as `Goal::orchestrator_given_up_wedged`. Meaningless while
    /// `reviewer_given_up_at` is `None`.
    pub reviewer_given_up_wedged: bool,
    /// When automatic recovery gave up on this request's keeper session.
    /// `None` while automatic recovery still owns that seat.
    pub keeper_given_up_at: Option<String>,
    /// Whether the keeper give-up came from an exhausted relaunch.
    /// Meaningless while `keeper_given_up_at` is `None`.
    pub keeper_given_up_wedged: bool,
    /// Whether the user asked Ariadne to keep a request of their own by
    /// hand (babysitting-a-request-by-hand): a keeper session runs on it while
    /// it is open, beside the task that would otherwise keep it — but a
    /// task-opened request never carries this, since asking is refused on one.
    pub babysit_asked: bool,
    /// The pin the user picked for that keeper session; None where nobody
    /// asked.
    pub babysit_model: Option<String>,
    pub babysit_effort: Option<String>,
    /// The skills the user picked for it beside `pr-babysit`, as a JSON
    /// list.
    #[sqlx(rename = "babysit_skills")]
    pub babysit_skills_json: String,
    /// How many times who wants the request was written (pull-requests): every
    /// ask or withdrawal of a review or a keeper, and a task adopting it.
    pub asks_revision: i64,
}

impl PullRequestRow {
    /// The skills the user picked for keeping this request by hand
    /// (babysitting-a-request-by-hand), beside the `pr-babysit` every keeper
    /// session loads.
    pub fn babysit_skills(&self) -> Vec<String> {
        serde_json::from_str(&self.babysit_skills_json).unwrap_or_default()
    }
}

/// What the forge says of a request, as the last read found it: held in
/// memory, never stored (pull-requests).
#[derive(Debug, Clone, Default)]
pub struct PullRequestLive {
    pub title: String,
    /// The request's description.
    pub body: String,
    pub author_login: String,
    /// `open`, `merged` or `closed`.
    pub state: String,
    pub draft: bool,
    pub head_branch: String,
    pub head_sha: String,
    pub head_repo: Option<String>,
    pub base_branch: String,
    /// The rolled-up checks: `pending`, `success`, `failure` or `none`.
    pub checks: String,
    pub review_decision: String,
    /// The forge's own mergeability of the head now: `clean`, `blocked`,
    /// `dirty` or `unknown`.
    pub mergeable: String,
    pub opened_at: String,
    /// When the forge last saw the request move.
    pub forge_updated_at: String,
    /// The checks that failed on the head: a JSON list of `{name, url,
    /// conclusion}`.
    pub failed_checks: String,
    /// Whether the base branch has commits the head does not.
    pub behind_base: bool,
    /// Whether the request asks for the user's review (reviewing-a-request).
    pub review_requested: bool,
    /// The commit a merged request landed as (workflows).
    pub merge_sha: Option<String>,
    /// The threads that wait on the integration login.
    pub unanswered_comments: i64,
}

/// Who wants a request, as a pass read it (pull-requests): the task that opened
/// it, and the review (reviewing-a-request) or the keeper
/// (babysitting-a-request-by-hand) the user asked of it by hand. What a pass
/// decides to stop working on a request from, and what
/// `Store::delete_pull_request_unless_asked_since` holds the row against: an
/// ask that landed since is one the pass never saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequestAsks {
    pub origin_task_id: Option<String>,
    pub review_asked: bool,
    pub babysit_asked: bool,
    /// The row's ask revision at the read: what the delete is guarded on.
    pub revision: i64,
}

impl From<&PullRequestRow> for PullRequestAsks {
    fn from(row: &PullRequestRow) -> Self {
        Self {
            origin_task_id: row.origin_task_id.clone(),
            review_asked: row.review_asked,
            babysit_asked: row.babysit_asked,
            revision: row.asks_revision,
        }
    }
}

impl From<&PullRequest> for PullRequestAsks {
    fn from(pull: &PullRequest) -> Self {
        Self {
            origin_task_id: pull.origin_task_id.clone(),
            review_asked: pull.review_asked,
            babysit_asked: pull.babysit_asked,
            revision: pull.asks_revision,
        }
    }
}

/// A request Ariadne works on, as the daemon reads it: its row, and what
/// the forge says of it now.
#[derive(Debug, Clone)]
pub struct PullRequest {
    pub id: String,
    pub repository_id: String,
    pub number: i64,
    pub url: String,
    pub title: String,
    pub body: String,
    pub author_login: String,
    pub state: String,
    pub draft: bool,
    pub head_branch: String,
    pub head_sha: String,
    pub head_repo: Option<String>,
    pub base_branch: String,
    pub checks: String,
    pub review_decision: String,
    pub mergeable: String,
    pub unanswered_comments: i64,
    pub origin_task_id: Option<String>,
    pub opened_at: String,
    pub forge_updated_at: String,
    pub role: String,

    pub created_at: String,
    pub updated_at: String,
    pub failed_checks: String,
    pub behind_base: bool,
    pub told_checks: String,
    pub told_behind_base: bool,
    pub told_conflicts: bool,
    pub told_review_decision: Option<String>,
    pub told_state: Option<String>,
    pub told_check_state: Option<String>,
    pub news_told_at: Option<String>,
    pub reviewed_sha: Option<String>,
    pub told_head_sha: Option<String>,
    pub told_keeper_head_sha: Option<String>,
    pub review_requested: bool,
    pub review_asked: bool,
    pub merge_sha: Option<String>,
    pub summary_comment_id: Option<String>,
    pub review_model: Option<String>,
    pub review_effort: Option<String>,
    pub review_skills_json: String,
    pub reviewer_given_up_at: Option<String>,
    pub reviewer_given_up_wedged: bool,
    pub keeper_given_up_at: Option<String>,
    pub keeper_given_up_wedged: bool,

    pub babysit_asked: bool,
    pub babysit_model: Option<String>,
    pub babysit_effort: Option<String>,
    pub babysit_skills_json: String,
    pub asks_revision: i64,
}

impl PullRequest {
    /// The request `row` keeps, as the forge reads it now.
    pub fn of(row: PullRequestRow, live: PullRequestLive) -> Self {
        Self {
            id: row.id,
            repository_id: row.repository_id,
            number: row.number,
            url: row.url,
            title: live.title,
            body: live.body,
            author_login: live.author_login,
            state: live.state,
            draft: live.draft,
            head_branch: live.head_branch,
            head_sha: live.head_sha,
            head_repo: live.head_repo,
            base_branch: live.base_branch,
            checks: live.checks,
            review_decision: live.review_decision,
            mergeable: live.mergeable,
            unanswered_comments: live.unanswered_comments,
            origin_task_id: row.origin_task_id,
            opened_at: live.opened_at,
            forge_updated_at: live.forge_updated_at,
            role: row.role,

            created_at: row.created_at,
            updated_at: row.updated_at,
            failed_checks: live.failed_checks,
            behind_base: live.behind_base,
            told_checks: row.told_checks,
            told_behind_base: row.told_behind_base,
            told_conflicts: row.told_conflicts,
            told_review_decision: row.told_review_decision,
            told_state: row.told_state,
            told_check_state: row.told_check_state,
            news_told_at: row.news_told_at,
            reviewed_sha: row.reviewed_sha,
            told_head_sha: row.told_head_sha,
            told_keeper_head_sha: row.told_keeper_head_sha,
            review_requested: live.review_requested,
            review_asked: row.review_asked,
            merge_sha: live.merge_sha,
            summary_comment_id: row.summary_comment_id,
            review_model: row.review_model,
            review_effort: row.review_effort,
            review_skills_json: row.review_skills_json,
            reviewer_given_up_at: row.reviewer_given_up_at,
            reviewer_given_up_wedged: row.reviewer_given_up_wedged,
            keeper_given_up_at: row.keeper_given_up_at,
            keeper_given_up_wedged: row.keeper_given_up_wedged,

            babysit_asked: row.babysit_asked,
            babysit_model: row.babysit_model,
            babysit_effort: row.babysit_effort,
            babysit_skills_json: row.babysit_skills_json,
            asks_revision: row.asks_revision,
        }
    }

    /// The skills the user picked for the review of a request of their own
    /// (reviewing-a-request), beside the `pr-reviewer` every review session
    /// loads.
    pub fn review_skills(&self) -> Vec<String> {
        serde_json::from_str(&self.review_skills_json).unwrap_or_default()
    }

    /// The skills the user picked for keeping a request of their own by
    /// hand (babysitting-a-request-by-hand), beside the `pr-babysit` every
    /// keeper session loads.
    pub fn babysit_skills(&self) -> Vec<String> {
        serde_json::from_str(&self.babysit_skills_json).unwrap_or_default()
    }
}

/// What the database keeps of one comment of a request Ariadne works on
/// (pull-requests): whether its session was told of it, and whether an Ariadne
/// review posted it. Its text, its author and its thread are the forge's.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct CommentMark {
    pub pull_request_id: String,
    pub forge_id: String,
    pub told_at: Option<String>,
    pub from_review: bool,
    /// When the request's keeping agent last escalated the comment's
    /// thread to a human (pull-requests).
    pub escalated_at: Option<String>,
    /// Why it escalated the thread, in the agent's own words.
    pub escalation_reason: Option<String>,
    /// The forge time of the newest comment its thread held when it was
    /// escalated: only a later comment settles the escalation.
    pub escalated_after: Option<String>,
}

/// The side of a change a review comment's line is on (pull-requests).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommentSide {
    /// The file before the change.
    Old,
    /// The file after the change.
    New,
}

/// One comment on a pull request, as the forge holds it and the daemon's
/// marks read beside it (pull-requests): a review comment on a line, a comment
/// on the conversation, or the body of a review.
#[derive(Debug, Clone)]
pub struct PullRequestComment {
    /// The forge's own id of the comment, which is also its id here.
    pub id: String,
    pub pull_request_id: String,
    pub forge_id: String,
    /// The forge's thread or discussion the comment is in.
    pub thread_id: String,
    pub kind: String,
    pub author_login: String,
    pub author_is_bot: bool,
    pub body: String,
    pub path: Option<String>,
    pub line: Option<i64>,
    /// The side of the change `line` is of; `None` where the forge names none.
    pub side: Option<CommentSide>,
    /// A review comment the forge no longer places on a line of the change:
    /// `line` is then the one it was written on.
    pub outdated: bool,
    pub in_reply_to: Option<String>,
    /// When the forge says the comment was written.
    pub created_at: String,
    /// A later comment in the thread is by the integration login.
    pub answered: bool,
    /// The forge reports the thread resolved.
    pub resolved: bool,
    /// When the comment was handed to the request's session.
    pub told_at: Option<String>,
    /// An Ariadne review session posted it (reviewing-a-request): on a request
    /// of the user's own it is a finding for the task's author, not the user's.
    pub from_review: bool,
}

/// A column captured when a goal starts.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct GoalStep {
    pub goal_id: String,
    pub ordinal: i64,
    pub id: String,
    pub title: String,
    pub description: String,
    pub skills: String,
    /// JSON array of the capability band the column named: every
    /// `ModelRank` planning may staff it on. `"[]"` where the document
    /// named none.
    pub ranks: String,
    /// The earlier column whose session this column runs in, if any.
    pub session: Option<String>,
    /// JSON array of the gates of the step, in the order of the document:
    /// none, one, or `approved` with a second one. Read through
    /// [`Task::gate_of`] and [`GoalStep::needs_approval`].
    pub gates: String,
    /// The steps of each subtask of a fan-out step, as the task saved them.
    /// None for each other step, and for a column of a goal.
    #[sqlx(skip)]
    pub subflow: Option<Vec<GoalStep>>,
    /// The members of a parallel step, in the order of its list, as the task
    /// saved them. Empty for each other step, and for a column of a goal.
    #[sqlx(skip)]
    pub members: Vec<GoalStep>,
}

impl GoalStep {
    /// The gates of the step, in the order of the document. Invalid where the
    /// row names one that this release does not know.
    pub fn gates(&self) -> crate::Result<Vec<StepGate>> {
        serde_json::from_str(&self.gates).map_err(|_| {
            crate::StoreError::Invalid(format!("column {} has an invalid gate", self.id))
        })
    }

    /// Whether the step waits for the user after its agent passes it
    /// (workflows, "Wait for the approval").
    pub fn needs_approval(&self) -> bool {
        self.has_gate(StepGate::Approved)
    }

    /// Whether the step has `gate`, as its document names it.
    pub fn has_gate(&self, gate: StepGate) -> bool {
        self.gates().is_ok_and(|gates| gates.contains(&gate))
    }

    /// Whether each subtask of the step runs a subflow: the step is a fan-out
    /// step (workflows, "Forms of a step").
    pub fn fans_out(&self) -> bool {
        self.subflow.is_some()
    }

    /// Whether the step has members in place of an agent of its own: the step
    /// is a parallel step (workflows, "Forms of a step").
    pub fn is_parallel(&self) -> bool {
        !self.members.is_empty()
    }

    /// The row of a step, with its members and with no subflow. Its task or
    /// its goal comes with the insert.
    pub(crate) fn of(ordinal: usize, step: &ariadne_core::workflow::WorkflowStep) -> Self {
        let members = step.members.iter().enumerate();
        Self {
            subflow: None,
            members: members
                .map(|(ordinal, member)| Self {
                    subflow: None,
                    members: Vec::new(),
                    goal_id: String::new(),
                    ordinal: ordinal as i64,
                    id: member.id.clone(),
                    title: member.title.clone(),
                    description: member.description.clone(),
                    skills: serde_json::to_string(&member.skills).expect("skills serialize"),
                    ranks: serde_json::to_string(&member.ranks).expect("ranks serialize"),
                    session: None,
                    gates: "[]".into(),
                })
                .collect(),
            goal_id: String::new(),
            ordinal: ordinal as i64,
            id: step.id.clone(),
            title: step.title.clone(),
            description: step.description.clone(),
            skills: serde_json::to_string(&step.skills).expect("skills serialize"),
            ranks: serde_json::to_string(&step.ranks).expect("ranks serialize"),
            session: step.session.clone(),
            gates: serde_json::to_string(&step.gates).expect("gates serialize"),
        }
    }
}
