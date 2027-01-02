//! The ACP runtime: the daemon's own client for agents that speak the Agent
//! Client Protocol.
//!
//! Every session is a child process of the daemon itself: spawned with piped
//! standard input and output, driven over ACP version 1, reaped when it
//! exits, and killed when its session is killed.
//!
//! The wire is the protocol's own Rust SDK (`agent-client-protocol`). The
//! daemon keeps the process — it spawns, signals and reaps it — and the SDK
//! only ever sees its two pipes (`crate::acp_transport`).
//!
//! What the agent does is reported through the one ingestion path
//! (`crate::http::events::ingest_event`), in the runtime's own event
//! vocabulary, which is what moves a session's status, attention and internal
//! id.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::v1::{ConnectionTo, schema as v1};
use agent_client_protocol::{Agent, Client, JsonRpcNotification, JsonRpcRequest};
use anyhow::{Context, Result, anyhow, bail};
use futures_util::FutureExt;
use futures_util::future::Shared;
use rustix::process::{Pid, Signal, kill_process_group};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{Notify, broadcast, mpsc, oneshot};

use ariadne_api::events::{AgentEventDto, IngestEventRequest, PermissionReplyDto};
use ariadne_api::plan_documents::{PlanDocumentDto, PlanReviewDto};
use ariadne_api::sessions::InputDelivery;
use ariadne_api::trajectory::QueuedMessageDto;
use ariadne_api::trajectory::{LoginMethodDto, LoginMethodKind, SessionLoginDto};
use ariadne_core::acp::LaunchConfig;
use ariadne_core::id::new_id;
use ariadne_core::models::agent_of;
use ariadne_core::{GoalStatus, PermissionMode, PromptKind, TokenUsage};
use ariadne_store::{ModelUsage, PullRequestTold, ReportedCost, Store, UsageReport};

use crate::acp_calls::{self, PromptTurn, Steer, auth_required};
use crate::acp_questions::{QUESTION_EVENT, QUESTION_RESOLVED_EVENT, Questions};
use crate::acp_queue::{QueueReceiver, QueueSender, Queued, queue};
use crate::acp_subagents::{CancelEligibility, SUBAGENT_UPDATE, Subagents};
use crate::acp_transport::{PromptWrites, witnessed_pipes};
use crate::ai_permissions::AiPermissions;
use crate::ai_permissions::decide::{Decision, decide, prepare};
use crate::ai_permissions::derive::derive;
use crate::bus::{EventBus, PlanReviews};
use crate::http::classify::summarize;
use crate::http::events::ingest_event;
use crate::learned_key::{Facts, Key, normalize};
use crate::prices::Prices;
use crate::scheduler::SchedEvent;
use crate::timeouts::Timeouts;
use crate::trajectory::brief_of;
use crate::transcript::{LaunchTranscript, TranscriptHomes, holds};

/// Live console events buffered per subscriber before it is told to resync.
const CONSOLE_CAPACITY: usize = 1024;

/// What one launch reports of its turns as they go, to whoever waits on the
/// agent's own word. Each launch
/// reports on channels of its own: a report never comes from the process
/// before, and none is ever dropped on the way — a follower's channel is
/// unbounded, and a follower lives only until it has what it waited for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TurnReport {
    /// A tool call ended, by the name the agent gave it — its title, else
    /// its id — as `post_tool_use` names it.
    ToolEnded(String),
    /// The turn ended, its `stop` recorded.
    TurnEnded,
}

/// Whoever follows one launch's turn reports, each on an unbounded channel
/// of their own; a follower that has gone is dropped at the next report.
type Followers = Arc<Mutex<Vec<mpsc::UnboundedSender<TurnReport>>>>;

/// Hand a report to every follower still listening.
fn report(followers: &Followers, report: TurnReport) {
    followers
        .lock()
        .expect("turn report followers lock")
        .retain(|follower| follower.send(report.clone()).is_ok());
}

const CODEX_AGENT_ID: &str = "codex-acp";

/// Claude's registry id. Its agent starts a session in `auto` where the
/// user's settings name no mode, and in `auto` it approves calls itself.
const CLAUDE_AGENT_ID: &str = "claude-acp";

/// Whether a launch of `agent_id` sets the session's mode to `default`, so
/// that the agent asks the daemon for each permission (acp-runtime, "Default
/// mode of Claude").
pub(crate) fn starts_in_default_mode(agent_id: &str) -> bool {
    agent_id == CLAUDE_AGENT_ID
}
/// The codex-acp mode every session starts in. Its default mode, `agent`,
/// hands each approval to Codex's guardian sub-agent, a model call that
/// judges the action; `agent-full-access` never asks for approval at all.
/// The mode, not `features.guardian_approval`, is what picks the reviewer.
const CODEX_INITIAL_AGENT_MODE: &str = "agent-full-access";

/// The Codex feature that lets the agent ask the user in its default mode,
/// not in plan mode only. Its question reaches Ariadne as `elicitation/create`.
const CODEX_QUESTION_FEATURE: &str = "default_mode_request_user_input";

/// `CODEX_CONFIG` for a Codex process: the configuration the daemon was
/// given, with the question feature on.
fn codex_config(given: Option<&str>) -> String {
    let mut config = given
        .and_then(|text| serde_json::from_str::<Value>(text).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}));
    if !config["features"].is_object() {
        config["features"] = json!({});
    }
    config["features"][CODEX_QUESTION_FEATURE] = json!(true);
    config.to_string()
}

/// The smallest context window that Claude Code works in, as oMLX sets it.
const CLAUDE_LEAST_CONTEXT_WINDOW: u64 = 48 * 1024;

/// The context windows that Claude Code takes as its compaction window.
const CLAUDE_COMPACT_WINDOWS: std::ops::RangeInclusive<u64> = 100_000..=1_000_000;

/// The token for a gateway with no key. With none at all, Claude Code uses the
/// user's own login.
const NO_GATEWAY_KEY: &str = "ariadne";

/// The smallest context window `agent_id` works in, where it has one.
pub(crate) fn least_context_window(agent_id: &str) -> Option<u64> {
    (agent_id == CLAUDE_AGENT_ID).then_some(CLAUDE_LEAST_CONTEXT_WINDOW)
}

/// The model of an AI gateway that a launch runs on (ai-gateways). It holds the
/// key, so it has no `Debug`.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct GatewayModel {
    /// The address of the OpenAI API of the gateway, as the user gave it.
    pub base_url: String,
    pub api_key: Option<String>,
    pub model: String,
    /// In tokens, where the gateway gives it.
    pub context_window: Option<u64>,
}

/// The environment that points Claude Code at `gateway`: what `omlx launch
/// claude` sets. Every model tier and the subagents run on the one model.
fn claude_gateway_environment(gateway: &GatewayModel) -> Vec<(&'static str, String)> {
    // Claude Code adds `/v1/messages` itself.
    let base_url = gateway.base_url.trim_end_matches('/');
    let base_url = base_url.strip_suffix("/v1").unwrap_or(base_url);
    let token = gateway.api_key.as_deref().unwrap_or(NO_GATEWAY_KEY);
    let mut env = vec![
        ("ANTHROPIC_BASE_URL", base_url.to_owned()),
        ("ANTHROPIC_AUTH_TOKEN", token.to_owned()),
        ("ANTHROPIC_API_KEY", String::new()),
        // A local model can take minutes to load and to read a prompt.
        ("API_TIMEOUT_MS", "3000000".to_owned()),
        ("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1".to_owned()),
    ];
    env.extend(
        [
            "ANTHROPIC_MODEL",
            "ANTHROPIC_DEFAULT_OPUS_MODEL",
            "ANTHROPIC_DEFAULT_SONNET_MODEL",
            "ANTHROPIC_DEFAULT_HAIKU_MODEL",
            "CLAUDE_CODE_SUBAGENT_MODEL",
        ]
        .map(|name| (name, gateway.model.clone())),
    );
    if let Some(window) = gateway.context_window {
        env.push(("CLAUDE_CODE_MAX_CONTEXT_TOKENS", window.to_string()));
        if CLAUDE_COMPACT_WINDOWS.contains(&window) {
            env.push(("CLAUDE_CODE_AUTO_COMPACT_WINDOW", window.to_string()));
        }
    }
    env
}

/// Apply the environment Ariadne owns for one registry agent process.
pub(crate) fn apply_agent_launch_environment(
    command: &mut Command,
    agent_id: &str,
    config: Option<&LaunchConfig>,
    gateway: Option<&GatewayModel>,
) {
    if agent_id == CLAUDE_AGENT_ID
        && let Some(gateway) = gateway
    {
        command.envs(claude_gateway_environment(gateway));
    }
    if agent_id == CODEX_AGENT_ID {
        command.env("INITIAL_AGENT_MODE", CODEX_INITIAL_AGENT_MODE);
        command.env(
            "CODEX_CONFIG",
            codex_config(std::env::var("CODEX_CONFIG").ok().as_deref()),
        );
    }
    if crate::acp_discovery::is_opencode(agent_id)
        && let Some(server) = config.and_then(|config| config.mcp_servers.first())
    {
        let mut command_args = vec![server.command.clone()];
        command_args.extend(server.args.iter().cloned());
        let environment: serde_json::Map<String, Value> = server
            .env
            .iter()
            .map(|variable| (variable.name.clone(), Value::String(variable.value.clone())))
            .collect();
        command.env(
            "OPENCODE_CONFIG_CONTENT",
            json!({
                "mcp": {
                    "ariadne": {
                        "type": "local",
                        "command": command_args,
                        "environment": environment,
                    }
                }
            })
            .to_string(),
        );
    }
}

/// Everything one launch of an ACP agent is made of. The launcher builds it
/// from the adapter's spawn plan: the registry command with the planned
/// flags behind it, the environment as planned, and the launch file as the
/// protocol's half.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct AcpLaunch {
    pub session_id: String,
    /// The launch every event of this process reports under.
    pub launch_id: String,
    /// The executable to spawn: the head of the registry command of the
    /// agent the session's pin names.
    pub program: String,
    /// The registry id of the agent being launched.
    pub agent_id: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    /// The part of `env` the registry gives the agent, which its terminal
    /// login needs too. A launch retained by an earlier release has none.
    #[serde(default)]
    pub agent_env: BTreeMap<String, String>,
    pub cwd: PathBuf,
    pub config: LaunchConfig,
    /// Repository this session works in. Learned approvals are scoped here.
    pub repository_id: String,
    /// That repository's checkout, empty where there is none: a learned
    /// key names it `<REPO>`.
    pub repository_path: String,
    /// The repository's permission mode, resolved before the launch.
    pub permission_mode: PermissionMode,
    /// The goal this session orchestrates; None for every other seat. While
    /// that goal is in planning, the daemon refuses the agent's
    /// `ExitPlanMode` (acp-runtime, "ExitPlanMode of a planning orchestrator").
    #[serde(default)]
    pub orchestrated_goal: Option<String>,
    /// Whether the launch sets the session's mode to `default` (acp-runtime,
    /// "Launch of an earlier release"). A launch retained by an earlier release
    /// has none: its relay holds a setup without that call, and a reconnect has
    /// to repeat the same one.
    #[serde(default)]
    pub default_mode: bool,
    /// The AI gateway model the agent runs on, or none for a model of its own
    /// (ai-gateways). The environment carries it, so no option call pins it.
    #[serde(default)]
    pub gateway: Option<GatewayModel>,
}

/// The daemon-owned ACP agents, one child process per live session.
///
/// Cheap to clone: every clone shares the one registry, which is what lets a
/// driver task deregister itself and the launcher ask who is alive. There is
/// no "could not be asked" — the registry always answers, and a daemon
/// restart answers "no" for every child of the daemon that died.
#[derive(Clone)]
pub struct AcpRuntime {
    inner: Arc<Inner>,
}

#[derive(Clone)]
struct Places {
    home: PathBuf,
    daemon: PathBuf,
    forced: Option<String>,
    path: Option<std::ffi::OsString>,
    herdr_socket: Option<PathBuf>,
    /// How long one call to a multiplexer may take, from the runtime's timeouts.
    probe: Duration,
}

impl Places {
    /// Find a location again, by name, as it was stored on a session row.
    fn find(&self, forced: Option<&str>) -> Result<crate::place::Place> {
        crate::place::Place::find_with(
            forced,
            self.path.as_deref(),
            self.herdr_socket.as_deref(),
            self.probe,
        )
    }
}

struct RelayProcess {
    place: crate::place::Place,
    home: PathBuf,
    pane: crate::place::Pane,
    bridge: tokio::task::JoinHandle<()>,
    effects: Arc<crate::acp_recovery::RelayEffects>,
    recovery: Option<crate::acp_recovery::RecoveryHistory>,
    active_turn: Option<PersistedTurn>,
}
impl Drop for RelayProcess {
    fn drop(&mut self) {
        self.bridge.abort();
    }
}

struct Inner {
    places: Option<Places>,
    /// Who waits on the setup of a launch, by Ariadne session id
    /// ([`AcpRuntime::follow_setup`]).
    setups: Mutex<HashMap<String, oneshot::Sender<Setup>>>,
    store: Store,
    timeouts: Timeouts,
    /// Where the agents write the transcripts a launch reads its usage from.
    transcripts: TranscriptHomes,
    /// The token prices that a launch's usage takes its cost from
    /// (model-prices).
    prices: Option<Prices>,
    /// Live agents by Ariadne session id.
    running: Mutex<HashMap<String, RunningAgent>>,
    /// Sessions the user reopened after their work ended.
    user_resumed: Mutex<HashSet<String>>,
    /// Sessions whose kill waits on the end of their running turn, or
    /// whose killed agent process is not reaped yet
    /// ([`AcpRuntime::hold_kill`]).
    held_kills: Mutex<HashSet<String>>,
    /// The key, or none, of the AI gateway of each session whose last launch
    /// runs on one (ai-gateways).
    gateways: Mutex<HashMap<String, Option<String>>>,
    /// Agents taken down whose driver has not reaped them yet, by Ariadne
    /// session id, each beside its launch id. A launch waits on these as
    /// well as on the agent it takes down itself: a kill followed by a
    /// relaunch finds no running entry left to take down, and the old agent
    /// still holds the conversation the relaunch resumes.
    ending: Mutex<HashMap<String, Vec<(String, Reaped)>>>,
    /// The branch each session works on, by Ariadne session id: what a
    /// learned key names `<BRANCH>`. Shared with the session's runtime, so a
    /// session moved to another branch keys on that one.
    branches: Mutex<HashMap<String, SessionBranch>>,
    /// Wakes the scheduler after an event lands, the way the HTTP ingestion
    /// does — present once a scheduler is running.
    scheduler: OnceLock<mpsc::UnboundedSender<SchedEvent>>,
    /// The seats of each request, task and goal, by its id: held by a switch
    /// of one, and by a scheduler pass that can start an agent on one.
    seats: crate::keyed_lock::KeyedLocks<String>,
    /// The live-only events — message and thought chunks, tool call
    /// progress — on their way to the trajectory and nowhere else: none
    /// of them is stored, and none reaches the domain bus. One channel per
    /// session, so a chatty session never lags another session's console,
    /// kept for as long as an agent runs for it or somebody listens.
    consoles: Mutex<HashMap<String, broadcast::Sender<AgentEventDto>>>,
    ai_permissions: Option<AiPermissions>,
    exhausted_patterns: Vec<String>,
    portable_config: Option<Arc<crate::config::Config>>,
    failure_diagnosis: Option<crate::failure_diagnosis::FailureDiagnosis>,
    /// Serializes a goal's attention decision (`tell_orchestrator`, in the
    /// scheduler) against the confirmation its own prior delivery's turn
    /// writes (`prompt_once`, right here), on the daemon's multi-threaded
    /// runtime where neither otherwise excludes the other: whichever
    /// acquires this first runs its whole decision, or its whole
    /// confirm-and-dequeue, to completion before the other so much as
    /// reads the state the first one is still writing. One lock for every
    /// goal rather than one per goal: a goal's own attention is not a hot
    /// path, and a pass over a different goal taking it only waits as
    /// long as the last one already held it, never on anything of its
    /// own.
    goal_attention: Arc<tokio::sync::Mutex<()>>,
    /// The goals whose "Every task is done" message and its repeats went
    /// unanswered, by goal id, with the time the last interval ended
    /// (RFC 3339). The scheduler writes it and the goal-done attention
    /// producer reads it.
    goal_done_open: Mutex<HashMap<String, String>>,
    /// The domain-event bus, used to announce when a plan review ends.
    events: Option<EventBus>,
    /// Live plan document reviews (plan-documents), shared with `events` when
    /// wired.
    plan_reviews: PlanReviews,
}

/// The branch one session works on, shared between the runtime and the
/// launcher that moves it.
type SessionBranch = Arc<Mutex<Option<String>>>;

/// Resolves once a driver has killed and reaped its child. Shared, so that
/// every launch of the session waits on the same reap.
type Reaped = Shared<oneshot::Receiver<()>>;

/// What holds a session's next launch back, from [`AcpRuntime::kill_gated`]
/// until it is dropped. It sits among the agents still ending, so a launch
/// waits on it as it waits on them.
pub(crate) struct LaunchGate {
    inner: Arc<Inner>,
    session_id: String,
    key: String,
    open: Option<oneshot::Sender<()>>,
}

impl Drop for LaunchGate {
    fn drop(&mut self) {
        let mut ending = self.inner.ending.lock().expect("acp ending lock");
        if let Some(launches) = ending.get_mut(&self.session_id) {
            launches.retain(|(key, _)| *key != self.key);
            if launches.is_empty() {
                ending.remove(&self.session_id);
            }
        }
        drop(ending);
        if let Some(open) = self.open.take() {
            let _ = open.send(());
        }
    }
}

/// Where a prompt came from, as `user_prompt_submit` reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum PromptSource {
    /// Typed into the session's console.
    Console,
    /// Everything the daemon itself says: the briefing, a nudge, a message.
    Daemon,
}

impl PromptSource {
    fn as_str(self) -> &'static str {
        match self {
            Self::Console => "console",
            Self::Daemon => "daemon",
        }
    }
}

/// One `session/prompt` waiting its turn.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Prompt {
    text: String,
    /// The images and files of console input, after the text (acp-runtime,
    /// "Order of the attachment blocks").
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    attachments: Vec<v1::ContentBlock>,
    source: PromptSource,
    /// What this prompt delivers: a step briefing, a post (posts-to-a-session)
    /// or a pull request's news (pull-requests). The driver claims it right
    /// before the prompt goes out. A nudge and console input carry none. A turn
    /// file that an earlier release wrote can name a delivery this build does
    /// not know, such as an agent message. It loads with none.
    #[serde(default, deserialize_with = "known_or_none")]
    delivery: Option<Delivery>,
    /// The lifecycle kind of a daemon prompt that has one, recorded as
    /// `prompt_kind` on `user_prompt_submit`.
    #[serde(default, deserialize_with = "known_or_none")]
    kind: Option<PromptKind>,
    /// The entry of the session state's queue that this message waits under
    /// (acp-runtime, "Queued list of the display state"). None where it did not
    /// wait.
    #[serde(default)]
    queued: Option<String>,
}

/// The content blocks of a prompt that says `text`: the text, then each
/// attachment. Attachments alone go without an empty text.
fn prompt_content(text: &str, attachments: &[v1::ContentBlock]) -> Vec<v1::ContentBlock> {
    let text = (!text.is_empty() || attachments.is_empty())
        .then(|| v1::ContentBlock::Text(v1::TextContent::new(text)));
    text.into_iter()
        .chain(attachments.iter().cloned())
        .collect()
}

/// The content blocks of a prompt as its event stores them.
fn stored_prompt(content: &[v1::ContentBlock]) -> Vec<Value> {
    let blocks: Vec<Value> = content
        .iter()
        .map(|block| serde_json::to_value(block).expect("an ACP content block is JSON"))
        .collect();
    stored_content(&blocks)
}

/// What a change to a message that left the queue is refused with.
fn not_queued() -> anyhow::Error {
    anyhow!("the message is not queued any more")
}

/// Why starting a plan document review failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlanReviewStartError {
    AlreadyRunning,
    NoLiveSession,
}

/// Keeps a goal's plan review active while its review prompt is queued or
/// running, and ends it on every exit path: turn completion, turn failure,
/// cancellation, or session stop (plan-documents).
struct PlanReviewGuard {
    inner: Arc<Inner>,
    goal_id: String,
    revision: i64,
    token: String,
    /// False if the prompt was never queued (rolled back before publishing).
    announce: bool,
}

impl PlanReviewGuard {
    async fn finish(self) {
        if self.inner.plan_reviews.finish(&self.goal_id, &self.token) && self.announce {
            publish_plan_document(&self.inner, &self.goal_id).await;
        }
    }
}

impl Drop for PlanReviewGuard {
    fn drop(&mut self) {
        if self.inner.plan_reviews.finish(&self.goal_id, &self.token) && self.announce {
            let inner = self.inner.clone();
            let goal_id = self.goal_id.clone();
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                handle.spawn(async move {
                    publish_plan_document(&inner, &goal_id).await;
                });
            }
        }
    }
}

async fn publish_plan_document(inner: &Inner, goal_id: &str) {
    let Some(events) = &inner.events else {
        return;
    };
    events.drained().await;
    let Ok(document) = inner.store.plan_document(goal_id).await else {
        return;
    };
    let dto = match document {
        Some(document) => crate::http::convert::plan_document_dto(document, None),
        None => PlanDocumentDto {
            goal_id: goal_id.to_string(),
            revision: 0,
            author: None,
            text: String::new(),
            problems: Vec::new(),
            approved_revision: None,
            other_author_revision: None,
            review: None,
        },
    };
    events.plan_document_updated(dto);
}

/// A prompt on its way to the driver, and the place it takes among the
/// agents at work until its turn is over.
struct QueuedPrompt {
    prompt: Prompt,
    work: Work,
    /// Present for a plan document review turn (plan-documents); dropped when
    /// the turn ends, fails, or the session stops.
    review: Option<PlanReviewGuard>,
}

impl Queued for QueuedPrompt {
    fn id(&self) -> Option<&str> {
        self.prompt.queued.as_deref()
    }
}

/// What a change to the queue of a session needs.
struct QueueAccess {
    prompts: QueueSender<QueuedPrompt>,
    now: mpsc::UnboundedSender<QueuedPrompt>,
    turn: Arc<tokio::sync::Mutex<Turn>>,
    outbound: Outbound,
    sink: EventSink,
}

/// One prompt queued or in its turn. Its drop ends the work and tells the
/// scheduler, whichever way the prompt went.
struct Work {
    pending: Arc<AtomicUsize>,
    scheduler: Option<mpsc::UnboundedSender<SchedEvent>>,
}

impl Work {
    fn new(pending: &Arc<AtomicUsize>, inner: &Inner) -> Self {
        pending.fetch_add(1, Ordering::SeqCst);
        Self {
            pending: pending.clone(),
            scheduler: inner.scheduler.get().cloned(),
        }
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        self.pending.fetch_sub(1, Ordering::SeqCst);
        if let Some(tx) = &self.scheduler {
            let _ = tx.send(SchedEvent::AgentStopped);
        }
    }
}

/// A value this build knows, or None for one it does not: a turn file
/// outlives the release that wrote it.
fn known_or_none<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let value = <Option<Value> as serde::Deserialize>::deserialize(deserializer)?;
    Ok(value.and_then(|value| serde_json::from_value(value).ok()))
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct PersistedPlanReview {
    goal_id: String,
    revision: i64,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct PersistedTurn {
    version: u32,
    launch_id: String,
    turn_id: String,
    prompt: Prompt,
    full: String,
    brief_after: Option<String>,
    #[serde(default)]
    plan_review: Option<PersistedPlanReview>,
}

/// What a daemon prompt hands over that the store records as handed, claimed
/// by the driver right before the prompt goes out and given back where the
/// prompt was never written.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) enum Delivery {
    Step(String),
    /// A step briefing that also claimed the task's naming instruction.
    StepTitle(String),
    /// An initial orchestrator briefing that claimed the goal's naming instruction.
    GoalTitle(String),
    /// A post (posts-to-a-session), by a one-off id. It has no row to claim.
    Post(String),
    /// The news of a pull request (pull-requests). Boxed: it carries two marks
    /// and a list, where a step carries an id.
    PullRequestNews(Box<NewsDelivery>),
    /// A goal's failed and stalled tasks (needs-attention), named by id with
    /// the `updated_at` each failure carried at the moment this was queued — a
    /// later retry of the same task stamps a new one, so an old confirmation
    /// never answers for a new failure of it. Confirmed only once this exact
    /// prompt's own turn ends (`prompt_once`), never by an unrelated turn
    /// landing on the same session: nothing here is written to the store until
    /// this delivery's own `session/prompt` call returns. The key comes off the
    /// launch's queue ledger (`claim_message`) when that turn ends either way,
    /// confirmed or not: its only job was keeping this one in-flight attempt
    /// from being queued twice, and a failed write already leaves the store
    /// itself reading unconfirmed, which is what makes the next pass retry — a
    /// key still held over a failed write would instead refuse that retry's own
    /// attempt to queue, past the point the store was already free to correct
    /// it. Confirming and taking the key off happen under
    /// `AcpRuntime::goal_attention_lock`, the same lock a scheduler pass holds
    /// across its own read of this goal's confirmed list and its own send: on
    /// the daemon's multi-threaded runtime, neither task's lack of an
    /// intervening `await` excludes the other from running on a different
    /// worker at the same moment, so the lock is what actually keeps a pass
    /// from reading "not confirmed yet" in the gap this turn's own confirmation
    /// is landing in.
    GoalAttention {
        goal_id: String,
        failed_tasks: Vec<(String, String)>,
    },
    /// The news of an automatic retry (scheduler-attention-and-watchdogs,
    /// "Notices of a retry"), by the unique id of its stored notice. It is
    /// claimed as the prompt goes out and forgotten when the prompt's own turn
    /// ends.
    RetryNotice(String),
    /// The news that the user approved the plan (plan-documents), by the goal
    /// id. It is claimed as the prompt goes out.
    PlanNotice(String),
}

/// One pull request's news, as its prompt delivers it: the comments it
/// names, the told mark it leaves, and the mark it found, which a prompt
/// that never went out puts back.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct NewsDelivery {
    pub(crate) pull_request_id: String,
    pub(crate) comment_ids: Vec<String>,
    pub(crate) reviewer: bool,
    pub(crate) told: PullRequestTold,
    pub(crate) before: PullRequestTold,
}

impl Delivery {
    /// What tells two queued deliveries apart: one per step briefing and
    /// post, and one per pull request, whose next news waits until the queued one is claimed.
    fn key(&self) -> String {
        match self {
            Delivery::Step(id) | Delivery::StepTitle(id) => format!("step:{id}"),
            Delivery::GoalTitle(id) => format!("goal_title:{id}"),
            Delivery::Post(id) => format!("post:{id}"),
            Delivery::PullRequestNews(news) => format!("news:{}", news.pull_request_id),
            // Signed by its own content, not only the goal: a situation
            // that changes while the previous one is still queued is a
            // different delivery, queued beside it rather than dropped.
            Delivery::GoalAttention {
                goal_id,
                failed_tasks,
            } => format!("goal_attention:{goal_id}:{failed_tasks:?}"),
            Delivery::RetryNotice(id) => format!("retry_notice:{id}"),
            Delivery::PlanNotice(goal_id) => format!("plan_notice:{goal_id}"),
        }
    }
}

/// The commands the agent most recently offered for this session.
struct AvailableCommands {
    /// The agent session the update named.
    session_id: Value,
    /// Each command exactly as the agent sent it.
    commands: Vec<Value>,
}

/// One run of text: the chunks of one kind, and of one message where the
/// agent names its messages, in a row.
struct Run {
    /// `agent_thought` or `agent_message`: the kind the run is stored as.
    kind: &'static str,
    /// The id every live chunk of the run and its stored whole carry
    /// (acp-runtime).
    item_id: String,
    /// The ACP `messageId` its chunks carry, where they carry one.
    message_id: Option<String>,
    /// The announced child that writes it, `{id, title}`, or none for the
    /// session's own agent.
    subagent: Option<Value>,
    text: String,
    /// Each ACP content block of the run, in order: one for each chunk.
    content: Vec<Value>,
}

impl Run {
    /// Whether a chunk of this kind and message, from this child or the
    /// session's own agent, goes on with this run. A chunk that names no
    /// message, or a run that named none, cannot be told apart, and goes on
    /// with it.
    fn continues(&self, kind: &str, message_id: Option<&str>, subagent: Option<&Value>) -> bool {
        self.kind == kind
            && self.subagent.as_ref() == subagent
            && match (self.message_id.as_deref(), message_id) {
                (Some(run), Some(chunk)) => run == chunk,
                _ => true,
            }
    }

    /// Add one chunk's content block to the run, as the agent sent it.
    fn push(&mut self, block: &Value) {
        if block["type"] == "text"
            && let Some(text) = block["text"].as_str()
        {
            self.text.push_str(text);
        }
        self.content.push(block.clone());
    }
}

/// The largest content block stored whole, in bytes (acp-runtime).
pub(crate) const MAX_STORED_BLOCK: usize = 1024 * 1024;

/// The size of a content block: the bytes of its data, text or embedded
/// resource, or of the whole block as compact JSON where it holds none.
fn block_size(block: &Value) -> usize {
    ["/data", "/text", "/resource/text", "/resource/blob"]
        .iter()
        .find_map(|pointer| block.pointer(pointer).and_then(Value::as_str))
        .map_or_else(|| block.to_string().len(), str::len)
}

/// The content blocks as they are stored: a block larger than
/// [`MAX_STORED_BLOCK`] becomes a placeholder with its type, its MIME type
/// and its size.
fn stored_content(blocks: &[Value]) -> Vec<Value> {
    blocks
        .iter()
        .map(|block| {
            let size = block_size(block);
            if size <= MAX_STORED_BLOCK {
                return block.clone();
            }
            let mime_type = block
                .get("mimeType")
                .or_else(|| block.pointer("/resource/mimeType"))
                .cloned()
                .unwrap_or(Value::Null);
            json!({"type": block["type"], "mime_type": mime_type, "size": size, "omitted": true})
        })
        .collect()
}

/// The turn in flight, as far as the agent has told it: the run of text it
/// is writing, and every tool call still open, merged per `toolCallId` from
/// the updates the agent sent about it.
#[derive(Default)]
struct Turn {
    /// A load replay: keep the first transcript, skip later copies.
    replay: Option<bool>,
    running: bool,
    /// A prompt the launch took that has not finished: set from the launch's
    /// startup prompt or a turn's start, cleared once the turn's `stop` and
    /// usage are written. `running` ends before those writes do.
    owed: bool,
    /// The agent's own session id, as the turn's events name it.
    agent_session: Option<String>,
    /// The run of chunks being written. The next thing the agent reports
    /// ends it — or a chunk of another kind or another message — and it is
    /// stored where it stands (acp-runtime).
    text: Option<Run>,
    tools: HashMap<String, OpenToolCall>,
    /// The order the next call opens in, so open calls are read in the
    /// order the agent opened them.
    next_tool: u64,
    available_commands: Option<AvailableCommands>,
    /// Each compaction the agent reported this launch, by id, as its
    /// updates and summary chunks patched it (acp-runtime, "Patch of a
    /// compaction update").
    compactions: HashMap<String, Compaction>,
}

/// One context compaction, as far as the agent has told it.
#[derive(Default)]
struct Compaction {
    /// The summary so far: the last whole summary, and every chunk after it.
    summary: Vec<Value>,
    error: Value,
}

impl Turn {
    /// Fold one compaction update into the compaction it names, under `key`.
    /// A summary chunk appends its content. A `compaction_update` patches
    /// `summary` and `error`: an omitted one keeps its value, null clears
    /// it, and a value replaces it. Answers the summary and the error that
    /// result, or None for an update of another kind.
    fn fold_compaction(&mut self, key: String, update: &Value) -> Option<(Vec<Value>, Value)> {
        let kind = update["sessionUpdate"].as_str()?;
        if !matches!(kind, "compaction_summary_chunk" | "compaction_update") {
            return None;
        }
        let compaction = self.compactions.entry(key).or_default();
        if kind == "compaction_summary_chunk" {
            compaction
                .summary
                .push(update.get("content").cloned().unwrap_or(Value::Null));
        } else {
            match update.get("summary") {
                Some(Value::Array(summary)) => compaction.summary = summary.clone(),
                Some(_) => compaction.summary.clear(),
                None => {}
            }
            if let Some(error) = update.get("error") {
                compaction.error = error.clone();
            }
        }
        Some((compaction.summary.clone(), compaction.error.clone()))
    }
}

/// An open tool call.
struct OpenToolCall {
    /// The call merged so far.
    call: Value,
    /// The `toolCallId` the agent gave it.
    id: String,
    /// The announced child that runs it, `{id, title}`, or none.
    subagent: Option<Value>,
    /// Its place among the calls of the turn.
    order: u64,
    /// When the call's last event was stored: its `pre_tool_use` or its
    /// last stored `tool_call_update`, once the store took it. None where
    /// nothing about it is stored.
    stored_at: Option<Instant>,
    /// What tells this call apart in the store: the source its abandonment
    /// is stored once under, by any retry (`EventSink::emit_once`).
    identity: String,
    /// The reason the call is being abandoned for, once the daemon started
    /// to store its end. A retry stores it under the same reason.
    abandoning: Option<&'static str>,
    /// Whether an event about the call is stored: its `pre_tool_use`, or a
    /// later `tool_call_update` where the store refused the opener or the
    /// agent sent none. Only such a call shows in a snapshot, and only such
    /// a call is abandoned.
    opened: bool,
}

impl OpenToolCall {
    /// The `tool_call_update` payload of the call merged so far.
    fn progress(&self, session_id: &Value) -> Value {
        tagged(
            json!({"session_id": session_id, "tool_call_id": self.id, "acp": self.call}),
            self.subagent.as_ref(),
        )
    }
}

impl Turn {
    /// The live state a console snapshot appends after its stored events.
    fn so_far(&self, session_id: &str, task_id: &Option<String>) -> Vec<AgentEventDto> {
        let mut events = Vec::new();
        if self.running {
            let session = json!(self.agent_session);
            events.extend(self.open_tools().into_iter().map(|call| {
                live_event(
                    session_id,
                    task_id.clone(),
                    "tool_call_update",
                    call.progress(&session),
                )
            }));
        }
        if let Some(run) = self.text.as_ref().filter(|_| self.running) {
            events.push(live_event(
                session_id,
                task_id.clone(),
                &format!("{}_chunk", run.kind),
                tagged(
                    json!({"session_id": self.agent_session, "item_id": run.item_id,
                           "text": run.text}),
                    run.subagent.as_ref(),
                ),
            ));
        }
        if let Some(commands) = &self.available_commands {
            events.push(live_event(
                session_id,
                task_id.clone(),
                "available_commands_update",
                json!({"session_id": commands.session_id, "available_commands": commands.commands}),
            ));
        }
        events
    }

    /// Whether this prompt starts with one of the agent's offered commands.
    fn is_command(&self, text: &str) -> bool {
        let Some(word) = text
            .strip_prefix('/')
            .and_then(|text| text.split_whitespace().next())
        else {
            return false;
        };
        self.available_commands.as_ref().is_some_and(|commands| {
            commands
                .commands
                .iter()
                .any(|command| command.get("name").and_then(Value::as_str) == Some(word))
        })
    }

    /// The open calls, in the order the agent opened them.
    fn open_tools(&self) -> Vec<&OpenToolCall> {
        let mut open: Vec<&OpenToolCall> = self
            .tools
            .values()
            .filter(|call| call.opened && call.abandoning.is_none())
            .collect();
        open.sort_by_key(|call| call.order);
        open
    }

    /// Each open call to abandon, in the order they opened, and the
    /// `tool_call_abandoned` event to store for it. A call keeps the reason
    /// it was first abandoned for, and stays open until [`Self::abandoned`]
    /// closes it, so a write that never landed is tried again. A call with
    /// no stored event goes at once: nothing shows it open.
    fn abandonments(&mut self, reason: &'static str) -> Vec<(String, String, Value)> {
        self.tools.retain(|_, call| call.opened);
        let session = json!(self.agent_session);
        let mut open: Vec<(&String, &mut OpenToolCall)> = self.tools.iter_mut().collect();
        open.sort_by_key(|(_, call)| call.order);
        open.into_iter()
            .map(|(key, call)| {
                let reason = *call.abandoning.get_or_insert(reason);
                let mut payload = call.progress(&session);
                payload["reason"] = json!(reason);
                (key.clone(), call.identity.clone(), payload)
            })
            .collect()
    }

    /// Close a call whose abandonment is stored.
    fn abandoned(&mut self, key: &str) {
        self.tools.remove(key);
    }

    /// End the run of text being written, and hand it back as the event to
    /// store: `agent_thought`, `agent_message` or a replayed
    /// `user_prompt_submit`, `{session_id, item_id, message_id, content,
    /// text}`. Text that came between turns belongs to no turn and is
    /// dropped.
    fn end_text(&mut self) -> Option<(&'static str, Value)> {
        let Run {
            kind,
            item_id,
            message_id,
            text,
            content,
            subagent,
        } = self.text.take()?;
        (self.running && !content.is_empty()).then(|| {
            let mut payload = json!({
                "session_id": self.agent_session,
                "item_id": item_id,
                "content": stored_content(&content),
                "text": text,
            });
            if let Some(message_id) = message_id {
                payload["message_id"] = json!(message_id);
            }
            (kind, tagged(payload, subagent.as_ref()))
        })
    }
}

/// `payload` with the `subagent` field of the announced child it is from,
/// where it is from one (acp-runtime).
fn tagged(mut payload: Value, subagent: Option<&Value>) -> Value {
    if let Some(subagent) = subagent {
        payload["subagent"] = subagent.clone();
    }
    payload
}

struct RunningAgent {
    persistent: bool,
    driver: Option<tokio::task::AbortHandle>,
    /// The launch this agent runs under: what tells a driver's own entry from
    /// a successor's on the same seat. A relaunch replaces the entry while
    /// the old driver is still winding down, and the old driver's parting
    /// deregistration must not take the new agent's entry — dropping its stop
    /// sender is what kills it — so removal is gated on this id.
    launch_id: String,
    /// Dropping or firing this tells the driver to kill its child and end.
    stop: oneshot::Sender<()>,
    /// Console input for this agent: each send becomes a `session/prompt`,
    /// sent at once if the agent is between turns and queued, in order,
    /// behind whichever one is running.
    prompts: QueueSender<QueuedPrompt>,
    /// Console input to deliver to the turn that runs (acp-runtime, "Input sent
    /// now during a turn").
    now: mpsc::UnboundedSender<QueuedPrompt>,
    /// How many prompts are queued or in their turn ([`Work`]).
    pending: Arc<AtomicUsize>,
    switches: mpsc::UnboundedSender<Change>,
    /// The deliveries in `prompts` that the driver has not taken off yet, by
    /// [`Delivery::key`]. A scheduler pass hands every unstamped message and
    /// every untold piece of news again, and one already queued here is not
    /// queued twice.
    queued_messages: HashSet<String>,
    /// The reply channel while the agent waits on one permission request.
    permission: Arc<Mutex<Option<oneshot::Sender<String>>>>,
    /// The questions the agent asks the user and waits on (acp-runtime).
    questions: Questions,
    /// The turn in flight, shared with the driver that fills it.
    turn: Arc<tokio::sync::Mutex<Turn>>,
    /// The task the session works on, copied onto every live event.
    task_id: Option<String>,
    /// The working directory of the agent.
    cwd: PathBuf,
    /// The notification path into the agent, for `session/cancel`.
    outbound: Outbound,
    /// The children this launch's agent has announced, for the console's
    /// cancel route (acp-runtime): the same registry the driver folds updates
    /// into.
    subagents: Subagents,
    /// This launch's turn reports, for [`AcpRuntime::turn_reports`].
    reports: Followers,
    /// Closes once the driver has killed and reaped the child: what a
    /// relaunch waits on, so that two agents never serve one conversation.
    ended: Reaped,
}

/// How the setup of a launch went, for who follows it
/// ([`AcpRuntime::follow_setup`]).
pub(crate) enum Setup {
    /// The agent runs what it was asked to.
    Ready,
    /// The agent waits for the user to sign in, for this reason.
    LoginRequired(String),
    /// The agent does not take the model or the effort, for this reason.
    PinRefused(String),
    /// The agent ended before it was ready.
    Ended,
}

/// What waits for the driver to be between turns, in order, ahead of the
/// next prompt.
enum Change {
    /// A switch of the seat's pin.
    Pin(ConfigSwitch),
    /// A mode or config option the user chose.
    Choice(ariadne_store::SessionChoice),
}

struct ConfigSwitch {
    model: String,
    effort: Option<String>,
    done: oneshot::Sender<Result<()>>,
}

/// The way into a running agent for the one notification sent from outside
/// its driver: `session/cancel`.
///
/// The connection is not there when the agent is registered — the driver
/// makes it — so it arrives in a cell the driver fills, and a cancel before
/// that simply finds no turn to cancel.
///
/// `sending` is what the agent's stdin lock used to be. A cancel must not be
/// written between the moment a turn is seen running and the moment it goes
/// out: the turn could end in that gap and a queued prompt start, and the
/// cancel would then land on a turn nobody asked to cancel. Every
/// `session/prompt` the driver sends takes the same lock, so no prompt can
/// start inside a cancel, and no cancel inside a prompt.
#[derive(Clone, Default)]
struct Outbound {
    connection: Arc<tokio::sync::OnceCell<ConnectionTo<Agent>>>,
    sending: Arc<tokio::sync::Mutex<()>>,
    /// The `plan` mode this launch set, which an approval of the plan ends
    /// ([`AcpRuntime::end_plan_mode`]). None where the launch set none.
    plan_mode: Arc<Mutex<Option<ModeOffer>>>,
    login: Arc<Mutex<Option<LoginWait>>>,
    /// What the agent takes in a prompt, once `initialize` told it.
    prompt_capabilities: Arc<OnceLock<ariadne_store::PromptCapabilities>>,
}

struct LoginWait {
    methods: Arc<SessionLoginDto>,
    reply: Option<oneshot::Sender<Option<String>>>,
}

impl Outbound {
    /// Err while the driver waits for login, where it reads nothing else.
    fn refuse_during_login(&self) -> Result<()> {
        if self.login.lock().expect("ACP login lock").is_some() {
            bail!("the agent is waiting for login");
        }
        Ok(())
    }

    /// Cancel whichever turn `turn` says is running. Answers whether a
    /// cancel went out, which is false when the agent is not connected yet
    /// or is between turns.
    async fn cancel(&self, turn: &tokio::sync::Mutex<Turn>) -> Result<bool> {
        let _sending = self.sending.lock().await;
        let Some(connection) = self.connection.get() else {
            return Ok(false);
        };
        let agent_session = {
            let turn = turn.lock().await;
            turn.running.then(|| turn.agent_session.clone()).flatten()
        };
        let Some(agent_session) = agent_session else {
            return Ok(false);
        };
        connection.send_notification(v1::CancelNotification::new(agent_session))?;
        Ok(true)
    }

    /// Cancel the session `agent_session_id` names directly: a child's own
    /// id, named by the console's cancel route rather than read off the
    /// parent's turn. The same lock as [`Self::cancel`] and every
    /// `session/prompt` serializes this against them, so it is never written
    /// between a turn being seen running and the moment its own cancel or
    /// its successor's prompt goes out.
    async fn cancel_session(&self, agent_session_id: &str) -> Result<()> {
        let _sending = self.sending.lock().await;
        let Some(connection) = self.connection.get() else {
            bail!("the agent is not connected");
        };
        connection.send_notification(v1::CancelNotification::new(agent_session_id.to_string()))?;
        Ok(())
    }
}

/// The transport, the permission reply slot, the turn and the report channel
/// a driver owns for one child.
struct DriverIo {
    stdin: Box<dyn tokio::io::AsyncWrite + Send + Unpin>,
    stdout: Box<dyn tokio::io::AsyncRead + Send + Unpin>,
    relay: Option<RelayProcess>,
    outbound: Outbound,
    permission: Arc<Mutex<Option<oneshot::Sender<String>>>>,
    questions: Questions,
    turn: Arc<tokio::sync::Mutex<Turn>>,
    task_id: Option<String>,
    subagents: Subagents,
    reports: Followers,
    /// Console input to deliver to the turn that runs.
    now: mpsc::UnboundedReceiver<QueuedPrompt>,
    pending: Arc<AtomicUsize>,
    /// [`Rpc::recovered`], as [`AcpRuntime::recover_queue`] read it.
    recovered: Vec<(String, Vec<v1::ContentBlock>, Option<String>)>,
    /// The live plan review restored for an in-flight relay turn
    /// (plan-documents).
    active_review: Option<PlanReviewGuard>,
}

impl AcpRuntime {
    pub fn new(store: Store) -> Self {
        Self::with_timeouts(store, Timeouts::default())
    }

    /// A runtime that waits on its agents as long as `timeouts` says.
    pub(crate) fn with_timeouts(store: Store, timeouts: Timeouts) -> Self {
        Self::with_transcripts(store, timeouts, TranscriptHomes::from_env())
    }

    /// A runtime that also reads its agents' transcripts under `transcripts`
    /// rather than where the daemon's environment puts them.
    pub fn with_transcripts(
        store: Store,
        timeouts: Timeouts,
        transcripts: TranscriptHomes,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                store,
                places: None,
                timeouts,
                transcripts,
                prices: None,
                running: Mutex::new(HashMap::new()),
                user_resumed: Mutex::default(),
                held_kills: Mutex::default(),
                setups: Mutex::default(),
                gateways: Mutex::default(),
                ending: Mutex::new(HashMap::new()),
                branches: Mutex::default(),
                scheduler: OnceLock::new(),
                consoles: Mutex::new(HashMap::new()),
                ai_permissions: None,
                exhausted_patterns: crate::config::default_exhausted_patterns(),
                portable_config: None,
                failure_diagnosis: None,
                goal_attention: Arc::new(tokio::sync::Mutex::new(())),
                goal_done_open: Mutex::new(HashMap::new()),
                events: None,
                plan_reviews: PlanReviews::default(),
                seats: Default::default(),
            }),
        }
    }

    /// Share the daemon's domain-event bus with the runtime, so live plan
    /// review state rides on `plan_document_updated` events and clears when a
    /// review turn ends, fails, or its session stops (plan-documents).
    pub fn with_events(mut self, events: EventBus) -> Self {
        let inner = Arc::get_mut(&mut self.inner).expect("runtime is not shared while configured");
        inner.plan_reviews = events.plan_reviews();
        inner.events = Some(events);
        self
    }

    /// Configure the daemon's relay locations. Test runtimes default to direct children.
    pub fn with_places(mut self, home: PathBuf, daemon: PathBuf, forced: Option<String>) -> Self {
        let probe = self.inner.timeouts.probe;
        Arc::get_mut(&mut self.inner)
            .expect("runtime is not shared while configured")
            .places = Some(Places {
            home,
            daemon,
            forced,
            path: std::env::var_os("PATH"),
            herdr_socket: None,
            probe,
        });
        self
    }

    /// What selection finds now, as `ariadne doctor` reports it. It asks with
    /// the settings a launch uses, so the report cannot disagree with one.
    pub fn place_report(&self) -> ariadne_api::doctor::PlaceDto {
        let (forced, path, socket) = match &self.inner.places {
            Some(settings) => (
                settings.forced.as_deref(),
                settings.path.as_deref(),
                settings.herdr_socket.as_deref(),
            ),
            None => (Some("none"), None, None),
        };
        crate::place::report(forced, path, socket, self.inner.timeouts.probe)
    }

    /// Override the socket herdr is looked for on, for an embedded daemon.
    pub fn with_herdr_socket(mut self, socket: PathBuf) -> Self {
        Arc::get_mut(&mut self.inner)
            .expect("runtime is not shared while configured")
            .places
            .as_mut()
            .expect("configure places before the herdr socket")
            .herdr_socket = Some(socket);
        self
    }

    /// Override the multiplexer search path for an embedded daemon.
    pub fn with_place_path(mut self, path: std::ffi::OsString) -> Self {
        Arc::get_mut(&mut self.inner)
            .expect("runtime is not shared while configured")
            .places
            .as_mut()
            .expect("configure places before their search path")
            .path = Some(path);
        self
    }

    /// Disconnect daemon drivers while leaving relay-owned agents alive.
    pub async fn detach_relays(&self) {
        let detached = {
            let mut running = self.inner.running.lock().expect("acp registry lock");
            let ids = running
                .iter()
                .filter(|(_, agent)| agent.persistent)
                .map(|(id, _)| id.clone())
                .collect::<Vec<_>>();
            ids.into_iter()
                .filter_map(|id| running.remove(&id))
                .collect::<Vec<_>>()
        };
        for agent in detached {
            if let Some(driver) = &agent.driver {
                driver.abort();
            }
            let ended = agent.ended.clone();
            drop(agent);
            let _ = ended.await;
        }
    }

    /// Connect existing relay sessions before the scheduler can retire their rows.
    pub async fn reconnect_relays(&self) -> Result<usize> {
        let Some(settings) = &self.inner.places else {
            return Ok(0);
        };
        let sessions = self
            .inner
            .store
            .list_sessions(ariadne_store::SessionFilter {
                live_only: true,
                ..Default::default()
            })
            .await?;
        let mut attached = 0;
        for session in sessions {
            if !matches!(session.place.as_deref(), Some("tmux" | "herdr"))
                || self.is_running(&session.id)
                || !settings
                    .home
                    .join("relays")
                    .join(format!("{}.sock", session.id))
                    .exists()
            {
                continue;
            }
            let reconnected: Result<()> = async {
                let launch: AcpLaunch = serde_json::from_slice(&std::fs::read(
                    settings
                        .home
                        .join("relays")
                        .join(format!("{}.launch.json", session.id)),
                )?)?;
                if session.launch_id.as_deref() != Some(launch.launch_id.as_str()) {
                    bail!("relay launch does not match session {}", session.id);
                }
                let branch_path = settings
                    .home
                    .join("relays")
                    .join(format!("{}.branch.json", session.id));
                let branch = if let Some(task_id) = &session.task_id {
                    Some(self.inner.store.get_task(task_id).await?.branch)
                } else if branch_path.exists() {
                    serde_json::from_slice::<Option<String>>(&std::fs::read(branch_path)?)?
                } else {
                    None
                };
                self.set_task_branch(&session.id, branch);
                self.launch_inner(launch, true).await
            }
            .await;
            match reconnected {
                Ok(()) => attached += 1,
                Err(error) => tracing::warn!(
                    session = %session.id,
                    error = %format!("{error:#}"),
                    "agent relay reconnect failed; leaving row for liveness sweep"
                ),
            }
        }
        Ok(attached)
    }

    /// Share live model-switching policy with the worker configuration endpoint.
    pub fn with_portable_config(mut self, cfg: Arc<crate::config::Config>) -> Self {
        Arc::get_mut(&mut self.inner)
            .expect("runtime is not shared while configured")
            .portable_config = Some(cfg);
        self
    }

    /// Take the cost of each launch's usage from `prices`
    /// (http-api-event-stream-and-usage, "Usage from the transcript").
    pub fn with_prices(mut self, prices: Prices) -> Self {
        Arc::get_mut(&mut self.inner)
            .expect("the runtime is not shared while it is configured")
            .prices = Some(prices);
        self
    }

    pub fn with_exhausted_patterns(mut self, patterns: Vec<String>) -> Self {
        Arc::get_mut(&mut self.inner)
            .expect("the runtime is not shared while it is configured")
            .exhausted_patterns = patterns;
        self
    }

    /// Set the branch a session works on: its task's. Its learned keys name
    /// it `<BRANCH>` from the next
    /// permission request on, a running agent's included.
    pub fn set_task_branch(&self, session_id: &str, branch: Option<String>) {
        *self.branch_of(session_id).lock().expect("ACP branch lock") = branch;
    }

    /// The branch a session works on, where one was set.
    pub fn task_branch(&self, session_id: &str) -> Option<String> {
        self.branch_of(session_id)
            .lock()
            .expect("ACP branch lock")
            .clone()
    }

    fn branch_of(&self, session_id: &str) -> SessionBranch {
        self.inner
            .branches
            .lock()
            .expect("ACP branches lock")
            .entry(session_id.to_string())
            .or_default()
            .clone()
    }

    /// Give this runtime the daemon's AI permission model before it is shared.
    pub fn with_ai_permissions(mut self, ai_permissions: AiPermissions) -> Self {
        Arc::get_mut(&mut self.inner)
            .expect("a new ACP runtime has one owner")
            .ai_permissions = Some(ai_permissions);
        self
    }

    /// Give this runtime the daemon's optional failure classifier
    /// (advisory-failure-diagnosis) before it is shared.
    pub fn with_failure_diagnosis(
        mut self,
        failure_diagnosis: crate::failure_diagnosis::FailureDiagnosis,
    ) -> Self {
        Arc::get_mut(&mut self.inner)
            .expect("a new ACP runtime has one owner")
            .failure_diagnosis = Some(failure_diagnosis);
        self
    }

    pub(crate) fn preserve_user_resume(&self, session_id: &str) {
        self.inner
            .user_resumed
            .lock()
            .expect("user resumes lock")
            .insert(session_id.to_string());
    }

    pub(crate) fn is_user_resumed(&self, session_id: &str) -> bool {
        self.inner
            .user_resumed
            .lock()
            .expect("user resumes lock")
            .contains(session_id)
    }

    /// The lock a goal's attention decision and its own prior delivery's
    /// confirmation serialize against each other on. An owned clone of the
    /// `Arc`, so the guard a caller holds across its own awaits never ties
    /// up a borrow of this runtime itself.
    pub(crate) fn goal_attention_lock(&self) -> Arc<tokio::sync::Mutex<()>> {
        self.inner.goal_attention.clone()
    }

    /// Mark a goal whose done message and its repeats got no answer.
    pub(crate) fn mark_goal_done_open(&self, goal_id: &str) {
        let mut open = self.inner.goal_done_open.lock().unwrap();
        open.entry(goal_id.to_string())
            .or_insert_with(|| chrono::Utc::now().to_rfc3339());
    }

    /// Take the mark off a goal.
    pub(crate) fn clear_goal_done_open(&self, goal_id: &str) {
        self.inner.goal_done_open.lock().unwrap().remove(goal_id);
    }

    /// The marked goals, each with the time it was marked.
    pub(crate) fn goals_done_open(&self) -> Vec<(String, String)> {
        let open = self.inner.goal_done_open.lock().unwrap();
        open.iter().map(|(g, t)| (g.clone(), t.clone())).collect()
    }

    /// Give the runtime the scheduler's waker. Called once, from the
    /// scheduler's own start.
    pub(crate) fn connect_scheduler(&self, tx: mpsc::UnboundedSender<SchedEvent>) {
        let _ = self.inner.scheduler.set(tx);
    }

    /// Hold the seats of the owner of `session` for a switch: its request,
    /// its task, or its goal. Dropping the hold wakes the scheduler about it.
    pub(crate) async fn hold_seats(
        &self,
        session: &ariadne_store::AgentSession,
    ) -> Option<SeatHold> {
        let (owner, wake) = if let Some(id) = &session.pull_request_id {
            (id, SchedEvent::PullRequestChanged(id.clone()))
        } else if let Some(id) = &session.task_id {
            (id, SchedEvent::TaskChanged(id.clone()))
        } else {
            let id = session.goal_id.as_ref()?;
            (id, SchedEvent::GoalChanged(id.clone()))
        };
        Some(SeatHold {
            held: Some(self.inner.seats.lock(owner.clone()).await),
            wake: self
                .inner
                .scheduler
                .get()
                .map(|scheduler| (scheduler.clone(), wake)),
        })
    }

    /// Take the seats of `owner`, a request, a task or a goal, for a pass
    /// that can start an agent on one. `None` while a switch holds them: the
    /// seat it moves has no agent for a moment, and is not empty.
    pub(crate) fn try_seats(&self, owner: &str) -> Option<tokio::sync::OwnedMutexGuard<()>> {
        self.inner.seats.try_lock(owner.to_string())
    }

    /// Whether this session's agent process is still owned and driven here.
    pub fn is_running(&self, session_id: &str) -> bool {
        self.inner
            .running
            .lock()
            .expect("acp registry lock")
            .contains_key(session_id)
    }

    /// Whether this session's agent is inside a turn: a `session/prompt`
    /// out and its response not yet in. `None` where no agent is driven here
    /// for the session, and there is nothing to ask.
    pub(crate) async fn in_turn(&self, session_id: &str) -> Option<bool> {
        let turn = self
            .inner
            .running
            .lock()
            .expect("acp registry lock")
            .get(session_id)?
            .turn
            .clone();
        Some(turn.lock().await.running)
    }

    /// Whether this session's agent owes a turn: a startup prompt not yet
    /// sent, or a turn whose `stop` and usage are not yet written. A failed
    /// prompt ends the driver, which takes the answer to `None`.
    pub(crate) async fn owes_turn(&self, session_id: &str) -> Option<bool> {
        let turn = self
            .inner
            .running
            .lock()
            .expect("acp registry lock")
            .get(session_id)?
            .turn
            .clone();
        let turn = turn.lock().await;
        Some(turn.running || turn.owed)
    }

    /// Whether this session's agent is at work
    /// (scheduler-attention-and-watchdogs, "Agents at work"): it owes a turn,
    /// or a prompt waits for it. False where no agent is driven here.
    pub(crate) async fn at_work(&self, session_id: &str) -> bool {
        let (turn, pending) = {
            let running = self.inner.running.lock().expect("acp registry lock");
            let Some(agent) = running.get(session_id) else {
                return false;
            };
            (agent.turn.clone(), agent.pending.clone())
        };
        if pending.load(Ordering::SeqCst) > 0 {
            return true;
        }
        let turn = turn.lock().await;
        turn.running || turn.owed
    }

    /// Tell the scheduler that an agent at work can have stopped.
    fn agent_stopped(&self) {
        if let Some(tx) = self.inner.scheduler.get() {
            let _ = tx.send(SchedEvent::AgentStopped);
        }
    }

    /// What resolves once the session's running turn stops, or once
    /// [`Timeouts::turn_end_grace`] runs out, whichever comes first. `None`
    /// where no turn runs here for the session: nothing is left to wait on.
    pub(crate) async fn turn_end(
        &self,
        session_id: &str,
    ) -> Option<impl Future<Output = ()> + Send + use<>> {
        // The follower goes on before the turn is read: a turn sets
        // `running` false before it reports its end, so a turn read running
        // here reports that end to this follower.
        let (turn, mut reports) = {
            let running = self.inner.running.lock().expect("acp registry lock");
            let agent = running.get(session_id)?;
            let (follower, reports) = mpsc::unbounded_channel();
            agent
                .reports
                .lock()
                .expect("turn report followers lock")
                .push(follower);
            (agent.turn.clone(), reports)
        };
        if !turn.lock().await.running {
            return None;
        }
        let grace = self.inner.timeouts.turn_end_grace;
        Some(async move {
            let stopped = async {
                while let Some(report) = reports.recv().await {
                    if report == TurnReport::TurnEnded {
                        break;
                    }
                }
            };
            let _ = tokio::time::timeout(grace, stopped).await;
        })
    }

    pub(crate) fn timeouts(&self) -> &Timeouts {
        &self.inner.timeouts
    }

    /// Follow the setup of the session's next launch, asked for before it. The
    /// receiver answers once, and errs where the launch starts no agent.
    pub(crate) fn follow_setup(&self, session_id: &str) -> oneshot::Receiver<Setup> {
        let (follower, setup) = oneshot::channel();
        self.setups().insert(session_id.to_string(), follower);
        setup
    }

    /// Tell who follows the setup of the session how it went. Only the first
    /// report of a launch counts.
    pub(crate) fn report_setup(&self, session_id: &str, setup: Setup) {
        if let Some(follower) = self.setups().remove(session_id) {
            let _ = follower.send(setup);
        }
    }

    fn setups(&self) -> std::sync::MutexGuard<'_, HashMap<String, oneshot::Sender<Setup>>> {
        self.inner.setups.lock().expect("launch setups lock")
    }

    /// Mark the session as one whose kill waits on its turn. False where a
    /// kill already waits for it.
    pub(crate) fn hold_kill(&self, session_id: &str) -> bool {
        self.inner
            .held_kills
            .lock()
            .expect("held kills lock")
            .insert(session_id.to_string())
    }

    /// Whether a kill waits on the session: on its turn, or on the reap of
    /// its agent process.
    pub(crate) fn is_kill_held(&self, session_id: &str) -> bool {
        self.inner
            .held_kills
            .lock()
            .expect("held kills lock")
            .contains(session_id)
    }

    /// The session's kill waits no more.
    pub(crate) fn release_kill(&self, session_id: &str) {
        self.inner
            .held_kills
            .lock()
            .expect("held kills lock")
            .remove(session_id);
    }

    /// Wake the scheduler for a task, where a scheduler runs.
    pub(crate) fn wake_task(&self, task_id: &str) {
        if let Some(tx) = self.inner.scheduler.get() {
            let _ = tx.send(SchedEvent::TaskChanged(task_id.to_string()));
        }
    }

    /// Queue an option change ahead of the next prompt. A running turn does
    /// not hold up the caller; between turns the caller receives the result.
    /// Errs while the agent waits for login: its driver reads no change then.
    pub(crate) async fn switch_pin(
        &self,
        session_id: &str,
        model: &str,
        effort: Option<&str>,
    ) -> Result<()> {
        let (switches, turn) = {
            let running = self.inner.running.lock().expect("acp registry lock");
            let agent = running
                .get(session_id)
                .ok_or_else(|| anyhow!("no ACP agent is running for session {session_id}"))?;
            agent.outbound.refuse_during_login()?;
            (agent.switches.clone(), agent.turn.clone())
        };
        let (done, result) = oneshot::channel();
        let mid_turn = turn.lock().await.running;
        switches.send(Change::Pin(ConfigSwitch {
            model: model.to_string(),
            effort: effort.map(str::to_string),
            done,
        }))?;
        if mid_turn {
            return Ok(());
        }
        result
            .await
            .map_err(|_| anyhow!("the ACP agent ended before changing its pin"))?
    }

    /// Queue the user's choice of a mode (`option_id` none) or of a config
    /// option, and show it as pending (acp-runtime, "Queue of a choice"). The
    /// driver takes it between turns, and the session state says how it ended.
    ///
    /// Errs where no agent runs for the session, or the agent does not offer
    /// the value.
    pub(crate) async fn choose(
        &self,
        session_id: &str,
        option_id: Option<String>,
        value: String,
    ) -> Result<()> {
        let (switches, launch_id, task_id, turn) = {
            let running = self.inner.running.lock().expect("acp registry lock");
            let agent = running
                .get(session_id)
                .ok_or_else(|| anyhow!("no ACP agent is running for session {session_id}"))?;
            (
                agent.switches.clone(),
                agent.launch_id.clone(),
                agent.task_id.clone(),
                agent.turn.clone(),
            )
        };
        let state = self.inner.store.session_display_state(session_id).await?;
        let options = reported_options(&state);
        let offered = match chosen_option(&options, option_id.as_deref(), &value) {
            Some(option) => offered_values(option).contains(&value.as_str()),
            None => option_id.is_none() && offers_mode(&state, &value),
        };
        if !offered {
            let what = match &option_id {
                Some(id) => format!("option `{id}`"),
                None => "the mode".to_string(),
            };
            bail!("the agent does not offer `{value}` for {what}");
        }
        let choice = ariadne_store::SessionChoice {
            id: new_id(),
            option_id,
            value,
            error: None,
        };
        let agent_session = turn.lock().await.agent_session.clone();
        let sink = EventSink {
            effect: None,
            runtime: self.clone(),
            session_id: session_id.to_string(),
            launch_id,
            task_id,
            agent_session: Arc::new(OnceLock::new()),
            spend: Arc::default(),
            console: self.console_of(session_id),
        };
        let pending = choice.clone();
        sink.update_display(&json!(agent_session), &["choices"], |state| {
            state
                .choices
                .retain(|held| held.option_id != pending.option_id);
            state.choices.push(pending);
        })
        .await;
        switches.send(Change::Choice(choice))?;
        Ok(())
    }

    /// End the `plan` mode the session's launch set: the user approved the
    /// plan (acp-runtime, "Mode after the approval"). The session goes back to
    /// the mode it ran in before ([`ModeOffer::mode_after`]).
    ///
    /// The call goes out on its own task, and nothing waits on it: the
    /// approval can come inside a turn, and an agent may hold a mode change
    /// until its turn ends. A session
    /// whose launch set no plan mode, or whose agent is gone, changes nothing.
    pub(crate) fn end_plan_mode(&self, session_id: &str) {
        let outbound = {
            let running = self.inner.running.lock().expect("acp registry lock");
            running.get(session_id).map(|agent| agent.outbound.clone())
        };
        let Some(outbound) = outbound else {
            return;
        };
        let Some(plan) = outbound
            .plan_mode
            .lock()
            .expect("ACP plan mode lock")
            .take()
        else {
            return;
        };
        let Some(connection) = outbound.connection.get().cloned() else {
            return;
        };
        let Some(mode) = plan.mode_after() else {
            return;
        };
        let runtime = self.clone();
        let session_id = session_id.to_string();
        tokio::spawn(async move {
            let sent = match &plan.switch {
                ModeSwitch::ConfigOption(config_id) => connection
                    .send_request(v1::SetSessionConfigOptionRequest::new(
                        plan.agent_session.clone(),
                        config_id.clone(),
                        v1::SessionConfigOptionValue::value_id(mode.clone()),
                    ))
                    .block_task()
                    .await
                    .map(|_| ()),
                ModeSwitch::SessionMode => connection
                    .send_request(v1::SetSessionModeRequest::new(
                        plan.agent_session.clone(),
                        mode.clone(),
                    ))
                    .block_task()
                    .await
                    .map(|_| ()),
            };
            if let Err(error) = sent {
                let key = runtime.gateway_key(&session_id);
                let error = without_key(key.as_deref(), format!("{error:#}"));
                tracing::warn!(session = %session_id, mode, %error, "the session stayed in plan mode after the plan was approved");
            }
        });
    }

    /// Hand the running agent a prompt from the daemon itself — a scheduler
    /// nudge, a review briefing, an agent message. Always a `session/prompt`,
    /// queued in order behind whichever turn runs: unlike console input it
    /// answers no pending permission, so a delivery is never consumed as an
    /// option answer meant for a person.
    ///
    /// Errs where there is nobody here to hear it: no agent runs for this
    /// session.
    pub(crate) fn send_step(&self, session_id: &str, transition: &str, text: String) -> Result<()> {
        self.queue_daemon_prompt(
            session_id,
            text,
            Some(Delivery::Step(transition.into())),
            None,
        )
    }

    pub fn send_prompt(&self, session_id: &str, text: String) -> Result<()> {
        self.queue_daemon_prompt(session_id, text, None, None)
    }

    /// [`Self::send_prompt`] for a prompt of a lifecycle `kind`, such as a
    /// resume nudge, which `user_prompt_submit` records as `prompt_kind`.
    pub(crate) fn send_prompt_of_kind(
        &self,
        session_id: &str,
        text: String,
        kind: PromptKind,
    ) -> Result<()> {
        self.queue_daemon_prompt(session_id, text, None, Some(kind))
    }

    /// Hand the running orchestrator a prompt naming its goal's failed and
    /// stalled tasks (needs-attention), tagged with exactly the failures named
    /// so the turn that answers it can confirm exactly those, and no other.
    pub(crate) fn send_goal_attention(
        &self,
        session_id: &str,
        text: String,
        goal_id: String,
        failed_tasks: Vec<(String, String)>,
    ) -> Result<()> {
        self.queue_daemon_prompt(
            session_id,
            text,
            Some(Delivery::GoalAttention {
                goal_id,
                failed_tasks,
            }),
            None,
        )
    }

    /// Hand the running orchestrator the news of an automatic retry, by the
    /// id of its stored notice.
    pub(crate) fn send_retry_notice(
        &self,
        session_id: &str,
        id: String,
        text: String,
    ) -> Result<()> {
        self.queue_daemon_prompt(session_id, text, Some(Delivery::RetryNotice(id)), None)
    }

    /// Hand the running orchestrator the news that the plan of its goal
    /// started (plan-documents).
    pub(crate) fn send_plan_notice(
        &self,
        session_id: &str,
        goal_id: String,
        text: String,
    ) -> Result<()> {
        self.queue_daemon_prompt(session_id, text, Some(Delivery::PlanNotice(goal_id)), None)
    }

    /// Hand the running agent a pull request's news as a prompt
    /// (pull-requests). The driver writes the told marks right before the
    /// prompt goes out, and gives them back where it never went out; news of a
    /// request still queued is not queued again.
    pub(crate) fn send_news(
        &self,
        session_id: &str,
        news: NewsDelivery,
        text: String,
    ) -> Result<()> {
        self.queue_daemon_prompt(
            session_id,
            text,
            Some(Delivery::PullRequestNews(Box::new(news))),
            None,
        )
    }

    /// Hand the running agent a post as a prompt (posts-to-a-session). It
    /// writes no row and ends no pending request of the session when its turn
    /// ends.
    pub(crate) fn send_post(&self, session_id: &str, text: String) -> Result<()> {
        self.queue_daemon_prompt(
            session_id,
            text,
            Some(Delivery::Post(new_id())),
            Some(PromptKind::IncomingMessage),
        )
    }

    /// The live plan document review running for `goal_id`, if any
    /// (plan-documents).
    pub(crate) fn plan_review(&self, goal_id: &str) -> Option<PlanReviewDto> {
        self.inner.plan_reviews.get(goal_id)
    }

    /// Start a review turn for `revision` of `goal_id`'s plan document on the
    /// live orchestrator `session_id` (plan-documents). Keeps the review active
    /// until the turn ends, fails, or the session stops.
    pub(crate) fn start_plan_review(
        &self,
        session_id: &str,
        goal_id: &str,
        revision: i64,
        text: String,
    ) -> std::result::Result<PlanReviewDto, PlanReviewStartError> {
        let mut running = self.inner.running.lock().expect("acp registry lock");
        let agent = running
            .get_mut(session_id)
            .ok_or(PlanReviewStartError::NoLiveSession)?;
        let Some((token, review)) = self.inner.plan_reviews.try_start(
            goal_id.to_string(),
            revision,
            session_id.to_string(),
        ) else {
            return Err(PlanReviewStartError::AlreadyRunning);
        };
        let guard = PlanReviewGuard {
            inner: self.inner.clone(),
            goal_id: goal_id.to_string(),
            revision,
            token,
            announce: true,
        };
        let sent = agent.prompts.send(QueuedPrompt {
            prompt: Prompt {
                text,
                attachments: Vec::new(),
                source: PromptSource::Daemon,
                delivery: None,
                kind: None,
                queued: None,
            },
            work: Work::new(&agent.pending, &self.inner),
            review: Some(guard),
        });
        match sent {
            Ok(()) => Ok(review),
            Err(mut queued) => {
                if let Some(guard) = queued.review.as_mut() {
                    guard.announce = false;
                }
                drop(queued);
                Err(PlanReviewStartError::NoLiveSession)
            }
        }
    }

    fn queue_daemon_prompt(
        &self,
        session_id: &str,
        text: String,
        delivery: Option<Delivery>,
        kind: Option<PromptKind>,
    ) -> Result<()> {
        let mut running = self.inner.running.lock().expect("acp registry lock");
        let agent = running
            .get_mut(session_id)
            .ok_or_else(|| anyhow!("no ACP agent is running for session {session_id}"))?;
        let key = delivery.as_ref().map(Delivery::key);
        if let Some(key) = &key
            && !agent.queued_messages.insert(key.clone())
        {
            return Ok(());
        }
        let sent = agent.prompts.send(QueuedPrompt {
            prompt: Prompt {
                text,
                attachments: Vec::new(),
                source: PromptSource::Daemon,
                delivery,
                kind,
                queued: None,
            },
            work: Work::new(&agent.pending, &self.inner),
            review: None,
        });
        if sent.is_err()
            && let Some(key) = &key
        {
            agent.queued_messages.remove(key);
        }
        sent.map_err(|_| anyhow!("the ACP agent for session {session_id} is no longer listening"))
    }

    /// Take a delivery off this launch's queue: the driver is about to claim
    /// it, and a later hand-over may queue it again. A relaunch has a queue
    /// of its own, which this leaves alone.
    fn dequeue_message(&self, session_id: &str, launch_id: &str, key: &str) {
        if let Some(agent) = self
            .inner
            .running
            .lock()
            .expect("acp registry lock")
            .get_mut(session_id)
            .filter(|agent| agent.launch_id == launch_id)
        {
            agent.queued_messages.remove(key);
        }
    }

    /// Test support: whether a delivery of the daemon waits in the queue of
    /// this session's running agent.
    pub fn has_queued_delivery_for_test(&self, session_id: &str) -> bool {
        self.inner
            .running
            .lock()
            .expect("acp registry lock")
            .get(session_id)
            .is_some_and(|agent| !agent.queued_messages.is_empty())
    }

    /// Test support: leave this session's registry entry exactly as it is —
    /// `is_running` still answers true — but replace its prompt channel with
    /// one whose receiving half is already dropped, so the next
    /// [`Self::send_prompt`] fails the way it does in the real window
    /// between a driver's own receiver dropping (its connection to the
    /// agent ending) and `deregister` removing the entry a few awaits
    /// later. A caller of `send_prompt` has no way to tell the two apart,
    /// which is the point: this reproduces the failure without needing the
    /// real window's timing.
    pub fn close_prompt_channel_for_test(&self, session_id: &str) {
        let _ = self.close_prompt_channel_until_reopened_for_test(session_id);
    }

    /// Test support: [`Self::close_prompt_channel_for_test`], and a function
    /// that gives the same agent its working channel back. A test that wants
    /// the agent to hear again reopens it rather than launching another
    /// under the session: the launch takes the agent down first, and a pass
    /// landing in between finds the seat empty and fills it itself.
    pub fn close_prompt_channel_until_reopened_for_test(
        &self,
        session_id: &str,
    ) -> impl FnOnce() + '_ {
        let (closed, unread) = queue();
        drop(unread);
        let taken = self
            .inner
            .running
            .lock()
            .expect("acp registry lock")
            .get_mut(session_id)
            .map(|agent| {
                (
                    agent.launch_id.clone(),
                    std::mem::replace(&mut agent.prompts, closed),
                )
            });
        let session_id = session_id.to_string();
        move || {
            let Some((launch_id, prompts)) = taken else {
                return;
            };
            if let Some(agent) = self
                .inner
                .running
                .lock()
                .expect("acp registry lock")
                .get_mut(&session_id)
                .filter(|agent| agent.launch_id == launch_id)
            {
                agent.prompts = prompts;
            }
        }
    }

    /// Give the blocked call one login attempt. Its driver owns the retry.
    pub(crate) fn request_login(&self, session_id: &str, method_id: Option<String>) -> Result<()> {
        let running = self.inner.running.lock().expect("acp registry lock");
        let agent = running
            .get(session_id)
            .ok_or_else(|| anyhow!("no ACP agent is running for session {session_id}"))?;
        let mut login = agent.outbound.login.lock().expect("ACP login lock");
        let wait = login
            .as_mut()
            .ok_or_else(|| anyhow!("the agent is not waiting for login"))?;
        if let Some(id) = &method_id {
            let method = wait
                .methods
                .methods
                .iter()
                .find(|method| &method.id == id)
                .ok_or_else(|| anyhow!("the agent did not offer that login method"))?;
            if method.kind == LoginMethodKind::Terminal {
                bail!("run the login command on the session's host, then retry");
            }
        }
        wait.reply
            .take()
            .ok_or_else(|| anyhow!("a login attempt is in progress"))?
            .send(method_id)
            .map_err(|_| anyhow!("the agent is no longer waiting for login"))
    }

    /// The working directory of the session's running agent, and what it
    /// takes in a prompt: none until its launch has told.
    pub(crate) fn prompt_target(
        &self,
        session_id: &str,
    ) -> Result<(PathBuf, Option<ariadne_store::PromptCapabilities>)> {
        let running = self.inner.running.lock().expect("acp registry lock");
        let agent = running
            .get(session_id)
            .ok_or_else(|| anyhow!("no ACP agent is running for session {session_id}"))?;
        let capabilities = agent.outbound.prompt_capabilities.get().copied();
        Ok((agent.cwd.clone(), capabilities))
    }

    /// Hand the running agent console input. A pending permission consumes it
    /// as an option answer; otherwise it becomes a prompt. With
    /// [`InputDelivery::Now`], a turn that runs gets it at once (acp-runtime,
    /// "Input sent now during a turn"). Between turns it is a prompt like any
    /// other.
    ///
    /// Errs where there is nobody here to hear it: no agent runs for this
    /// session. A pending permission refuses input with `attachments`, which
    /// an answer cannot carry.
    pub(crate) async fn send_input(
        &self,
        session_id: &str,
        text: String,
        attachments: Vec<v1::ContentBlock>,
        delivery: InputDelivery,
    ) -> Result<()> {
        let (prompts, now, pending, turn, permission, launch_id, task_id) = {
            let running = self.inner.running.lock().expect("acp registry lock");
            let agent = running
                .get(session_id)
                .ok_or_else(|| anyhow!("no ACP agent is running for session {session_id}"))?;
            agent.outbound.refuse_during_login()?;
            (
                agent.prompts.clone(),
                agent.now.clone(),
                agent.pending.clone(),
                agent.turn.clone(),
                agent.permission.clone(),
                agent.launch_id.clone(),
                agent.task_id.clone(),
            )
        };
        let reply = {
            let mut waiting = permission.lock().expect("ACP permission lock");
            if waiting.is_some() && !attachments.is_empty() {
                bail!("the agent waits for a permission answer, which takes no attachments");
            }
            waiting.take()
        };
        if let Some(reply) = reply {
            return reply.send(text).map_err(|_| {
                anyhow!("the ACP agent for session {session_id} is no longer waiting")
            });
        }
        // Held until the message is in, so that the end of the turn finds it
        // (`prompt_once`) and it never reaches the turn after.
        let turn = turn.lock().await;
        let to_turn = delivery == InputDelivery::Now && turn.running;
        // Every message is listed until it goes out: an agent that still
        // starts holds one as surely as a running turn does.
        let message = ariadne_store::SessionQueuedMessage {
            id: new_id(),
            text: text.clone(),
            // The running turn takes it: no console lists it (acp-runtime,
            // "Input sent now is not listed").
            sent_now: to_turn,
        };
        let prompt = QueuedPrompt {
            prompt: Prompt {
                text,
                attachments,
                source: PromptSource::Console,
                delivery: None,
                kind: None,
                queued: Some(message.id.clone()),
            },
            work: Work::new(&pending, &self.inner),
            review: None,
        };
        let sent = match to_turn {
            true => now.send(prompt).is_ok(),
            false => prompts.send(prompt).is_ok(),
        };
        if !sent {
            bail!("the ACP agent for session {session_id} is no longer listening");
        }
        // Listed after the send, so that a caller that goes away in between
        // costs the entry and never the message. The turn lock keeps the
        // driver from taking the entry out before it is in.
        let sink = EventSink {
            effect: None,
            runtime: self.clone(),
            session_id: session_id.to_string(),
            launch_id,
            task_id,
            agent_session: Arc::new(OnceLock::new()),
            spend: Arc::default(),
            console: self.console_of(session_id),
        };
        sink.update_display(&json!(turn.agent_session), &["queued"], |state| {
            state.queued.push(message);
        })
        .await;
        Ok(())
    }

    /// What a change to the queue of a session's console messages needs.
    fn queue_of(&self, session_id: &str) -> Result<QueueAccess> {
        // Taken first: it locks the registry too.
        let console = self.console_of(session_id);
        let running = self.inner.running.lock().expect("acp registry lock");
        let agent = running
            .get(session_id)
            .ok_or_else(|| anyhow!("no ACP agent is running for session {session_id}"))?;
        Ok(QueueAccess {
            prompts: agent.prompts.clone(),
            now: agent.now.clone(),
            turn: agent.turn.clone(),
            outbound: agent.outbound.clone(),
            sink: EventSink {
                effect: None,
                runtime: self.clone(),
                session_id: session_id.to_string(),
                launch_id: agent.launch_id.clone(),
                task_id: agent.task_id.clone(),
                agent_session: Arc::new(OnceLock::new()),
                spend: Arc::default(),
                console,
            },
        })
    }

    /// The console messages that wait and that a user can still change.
    pub(crate) async fn queued_messages(&self, session_id: &str) -> Result<Vec<QueuedMessageDto>> {
        let state = self.inner.store.session_display_state(session_id).await?;
        Ok(state
            .queued
            .into_iter()
            .filter(|message| !message.sent_now)
            .map(|message| QueuedMessageDto {
                id: message.id,
                text: message.text,
            })
            .collect())
    }

    /// Take a queued console message back. The agent never gets it.
    pub(crate) async fn remove_queued(
        &self,
        session_id: &str,
        message_id: &str,
    ) -> Result<QueuedMessageDto> {
        let queue = self.queue_of(session_id)?;
        // The turn lock orders this change among the others of the queue.
        let turn = queue.turn.lock().await;
        let removed = queue.prompts.remove(message_id).ok_or_else(not_queued)?;
        let agent_session = json!(turn.agent_session);
        queue.sink.unqueue(&agent_session, message_id).await;
        Ok(QueuedMessageDto {
            id: message_id.into(),
            text: removed.prompt.text,
        })
    }

    /// Move a queued console message to `position` among the listed ones.
    pub(crate) async fn move_queued(
        &self,
        session_id: &str,
        message_id: &str,
        position: usize,
    ) -> Result<()> {
        let queue = self.queue_of(session_id)?;
        let turn = queue.turn.lock().await;
        // In one step, so that the driver cannot take a message of the old
        // order while the list is written.
        let order = queue
            .prompts
            .move_to(message_id, position)
            .ok_or_else(not_queued)?;
        queue
            .sink
            .update_display(&json!(turn.agent_session), &["queued"], |state| {
                // The listed entries take the order of the queue, in the
                // places they hold now.
                let rank = |id: &str| order.iter().position(|one| one == id);
                let slots: Vec<usize> = (0..state.queued.len())
                    .filter(|at| rank(&state.queued[*at].id).is_some())
                    .collect();
                let mut waiting: Vec<_> =
                    slots.iter().map(|at| state.queued[*at].clone()).collect();
                waiting.sort_by_key(|one| rank(&one.id));
                for (at, message) in slots.into_iter().zip(waiting) {
                    state.queued[at] = message;
                }
            })
            .await;
        Ok(())
    }

    /// Send a queued console message now: it leaves the queue and reaches the
    /// agent as input with [`InputDelivery::Now`] does (acp-runtime, "Send of a
    /// queued message"). Between turns it is the next prompt.
    pub(crate) async fn send_queued_now(&self, session_id: &str, message_id: &str) -> Result<()> {
        let queue = self.queue_of(session_id)?;
        queue.outbound.refuse_during_login()?;
        // As in `send_input`: the end of the turn finds the message.
        let turn = queue.turn.lock().await;
        let message = queue.prompts.remove(message_id).ok_or_else(not_queued)?;
        let running = turn.running;
        let sent = match running {
            true => queue.now.send(message).is_ok(),
            false => queue.prompts.send_first(message).is_ok(),
        };
        if !sent {
            bail!("the ACP agent for session {session_id} is no longer listening");
        }
        queue
            .sink
            .update_display(&json!(turn.agent_session), &["queued"], |state| {
                let Some(at) = state.queued.iter().position(|one| one.id == message_id) else {
                    return;
                };
                // A running turn takes it at once, so it is no longer listed.
                // The entry stays until it goes out, so that no loss is silent.
                if running {
                    state.queued[at].sent_now = true;
                } else {
                    let message = state.queued.remove(at);
                    state.queued.insert(0, message);
                }
            })
            .await;
        Ok(())
    }

    /// Whether the session's agent waits on a permission answer now, so
    /// console input goes to it rather than to a question.
    pub fn permission_pending(&self, session_id: &str) -> bool {
        let running = self.inner.running.lock().expect("acp registry lock");
        running.get(session_id).is_some_and(|agent| {
            agent
                .permission
                .lock()
                .expect("ACP permission lock")
                .is_some()
        })
    }

    /// The questions the session's agent waits on now, oldest first.
    pub async fn open_questions(
        &self,
        session_id: &str,
    ) -> Vec<ariadne_api::sessions::QuestionDto> {
        let questions = {
            let running = self.inner.running.lock().expect("acp registry lock");
            running.get(session_id).map(|agent| agent.questions.clone())
        };
        match questions {
            Some(questions) => questions.settled().await,
            None => Vec::new(),
        }
    }

    /// Every open question of every running agent.
    pub(crate) async fn all_open_questions(&self) -> Vec<ariadne_api::sessions::QuestionDto> {
        let questions: Vec<Questions> = {
            let running = self.inner.running.lock().expect("acp registry lock");
            running
                .values()
                .map(|agent| agent.questions.clone())
                .collect()
        };
        let mut open = Vec::new();
        for questions in questions {
            open.extend(questions.settled().await);
        }
        open
    }

    /// Whether the session's agent waits on a question of its own: a
    /// person's to answer, so no watchdog reads the silence as a stall.
    pub(crate) fn question_open(&self, session_id: &str) -> bool {
        let running = self.inner.running.lock().expect("acp registry lock");
        running
            .get(session_id)
            .is_some_and(|agent| !agent.questions.is_empty())
    }

    /// Give the agent the person's answer to one open question.
    pub(crate) fn answer_question(
        &self,
        session_id: &str,
        question_id: &str,
        result: Value,
    ) -> crate::acp_questions::Answered {
        let questions = {
            let running = self.inner.running.lock().expect("acp registry lock");
            match running.get(session_id) {
                Some(agent) => agent.questions.clone(),
                None => return crate::acp_questions::Answered::Unknown,
            }
        };
        questions.answer(question_id, result)
    }

    /// Cancel the turn in flight: ACP `session/cancel`, sent while the
    /// `session/prompt` it interrupts is still outstanding, whose response
    /// then ends the turn with `stopReason: cancelled`.
    ///
    /// Errs where there is nothing to cancel: no agent runs for this session,
    /// or the agent is between turns. The agent's stdin is held from the
    /// check to the send: a turn that ends meanwhile cannot have its
    /// successor's prompt written first, so the cancel never lands on the
    /// next turn. The turn lock itself is taken only for the check, so a
    /// child that stops reading its stdin stalls this call and not the
    /// driver.
    pub(crate) async fn cancel(&self, session_id: &str) -> Result<()> {
        self.cancel_turn(session_id, None).await
    }

    /// Cancel one child the session's agent announced: ACP `session/cancel`,
    /// sent with the child's own session id rather than the parent's
    /// (acp-runtime).
    ///
    /// Errs where there is nothing to cancel: no agent runs for this
    /// session, or `subagent_id` names a child that is unknown, has already
    /// ended, or never advertised the capability. The parent's own turn is
    /// untouched either way.
    pub(crate) async fn cancel_subagent(&self, session_id: &str, subagent_id: &str) -> Result<()> {
        let (outbound, subagents) = {
            let running = self.inner.running.lock().expect("acp registry lock");
            let agent = running
                .get(session_id)
                .ok_or_else(|| anyhow!("no ACP agent is running for session {session_id}"))?;
            (agent.outbound.clone(), agent.subagents.clone())
        };
        match subagents.cancel_eligibility(subagent_id) {
            CancelEligibility::Unknown => {
                bail!("{subagent_id} is not a subagent of session {session_id}")
            }
            CancelEligibility::Ended => bail!("subagent {subagent_id} has already ended"),
            CancelEligibility::NotAdvertised => {
                bail!("subagent {subagent_id} does not advertise cancel")
            }
            CancelEligibility::Ready => {}
        }
        outbound.cancel_session(subagent_id).await
    }

    /// Follow the turn reports of the session's agent, as long as it still
    /// runs under `launch_id`: the reports of that launch and no other, from
    /// this moment on, every one of them — the channel is unbounded, so a
    /// follower that reads late reads them all.
    ///
    /// Errs where there is nothing to follow: no agent runs for this
    /// session, or the one that does is a relaunch.
    pub fn turn_reports(
        &self,
        session_id: &str,
        launch_id: &str,
    ) -> Result<mpsc::UnboundedReceiver<TurnReport>> {
        let running = self.inner.running.lock().expect("acp registry lock");
        let agent = running
            .get(session_id)
            .ok_or_else(|| anyhow!("no ACP agent is running for session {session_id}"))?;
        if agent.launch_id != launch_id {
            bail!("the ACP agent for session {session_id} has been relaunched since");
        }
        let (follower, reports) = mpsc::unbounded_channel();
        agent
            .reports
            .lock()
            .expect("turn report followers lock")
            .push(follower);
        Ok(reports)
    }

    async fn cancel_turn(&self, session_id: &str, of_launch: Option<&str>) -> Result<()> {
        let (turn, outbound, questions) = {
            let running = self.inner.running.lock().expect("acp registry lock");
            let agent = running
                .get(session_id)
                .ok_or_else(|| anyhow!("no ACP agent is running for session {session_id}"))?;
            if of_launch.is_some_and(|launch| launch != agent.launch_id) {
                bail!("the ACP agent for session {session_id} has been relaunched since");
            }
            (
                agent.turn.clone(),
                agent.outbound.clone(),
                agent.questions.clone(),
            )
        };
        match outbound.cancel(&turn).await? {
            // ACP has the client answer what it still holds open `cancel`
            // once it cancels the turn.
            true => {
                questions.cancel_all();
                Ok(())
            }
            false => bail!("no turn is running for session {session_id}"),
        }
    }

    /// Follow the live console events, and read the running turn's text so
    /// far under the same lock the driver appends and publishes under: every
    /// chunk is then either in the text returned or on the subscription, and
    /// never in both.
    pub(crate) async fn subscribe_console(
        &self,
        session_id: &str,
    ) -> (broadcast::Receiver<AgentEventDto>, Vec<AgentEventDto>) {
        let Some((turn, task_id)) = self.turn_of(session_id) else {
            return (self.console_of(session_id).subscribe(), Vec::new());
        };
        let turn = turn.lock().await;
        let rx = self.console_of(session_id).subscribe();
        let mut events = turn.so_far(session_id, &task_id);
        if let Some(key) = self.gateway_key(session_id) {
            for event in &mut events {
                crate::ai_gateways::hide_in_event(&key, &mut event.payload);
                event.summary = summarize(&event.kind, &event.payload);
            }
        }
        (rx, events)
    }

    /// The session's live console channel, made on first use — by a launch
    /// or by a subscriber, whichever comes first, so a console opened before
    /// the agent is up still hears its first turn.
    ///
    /// Each channel holds its whole buffer from the start, so the ones
    /// nobody needs any more — no agent running, no console listening — are
    /// pruned here, on the way to making the next one.
    fn console_of(&self, session_id: &str) -> broadcast::Sender<AgentEventDto> {
        let running = self.inner.running.lock().expect("acp registry lock");
        let mut consoles = self.inner.consoles.lock().expect("acp console lock");
        consoles.retain(|session, console| {
            console.receiver_count() > 0 || running.contains_key(session)
        });
        consoles
            .entry(session_id.to_string())
            .or_insert_with(|| broadcast::Sender::new(CONSOLE_CAPACITY))
            .clone()
    }

    fn turn_of(&self, session_id: &str) -> Option<(Arc<tokio::sync::Mutex<Turn>>, Option<String>)> {
        self.inner
            .running
            .lock()
            .expect("acp registry lock")
            .get(session_id)
            .map(|agent| (agent.turn.clone(), agent.task_id.clone()))
    }

    /// Spawn the agent and drive it until it exits or is killed. A driver
    /// still holding this session is stopped first, and its child is gone
    /// before this one starts — whether this launch took it down or a kill
    /// before it did: one seat, one agent.
    ///
    /// The agent leads a process group of its own, which the kill takes
    /// whole (see [`Self::drive`]).
    pub async fn launch(&self, launch: AcpLaunch) -> Result<()> {
        self.launch_inner(launch, false).await
    }

    /// Whether the last launch of the session runs on an AI gateway.
    pub(crate) fn is_on_gateway(&self, session_id: &str) -> bool {
        self.gateways().contains_key(session_id)
    }

    /// The key of the AI gateway that the session runs on, where it has one.
    fn gateway_key(&self, session_id: &str) -> Option<String> {
        self.gateways().get(session_id).cloned().flatten()
    }

    fn gateways(&self) -> std::sync::MutexGuard<'_, HashMap<String, Option<String>>> {
        self.inner.gateways.lock().expect("session gateways lock")
    }

    async fn launch_inner(&self, launch: AcpLaunch, reconnect: bool) -> Result<()> {
        if !reconnect {
            self.take_down(&launch.session_id);
        }
        for reaped in self.ending_for(&launch.session_id) {
            let _ = reaped.await;
        }
        // The agent before is gone, so nothing reports under its key any more.
        match &launch.gateway {
            Some(on) => self
                .gateways()
                .insert(launch.session_id.clone(), on.api_key.clone()),
            None => self.gateways().remove(&launch.session_id),
        };
        let session = self.inner.store.get_session(&launch.session_id).await?;
        let place = if reconnect {
            let settings = self
                .inner
                .places
                .as_ref()
                .context("relay paths are not configured")?;
            existing_relay_pane(settings, &launch, session.place.as_deref())
                .await?
                .0
        } else {
            let place = match &self.inner.places {
                Some(settings) => settings.find(settings.forced.as_deref())?,
                None => crate::place::Place::None,
            };
            if let Some(settings) = &self.inner.places {
                cleanup_relay(settings, &launch.session_id, session.place.as_deref()).await?;
            }
            self.inner
                .store
                .set_session_place(&launch.session_id, place.name())
                .await?;
            place
        };
        let (child, stdin, stdout, relay) = if place != crate::place::Place::None {
            let settings = self
                .inner
                .places
                .as_ref()
                .expect("a multiplexer requires configured paths");
            let (stdin, stdout, relay) = self
                .start_relay(&launch, &session, settings, place, reconnect)
                .await?;
            (None, stdin, stdout, Some(relay))
        } else {
            let mut command = Command::new(&launch.program);
            command
                .args(&launch.args)
                .envs(launch.env.iter().cloned())
                .current_dir(&launch.cwd)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .process_group(0)
                .kill_on_drop(true);
            apply_agent_launch_environment(
                &mut command,
                &launch.agent_id,
                Some(&launch.config),
                launch.gateway.as_ref(),
            );
            let mut child = match command.spawn() {
                Ok(child) => child,
                Err(error) => {
                    crate::metrics::record_launch_failed_to_spawn();
                    return Err(anyhow::Error::new(error).context(format!(
                        "starting ACP agent {} in {}",
                        launch.program,
                        launch.cwd.display()
                    )));
                }
            };
            let stdin = child
                .stdin
                .take()
                .context("opening the ACP agent's stdin")?;
            let stdout = child
                .stdout
                .take()
                .context("opening the ACP agent's stdout")?;
            if let Some(stderr) = child.stderr.take() {
                let session = launch.session_id.clone();
                let key = launch.gateway.as_ref().and_then(|on| on.api_key.clone());
                tokio::spawn(async move {
                    let mut lines = BufReader::new(stderr).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        let line = without_key(key.as_deref(), line);
                        tracing::debug!(session = %session, "acp agent stderr: {line}");
                    }
                });
            }

            (
                Some(child),
                Box::new(stdin) as Box<dyn tokio::io::AsyncWrite + Send + Unpin>,
                Box::new(stdout) as Box<dyn tokio::io::AsyncRead + Send + Unpin>,
                None,
            )
        };
        crate::metrics::record_launch_spawned(&launch.launch_id);

        let (stop, stopped) = oneshot::channel();
        let (reaped, ended) = oneshot::channel();
        let (prompts, queued) = queue();
        let (now, sent_now) = mpsc::unbounded_channel();
        let (switches, pending_switches) = mpsc::unbounded_channel();
        let reports: Followers = Arc::default();
        let permission = Arc::new(Mutex::new(None));
        let questions = Questions::default();
        // A startup prompt is owed from here: the row reads `running` while
        // the agent still loads, before its `session/prompt` goes out.
        let turn = Arc::new(tokio::sync::Mutex::new(Turn {
            owed: launch.config.initial_prompt.is_some()
                || relay.as_ref().is_some_and(|relay| {
                    relay.active_turn.is_some()
                        || relay
                            .recovery
                            .as_ref()
                            .is_some_and(|history| history.pending_prompt().is_some())
                }),
            ..Turn::default()
        }));
        let session = self.inner.store.get_session(&launch.session_id).await?;
        let task_id = session.task_id;
        let outbound = Outbound::default();
        let subagents = Subagents::default();
        let pending = Arc::<AtomicUsize>::default();
        // Before the session takes input: a message this daemon queues is
        // not one the old daemon lost.
        let recovered = match relay.as_ref().and_then(|relay| relay.recovery.as_ref()) {
            Some(history) => self.recover_queue(&launch, task_id.clone(), history).await,
            None => Vec::new(),
        };
        // Restore any in-flight plan review from a reconnected relay turn
        // before `reconnect_relays` returns so reads, saves, approvals, and
        // event subscribers observe it right away (plan-documents, "Event of a
        // review that starts").
        let active_review = match relay
            .as_ref()
            .and_then(|relay| relay.active_turn.as_ref())
            .and_then(|turn| turn.plan_review.as_ref())
        {
            Some(persisted) => {
                if let Some((token, _)) = self.inner.plan_reviews.try_start(
                    persisted.goal_id.clone(),
                    persisted.revision,
                    launch.session_id.clone(),
                ) {
                    publish_plan_document(&self.inner, &persisted.goal_id).await;
                    Some(PlanReviewGuard {
                        inner: self.inner.clone(),
                        goal_id: persisted.goal_id.clone(),
                        revision: persisted.revision,
                        token,
                        announce: true,
                    })
                } else {
                    None
                }
            }
            None => None,
        };
        self.inner
            .running
            .lock()
            .expect("acp registry lock")
            .insert(
                launch.session_id.clone(),
                RunningAgent {
                    persistent: relay.is_some(),
                    driver: None,
                    launch_id: launch.launch_id.clone(),
                    stop,
                    prompts,
                    now,
                    pending: pending.clone(),
                    switches,
                    queued_messages: HashSet::new(),
                    permission: permission.clone(),
                    questions: questions.clone(),
                    turn: turn.clone(),
                    task_id: task_id.clone(),
                    cwd: launch.cwd.clone(),
                    outbound: outbound.clone(),
                    subagents: subagents.clone(),
                    reports: reports.clone(),
                    ended: ended.shared(),
                },
            );
        let runtime = self.clone();
        let session_id = launch.session_id.clone();
        let launch_id = launch.launch_id.clone();
        let driver = tokio::spawn(async move {
            runtime
                .drive(
                    launch,
                    child,
                    DriverIo {
                        stdin,
                        stdout,
                        relay,
                        outbound,
                        permission,
                        questions,
                        turn,
                        task_id,
                        subagents,
                        reports,
                        now: sent_now,
                        pending,
                        recovered,
                        active_review,
                    },
                    stopped,
                    queued,
                    pending_switches,
                )
                .await;
            drop(reaped);
        });
        if let Some(agent) = self
            .inner
            .running
            .lock()
            .expect("acp registry lock")
            .get_mut(&session_id)
            && agent.launch_id == launch_id
        {
            agent.driver = Some(driver.abort_handle());
        }
        Ok(())
    }

    async fn start_relay(
        &self,
        launch: &AcpLaunch,
        session: &ariadne_store::AgentSession,
        settings: &Places,
        place: crate::place::Place,
        reconnect: bool,
    ) -> Result<(
        Box<dyn tokio::io::AsyncWrite + Send + Unpin>,
        Box<dyn tokio::io::AsyncRead + Send + Unpin>,
        RelayProcess,
    )> {
        use std::os::unix::fs::PermissionsExt;
        let directory = settings.home.join("relays");
        std::fs::create_dir_all(&directory)?;
        std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o700))?;
        if !reconnect {
            save_relay_metadata(
                &directory.join(format!("{}.launch.json", launch.session_id)),
                launch,
            )?;
            save_relay_metadata(
                &directory.join(format!("{}.branch.json", launch.session_id)),
                &self.task_branch(&launch.session_id),
            )?;
        }
        let mut command = Command::new(&launch.program);
        command.envs(launch.env.iter().cloned());
        apply_agent_launch_environment(
            &mut command,
            &launch.agent_id,
            Some(&launch.config),
            launch.gateway.as_ref(),
        );
        let env = command
            .as_std()
            .get_envs()
            .filter_map(|(key, value)| {
                value.map(|value| {
                    (
                        key.to_string_lossy().into_owned(),
                        value.to_string_lossy().into_owned(),
                    )
                })
            })
            .collect::<Vec<_>>();
        let pane_path = directory.join(format!("{}.pane.json", launch.session_id));
        let pane = if reconnect {
            existing_relay_pane(settings, launch, session.place.as_deref())
                .await?
                .1
        } else {
            let pane = place
                .start_pane(&crate::place::PaneLaunch {
                    home: &settings.home,
                    cwd: &launch.cwd,
                    session_id: &launch.session_id,
                    launch_id: &launch.launch_id,
                    agent_id: &launch.agent_id,
                    task_id: session.task_id.as_deref().unwrap_or("none"),
                    daemon: &settings.daemon,
                    program: &launch.program,
                    args: &launch.args,
                    env: &env,
                    probe: settings.probe,
                })
                .await?;
            save_relay_metadata(&pane_path, &(place.clone(), pane.clone()))?;
            pane
        };
        let recovery = if reconnect {
            let history = crate::acp_recovery::RecoveryHistory::load(
                &self.inner.store,
                &launch.session_id,
                &launch.launch_id,
            )
            .await?;
            Some(history)
        } else {
            None
        };
        let turn_path = directory.join(format!("{}.turn.json", launch.session_id));
        let active_turn = if recovery.as_ref().is_some_and(|history| {
            history.pending_prompt().is_some()
                || (!history
                    .requests
                    .iter()
                    .any(|request| request.message["method"] == "session/prompt")
                    && turn_path.exists())
        }) {
            let turn: PersistedTurn = serde_json::from_slice(
                &std::fs::read(&turn_path).context("reading active relay turn")?,
            )?;
            if turn.version != 1 || turn.launch_id != launch.launch_id {
                bail!("unsupported or stale relay turn metadata");
            }
            Some(turn)
        } else {
            None
        };
        let linked = tokio::time::timeout(self.inner.timeouts.probe, async {
            loop {
                match crate::relay_link::RelayLink::connect(
                    self.inner.store.clone(),
                    &settings.home,
                    &launch.session_id,
                    &launch.launch_id,
                )
                .await
                {
                    Ok(link) => break Ok(link),
                    Err(error) => {
                        let transient =
                            error.downcast_ref::<std::io::Error>().is_some_and(|error| {
                                matches!(
                                    error.kind(),
                                    std::io::ErrorKind::NotFound
                                        | std::io::ErrorKind::ConnectionRefused
                                )
                            });
                        if !transient {
                            break Err(error);
                        }
                        if !place
                            .live_panes(&settings.home, settings.probe)
                            .await?
                            .iter()
                            .any(|live| live.id == pane.id)
                        {
                            break Err(error.context("relay pane exited before connecting"));
                        }
                        tokio::time::sleep(Duration::from_millis(10)).await;
                    }
                }
            }
        })
        .await;
        let link = match linked {
            Ok(Ok(link)) => link,
            result => {
                let _ = place.stop_pane(&settings.home, &pane, settings.probe).await;
                return match result {
                    Ok(Err(error)) => Err(error),
                    _ => Err(anyhow!("timed out connecting to relay pane")),
                };
            }
        };
        let (sdk, socket) = tokio::io::duplex(65536);
        let (stdout, stdin) = tokio::io::split(sdk);
        let effects = Arc::new(crate::acp_recovery::RelayEffects::new(
            self.inner.store.clone(),
            launch.session_id.clone(),
            launch.launch_id.clone(),
        ));
        let bridge = tokio::spawn(relay_bridge(
            link,
            socket,
            launch.session_id.clone(),
            effects.clone(),
            recovery.clone(),
            launch.gateway.as_ref().and_then(|on| on.api_key.clone()),
        ));
        Ok((
            Box::new(stdin),
            Box::new(stdout),
            RelayProcess {
                place,
                home: settings.home.clone(),
                pane,
                bridge,
                effects,
                recovery,
                active_turn,
            },
        ))
    }

    /// Take the agent down and wait until the driver has cancelled the turn and
    /// reaped the child: for a caller that starts another agent on the same
    /// work under another session id, which no launch of this one waits for.
    pub async fn kill_and_wait(&self, session_id: &str) {
        self.take_down(session_id);
        for reaped in self.ending_for(session_id) {
            let _ = reaped.await;
        }
    }

    /// Take the agent down and return a future that resolves once the driver has
    /// cancelled the turn, reported what it spent and its end, and reaped the
    /// child: for a caller that must not wait in line, but has work to do
    /// once the agent's last words are in.
    ///
    /// The [`LaunchGate`] holds the session's next launch back until it is
    /// dropped, the way an agent still ending holds it back: the caller's
    /// work after the reap reads the session as this agent left it, and no
    /// agent launched after it can add to that.
    pub(crate) fn kill_gated(
        &self,
        session_id: &str,
    ) -> (impl Future<Output = ()> + use<>, LaunchGate) {
        self.take_down(session_id);
        let reaped = self.ending_for(session_id);
        let (open, opened) = oneshot::channel();
        let key = format!("gate:{}", ariadne_core::id::new_id());
        self.inner
            .ending
            .lock()
            .expect("acp ending lock")
            .entry(session_id.to_string())
            .or_default()
            .push((key.clone(), opened.shared()));
        let gate = LaunchGate {
            inner: self.inner.clone(),
            session_id: session_id.to_string(),
            key,
            open: Some(open),
        };
        let reaped = async move {
            for reaped in reaped {
                let _ = reaped.await;
            }
        };
        (reaped, gate)
    }

    /// [`Self::kill`]: the agent moves from the running to the ending.
    fn take_down(&self, session_id: &str) {
        let Some(agent) = self
            .inner
            .running
            .lock()
            .expect("acp registry lock")
            .remove(session_id)
        else {
            return;
        };
        tracing::info!(session = %session_id, "killing the ACP agent");
        let _ = agent.stop.send(());
        self.inner
            .ending
            .lock()
            .expect("acp ending lock")
            .entry(session_id.to_string())
            .or_default()
            .push((agent.launch_id, agent.ended));
        self.agent_stopped();
    }

    /// What resolves once every agent taken down for this session is reaped.
    fn ending_for(&self, session_id: &str) -> Vec<Reaped> {
        self.inner
            .ending
            .lock()
            .expect("acp ending lock")
            .get(session_id)
            .into_iter()
            .flatten()
            .map(|(_, reaped)| reaped.clone())
            .collect()
    }

    /// Read what a reconnect takes over from the old daemon's queue
    /// (acp-runtime, "Queued messages after a reconnect"). The messages of the
    /// turn are asked again, each with its entry. Every other entry went with
    /// the old daemon, and is reported.
    async fn recover_queue(
        &self,
        launch: &AcpLaunch,
        task_id: Option<String>,
        history: &crate::acp_recovery::RecoveryHistory,
    ) -> Vec<(String, Vec<v1::ContentBlock>, Option<String>)> {
        let sink = EventSink {
            effect: None,
            runtime: self.clone(),
            session_id: launch.session_id.clone(),
            launch_id: launch.launch_id.clone(),
            task_id,
            agent_session: Arc::new(OnceLock::new()),
            spend: Arc::default(),
            console: self.console_of(&launch.session_id),
        };
        let mut listed = self
            .inner
            .store
            .session_display_state(&launch.session_id)
            .await
            .map(|state| state.queued)
            .unwrap_or_default();
        let recovered: Vec<_> = history
            .steered()
            .iter()
            .map(|request| {
                let (text, attachments) = steered_message(request);
                // A message the turn took left the list then: an entry of
                // its text is another one. An entry with no mark is the
                // message's own only where no marked one has its text: the
                // old daemon can end between the send and the mark.
                let entry = |sent_now: bool| {
                    listed
                        .iter()
                        .position(|one| one.sent_now == sent_now && one.text == text)
                };
                let at = entry(true)
                    .or_else(|| entry(false))
                    .filter(|_| !was_taken(request));
                let id = at.map(|at| listed.remove(at).id);
                (text, attachments, id)
            })
            .collect();
        let kept: Vec<&str> = recovered
            .iter()
            .filter_map(|(_, _, id)| id.as_deref())
            .collect();
        let agent_session = sink.agent_session_id(&launch.config);
        if !kept.is_empty() {
            sink.update_display(&agent_session, &["queued"], |state| {
                for message in &mut state.queued {
                    message.sent_now |= kept.contains(&message.id.as_str());
                }
            })
            .await;
        }
        sink.report_unsent(&agent_session, &kept).await;
        recovered
    }

    /// Drop a driver's own entry, and only its own: by the time a replaced
    /// driver gets here, the seat's entry is its successor's, and removing
    /// that one would kill the very agent the relaunch just started.
    ///
    /// Answers whether the entry was still this driver's: an agent that
    /// ended by itself, rather than one a kill or a relaunch took down first.
    fn deregister(&self, session_id: &str, launch_id: &str) -> bool {
        let mut running = self.inner.running.lock().expect("acp registry lock");
        let own = running
            .get(session_id)
            .is_some_and(|agent| agent.launch_id == launch_id);
        if own {
            running.remove(session_id);
        }
        // The driver has reaped its child by now: a launch that comes later
        // has nothing of this one's to wait on.
        {
            let mut ending = self.inner.ending.lock().expect("acp ending lock");
            if let Some(launches) = ending.get_mut(session_id) {
                launches.retain(|(ending_launch, _)| ending_launch != launch_id);
                if launches.is_empty() {
                    ending.remove(session_id);
                }
            }
        }
        // The console channel goes with the last agent, once nobody listens;
        // a console still open keeps it for the agent that comes next.
        let mut consoles = self.inner.consoles.lock().expect("acp console lock");
        if consoles
            .get(session_id)
            .is_some_and(|console| console.receiver_count() == 0)
        {
            consoles.remove(session_id);
        }
        own
    }

    /// One agent's whole life: the protocol until it ends, is killed, or
    /// fails; on a kill, the running turn's cancel; then the kill and the
    /// reap; then the session's last words.
    async fn drive(
        self,
        launch: AcpLaunch,
        mut child: Option<Child>,
        io: DriverIo,
        stopped: oneshot::Receiver<()>,
        prompts: QueueReceiver<QueuedPrompt>,
        switches: mpsc::UnboundedReceiver<Change>,
    ) {
        let active_turn = io
            .relay
            .as_ref()
            .and_then(|relay| relay.active_turn.clone());
        let recovery = io.relay.as_ref().and_then(|relay| relay.recovery.clone());
        let effects = io.relay.as_ref().map(|relay| relay.effects.clone());
        let sink = EventSink {
            effect: None,
            runtime: self.clone(),
            session_id: launch.session_id.clone(),
            launch_id: launch.launch_id.clone(),
            task_id: io.task_id,
            agent_session: Arc::new(OnceLock::new()),
            spend: Arc::default(),
            console: self.console_of(&launch.session_id),
        };
        let outbound = io.outbound.clone();
        let (turn, permission) = (io.turn.clone(), io.permission.clone());
        let questions = io.questions.clone();
        let closing = Arc::new(AtomicBool::new(false));
        let turn_ended = Arc::new(Notify::new());
        let in_flight = MessageInFlight::default();
        let transport = witnessed_pipes(io.stdin, io.stdout, in_flight.writes.clone());
        // What the connection's handlers need. They run on its dispatch
        // loop, one message at a time, which is the order the transport's own
        // loop gave them.
        let incoming = RuntimeIncoming {
            sink: sink.clone(),
            turn: turn.clone(),
            repository_id: launch.repository_id.clone(),
            permission_mode: launch.permission_mode,
            workspace: launch.cwd.display().to_string(),
            key_facts: Facts {
                repository: launch.repository_path.clone(),
                worktree: launch.cwd.display().to_string(),
                branch: None,
                home: std::env::var("HOME").unwrap_or_default(),
            },
            branch: self.branch_of(&launch.session_id),
            pending_permission: permission.clone(),
            questions: io.questions.clone(),
            reports: io.reports.clone(),
            subagents: io.subagents.clone(),
            orchestrated_goal: launch.orchestrated_goal.clone(),
            ariadne_server: launch
                .config
                .mcp_servers
                .first()
                .map(|server| server.name.clone()),
        };
        if let Some(history) = &recovery {
            incoming.restore_prior_turn_state(history).await;
        }
        // The protocol's own outcome, set inside the connection: the
        // connection future answers for the link, not for the conversation.
        let mut protocol_outcome = None;
        let mut protocol = Box::pin(
            Client
                .v1()
                .name("ariadne")
                .on_receive_notification(
                    async |update: RawSessionUpdate, _cx| {
                        let mut incoming = incoming.clone();
                        incoming.sink.effect = effects
                            .as_ref()
                            .and_then(|effects| effects.take("session/update", &update.0));
                        let effect = incoming.sink.effect.clone();
                        incoming.handle_update(&update.0).await?;
                        if let (Some(effects), Some(effect)) = (&effects, effect) {
                            effects.processed(effect.seq).await?;
                        }
                        Ok(())
                    },
                    agent_client_protocol::on_receive_notification!(),
                )
                .on_receive_request(
                    async |request: RawPermissionRequest, responder, _cx| {
                        let mut incoming = incoming.clone();
                        incoming.sink.effect = effects.as_ref().and_then(|effects| {
                            effects.take("session/request_permission", &request.0)
                        });
                        let key = serde_json::to_value(responder.id())
                            .expect("request IDs serialize")
                            .to_string();
                        let cached = recovery
                            .as_ref()
                            .and_then(|history| history.answered_permissions.get(&key));
                        let answer = if let Some(answer) = cached {
                            incoming.end_text().await;
                            answer.clone()
                        } else {
                            incoming.handle_permission(&request.0).await?
                        };
                        responder.respond(answer)
                    },
                    agent_client_protocol::on_receive_request!(),
                )
                .on_receive_request(
                    async |request: RawElicitationRequest, responder, cx| {
                        let mut incoming = incoming.clone();
                        incoming.sink.effect = effects
                            .as_ref()
                            .and_then(|effects| effects.take("elicitation/create", &request.0));
                        let key = serde_json::to_value(responder.id())
                            .expect("request IDs serialize")
                            .to_string();
                        // An answer the relay already carried to the agent
                        // is sent again, never asked again.
                        if let Some(answer) = recovery
                            .as_ref()
                            .and_then(|history| history.answered_permissions.get(&key))
                        {
                            return responder.respond(answer.clone());
                        }
                        let cancellation = responder.cancellation();
                        let asked = incoming.open_question(&request.0, &key).await;
                        // The question waits off the dispatch loop: the
                        // agent's updates, its other questions and its
                        // cancel of this one still arrive meanwhile.
                        cx.spawn(async move {
                            let result = incoming.close_question(asked, cancellation).await;
                            responder.respond(result)
                        })
                    },
                    agent_client_protocol::on_receive_request!(),
                )
                .connect_with(transport, async |cx| {
                    // Everything that sends from outside the driver waits on
                    // this: a cancel before it simply finds nothing running.
                    let _ = outbound.connection.set(cx.clone());
                    let mut rpc = Rpc::new(
                        cx,
                        outbound.clone(),
                        sink.clone(),
                        turn.clone(),
                        io.reports.clone(),
                        closing.clone(),
                        turn_ended.clone(),
                    );
                    rpc.questions = questions.clone();
                    rpc.now = io.now;
                    rpc.pending = io.pending;
                    rpc.recovered = io.recovered;
                    rpc.effects = effects.clone();
                    rpc.reconnected = recovery.is_some();
                    rpc.default_mode = launch.default_mode;
                    rpc.on_gateway = launch.gateway.is_some();
                    rpc.permission_mode = launch.permission_mode;
                    rpc.active_turn = active_turn.clone();
                    rpc.active_review = io.active_review;
                    rpc.in_flight = in_flight.clone();
                    rpc.seat_brief = seat_brief_of(&launch.config.system_prompt);
                    rpc.brief = rpc.seat_brief.clone();
                    let mut config = launch.config.clone();
                    if let Some(history) = &recovery {
                        let pending = history.pending_prompt();
                        let had_prompt = history
                            .requests
                            .iter()
                            .any(|request| request.message["method"] == "session/prompt");
                        if had_prompt {
                            rpc.brief = None;
                        }
                        if let Some(pending) = pending {
                            config.initial_prompt = pending
                                .message
                                .pointer("/params/prompt/0/text")
                                .and_then(Value::as_str)
                                .map(str::to_string);
                        } else if had_prompt {
                            config.initial_prompt = None;
                        }
                        if let Some(active) = &active_turn {
                            config.initial_prompt = Some(active.full.clone());
                        }
                        rpc.after_cancel = history
                            .requests
                            .iter()
                            .rev()
                            .find(|request| request.message["method"] == "session/prompt")
                            .and_then(|request| request.response.as_ref())
                            .is_some_and(|response| {
                                response["result"]["stopReason"] == "cancelled"
                            });
                        let mut total = TokenUsage::default();
                        for request in &history.requests {
                            if request.message["method"] == "session/prompt"
                                && let Some(response) = &request.response
                                && let Some(usage) = usage_for_prompt_response(&response["result"])
                            {
                                total += usage;
                                rpc.launch_totals.push(total);
                                // The turn that is still to be processed adds
                                // its own usage then.
                                if pending
                                    .is_none_or(|pending| request.input_seq != pending.input_seq)
                                {
                                    rpc.launch_usage += usage;
                                }
                            }
                        }
                    }
                    turn.lock().await.owed = config.initial_prompt.is_some();
                    protocol_outcome =
                        Some(run_protocol(&mut rpc, &launch, &config, prompts, switches).await);
                    Ok(())
                }),
        );
        let mut ended = tokio::select! {
            result = &mut protocol => Some(result),
            _ = stopped => None,
        };
        if ended.is_none() {
            let ending = TurnEnding {
                turn: &turn,
                permission: &permission,
                outbound: &outbound,
                closing: &closing,
                turn_ended: &turn_ended,
                grace: self.inner.timeouts.cancel_grace,
            };
            ended = ending.settle(protocol.as_mut()).await;
        }
        // Whatever the protocol was in the middle of goes now, and every lock
        // it held with it — the store's event order among them, which the
        // session's last words below take again.
        drop(protocol);
        let login = outbound.login.lock().expect("ACP login lock").take();
        if login.is_some() {
            sink.update_display(
                &sink.agent_session_id(&launch.config),
                &["login"],
                |state| {
                    state.login = None;
                },
            )
            .await;
        }
        // A claimed delivery whose prompt never reached the agent's stdin —
        // the write failed, or a kill came first — waits for the next live
        // agent again (pull-requests).
        if let Some(delivery) = in_flight.unwritten() {
            let released = match &delivery {
                Delivery::Step(id) => self.inner.store.release_step_briefing(id, None).await,
                Delivery::StepTitle(id) => {
                    self.inner
                        .store
                        .release_step_briefing(id, Some(&launch.session_id))
                        .await
                }
                Delivery::GoalTitle(id) => {
                    self.inner
                        .store
                        .release_goal_title_briefing(id, &launch.session_id)
                        .await
                }
                // No row was claimed, so a post that never went out is lost
                // with its launch, and the sender may post again.
                Delivery::Post(_) => Ok(()),
                Delivery::PullRequestNews(news) => {
                    self.inner
                        .store
                        .release_pull_request_news_for_seat(
                            &news.pull_request_id,
                            &news.comment_ids,
                            &news.before,
                            news.reviewer,
                        )
                        .await
                }
                // Nothing was claimed ahead of the write (`claim_message`),
                // so there is nothing to release: the next pass over the
                // goal queues it again on its own.
                Delivery::RetryNotice(id) => self.inner.store.release_retry_notice(id).await,
                Delivery::PlanNotice(goal) => self.inner.store.release_plan_notice(goal).await,
                Delivery::GoalAttention { .. } => Ok(()),
            };
            if let Err(error) = released {
                tracing::warn!(session = %launch.session_id, delivery = %delivery.key(), error = %format!("{error:#}"), "releasing the delivery failed");
            }
        }
        // The conversation's outcome where it reached one; otherwise the
        // link's, so a connection that failed before the protocol could say
        // anything is still reported.
        let outcome = match (protocol_outcome, ended) {
            (Some(outcome), _) => Some(outcome),
            (None, Some(Err(error))) => Some(Err(anyhow!("ACP connection failed: {error}"))),
            (None, _) => None,
        };
        // Reap on exit, kill on a kill: the signal is a no-op on a child
        // already gone, and the wait is what collects it either way. The
        // signal goes to the agent's whole process group: an adapter that
        // runs the agent in a process of its own — codex-acp's `codex
        // app-server` — otherwise leaves that process up past the reap, still
        // the writer of the conversation a relaunch is about to resume. The
        // child is not reaped yet, so its pid still names its group.
        if let Some(child) = child.as_mut() {
            if let Some(group) = child.id().and_then(|pid| Pid::from_raw(pid.cast_signed())) {
                let _ = kill_process_group(group, Signal::KILL);
            }
            let _ = child.start_kill();
            let _ = child.wait().await;
        }
        if let Some(relay) = io.relay {
            relay.bridge.abort();
            if let Err(error) = relay
                .place
                .stop_pane(&relay.home, &relay.pane, self.inner.timeouts.probe)
                .await
            {
                tracing::warn!(session = %launch.session_id, %error, "stopping relay pane failed");
            }
        }
        // No `stop` read what a failed turn wrote since the last poll, and the
        // last lines of an Antigravity transcript, or all of it, can be on disk
        // only now.
        sink.record_spend(None).await;
        // A call still open when the agent ends ends with it.
        abandon_open_calls(&turn, &sink, "session_ended").await;
        // The queue went with the protocol.
        sink.report_unsent(&sink.agent_session_id(&launch.config), &[])
            .await;
        if let Some(Err(error)) = &outcome {
            tracing::warn!(session = %launch.session_id, error = %sink.without_key(format!("{error:#}")), "ACP agent failed");
            let protocol = error
                .chain()
                .find_map(|cause| cause.downcast_ref::<agent_client_protocol::Error>());
            let mut reported = match protocol {
                Some(error) => json!({
                    "code": i32::from(error.code),
                    "message": error.message,
                    "data": error.data,
                }),
                None => json!({"data": {"message": format!("{error:#}")}}),
            };
            sink.hide_key(&mut reported);
            if let Some(protocol) = protocol
                && let Some(data) = protocol.data.as_ref()
                && reported
                    .pointer("/data/message")
                    .and_then(Value::as_str)
                    .is_none_or(|message| message.trim().is_empty())
            {
                let detail = acp_error_detail(data);
                let detail = detail.split_whitespace().collect::<Vec<_>>().join(" ");
                let line = if detail.is_empty() || detail == protocol.message.trim() {
                    protocol.message.clone()
                } else {
                    format!("{}: {detail}", protocol.message)
                };
                if let Some(fields) = reported["data"].as_object_mut() {
                    fields.insert("message".into(), json!(line));
                } else {
                    reported["data"] = json!({"message": line, "details": data});
                }
            }
            let message = protocol
                .map(|error| error.message.clone())
                .unwrap_or_else(|| format!("{error:#}"));
            if let Some(reason) = exhausted_reason(
                &message,
                protocol.and_then(|error| error.data.as_ref()),
                &self
                    .inner
                    .portable_config
                    .as_ref()
                    .map(|cfg| cfg.live_settings().exhausted_patterns)
                    .unwrap_or_else(|| self.inner.exhausted_patterns.clone()),
            ) {
                reported["exhausted"] = json!(true);
                reported["exhausted_reason"] = json!(reason);
            }
            let error_event_id = sink
                .emit(
                    "session.error",
                    json!({
                        "session_id": sink.agent_session_id(&launch.config),
                        "error": reported,
                    }),
                )
                .await;
            // The advisory diagnosis is considered only once the session's
            // own error is recorded and published (advisory-failure-diagnosis):
            // it never holds this up, and runs as its own bounded task from
            // here on.
            if let Some(failure_diagnosis) = &self.inner.failure_diagnosis {
                // The model that reads the error can be on another gateway.
                let message = sink.without_key(message);
                let mut data = protocol.and_then(|error| error.data.clone());
                if let Some(data) = &mut data {
                    sink.hide_key(data);
                }
                failure_diagnosis
                    .consider(
                        launch.session_id.clone(),
                        launch.launch_id.clone(),
                        error_event_id,
                        message,
                        data,
                    )
                    .await;
            }
        }
        self.report_setup(&launch.session_id, Setup::Ended);
        turn.lock().await.available_commands = None;
        // A question still open has nobody left to answer it.
        for question in questions.drain() {
            sink.emit(
                QUESTION_RESOLVED_EVENT,
                json!({
                    "session_id": sink.agent_session_id(&launch.config),
                    "question_id": question.id,
                    "action": "cancel",
                    "closed_by": "session",
                }),
            )
            .await;
        }
        sink.emit(
            "session_end",
            json!({"session_id": sink.agent_session_id(&launch.config)}),
        )
        .await;
        // Every wake the session's last words sent can be answered by a pass
        // that still finds this agent registered, and leaves the seat alone
        // as filled. Only from here does the runtime say nobody runs for it,
        // so the scheduler is told once more, past any window. An agent a
        // kill or a relaunch took down is the daemon's own doing, and owes
        // no pass.
        if self.deregister(&launch.session_id, &launch.launch_id)
            && let Some(tx) = self.inner.scheduler.get()
        {
            let _ = tx.send(SchedEvent::SessionEnded {
                session_id: launch.session_id.clone(),
                launch_id: launch.launch_id.clone(),
            });
            let _ = tx.send(SchedEvent::AgentStopped);
        }
    }
}

fn acp_error_detail(data: &Value) -> String {
    const KEYS: [&str; 6] = [
        "details",
        "detail",
        "error",
        "reason",
        "description",
        "stderr",
    ];
    if let Some(detail) = data.as_str() {
        return detail.to_string();
    }
    if let Some(fields) = data.as_object() {
        for key in KEYS {
            let Some(value) = fields.get(key) else {
                continue;
            };
            if let Some(detail) = value.as_str().filter(|detail| !detail.trim().is_empty()) {
                return detail.to_string();
            }
            if let Some(nested) = value.as_object() {
                for nested_key in ["message"].into_iter().chain(KEYS) {
                    if let Some(detail) = nested
                        .get(nested_key)
                        .and_then(Value::as_str)
                        .filter(|detail| !detail.trim().is_empty())
                    {
                        return detail.to_string();
                    }
                }
            }
        }
    }
    let json = data.to_string();
    let mut chars = json.chars();
    let mut detail: String = chars.by_ref().take(200).collect();
    if chars.next().is_some() {
        detail.push('…');
    }
    detail
}

fn exhausted_reason(message: &str, data: Option<&Value>, patterns: &[String]) -> Option<String> {
    if let Some(reason) = data
        .and_then(|data| data.get("codexErrorInfo"))
        .and_then(Value::as_str)
        .filter(|reason| *reason == "usageLimitExceeded")
    {
        return Some(reason.to_string());
    }
    if data
        .and_then(|data| data.pointer("/_meta/jetbrains/air/sessionFailure/category"))
        .and_then(Value::as_str)
        == Some("limit")
    {
        return Some("limit".to_string());
    }
    if let Some(reason) = data
        .and_then(|data| data.get("errorKind"))
        .and_then(Value::as_str)
        .filter(|reason| *reason == "rate_limit")
    {
        return Some(reason.to_string());
    }
    // An adapter may say "Internal error" and keep the provider's own words
    // in its data — claude-acp's 429 on `session/set_config_option` does.
    let text = match data {
        Some(data) => format!("{message}\n{}", acp_error_detail(data)),
        None => message.to_string(),
    }
    .to_lowercase();
    patterns
        .iter()
        .find(|pattern| text.contains(&pattern.to_lowercase()))
        .cloned()
}

/// What a killed driver needs to let its running turn end the ACP way.
struct TurnEnding<'a> {
    turn: &'a tokio::sync::Mutex<Turn>,
    permission: &'a Mutex<Option<oneshot::Sender<String>>>,
    outbound: &'a Outbound,
    closing: &'a AtomicBool,
    turn_ended: &'a Notify,
    grace: Duration,
}

impl TurnEnding<'_> {
    /// Cancel the running turn and serve the agent until its response is in
    /// — the `stop` that carries what the turn spent — or the protocol ends,
    /// or `grace` ([`Timeouts::cancel_grace`]) runs out. The protocol's outcome where it
    /// ended here, `None` otherwise.
    ///
    /// No queued prompt starts meanwhile, and a turn waiting on a permission
    /// answer is not asked: nobody is left to answer it, and ACP has the
    /// client answer that request before the turn can end.
    async fn settle<T>(&self, mut protocol: Pin<&mut impl Future<Output = T>>) -> Option<T> {
        self.closing.store(true, Ordering::SeqCst);
        if self
            .permission
            .lock()
            .expect("ACP permission lock")
            .is_some()
        {
            return None;
        }
        let ended = self.turn_ended.notified();
        tokio::pin!(ended);
        ended.as_mut().enable();
        let cancelled = async { self.outbound.cancel(self.turn).await.unwrap_or(false) };
        let answered = async {
            if cancelled.await {
                ended.await;
            }
        };
        tokio::select! {
            result = &mut protocol => Some(result),
            _ = answered => None,
            _ = tokio::time::sleep(self.grace) => None,
        }
    }
}

/// One `session/update`, as the JSON the agent sent.
///
/// Not the SDK's typed `SessionUpdate`: that is a closed enum, so a kind it
/// does not know fails to parse, where the daemon has always read the kinds
/// it handles and let the rest by. What it stores is this JSON too — a tool
/// call reaches the console as the agent wrote it, extensions and all.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, JsonRpcNotification)]
#[notification(method = "session/update")]
struct RawSessionUpdate(Value);

/// One `session/request_permission`, as the JSON the agent sent, answered
/// with the JSON the daemon replies.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, JsonRpcRequest)]
#[request(method = "session/request_permission", response = Value)]
struct RawPermissionRequest(Value);

/// One `elicitation/create`, as the JSON the agent sent, answered with the
/// ACP result the person gave.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, JsonRpcRequest)]
#[request(method = "elicitation/create", response = Value)]
struct RawElicitationRequest(Value);

/// A question the driver holds open, or the result it already has.
enum AskedQuestion {
    Open {
        id: String,
        agent_session: Value,
        reply: oneshot::Receiver<Value>,
    },
    Settled(Value),
}

/// Where the driver reports what its agent does: the one ingestion path
/// every event takes into the store, and the live path the chunks take to
/// the trajectory alone.
#[derive(Clone)]
struct EventSink {
    effect: Option<crate::acp_recovery::Effect>,
    runtime: AcpRuntime,
    session_id: String,
    launch_id: String,
    task_id: Option<String>,
    /// The agent's own session id, once setup has learned it: what every
    /// payload names as `session_id`, and what the ingestion records on the
    /// row.
    agent_session: Arc<OnceLock<String>>,
    /// What this launch's usage and cost are read from.
    spend: Arc<LaunchSpend>,
    /// The session's live console channel.
    console: broadcast::Sender<AgentEventDto>,
}

/// Where one launch's usage and cost come from
/// (http-api-event-stream-and-usage, "Usage from the transcript").
#[derive(Default)]
struct LaunchSpend {
    /// The session's transcript, read for what this launch spent: from
    /// session setup on, until a turn ends with none found.
    transcript: Mutex<Option<Arc<Mutex<LaunchTranscript>>>>,
    /// The last cost the agent reported since the turn started: the turn's
    /// `stop` carries it, so the tokens it adds are not priced again.
    reported: Mutex<Option<ReportedCost>>,
    /// The total cost of the conversation when the launch began, where its
    /// transcript says so: part of every cost the agent reports.
    carried_usd: Mutex<Option<f64>>,
}

impl LaunchSpend {
    async fn read(&self, transcript: LaunchTranscript) {
        let read = tokio::task::spawn_blocking(move || (transcript.carried_usd(), transcript));
        if let Ok((carried, transcript)) = read.await {
            *self.carried_usd.lock().expect("carried cost") = carried;
            *self.transcript.lock().expect("launch transcript") =
                Some(Arc::new(Mutex::new(transcript)));
        }
    }

    /// What the launch has spent by its transcript, by model, read off the
    /// runtime's threads; `None` where it has no transcript, or none is found.
    async fn usage(&self) -> Option<BTreeMap<String, TokenUsage>> {
        let transcript = self.transcript.lock().expect("launch transcript").clone()?;
        tokio::task::spawn_blocking(move || transcript.lock().expect("transcript lock").usage())
            .await
            .ok()
            .flatten()
    }

    /// Tell the transcript that a prompt goes out
    /// ([`LaunchTranscript::begin_turn`]).
    async fn begin_turn(&self, prompts: u64) {
        let Some(transcript) = self.transcript.lock().expect("launch transcript").clone() else {
            return;
        };
        let _ = tokio::task::spawn_blocking(move || {
            let mut transcript = transcript.lock().expect("transcript lock");
            transcript.begin_turn(prompts);
        })
        .await;
    }

    /// Tell the transcript that a turn ended ([`LaunchTranscript::end_turn`]).
    async fn end_turn(&self, turn: TokenUsage, responses: TokenUsage) {
        let Some(transcript) = self.transcript.lock().expect("launch transcript").clone() else {
            return;
        };
        let _ = tokio::task::spawn_blocking(move || {
            let mut transcript = transcript.lock().expect("transcript lock");
            transcript.end_turn(turn, responses);
        })
        .await;
    }

    /// Ask the launch's transcript a question it answers from what it has
    /// read. A read under way answers no: its own write follows.
    fn transcript_says(&self, question: fn(&LaunchTranscript) -> bool) -> bool {
        let transcript = self.transcript.lock().expect("launch transcript").clone();
        transcript.is_some_and(|transcript| {
            transcript
                .try_lock()
                .is_ok_and(|transcript| question(&transcript))
        })
    }
}

/// A live-only event as the trajectory reads it: an id and a timestamp
/// of its own, and the same summary a stored event gets, so a client reads
/// both the same way.
fn live_event(
    session_id: &str,
    task_id: Option<String>,
    kind: &str,
    payload: Value,
) -> AgentEventDto {
    AgentEventDto {
        id: new_id(),
        session_id: Some(session_id.to_string()),
        task_id,
        kind: kind.to_string(),
        summary: summarize(kind, &payload),
        payload,
        created_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
    }
}

/// `text` with the key of the session's gateway replaced.
fn without_key(key: Option<&str>, text: String) -> String {
    match key {
        Some(key) => crate::ai_gateways::hide(key, &text),
        None => text,
    }
}

impl EventSink {
    /// Replace the key of the session's gateway in what the agent reported:
    /// the agent has it in its environment, and can print it (ai-gateways).
    fn without_key(&self, text: String) -> String {
        without_key(self.runtime.gateway_key(&self.session_id).as_deref(), text)
    }

    fn hide_key(&self, payload: &mut Value) {
        if let Some(key) = self.runtime.gateway_key(&self.session_id) {
            crate::ai_gateways::hide_in_event(&key, payload);
        }
    }

    /// Publish a live-only event to the trajectory. Nothing is stored,
    /// nothing wakes the scheduler, and nobody listening costs nothing.
    async fn emit_live(&self, kind: &str, mut payload: Value) {
        // The client sends the values of a display state back, so they stay.
        if kind != "display_state_update" {
            self.hide_key(&mut payload);
        }
        // The id is taken and the event sent under the store's event lock,
        // the one a stored event holds from its id to its publication: a live
        // event cannot pass a stored event with a lower id, nor the other way
        // round, whichever driver of a relaunched session emits it.
        let _order = self.runtime.inner.store.event_order().lock().await;
        let _ = self.console.send(live_event(
            &self.session_id,
            self.task_id.clone(),
            kind,
            payload,
        ));
    }

    /// Event reporting is fail-safe: an event that cannot be recorded costs
    /// the record, never the agent. Returns the id it was stored under,
    /// where it was stored at all — `None` on a store failure, and for the
    /// one case nothing is stored (the end of a launch this session has
    /// moved past) — for a caller that needs to correlate something with
    /// it (`crate::failure_diagnosis`, with a `session.error`).
    async fn emit(&self, kind: &str, payload: Value) -> Option<String> {
        self.emit_stored(kind, payload).await.map(|event| event.id)
    }

    /// [`Self::emit`], answering with the event as stored: for a relay's
    /// replay, the one stored the first time.
    async fn emit_stored(&self, kind: &str, payload: Value) -> Option<ariadne_store::AgentEvent> {
        let once = self.effect.as_ref().map(|effect| {
            (
                effect.source.clone(),
                effect.ordinal.fetch_add(1, Ordering::SeqCst),
            )
        });
        self.record(kind, payload, once).await.ok().flatten()
    }

    /// [`Self::emit`], answering whether the store holds the event now: a
    /// relay replay of an event already stored holds too.
    async fn emit_held(&self, kind: &str, payload: Value) -> bool {
        let once = self.effect.as_ref().map(|effect| {
            (
                effect.source.clone(),
                effect.ordinal.fetch_add(1, Ordering::SeqCst),
            )
        });
        self.record(kind, payload, once).await.is_ok()
    }

    /// An id that stays the same when a relay replays the output frame
    /// being handled (acp-runtime, "Identity of a normalized effect"): the
    /// frame's own source, else a new id.
    fn identity(&self) -> String {
        match &self.effect {
            Some(effect) => format!("{}:{}", self.launch_id, effect.source),
            None => new_id(),
        }
    }

    /// Store and publish one event. `Err` where the store refused it: the
    /// failure is logged here, and costs the record, never the agent.
    async fn record(
        &self,
        kind: &str,
        mut payload: Value,
        once: Option<(String, u64)>,
    ) -> Result<Option<ariadne_store::AgentEvent>, ()> {
        self.hide_key(&mut payload);
        let request = IngestEventRequest {
            session_id: self.session_id.clone(),
            launch: Some(self.launch_id.clone()),
            kind: kind.to_string(),
            payload,
        };
        let recorded = match &once {
            Some((source, ordinal)) => {
                crate::http::ingest_relay_event(
                    &self.runtime.inner.store,
                    &request,
                    source,
                    *ordinal,
                )
                .await
            }
            None => ingest_event(&self.runtime.inner.store, &request).await,
        };
        let event = match recorded {
            Ok(event) => event,
            Err(e) => {
                tracing::warn!(session = %self.session_id, kind, error = %e, "recording an ACP event failed");
                return Err(());
            }
        };
        crate::metrics::record_agent_activity(
            &self.runtime.inner.store,
            &self.session_id,
            &self.launch_id,
            kind,
            &request.payload,
        )
        .await;
        if let Some(tx) = self.runtime.inner.scheduler.get() {
            let _ = tx.send(SchedEvent::SessionEvent(self.session_id.clone()));
        }
        Ok(event)
    }

    /// Keep the session's newest context window report. The report is live
    /// session state, not an agent event, and a storage failure cannot stop
    /// the agent's protocol conversation.
    async fn update_context_window(&self, used: i64, size: i64) {
        if let Err(error) = self
            .runtime
            .inner
            .store
            .set_session_context_window(&self.session_id, &self.launch_id, used, size)
            .await
        {
            tracing::warn!(
                session = %self.session_id,
                error = %error,
                "recording ACP context window failed"
            );
        }
    }

    /// Change the session's display state as this launch reports it, and
    /// send the `fields` that changed live as `display_state_update`. The
    /// state is not an agent event: a store failure costs the record, never
    /// the agent, and a launch the session has replaced changes nothing.
    async fn update_display(
        &self,
        session_id: &Value,
        fields: &[&str],
        change: impl FnOnce(&mut ariadne_store::SessionDisplayState),
    ) {
        let key = self.runtime.gateway_key(&self.session_id);
        let state = match self
            .runtime
            .inner
            .store
            .update_session_display_state(&self.session_id, &self.launch_id, |state| {
                change(state);
                let Some(key) = &key else { return };
                if let Some(title) = &mut state.title {
                    *title = crate::ai_gateways::hide(key, title);
                }
                for shown in state.commands.iter_mut().chain(&mut state.login) {
                    crate::ai_gateways::hide_in_event(key, shown);
                }
            })
            .await
        {
            Ok(Some(state)) => state,
            Ok(None) => return,
            Err(error) => {
                tracing::warn!(
                    session = %self.session_id,
                    error = %error,
                    "recording the ACP display state failed"
                );
                return;
            }
        };
        let state = serde_json::to_value(state).expect("a display state is JSON");
        let mut payload = json!({"session_id": session_id});
        for field in fields {
            payload[*field] = state[*field].clone();
        }
        self.emit_live("display_state_update", payload).await;
    }

    /// Take a message that went out off the queue of the session state.
    async fn unqueue(&self, session_id: &Value, id: &str) {
        self.update_display(session_id, &["queued"], |state| {
            state.queued.retain(|message| message.id != id);
        })
        .await;
    }

    /// Say that each listed message but those of `kept` did not reach the
    /// agent, and take it off the queue (acp-runtime, "Queued messages of an
    /// ended session").
    async fn report_unsent(&self, session_id: &Value, kept: &[&str]) {
        let state = self
            .runtime
            .inner
            .store
            .session_display_state(&self.session_id)
            .await;
        let unsent: Vec<_> = match state {
            Ok(state) => state
                .queued
                .into_iter()
                .filter(|message| !kept.contains(&message.id.as_str()))
                .collect(),
            Err(error) => {
                tracing::warn!(session = %self.session_id, %error, "reading the queue failed");
                return;
            }
        };
        for message in unsent {
            let notice = json!({
                "session_id": session_id,
                "severity": "warning",
                "title": "A queued message was not sent",
                "description": message.text,
            });
            self.emit("notice", notice).await;
            self.unqueue(session_id, &message.id).await;
        }
    }

    /// Each model's usage beside the price that model has now
    /// (http-api-event-stream-and-usage, "Usage from the transcript"). An empty
    /// model is the session's own, whose agent's prices all of them take. A
    /// model of an AI gateway has none (model-prices, "Price of a gateway
    /// model").
    async fn priced(&self, models: BTreeMap<String, TokenUsage>) -> Vec<ModelUsage> {
        let inner = &self.runtime.inner;
        let prices = inner
            .prices
            .as_ref()
            .filter(|_| !self.runtime.is_on_gateway(&self.session_id));
        let session = match prices {
            Some(_) => inner.store.get_session(&self.session_id).await.ok(),
            None => None,
        };
        let mut priced = Vec::new();
        for (model, tokens) in models {
            let price = match (prices, &session) {
                (Some(prices), Some(session)) => {
                    let named = match model.is_empty() {
                        true => &session.model,
                        false => &model,
                    };
                    prices.price(agent_of(&session.model), named).await
                }
                _ => None,
            };
            priced.push(ModelUsage {
                model,
                tokens,
                price,
            });
        }
        priced
    }

    async fn runs_antigravity(&self) -> bool {
        let session = self.runtime.inner.store.get_session(&self.session_id).await;
        session.is_ok_and(|session| agent_of(&session.model) == "antigravity-acp")
    }

    /// The prompts recorded for the conversation `agent_session`, a message
    /// that went into a turn included.
    async fn prompts_of(&self, agent_session: &str) -> u64 {
        let store = &self.runtime.inner.store;
        let kinds = ["user_prompt_submit", "user_message"];
        let prompts = async {
            let heads = store
                .session_event_heads(&self.session_id, None, None, &kinds)
                .await?;
            let ids: Vec<String> = heads.into_iter().map(|head| head.id).collect();
            store.events_by_ids(&ids).await
        };
        match prompts.await {
            Ok(events) => events
                .iter()
                .filter_map(|event| serde_json::from_str::<Value>(&event.payload).ok())
                .filter(|payload| payload["session_id"] == agent_session)
                .count() as u64,
            Err(error) => {
                tracing::warn!(session = %self.session_id, %error, "counting the prompts failed");
                0
            }
        }
    }

    /// Record what this launch has spent so far by its transcript, if one is
    /// found, and the cost its agent `reported` for it.
    async fn record_spend(&self, reported: Option<ReportedCost>) {
        let models = self.spend.usage().await.unwrap_or_default();
        let report = UsageReport {
            models: self.priced(models).await,
            reported,
        };
        let store = &self.runtime.inner.store;
        match store
            .upsert_session_usage(&self.session_id, &self.launch_id, report)
            .await
        {
            Err(e) => {
                tracing::warn!(session = %self.session_id, error = %e, "recording a transcript's usage failed");
            }
            Ok(Some(moved)) => {
                crate::metrics::record_usage(store, &self.session_id, moved).await;
            }
            Ok(None) => {}
        }
    }

    /// The ACP session id as a payload value: the one setup learned, else the
    /// one a resume was asked for, else null.
    fn agent_session_id(&self, config: &LaunchConfig) -> Value {
        self.agent_session
            .get()
            .cloned()
            .or_else(|| config.resume_session_id.clone())
            .map_or(Value::Null, Value::String)
    }
}

/// Where the end of an abandoned call is stored: the session's sink, or a
/// test's stand-in for a store that refuses the write.
trait CallEnds {
    /// Store `payload` at most once under `source` in this launch, however
    /// often it is tried. True where the store holds it now, from this write
    /// or an earlier one; false where the store refused it.
    async fn store_once(&self, payload: Value, source: &str) -> bool;
}

impl CallEnds for EventSink {
    async fn store_once(&self, payload: Value, source: &str) -> bool {
        self.record(
            "tool_call_abandoned",
            payload,
            Some((source.to_string(), 0)),
        )
        .await
        .is_ok()
    }
}

struct Rpc {
    /// Whether the agent runs on a model of an AI gateway, which its
    /// environment pins (ai-gateways).
    on_gateway: bool,
    active_turn: Option<PersistedTurn>,
    active_review: Option<PlanReviewGuard>,
    effects: Option<Arc<crate::acp_recovery::RelayEffects>>,
    /// The live connection to the agent, for everything this launch sends.
    connection: ConnectionTo<Agent>,
    /// The lock a `session/prompt` takes while it is written, so that a
    /// `session/cancel` cannot be sent between a turn being seen running and
    /// the cancel going out. See [`Outbound`].
    outbound: Outbound,
    sink: EventSink,
    turn: Arc<tokio::sync::Mutex<Turn>>,
    /// What this launch's turns have spent so far: each prompt response
    /// reports one turn (ACP), and the `stop` carries their running sum.
    /// Reported only where the launch has no transcript.
    launch_usage: TokenUsage,
    /// That sum after each response the relay kept when this daemon took the
    /// launch over, the one of a turn that is still to be processed included:
    /// the daemon before can have stored its usage.
    launch_totals: Vec<TokenUsage>,
    /// Set once the agent is being killed: no queued prompt starts after it.
    closing: Arc<AtomicBool>,
    /// Told each time a turn's `stop` has been recorded.
    turn_ended: Arc<Notify>,
    /// The questions the agent waits on, which an interrupt cancels.
    questions: Questions,
    /// Console input to deliver to the turn that runs (acp-runtime, "Input sent
    /// now during a turn").
    now: mpsc::UnboundedReceiver<QueuedPrompt>,
    /// The count of the prompts queued or in their turn, which a message of
    /// `recovered` takes a place in.
    pending: Arc<AtomicUsize>,
    /// The messages sent now that no turn took: the next prompts, before
    /// every queued one, in the order they were sent.
    first: VecDeque<QueuedPrompt>,
    /// The messages an earlier daemon sent into the turn this one reconnects
    /// to. Each is asked again, and `relay_bridge` gives it the answer to the
    /// first request. Each comes with its attachments, and with its entry in
    /// the queue, where one is.
    recovered: Vec<(String, Vec<v1::ContentBlock>, Option<String>)>,
    /// Whether the agent takes `_session/steering`.
    steering: bool,
    /// This launch's turn reports; nobody listening costs nothing.
    reports: Followers,
    /// The agent message whose prompt is going out.
    in_flight: MessageInFlight,
    /// The seat text and skill index this launch sends in a turn
    /// (prompts-and-simplified-technical-english). None for a session with no
    /// seat.
    seat_brief: Option<String>,
    /// The brief `session/new` carried as the system prompt, until the first
    /// prompt records it.
    system_brief: Option<String>,
    /// Whether the last turn ended cancelled: the next daemon prompt then
    /// says the calls the cancel cut off were not refused (acp-runtime).
    after_cancel: bool,
    /// The seat brief the next turn carries: set at the launch and again
    /// after a model switch, and taken by the first turn after either.
    brief: Option<String>,
    /// A daemon reconnecting to a relay that runs this launch already: its
    /// setup answers come from the relay's record, not from the agent now.
    reconnected: bool,
    /// Whether this launch sets the session's mode to `default` (acp-runtime,
    /// "Default mode of Claude").
    default_mode: bool,
    /// The repository's permission mode, which a launch that cannot be put in
    /// `default` is checked against.
    permission_mode: PermissionMode,
    /// The options of the last `session/set_config_option` answer that
    /// carried any: what the agent says it runs on now, whatever the
    /// daemon's own copy holds.
    answered_options: Option<Vec<v1::SessionConfigOption>>,
    login_methods: Arc<SessionLoginDto>,
}

impl Rpc {
    /// Tell apart, by model and kind of token, the usage this launch wrote
    /// before there were costs, so the next write prices only what comes after
    /// it (http-api-event-stream-and-usage, "Past point of a taken-over
    /// launch"). Its totals name the point of the transcript, or the prompt
    /// response, that they were read at.
    async fn split_past_usage(&self, transcript: LaunchTranscript) -> Result<LaunchTranscript> {
        let (store, session, launch) = (
            &self.sink.runtime.inner.store,
            &self.sink.session_id,
            &self.sink.launch_id,
        );
        let Some(past) = store.past_usage(session, launch).await? else {
            return Ok(transcript);
        };
        let (transcript, models) = tokio::task::spawn_blocking(move || {
            let models = transcript.usage_at(&past);
            (transcript, models)
        })
        .await
        .context("reading the past usage of the launch")?;
        let models = models.or_else(|| {
            let total = self
                .launch_totals
                .iter()
                .find(|total| holds(total, &past))?;
            Some(BTreeMap::from([(String::new(), *total)]))
        });
        if let Some(models) = models {
            store.split_past_usage(session, launch, &models).await?;
        }
        Ok(transcript)
    }

    fn new(
        connection: ConnectionTo<Agent>,
        outbound: Outbound,
        sink: EventSink,
        turn: Arc<tokio::sync::Mutex<Turn>>,
        reports: Followers,
        closing: Arc<AtomicBool>,
        turn_ended: Arc<Notify>,
    ) -> Self {
        Self {
            active_turn: None,
            active_review: None,
            effects: None,
            connection,
            outbound,
            sink,
            turn,
            launch_usage: TokenUsage::default(),
            launch_totals: Vec::new(),
            closing,
            turn_ended,
            questions: Questions::default(),
            now: mpsc::unbounded_channel().1,
            pending: Arc::default(),
            first: VecDeque::new(),
            recovered: Vec::new(),
            steering: false,
            reports,
            in_flight: MessageInFlight::default(),
            seat_brief: None,
            system_brief: None,
            brief: None,
            after_cancel: false,
            reconnected: false,
            default_mode: false,
            on_gateway: false,
            permission_mode: PermissionMode::Auto,
            answered_options: None,
            login_methods: Arc::new(SessionLoginDto {
                methods: Vec::new(),
            }),
        }
    }

    /// Send one call to the agent and wait for its answer. Whatever the
    /// agent says meanwhile — an update, a permission request — is handled
    /// by the connection's own handlers, not here.
    async fn call<R>(&self, method: &str, request: R) -> Result<R::Response>
    where
        R: JsonRpcRequest + Clone + Send,
    {
        loop {
            let response = acp_calls::call(&self.connection, method, request.clone()).await;
            match response {
                Err(error) if auth_required(&error) => self.wait_for_login(error).await?,
                response => return response,
            }
        }
    }

    /// Pause the rejected call until the user signs in or asks to retry it.
    async fn wait_for_login(&self, mut reason: anyhow::Error) -> Result<()> {
        let mut sink = self.sink.clone();
        sink.effect = None;
        let session_id = json!(sink.agent_session.get());
        let login =
            serde_json::to_value(self.login_methods.as_ref()).expect("login methods are JSON");
        let mut publish_methods = true;
        let why = sink.without_key(format!("{reason:#}"));
        sink.runtime
            .report_setup(&sink.session_id, Setup::LoginRequired(why));
        loop {
            let (reply, answer) = oneshot::channel();
            *self.outbound.login.lock().expect("ACP login lock") = Some(LoginWait {
                methods: self.login_methods.clone(),
                reply: Some(reply),
            });
            if std::mem::take(&mut publish_methods) {
                sink.update_display(&session_id, &["login"], |state| {
                    state.login = Some(login.clone())
                })
                .await;
            }
            sink.emit(
                "session.login_required",
                json!({
                    "session_id": session_id,
                    "reason": format!("{reason:#}"),
                }),
            )
            .await;
            let method_id = tokio::select! {
                answer = answer => answer.context("ACP login answer channel closed")?,
                () = self.connection.incoming_closed() => bail!("the agent disconnected during login"),
            };
            if let Some(id) = method_id
                && let Err(error) = acp_calls::call(
                    &self.connection,
                    "authenticate",
                    v1::AuthenticateRequest::new(id),
                )
                .await
            {
                reason = error;
                continue;
            }
            sink.update_display(&session_id, &["login"], |state| state.login = None)
                .await;
            sink.emit("session.login_resolved", json!({"session_id": session_id}))
                .await;
            self.outbound.login.lock().expect("ACP login lock").take();
            return Ok(());
        }
    }

    /// Learn whether the agent steers: what this launch recorded, else what
    /// `initialize` said. A relay reconnect repeats the recorded
    /// `initialize`, which an agent that refused steering has disproved.
    async fn learn_steering(&mut self, initialized: &v1::InitializeResponse) {
        let recorded = self
            .sink
            .runtime
            .inner
            .store
            .session_display_state(&self.sink.session_id)
            .await
            .ok()
            .and_then(|state| state.steering);
        match recorded {
            Some(steering) => self.steering = steering,
            None => self.set_steering(steering_supported(initialized)).await,
        }
    }

    /// Keep what `initialize` said the agent takes in a prompt (acp-runtime,
    /// "Prompt capabilities").
    async fn learn_prompt_capabilities(&self, initialized: &v1::InitializeResponse) {
        let told = &initialized.agent_capabilities.prompt_capabilities;
        let capabilities = ariadne_store::PromptCapabilities {
            image: told.image,
            embedded_context: told.embedded_context,
        };
        let _ = self.outbound.prompt_capabilities.set(capabilities);
        let session_id = self.sink.agent_session.get();
        self.sink
            .update_display(&json!(session_id), &["prompt_capabilities"], |state| {
                state.prompt_capabilities = capabilities;
            })
            .await;
    }

    async fn set_steering(&mut self, steering: bool) {
        self.steering = steering;
        let session_id = self.sink.agent_session.get().cloned();
        self.sink
            .update_display(&json!(session_id), &["steering"], |state| {
                state.steering = Some(steering);
            })
            .await;
    }

    /// Deliver a message to the turn that runs. An agent that steers gets it
    /// as `_session/steering`, and the answer comes back for
    /// [`Self::settle_steering`]. Any other agent has its turn cancelled, and
    /// the message is the next prompt.
    async fn deliver_now(
        &mut self,
        session_id: &str,
        prompt: QueuedPrompt,
    ) -> Result<Option<Steering>> {
        if !self.steering {
            self.interrupt_for(prompt).await?;
            return Ok(None);
        }
        self.steer(session_id, prompt).map(Some)
    }

    /// Send a message as `_session/steering`.
    fn steer(&self, session_id: &str, prompt: QueuedPrompt) -> Result<Steering> {
        let content = prompt_content(&prompt.prompt.text, &prompt.prompt.attachments);
        let sent = self.connection.send_request(Steer(json!({
            "sessionId": session_id,
            "prompt": content,
            "_meta": {"steering": {"idleBehavior": "promptRequired"}},
        })));
        let request_id = serde_json::to_value(sent.id())?;
        let (tell, answer) = oneshot::channel();
        let settled = Arc::new(AtomicBool::new(false));
        let claim = settled.clone();
        let (mut sink, turn) = (self.sink.clone(), self.turn.clone());
        let effects = self.effects.clone();
        let (session, message) = (session_id.to_string(), prompt.prompt.clone());
        // The dispatch loop waits for this callback, so the message is
        // stored between what the agent said before it and after it.
        sent.on_receiving_result(move |result| async move {
            // The turn ended and stopped waiting: the message is queued.
            if claim.swap(true, Ordering::SeqCst) {
                return Ok(());
            }
            let outcome = SteerOutcome::of(result);
            sink.effect = effects
                .as_ref()
                .and_then(|effects| effects.response(&request_id));
            record_steering(&sink, &turn, &session, &message, outcome).await;
            if let (Some(effects), Some(effect)) = (&effects, &sink.effect) {
                effects.processed(effect.seq).await?;
            }
            let _ = tell.send(outcome);
            Ok(())
        })?;
        Ok(Steering {
            prompt,
            answer,
            settled,
        })
    }

    /// Cancel the turn that runs, and make `prompt` the next one.
    async fn interrupt_for(&mut self, prompt: QueuedPrompt) -> Result<()> {
        self.first.push_back(prompt);
        if self.outbound.cancel(&self.turn).await? {
            self.questions.cancel_all();
        }
        Ok(())
    }

    /// Act on what the agent did with a message. `in_turn` says whether the
    /// turn it was sent into still runs.
    async fn settle_steering(
        &mut self,
        prompt: QueuedPrompt,
        outcome: SteerOutcome,
        in_turn: bool,
    ) -> Result<()> {
        match outcome {
            SteerOutcome::Taken => {}
            SteerOutcome::PromptRequired | SteerOutcome::Refused => self.first.push_back(prompt),
            SteerOutcome::Unsupported => {
                self.set_steering(false).await;
                if in_turn {
                    self.interrupt_for(prompt).await?;
                } else {
                    self.first.push_back(prompt);
                }
            }
        }
        Ok(())
    }

    /// Wait for the answer to a message whose turn has ended, no longer than
    /// [`Timeouts::steering_answer`]. No answer is a refusal.
    async fn finish_steering(&mut self, session_id: &str, steering: Steering) -> Result<()> {
        let Steering {
            prompt,
            mut answer,
            settled,
        } = steering;
        let grace = self.sink.runtime.inner.timeouts.steering_answer;
        let answered = match tokio::time::timeout(grace, &mut answer).await {
            Ok(answered) => answered.ok(),
            // The answer came in as the limit ran out, and is being stored.
            Err(_) if settled.swap(true, Ordering::SeqCst) => answer.await.ok(),
            Err(_) => None,
        };
        let outcome = match answered {
            Some(outcome) => outcome,
            None => {
                // No output frame stands behind this record, so it takes no
                // place among the records of one.
                let sink = EventSink {
                    effect: None,
                    ..self.sink.clone()
                };
                let outcome = SteerOutcome::Refused;
                record_steering(&sink, &self.turn, session_id, &prompt.prompt, outcome).await;
                outcome
            }
        };
        self.settle_steering(prompt, outcome, false).await
    }

    /// Take no more messages into the turn. What it did not take waits as a
    /// prompt. The caller holds the lock that `send_input` sends in, so none
    /// is left for a later turn to act on.
    fn end_turn(&mut self, turn: &mut Turn) {
        turn.running = false;
        while let Ok(prompt) = self.now.try_recv() {
            self.first.push_back(prompt);
        }
    }

    /// The next prompt: a message sent now that no turn took, then the queue.
    /// None once the console side is gone.
    async fn next_prompt(
        first: &mut VecDeque<QueuedPrompt>,
        queued: &mut QueueReceiver<QueuedPrompt>,
    ) -> Option<QueuedPrompt> {
        match first.pop_front() {
            Some(prompt) => Some(prompt),
            None => queued.recv().await,
        }
    }
}

/// A message the agent was asked to take into its turn, and the answer it
/// owes.
struct Steering {
    prompt: QueuedPrompt,
    answer: oneshot::Receiver<SteerOutcome>,
    /// Set by whichever comes first, the answer or the end of the wait for
    /// it, so that only one of them settles the message.
    settled: Arc<AtomicBool>,
}

/// What an agent did with a message sent into its turn (acp-runtime, "Steering
/// request").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SteerOutcome {
    /// `injected` or `startedNewTurn`: the agent has the message.
    Taken,
    /// `promptRequired`: no turn could take it, and it must be a prompt.
    PromptRequired,
    /// The agent does not know the method.
    Unsupported,
    /// `failed`, another outcome or another error.
    Refused,
}

impl SteerOutcome {
    fn of(result: Result<Value, agent_client_protocol::Error>) -> Self {
        match result {
            Ok(result) => match result["outcome"].as_str() {
                Some("injected" | "startedNewTurn") => Self::Taken,
                Some("promptRequired") => Self::PromptRequired,
                _ => Self::Refused,
            },
            Err(error) if i32::from(error.code) == -32601 => Self::Unsupported,
            Err(_) => Self::Refused,
        }
    }
}

/// The text and the attachments of a `_session/steering` request that an
/// earlier daemon sent: what [`prompt_content`] made of them.
fn steered_message(
    request: &&crate::acp_recovery::RecoveredRequest,
) -> (String, Vec<v1::ContentBlock>) {
    let prompt = &request.message["params"]["prompt"];
    let mut blocks: VecDeque<v1::ContentBlock> =
        serde_json::from_value(prompt.clone()).unwrap_or_default();
    let text = match blocks.front() {
        Some(v1::ContentBlock::Text(text)) => {
            let text = text.text.clone();
            blocks.pop_front();
            text
        }
        _ => String::new(),
    };
    (text, blocks.into())
}

/// Whether the earlier daemon recorded that the turn took this message.
fn was_taken(request: &crate::acp_recovery::RecoveredRequest) -> bool {
    let answer = request
        .response
        .as_ref()
        .filter(|_| request.response_processed);
    answer.is_some_and(|answer| {
        let result = answer.get("result").cloned().unwrap_or_default();
        matches!(SteerOutcome::of(Ok(result)), SteerOutcome::Taken)
    })
}

/// Whether `initialize` says the agent takes `_session/steering`.
fn steering_supported(initialized: &v1::InitializeResponse) -> bool {
    initialized
        .meta
        .as_ref()
        .and_then(|meta| meta.get("steering"))
        .and_then(|steering| steering.get("supported"))
        == Some(&Value::Bool(true))
}

/// Store what became of a message sent into a turn: the message where the
/// agent took it, a notice where it refused it. The run of text the agent
/// was writing ends first, so the record stands where it happened.
///
/// This is the one record of a steered message. An adapter may also echo it
/// as a live `user_message_chunk`, which the runtime drops.
async fn record_steering(
    sink: &EventSink,
    turn: &tokio::sync::Mutex<Turn>,
    session_id: &str,
    prompt: &Prompt,
    outcome: SteerOutcome,
) {
    let (kind, payload) = match outcome {
        SteerOutcome::Taken => (
            "user_message",
            json!({
                "session_id": session_id,
                "content": stored_prompt(&prompt_content(&prompt.text, &prompt.attachments)),
                "text": prompt.text,
                "source": PromptSource::Console.as_str(),
            }),
        ),
        SteerOutcome::Refused => (
            "notice",
            json!({
                "session_id": session_id,
                "severity": "warning",
                "title": "The agent did not take the message in its turn",
                "description": "The message is first in the queue.",
            }),
        ),
        SteerOutcome::PromptRequired | SteerOutcome::Unsupported => return,
    };
    let mut turn = turn.lock().await;
    if let Some((kind, payload)) = turn.end_text() {
        sink.emit(kind, payload).await;
    }
    sink.emit(kind, payload).await;
    if outcome == SteerOutcome::Taken
        && let Some(id) = &prompt.queued
    {
        sink.unqueue(&json!(session_id), id).await;
    }
}

/// Everything the handling of one incoming ACP message needs, owned rather
/// than borrowed: the SDK's handlers outlive any one call, so this is cloned
/// into them once and shares what it holds with the driver.
#[derive(Clone)]
struct RuntimeIncoming {
    sink: EventSink,
    turn: Arc<tokio::sync::Mutex<Turn>>,
    repository_id: String,
    permission_mode: PermissionMode,
    workspace: String,
    /// What a learned key replaces with placeholders, but the branch.
    key_facts: Facts,
    /// The session's branch, which can change while it runs.
    branch: SessionBranch,
    pending_permission: Arc<Mutex<Option<oneshot::Sender<String>>>>,
    questions: Questions,
    reports: Followers,
    /// The children the agent announced this launch.
    subagents: Subagents,
    /// The goal this session orchestrates, None for every other seat.
    orchestrated_goal: Option<String>,
    /// The name of the MCP server the daemon passed this launch: Ariadne's.
    ariadne_server: Option<String>,
}

impl RuntimeIncoming {
    /// Rebuild state that persists between turns without publishing old effects again.
    async fn restore_prior_turn_state(&self, history: &crate::acp_recovery::RecoveryHistory) {
        let cursor = history.replay_after();
        for output in history
            .outputs
            .iter()
            .filter(|output| output.seq <= cursor as i64)
        {
            let Ok(frame) = serde_json::from_str::<Value>(&output.frame) else {
                continue;
            };
            if frame["stream"] != "stdout" {
                continue;
            }
            let Some(data) = frame["data"].as_str() else {
                continue;
            };
            let Ok(message) = serde_json::from_str::<Value>(data) else {
                continue;
            };
            if message["method"] != "session/update" {
                continue;
            }
            let params = &message["params"];
            let session = &params["sessionId"];
            let update = &params["update"];
            self.subagents.fold(session, update);
            // A compaction that a later turn completes keeps the summary
            // and the error that its earlier frames reported.
            let compaction = update["compactionId"].as_str().unwrap_or_default();
            let key = tool_key(compaction, self.subagents.tag(session).as_ref());
            self.turn.lock().await.fold_compaction(key, update);
            if update["sessionUpdate"] == "available_commands_update"
                && self.subagents.tag(session).is_none()
            {
                self.turn.lock().await.available_commands = Some(AvailableCommands {
                    session_id: session.clone(),
                    commands: update["availableCommands"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default(),
                });
            }
        }
    }

    async fn handle_update(&mut self, params: &Value) -> Result<()> {
        let session_id = params.get("sessionId").cloned().unwrap_or(Value::Null);
        let update = params.get("update").cloned().unwrap_or_default();
        let update_kind = update.get("sessionUpdate").and_then(Value::as_str);
        if self.turn.lock().await.replay == Some(false)
            && update_kind != Some("available_commands_update")
        {
            return Ok(());
        }
        if let Some(payload) = self.subagents.fold(&session_id, &update) {
            self.end_text().await;
            self.sink.emit(SUBAGENT_UPDATE, payload).await;
            return Ok(());
        }
        // An update under an announced child's session id is the child's,
        // stored on this session and named for it. The session's context
        // window is its own agent's alone, and so is the command list a
        // console snapshot carries: a child's list goes live, named, and
        // replaces nothing.
        let subagent = self.subagents.tag(&session_id);
        // A child's options, title and cost are its own, and never the
        // session's display state (acp-runtime, "Subagent update and the
        // display state").
        if subagent.is_some()
            && matches!(
                update_kind,
                Some("usage_update" | "config_option_update" | "session_info_update")
            )
        {
            return Ok(());
        }
        if subagent.is_some() && update_kind == Some("available_commands_update") {
            let commands = update.get("availableCommands").cloned();
            self.sink
                .emit_live(
                    "available_commands_update",
                    tagged(
                        json!({"session_id": session_id,
                               "available_commands": commands.unwrap_or_else(|| json!([]))}),
                        subagent.as_ref(),
                    ),
                )
                .await;
            return Ok(());
        }
        let subagent = subagent.as_ref();
        match update_kind {
            // The text so far is appended and its chunk published under the
            // one lock, so a console opening mid-turn reads a text that ends
            // exactly where its subscription begins. A chunk of the other
            // kind, or of another message, ends the run before it; so does
            // every update below that reports something, which is stored
            // after the text before it.
            Some(kind @ ("agent_message_chunk" | "agent_thought_chunk" | "user_message_chunk")) => {
                if kind == "user_message_chunk" && self.turn.lock().await.replay != Some(true) {
                    return Ok(());
                }
                if let Some(block) = update.get("content").filter(|block| block.is_object()) {
                    let text = match block["type"].as_str() {
                        Some("text") => block["text"].as_str().unwrap_or_default(),
                        _ => "",
                    };
                    let whole = match kind {
                        "agent_thought_chunk" => "agent_thought",
                        "user_message_chunk" => "user_prompt_submit",
                        _ => "agent_message",
                    };
                    let message_id = update.get("messageId").and_then(Value::as_str);
                    let mut turn = self.turn.lock().await;
                    if turn
                        .text
                        .as_ref()
                        .is_some_and(|run| !run.continues(whole, message_id, subagent))
                    {
                        self.store_text(&mut turn).await;
                    }
                    let run = turn.text.get_or_insert_with(|| Run {
                        kind: whole,
                        item_id: self.sink.identity(),
                        message_id: None,
                        subagent: subagent.cloned(),
                        text: String::new(),
                        content: Vec::new(),
                    });
                    run.message_id = run.message_id.take().or(message_id.map(str::to_string));
                    run.push(block);
                    let item_id = run.item_id.clone();
                    self.sink
                        .emit_live(
                            kind,
                            tagged(
                                json!({"session_id": session_id, "item_id": item_id, "text": text}),
                                subagent,
                            ),
                        )
                        .await;
                }
            }
            Some("plan") => {
                self.end_text().await;
                self.sink
                    .emit(
                        "plan",
                        tagged(
                            json!({"session_id": session_id, "entries": update.get("entries")}),
                            subagent,
                        ),
                    )
                    .await;
            }
            Some("plan_update") => {
                self.end_text().await;
                let plan = plan_payload(update.get("plan").unwrap_or(&Value::Null));
                self.sink
                    .emit(
                        "plan_update",
                        tagged(json!({"session_id": session_id, "plan": plan}), subagent),
                    )
                    .await;
            }
            Some("plan_removed") => {
                self.end_text().await;
                self.sink
                    .emit(
                        "plan_removed",
                        tagged(
                            json!({"session_id": session_id, "plan_id": update.get("planId")}),
                            subagent,
                        ),
                    )
                    .await;
            }
            Some("notice") => {
                self.end_text().await;
                self.sink
                    .emit(
                        "notice",
                        tagged(
                            json!({"session_id": session_id,
                                   "severity": update.get("severity"),
                                   "title": update.get("title"),
                                   "description": update.get("description")}),
                            subagent,
                        ),
                    )
                    .await;
            }
            // A summary chunk goes live alone; the stored compaction holds
            // the whole summary so far.
            Some("compaction_summary_chunk") => {
                let id = update["compactionId"].as_str().unwrap_or_default();
                let content = update.get("content").cloned().unwrap_or(Value::Null);
                self.turn
                    .lock()
                    .await
                    .fold_compaction(tool_key(id, subagent), &update);
                self.sink
                    .emit_live(
                        "compaction_summary_chunk",
                        tagged(
                            json!({"session_id": session_id, "compaction_id": id,
                                   "content": content}),
                            subagent,
                        ),
                    )
                    .await;
            }
            Some("compaction_update") => {
                self.end_text().await;
                let id = update["compactionId"].as_str().unwrap_or_default();
                let (summary, error) = self
                    .turn
                    .lock()
                    .await
                    .fold_compaction(tool_key(id, subagent), &update)
                    .unwrap_or_default();
                self.sink
                    .emit(
                        "compaction_update",
                        tagged(
                            json!({"session_id": session_id, "compaction_id": id,
                                   "status": update.get("status"),
                                   "summary": summary, "error": error}),
                            subagent,
                        ),
                    )
                    .await;
            }
            Some("current_mode_update") => {
                self.end_text().await;
                let mode = update.get("currentModeId").cloned().unwrap_or(Value::Null);
                self.sink
                    .emit(
                        "mode_update",
                        tagged(
                            json!({"session_id": session_id, "current_mode_id": mode}),
                            subagent,
                        ),
                    )
                    .await;
                if subagent.is_none() {
                    self.sink
                        .update_display(&session_id, &["mode"], |state| {
                            state.mode.get_or_insert_default().current_id =
                                mode.as_str().map(str::to_string);
                        })
                        .await;
                }
            }
            Some("config_option_update") => {
                let options = update
                    .get("configOptions")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                self.sink
                    .update_display(&session_id, &["config_options", "mode"], |state| {
                        state.config_options = options;
                        follow_mode_option(state);
                    })
                    .await;
            }
            Some("session_info_update") => {
                if let Some(title) = update.get("title") {
                    let title = title.as_str().map(str::to_string);
                    self.sink
                        .update_display(&session_id, &["title"], |state| state.title = title)
                        .await;
                }
            }
            // A call's state and what is published about it change under
            // the one turn lock a console snapshot reads it under, so a
            // console never reads a call before its opener is stored, nor
            // its progress twice.
            Some("tool_call") => {
                self.end_text().await;
                let (id, mut call) = tool_call_of(&update);
                // A call can open with its whole output: that is cut too.
                if let Some(meta) = call.get_mut("_meta") {
                    *meta = merge_meta(Value::Null, meta.take());
                }
                let mut turn = self.turn.lock().await;
                let stored = self
                    .sink
                    .emit_held(
                        "pre_tool_use",
                        tagged(tool_payload(session_id, &call), subagent),
                    )
                    .await;
                // A call that opens already ended is never open. One whose
                // opener the store refused is kept for the updates that
                // merge into it, and is open — shown in a snapshot, and
                // abandoned at a turn's end — only once one of them is
                // stored.
                if terminal_tool_status(&call) {
                    return Ok(());
                }
                let order = turn.next_tool;
                turn.next_tool += 1;
                turn.tools.insert(
                    tool_key(&id, subagent),
                    OpenToolCall {
                        call,
                        id,
                        subagent: subagent.cloned(),
                        order,
                        // The opening counts as the call's first stored
                        // event: a call that ends within the interval stores
                        // no progress.
                        stored_at: stored.then(Instant::now),
                        identity: self.sink.identity(),
                        abandoning: None,
                        opened: stored,
                    },
                );
            }
            Some("tool_call_update") => {
                self.end_text().await;
                let (id, update) = tool_call_of(&update);
                let terminal = terminal_tool_status(&update);
                let key = tool_key(&id, subagent);
                let interval = self.sink.runtime.inner.timeouts.tool_progress;
                let mut turn = self.turn.lock().await;
                let order = turn.next_tool;
                let identity = self.sink.identity();
                let call = turn
                    .tools
                    .entry(key.clone())
                    .or_insert_with(|| OpenToolCall {
                        call: json!({"toolCallId": id}),
                        id: id.clone(),
                        subagent: subagent.cloned(),
                        order,
                        stored_at: None,
                        identity,
                        abandoning: None,
                        opened: false,
                    });
                merge_tool_call(&mut call.call, &update);
                // A running call's progress is stored at most once per
                // interval, counted from when the store took the call's last
                // stored event (acp-runtime).
                let due = call
                    .stored_at
                    .is_none_or(|stored| stored.elapsed() >= interval);
                let merged = call.call.clone();
                let opened = call.order == order;
                if opened {
                    turn.next_tool += 1;
                }
                if terminal {
                    turn.tools.remove(&key);
                    let payload = tagged(completed_tool_payload(session_id, &merged), subagent);
                    let name = payload["tool_name"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string();
                    self.sink.emit("post_tool_use", payload).await;
                    drop(turn);
                    report(&self.reports, TurnReport::ToolEnded(name));
                    return Ok(());
                }
                // A stored update reaches the console from the store, so it
                // does not go live as well.
                let payload = tagged(
                    json!({"session_id": session_id, "tool_call_id": id, "acp": merged}),
                    subagent,
                );
                if !due {
                    self.sink.emit_live("tool_call_update", payload).await;
                } else if self
                    .sink
                    .emit_held("tool_call_update", payload.clone())
                    .await
                {
                    if let Some(call) = turn.tools.get_mut(&key) {
                        call.stored_at = Some(Instant::now());
                        call.opened = true;
                    }
                } else {
                    // The store refused it: the console still gets it, and
                    // the next update tries the store again.
                    self.sink.emit_live("tool_call_update", payload).await;
                }
            }
            Some("usage_update") => {
                if let Some((used, size)) = update
                    .get("used")
                    .and_then(Value::as_u64)
                    .zip(update.get("size").and_then(Value::as_u64))
                    .and_then(|(used, size)| i64::try_from(used).ok().zip(i64::try_from(size).ok()))
                {
                    self.sink.update_context_window(used, size).await;
                }
                if let Some(cost) = update.get("cost") {
                    let cost =
                        serde_json::from_value::<ariadne_store::SessionCost>(cost.clone()).ok();
                    let reported = cost
                        .as_ref()
                        .filter(|cost| cost.currency == "USD" && cost.amount >= 0.0)
                        .map(|cost| ReportedCost {
                            usd: cost.amount,
                            tokens: update
                                .pointer("/cumulativeUsage/totalTokens")
                                .and_then(Value::as_u64),
                            carried_usd: *self.sink.spend.carried_usd.lock().expect("carried cost"),
                        });
                    self.sink
                        .update_display(&session_id, &["cost"], |state| state.cost = cost)
                        .await;
                    if reported.is_some() {
                        *self.sink.spend.reported.lock().expect("reported cost") = reported;
                        self.sink.record_spend(reported).await;
                    }
                }
            }
            Some("available_commands_update") => {
                let commands = update
                    .get("availableCommands")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let mut turn = self.turn.lock().await;
                turn.available_commands = Some(AvailableCommands {
                    session_id: session_id.clone(),
                    commands: commands.clone(),
                });
                self.sink
                    .emit_live(
                        "available_commands_update",
                        json!({"session_id": session_id, "available_commands": commands.clone()}),
                    )
                    .await;
                drop(turn);
                self.sink
                    .update_display(&session_id, &["commands"], |state| {
                        state.commands = commands;
                    })
                    .await;
            }
            _ => {}
        }
        Ok(())
    }

    /// Store the run of text the agent was writing, before whatever it
    /// reports next.
    async fn end_text(&self) {
        let mut turn = self.turn.lock().await;
        self.store_text(&mut turn).await;
    }

    /// End the run of text and store it, under the turn lock the caller
    /// holds: a console opening meanwhile reads that text either as its text
    /// so far or stored, and never as neither.
    async fn store_text(&self, turn: &mut Turn) {
        if let Some((kind, payload)) = turn.end_text() {
            self.sink.emit(kind, payload).await;
        }
    }

    /// Record the question one `elicitation/create` asks and hold it open.
    /// Only form mode is declared, so another mode is declined at once.
    async fn open_question(&self, params: &Value, request_id: &str) -> AskedQuestion {
        if params.get("mode").and_then(Value::as_str) != Some("form") {
            return AskedQuestion::Settled(json!({"action": "decline"}));
        }
        let agent_session = params.get("sessionId").cloned().unwrap_or(Value::Null);
        let question = ariadne_api::sessions::QuestionDto {
            id: crate::acp_questions::question_id(&self.sink.launch_id, request_id),
            session_id: self.sink.session_id.clone(),
            message: params
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            schema: params.get("requestedSchema").cloned().unwrap_or_default(),
            created_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        };
        let mut payload = tagged(
            json!({"session_id": agent_session, "question": question}),
            self.subagents.tag(&agent_session).as_ref(),
        );
        if let Some(tool_call_id) = params.get("toolCallId") {
            payload["tool_call_id"] = tool_call_id.clone();
        }
        let id = question.id.clone();
        // Open before it is recorded: whoever reads the event finds the
        // question it names already waiting for its answer, as stored.
        let _asking = self.questions.asking().await;
        let reply = self.questions.open(question);
        self.end_text().await;
        // A request the relay replays is the question asked the first time,
        // as its stored event has it.
        if let Some(stored) = self.sink.emit_stored(QUESTION_EVENT, payload).await
            && let Ok(stored) = serde_json::from_str::<Value>(&stored.payload)
            && let Ok(asked) = serde_json::from_value(stored["question"].clone())
        {
            self.questions.settle(asked);
        }
        AskedQuestion::Open {
            id,
            agent_session,
            reply,
        }
    }

    /// Wait for the person's answer, or the agent's cancel of its own
    /// request, then record the result and give it back for the agent.
    async fn close_question(
        &self,
        asked: AskedQuestion,
        cancellation: agent_client_protocol::RequestCancellation,
    ) -> Value {
        let (id, agent_session, reply) = match asked {
            AskedQuestion::Settled(result) => return result,
            AskedQuestion::Open {
                id,
                agent_session,
                reply,
            } => (id, agent_session, reply),
        };
        let (result, by) = tokio::select! {
            answer = reply => match answer {
                Ok(result) => (result, "user"),
                // The session ends: nobody is left to answer.
                Err(_) => (json!({"action": "cancel"}), "session"),
            },
            () = cancellation.cancelled() => {
                self.questions.withdraw(&id);
                (json!({"action": "cancel"}), "agent")
            }
        };
        let mut payload = json!({
            "session_id": agent_session,
            "question_id": id,
            "action": result["action"],
            "closed_by": by,
        });
        if let Some(content) = result.get("content") {
            payload["content"] = content.clone();
        }
        self.sink.emit(QUESTION_RESOLVED_EVENT, payload).await;
        result
    }

    /// Answer one `session/request_permission`, with the params the agent
    /// sent and the result the daemon replies — the connection wraps it.
    async fn handle_permission(&mut self, params: &Value) -> Result<Value> {
        let requested_at = Instant::now();
        // The choice is stored, synced and logged, and the model that judges
        // it can be on another gateway. The learned key is made of the same
        // text, so a stored row still matches.
        let mut params = params.clone();
        self.sink.hide_key(&mut params);
        let params = &params;
        let session_id = params.get("sessionId").cloned().unwrap_or(Value::Null);
        let mut payload = tagged(
            tool_payload(session_id.clone(), &params["toolCall"]),
            self.subagents.tag(&session_id).as_ref(),
        );
        payload["options"] = params.get("options").cloned().unwrap_or_default();
        let signature = permission_signature(&params["toolCall"]);
        if signature.tool_name == EXIT_PLAN_MODE && self.goal_in_planning().await {
            let selected = console_rejecting_option(params);
            return Ok(self
                .answer_in_planning(params, session_id, payload, requested_at, selected)
                .await);
        }
        if self.is_ariadne_tool(&signature.tool_name)
            && let Some(selected) = allowing_agent_option(params)
            && self.goal_in_planning().await
        {
            return Ok(self
                .answer_in_planning(params, session_id, payload, requested_at, Some(selected))
                .await);
        }
        // The learned row's key and the request's risk tags. The model reads
        // neither: it is given the raw input.
        let key = normalize(
            &signature.tool_name,
            signature.raw_input.as_ref().unwrap_or(&Value::Null),
            &Facts {
                branch: self.branch.lock().expect("ACP branch lock").clone(),
                ..self.key_facts.clone()
            },
        );
        let request_tags: Vec<String> = derive(
            &json!({"toolCall": params["toolCall"], "options": params["options"]}),
            Some(&self.workspace),
        )
        .risk_tags
        .into_iter()
        .map(str::to_string)
        .collect();
        let remembers = matches!(
            self.permission_mode,
            PermissionMode::Learn | PermissionMode::Ai
        );
        let ai_permissions_decision = if self.permission_mode == PermissionMode::Ai {
            let prepared = prepare(
                &params["toolCall"],
                &params["options"],
                Some(&self.workspace),
            );
            match self.sink.runtime.inner.ai_permissions.as_ref() {
                Some(ai_permissions) => match ai_permissions.live().await {
                    Some(live) => {
                        // A permission decision blocks the agent's turn; an
                        // advisory diagnosis blocks nothing. Abort one
                        // reaching this same model first, so it never makes
                        // this decision wait behind it
                        // (advisory-failure-diagnosis).
                        ai_permissions.preempt_diagnosis();
                        Some(
                            decide(
                                &live,
                                &prepared,
                                self.sink.runtime.inner.timeouts.ai_permissions_decision,
                            )
                            .await,
                        )
                    }
                    None => {
                        tracing::warn!(
                            "AI permission model is unavailable for a permission decision"
                        );
                        Some(prepared.unanswered("unavailable"))
                    }
                },
                None => {
                    tracing::warn!("AI permission model is unavailable for a permission decision");
                    Some(prepared.unanswered("unavailable"))
                }
            }
        } else {
            None
        };
        let learned = if remembers && allowing_agent_option(params).is_some() {
            self.learned_allow(&signature, &key, &request_tags).await
        } else {
            None
        };
        let ai_permissions_selection = match &ai_permissions_decision {
            Some(Decision::Allow { .. }) => {
                approved_option(params).filter(|option| allowing_option(params, option))
            }
            Some(Decision::Deny { .. }) => rejecting_option(params),
            _ => None,
        };
        let deny_without_option = matches!(&ai_permissions_decision, Some(Decision::Deny { .. }))
            && ai_permissions_selection.is_none();
        let waiting = matches!(self.permission_mode, PermissionMode::Ask)
            || deny_without_option
            || (remembers && learned.is_none() && ai_permissions_selection.is_none());
        if waiting && remembers {
            payload["agent_options"] = payload["options"].clone();
            payload["options"] = learned_choices(params, &key.family);
        }
        // What the model made of the request, whoever answers it: the
        // question shows it while it waits, and the reply keeps it, so a
        // reader asking why the console was asked finds the score it fell
        // short with.
        let label = match &ai_permissions_decision {
            Some(Decision::Allow { .. }) => Some("allow"),
            Some(Decision::Ask { .. }) => Some("ask"),
            Some(Decision::Deny { .. }) => Some("deny"),
            Some(Decision::Unanswered { .. }) | None => None,
        };
        let score = ai_permissions_decision.as_ref().and_then(Decision::score);
        let danger = score.map(|score| score.danger);
        let allow_threshold = score.map(|score| score.allow_threshold);
        let deny_threshold = score.map(|score| score.deny_threshold);
        let probabilities = score.map(|score| score.probabilities.clone());
        let ai_error = match &ai_permissions_decision {
            Some(Decision::Unanswered { reason, .. }) => Some(*reason),
            _ => None,
        };
        let derived = ai_permissions_decision.as_ref().map(Decision::derived);
        let operation = derived.and_then(|derived| derived.operation);
        let risk_tags = derived.map(|derived| derived.risk_tags.clone());
        let cap = ai_permissions_decision.as_ref().and_then(Decision::cap);
        let request_decided_by = if waiting {
            None
        } else if ai_permissions_selection.is_some() {
            Some("ai")
        } else if learned.is_some() {
            Some("learned")
        } else {
            Some("auto")
        };
        for (key, value) in [
            ("decided_by", json!(request_decided_by)),
            ("label", json!(label)),
            ("danger", json!(danger)),
            ("allow_threshold", json!(allow_threshold)),
            ("deny_threshold", json!(deny_threshold)),
            ("ai_error", json!(ai_error)),
            ("operation", json!(operation)),
            ("risk_tags", json!(risk_tags)),
            ("cap", json!(cap)),
            ("probabilities", json!(probabilities)),
            (
                "learned_id",
                json!(
                    learned
                        .as_ref()
                        .filter(|_| request_decided_by == Some("learned"))
                        .map(|row| &row.id)
                ),
            ),
            (
                "learned_level",
                json!(
                    learned
                        .as_ref()
                        .filter(|_| request_decided_by == Some("learned"))
                        .map(|row| &row.level)
                ),
            ),
            (
                "learned_key",
                json!(
                    learned
                        .as_ref()
                        .filter(|_| request_decided_by == Some("learned"))
                        .map(|row| &row.key)
                ),
            ),
        ] {
            payload[key] = value;
        }
        let receiver = waiting.then(|| self.begin_permission());
        payload["waiting"] = json!(waiting);
        self.end_text().await;
        self.sink.emit("permission_request", payload.clone()).await;
        let (selected, decided_by, console_choice) = match receiver {
            Some(receiver) => {
                let choice = self.wait_for_permission(&payload, receiver).await?;
                let selected = if remembers {
                    match choice.as_deref() {
                        Some("once" | "command" | "family") => allowing_agent_option(params),
                        Some("reject") => console_rejecting_option(params),
                        _ => None,
                    }
                } else {
                    choice.clone()
                };
                (selected, "console", choice)
            }
            None if ai_permissions_selection.is_some() => (ai_permissions_selection, "ai", None),
            None if learned.is_some() => (allowing_agent_option(params), "learned", None),
            None => (approved_option(params), "auto", None),
        };
        if self.permission_mode == PermissionMode::Ai {
            tracing::info!(
                tool = %signature.tool_name,
                decided_by,
                label,
                danger,
                allow_threshold,
                deny_threshold,
                ai_error,
                operation,
                risk_tags = ?risk_tags,
                cap,
                probabilities = ?probabilities,
                "AI permission decision"
            );
        }
        // Every choice a person makes, and every denial, is training data
        // for the model: allows the daemon made itself are not.
        let recorded = match decided_by {
            "console" => true,
            "ai" => matches!(&ai_permissions_decision, Some(Decision::Deny { .. })),
            _ => false,
        };
        if let Some(selected_option) = selected.clone().filter(|_| recorded)
            && !self.repository_id.is_empty()
        {
            // An unavailable model has no output.
            let output = ai_permissions_decision
                .as_ref()
                .filter(|decision| {
                    !matches!(
                        decision,
                        Decision::Unanswered {
                            reason: "unavailable",
                            ..
                        }
                    )
                })
                .map(|_| {
                    json!({"label": label, "danger": danger,
                       "allow_threshold": allow_threshold, "deny_threshold": deny_threshold,
                       "probabilities": probabilities, "operation": operation,
                       "risk_tags": risk_tags, "cap": cap, "ai_error": ai_error})
                });
            let level = match (decided_by, console_choice.as_deref()) {
                ("console", Some("command")) => "command",
                ("console", Some("family")) => "family",
                ("console", _) => "once",
                _ => "command",
            };
            self.sink
                .runtime
                .inner
                .store
                .record_learned_permission(ariadne_store::NewLearnedPermission {
                    repository_id: self.repository_id.clone(),
                    tool_name: signature.tool_name.clone(),
                    key: if level == "family" {
                        key.family.clone()
                    } else {
                        key.key.clone()
                    },
                    level: level.into(),
                    family: key.family.clone(),
                    risk_tags: request_tags.clone(),
                    scope: "repository".into(),
                    tool_call: params["toolCall"].clone(),
                    options: params.get("options").cloned().unwrap_or_default(),
                    selected_option,
                    target: self.permission_mode.as_str().to_string(),
                    output,
                })
                .await
                .map_err(|error| anyhow!("recording ACP permission choice: {error}"))?;
        }
        let outcome = selected.as_ref().map_or_else(
            || json!({"outcome": "cancelled"}),
            |option_id| json!({"outcome": "selected", "optionId": option_id}),
        );
        let learned_reply = learned.as_ref().filter(|_| decided_by == "learned");
        let reply = PermissionReplyDto {
            session_id,
            option_id: selected,
            console_option_id: console_choice,
            decided_by: decided_by.into(),
            label: label.map(str::to_string),
            danger,
            allow_threshold,
            deny_threshold,
            ai_error: ai_error.map(str::to_string),
            operation: operation.map(str::to_string),
            risk_tags: risk_tags.map(|tags| tags.into_iter().map(str::to_string).collect()),
            cap: cap.map(str::to_string),
            probabilities,
            learned_id: learned_reply.map(|row| row.id.clone()),
            learned_level: learned_reply.map(|row| row.level.clone()),
            learned_key: learned_reply.map(|row| row.key.clone()),
        };
        crate::metrics::record_permission(
            decided_by,
            permission_answer(reply.option_id.as_deref(), reply.label.as_deref(), params),
            metric_tool_name_of(&params["toolCall"]),
            requested_at.elapsed().as_secs_f64(),
        );
        self.sink.emit("permission.replied", json!(reply)).await;
        Ok(json!({"outcome": outcome}))
    }

    /// Whether this session orchestrates a goal that is in planning now.
    async fn goal_in_planning(&self) -> bool {
        let Some(goal_id) = &self.orchestrated_goal else {
            return false;
        };
        self.sink
            .runtime
            .inner
            .store
            .get_goal(goal_id)
            .await
            .is_ok_and(|goal| goal.status() == GoalStatus::Planning)
    }

    /// Whether `tool_name` is a tool of the MCP server the daemon passed at
    /// launch.
    fn is_ariadne_tool(&self, tool_name: &str) -> bool {
        self.ariadne_server
            .as_deref()
            .is_some_and(|server| names_server_tool(server, tool_name))
    }

    /// Answer a planning orchestrator's permission request with `selected`,
    /// in every repository permission mode (acp-runtime, "ExitPlanMode of a
    /// planning orchestrator"): the rejecting option for `ExitPlanMode`,
    /// because the user's approval is what ends plan mode, and the allowing
    /// option for an Ariadne tool. The request and the reply are recorded as
    /// every daemon answer is, decided by `plan`.
    async fn answer_in_planning(
        &self,
        params: &Value,
        session_id: Value,
        mut payload: Value,
        requested_at: Instant,
        selected: Option<String>,
    ) -> Value {
        let decided_by = "plan";
        payload["decided_by"] = json!(decided_by);
        payload["waiting"] = json!(false);
        self.end_text().await;
        self.sink.emit("permission_request", payload).await;
        let reply = PermissionReplyDto {
            session_id,
            option_id: selected.clone(),
            console_option_id: None,
            decided_by: decided_by.into(),
            label: None,
            danger: None,
            allow_threshold: None,
            deny_threshold: None,
            ai_error: None,
            operation: None,
            risk_tags: None,
            cap: None,
            probabilities: None,
            learned_id: None,
            learned_level: None,
            learned_key: None,
        };
        crate::metrics::record_permission(
            decided_by,
            permission_answer(selected.as_deref(), None, params),
            metric_tool_name_of(&params["toolCall"]),
            requested_at.elapsed().as_secs_f64(),
        );
        self.sink.emit("permission.replied", json!(reply)).await;
        let outcome = selected.map_or_else(
            || json!({"outcome": "cancelled"}),
            |option_id| json!({"outcome": "selected", "optionId": option_id}),
        );
        json!({"outcome": outcome})
    }

    /// Find an allowing command row, then a family row, whose risk tags hold
    /// every tag of the request. A
    /// request with no `rawInput` never matches one.
    async fn learned_allow(
        &self,
        signature: &PermissionSignature,
        key: &Key,
        request_tags: &[String],
    ) -> Option<ariadne_store::LearnedPermission> {
        if signature.raw_input.is_none() || self.repository_id.is_empty() {
            return None;
        }
        for (level, row_key) in [("command", &key.key), ("family", &key.family)] {
            if level == "family" && !key.family_safe {
                continue;
            }
            let row = self
                .sink
                .runtime
                .inner
                .store
                .find_learned_permission(&self.repository_id, &signature.tool_name, level, row_key)
                .await
                .ok()
                .flatten();
            if let Some(row) = row {
                let options = serde_json::from_str::<Value>(&row.options).unwrap_or_default();
                let row_tags =
                    serde_json::from_str::<Vec<String>>(&row.risk_tags).unwrap_or_default();
                if allowing_option(&json!({ "options": options }), &row.selected_option)
                    && request_tags.iter().all(|tag| row_tags.contains(tag))
                {
                    return Some(row);
                }
            }
        }
        None
    }

    /// Make the input path answer the permission request now visible to the
    /// console. There is one outstanding ACP request per session.
    fn begin_permission(&self) -> oneshot::Receiver<String> {
        let (sender, receiver) = oneshot::channel();
        *self.pending_permission.lock().expect("ACP permission lock") = Some(sender);
        receiver
    }

    /// Wait for the console answer after its request was published.
    async fn wait_for_permission(
        &self,
        choices: &Value,
        receiver: oneshot::Receiver<String>,
    ) -> Result<Option<String>> {
        let answer = receiver
            .await
            .map_err(|_| anyhow!("ACP permission answer channel closed"))?;
        Ok(permission_option(choices, &answer))
    }
}

/// Initialize, set the session up, pin the model and the effort, run the
/// initial prompt, then serve the agent — and whatever the console sends it —
/// until it exits.
async fn run_protocol(
    rpc: &mut Rpc,
    launch: &AcpLaunch,
    config: &LaunchConfig,
    prompts: QueueReceiver<QueuedPrompt>,
    switches: mpsc::UnboundedReceiver<Change>,
) -> Result<()> {
    if rpc.effects.is_some() {
        rpc.sink.effect = Some(crate::acp_recovery::Effect {
            seq: 0,
            source: "setup".into(),
            ordinal: Default::default(),
        });
    }
    let initialized = rpc.call("initialize", initialize()).await?;
    if initialized.protocol_version != ProtocolVersion::V1 {
        bail!("ACP agent did not negotiate protocol version 1");
    }

    rpc.login_methods = Arc::new(SessionLoginDto {
        methods: initialized
            .auth_methods
            .iter()
            .filter_map(|method| login_method(method, launch))
            .collect(),
    });
    let cwd = &launch.cwd;
    let capable = takes_system_prompt(&initialized);
    // The first prompt that goes with a system prompt records it as the
    // brief. A session with no record sends the brief of this launch.
    let delivered = match capable {
        true => recorded_brief(&rpc.sink).await?,
        false => None,
    };
    // The system prompt of a reopened session is the one it got before.
    let system_prompt = delivered
        .clone()
        .or_else(|| seat_brief_of(&config.system_prompt))
        .filter(|_| capable);
    let mut setup = session_setup(rpc, cwd, config, &initialized, system_prompt.as_deref()).await?;
    // Where the agent takes a system prompt, no turn carries the brief
    // (prompts-and-simplified-technical-english, "No copy in the turns of a
    // capable agent").
    if capable {
        if delivered.is_none() {
            rpc.system_brief = system_prompt;
        }
        rpc.seat_brief = None;
        rpc.brief = None;
    }
    let session_id = setup.session_id;
    let _ = rpc.sink.agent_session.set(session_id.clone());
    rpc.learn_prompt_capabilities(&initialized).await;
    rpc.learn_steering(&initialized).await;
    let (homes, internal, cwd_owned) = (
        rpc.sink.runtime.inner.transcripts.clone(),
        session_id.clone(),
        cwd.to_path_buf(),
    );
    let resumed = config.resume_session_id.is_some();
    let earlier_prompts = match resumed {
        true => rpc.sink.prompts_of(&session_id).await,
        false => 0,
    };
    let open = move |homes, internal: String, cwd: PathBuf| {
        let mut transcript = LaunchTranscript::open(homes, &internal, &cwd, resumed);
        transcript.follows(earlier_prompts);
        transcript
    };
    let baseline = rpc
        .effects
        .as_ref()
        .and_then(|_| rpc.sink.runtime.inner.places.as_ref())
        .map(|settings| {
            settings
                .home
                .join("relays")
                .join(format!("{}.transcript.json", rpc.sink.session_id))
        });
    if let Some(path) = baseline {
        let launch = rpc.sink.launch_id.clone();
        let transcript = tokio::task::spawn_blocking(move || -> Result<LaunchTranscript> {
            if path.exists() {
                let (saved_launch, transcript): (String, LaunchTranscript) =
                    serde_json::from_slice(&std::fs::read(&path)?)?;
                if saved_launch == launch {
                    return Ok(transcript);
                }
            }
            let transcript = open(homes, internal, cwd_owned);
            save_relay_metadata(&path, &(launch, &transcript))?;
            Ok(transcript)
        })
        .await
        .context("reading relay transcript baseline")??;
        let mut transcript = rpc.split_past_usage(transcript).await?;
        // What the daemon before learned at each turn's end was not saved.
        if rpc.sink.runs_antigravity().await {
            transcript.took_over(rpc.launch_usage);
        }
        rpc.sink.spend.read(transcript).await;
    } else if let Ok(transcript) =
        tokio::task::spawn_blocking(move || open(homes, internal, cwd_owned)).await
    {
        rpc.sink.spend.read(transcript).await;
    }
    let mut options = setup.config_options;
    if !rpc.on_gateway {
        options = pin_launch(
            rpc,
            &session_id,
            options,
            &["model"],
            &["model"],
            ("model", &config.model),
            config.pin_required,
        )
        .await?;
    }
    if let Some(effort) = &config.effort
        && !rpc.on_gateway
    {
        options = pin_launch(
            rpc,
            &session_id,
            options,
            &["thought_level"],
            &["effort", "reasoning", "thought_level"],
            ("effort", effort),
            config.pin_required,
        )
        .await?;
    }
    if rpc.default_mode {
        options = enter_default_mode(rpc, &session_id, options, setup.modes.as_mut()).await?;
    }
    if config.plan_mode {
        options = enter_plan_mode(rpc, &session_id, options, setup.modes.as_ref()).await;
    }
    // The launch's display state starts from what the session opened with,
    // after the pins and the plan mode (acp-runtime, "Opening state of a
    // launch"). A mode change the agent reported meanwhile is newer than the
    // answer, unless the daemon set `plan` after it. A reconnect replays setup
    // answers that the state has moved past, so it writes nothing.
    let planning = matches!(
        rpc.outbound
            .plan_mode
            .lock()
            .expect("ACP plan mode lock")
            .as_ref(),
        Some(ModeOffer {
            switch: ModeSwitch::SessionMode,
            ..
        })
    );
    let modes = setup
        .modes
        .as_ref()
        .map(|modes| ariadne_store::SessionModes {
            current_id: Some(match planning {
                true => PLAN_MODE.to_string(),
                false => modes.current_mode_id.0.to_string(),
            }),
            available: modes
                .available_modes
                .iter()
                .map(|mode| serde_json::to_value(mode).expect("an ACP mode is JSON"))
                .collect(),
        });
    let opened_with = option_values(&options);
    if !rpc.reconnected {
        rpc.sink
            .update_display(&json!(session_id), &["mode", "config_options"], |state| {
                let reported = state.mode.take().and_then(|mode| mode.current_id);
                state.mode = modes.map(|mut modes| {
                    if !planning && reported.is_some() {
                        modes.current_id = reported;
                    }
                    modes
                });
                state.config_options = opened_with;
            })
            .await;
    }
    // The user can approve the plan while the launch is under way. The
    // approval then found no plan mode to end.
    if config.plan_mode && planning_ended(&rpc.sink).await {
        rpc.sink.runtime.end_plan_mode(&rpc.sink.session_id);
    }

    rpc.sink
        .runtime
        .report_setup(&rpc.sink.session_id, Setup::Ready);
    rpc.sink
        .emit("session_start", json!({"session_id": session_id}))
        .await;
    if let Some(prompt) = config.initial_prompt.as_deref() {
        let mut prompt = rpc
            .active_turn
            .as_ref()
            .map(|turn| turn.prompt.clone())
            .unwrap_or_else(|| Prompt {
                text: prompt.to_string(),
                attachments: Vec::new(),
                source: PromptSource::Daemon,
                delivery: None,
                kind: None,
                queued: None,
            });
        if rpc.active_turn.is_none()
            && let Some(goal) = &launch.orchestrated_goal
            && rpc
                .sink
                .runtime
                .inner
                .store
                .claim_goal_title_briefing(goal, &rpc.sink.session_id)
                .await?
        {
            prompt.text.insert_str(
                0,
                &format!("{}\n\n", crate::agents::prompts::SET_TITLE_INSTRUCTION),
            );
            prompt.delivery = Some(Delivery::GoalTitle(goal.clone()));
        }
        if let Some(delivery) = &prompt.delivery {
            rpc.in_flight.claim(delivery.clone());
        }
        let review = rpc.active_review.take();
        prompt_once(rpc, &session_id, &prompt, review).await?;
        rpc.in_flight.settle();
    } else {
        rpc.active_review.take();
    }
    serve_with_input(rpc, &session_id, prompts, switches, options).await
}

/// Serve the agent until it exits: the turn is over, and the agent stays up
/// for the next one the way a TUI stays at its prompt. What ends this is the
/// agent closing its stdout — its own exit, or the kill.
///
/// Console input is the other thing that can start a turn here, alongside the
/// agent's own notifications: a prompt queued while one was running waits in
/// `prompts` for this loop to come back around, and is sent the moment it
/// does. Only one turn is ever in flight — `prompt_once` does not return
/// until the agent's response does — so nothing here is sent while another
/// `session/prompt` is outstanding. A message sent now that no turn took goes
/// out before the queue (acp-runtime, "Message that its turn did not take"). A
/// prompt that carries an agent message is claimed before it goes out, and
/// skipped where the claim fails.
async fn serve_with_input(
    rpc: &mut Rpc,
    session_id: &str,
    mut prompts: QueueReceiver<QueuedPrompt>,
    mut switches: mpsc::UnboundedReceiver<Change>,
    mut options: Vec<v1::SessionConfigOption>,
) -> Result<()> {
    // Once the console side is gone there is nothing left to queue, but the
    // agent may still have plenty to say — the branch is dropped rather than
    // polled into a busy loop of immediate `None`s. An agent being killed
    // starts nothing more either.
    let mut console_open = true;
    let mut switches_open = true;
    let closing = rpc.closing.clone();
    // A choice that was pending when an earlier daemon let go of this agent
    // went with that daemon's queue.
    if rpc.reconnected {
        rpc.sink
            .update_display(&json!(session_id), &["choices"], |state| {
                state.choices.retain(|choice| choice.error.is_some());
            })
            .await;
    }
    loop {
        tokio::select! {
            biased;
            change = switches.recv(), if switches_open && !closing.load(Ordering::SeqCst) => {
                match change {
                    Some(Change::Pin(change)) => {
                        rpc.answered_options = None;
                        let result = async {
                            options = set_pinned_option(rpc, session_id, options.clone(), &["model"], &["model"], "model", &change.model).await?;
                            if let Some(effort) = &change.effort {
                                options = set_pinned_option(rpc, session_id, options.clone(), &["thought_level"], &["effort", "reasoning", "thought_level"], "effort", effort).await?;
                            }
                            Ok(())
                        }.await;
                        // A new model reads the seat brief again, where
                        // the agent takes it in a turn.
                        if result.is_ok() {
                            rpc.brief = rpc.seat_brief.clone();
                        }
                        // Only an answer the agent gave moves the options,
                        // and it moves them whatever the daemon's own copy
                        // holds: a refused switch leaves the ones it reported.
                        if let Some(answered) = rpc.answered_options.take() {
                            let switched = option_values(&answered);
                            rpc.sink
                                .update_display(&json!(session_id), &["config_options"], |state| {
                                    state.config_options = switched;
                                })
                                .await;
                        }
                        let _ = change.done.send(result);
                    }
                    Some(Change::Choice(choice)) => {
                        apply_choice(rpc, session_id, &mut options, choice).await;
                    }
                    None => switches_open = false,
                }
            }
            prompt = Rpc::next_prompt(&mut rpc.first, &mut prompts), if console_open && !closing.load(Ordering::SeqCst) => {
                match prompt {
                    Some(QueuedPrompt { mut prompt, work: _work, review }) => {
                        if !claim_message(rpc, &mut prompt).await {
                            continue;
                        }
                        // A failed turn leaves its claim to the driver, which
                        // gives it back where the prompt was never written.
                        prompt_once(rpc, session_id, &prompt, review).await?;
                        rpc.in_flight.settle();
                    }
                    None => console_open = false,
                }
            }
            () = rpc.connection.incoming_closed() => return Ok(()),
            // A line of an ended turn can arrive late
            // (http-api-event-stream-and-usage, "Last read of a turn").
            () = tokio::time::sleep(rpc.sink.runtime.inner.timeouts.transcript_poll),
                if rpc.sink.spend.transcript_says(LaunchTranscript::owes_lines) =>
            {
                rpc.sink.record_spend(None).await;
            }
        }
    }
}

/// The config options as the agent last reported them.
fn reported_options(state: &ariadne_store::SessionDisplayState) -> Vec<v1::SessionConfigOption> {
    state
        .config_options
        .iter()
        .filter_map(|option| serde_json::from_value(option.clone()).ok())
        .collect()
}

/// Move the session mode to the value of the option of category `mode`: an
/// agent may report a new mode in that option alone.
fn follow_mode_option(state: &mut ariadne_store::SessionDisplayState) {
    let options = reported_options(state);
    let Some(value) = find_config_option(&options, &["mode"], &[]).and_then(current_value) else {
        return;
    };
    if offers_mode(state, value)
        && let Some(modes) = &mut state.mode
    {
        modes.current_id = Some(value.to_string());
    }
}

/// Whether the ACP session modes hold `value`.
fn offers_mode(state: &ariadne_store::SessionDisplayState, value: &str) -> bool {
    state
        .mode
        .as_ref()
        .is_some_and(|modes| modes.available.iter().any(|mode| mode["id"] == *value))
}

/// The config option a choice sets: the one of `option_id`, else for the
/// mode the option of category `mode` that offers `value`. A mode with no
/// such option is an ACP session mode.
fn chosen_option<'a>(
    options: &'a [v1::SessionConfigOption],
    option_id: Option<&str>,
    value: &str,
) -> Option<&'a v1::SessionConfigOption> {
    match option_id {
        Some(id) => options.iter().find(|option| option.id.0.as_ref() == id),
        None => find_config_option(options, &["mode"], &[])
            .filter(|option| select_values(option).contains(&value)),
    }
}

/// Send a user's choice to the agent and record how it ended (acp-runtime,
/// "Confirmed choice"): a confirmed one leaves the pending choices and shows as
/// the current value, and a refused one stays with its reason beside the old
/// value.
async fn apply_choice(
    rpc: &mut Rpc,
    session_id: &str,
    options: &mut Vec<v1::SessionConfigOption>,
    choice: ariadne_store::SessionChoice,
) {
    let state = match rpc
        .sink
        .runtime
        .inner
        .store
        .session_display_state(&rpc.sink.session_id)
        .await
    {
        Ok(state) => state,
        Err(error) => {
            tracing::warn!(session = %rpc.sink.session_id, %error, "reading the choice's options failed");
            return;
        }
    };
    // An empty list is what the agent reports too: it dropped every option.
    *options = reported_options(&state);
    let value = choice.value.clone();
    let chosen = chosen_option(options, choice.option_id.as_deref(), &value);
    // An option can change while its choice waits, its values or its type.
    let gone = chosen.is_some_and(|option| !offered_values(option).contains(&value.as_str()));
    let option = chosen.map(|option| {
        let asked = match option.kind {
            v1::SessionConfigKind::Boolean(_) => {
                v1::SessionConfigOptionValue::boolean(value == "true")
            }
            _ => v1::SessionConfigOptionValue::value_id(value.clone()),
        };
        (option.id.clone(), option.category.clone(), asked)
    });
    let is_mode = choice.option_id.is_none()
        || matches!(
            option,
            Some((_, Some(v1::SessionConfigOptionCategory::Mode), _))
        );
    let is_model = matches!(
        option,
        Some((_, Some(v1::SessionConfigOptionCategory::Model), _))
    );
    let mut answered = None;
    let result = match option {
        Some(_) if gone => Err(anyhow!("the agent no longer offers this value")),
        Some((config_id, _, asked)) => {
            let request = v1::SetSessionConfigOptionRequest::new(
                session_id.to_string(),
                config_id.clone(),
                asked,
            );
            match rpc.call("session/set_config_option", request).await {
                Ok(response) => {
                    if !response.config_options.is_empty() {
                        answered = Some(option_values(&response.config_options));
                        *options = response.config_options;
                    }
                    let held = options.iter().find(|held| held.id == config_id);
                    match held.and_then(|held| Some((held, settled_value(held)?))) {
                        Some((held, settled))
                            if settled != value && !respelled(held, &value, settled) =>
                        {
                            Err(anyhow!(
                                "the agent kept `{settled}` when asked for `{value}`"
                            ))
                        }
                        _ => Ok(()),
                    }
                }
                Err(error) => Err(error),
            }
        }
        // An option can go while its choice waits, as an effort does with a
        // model that has none. Its value is no mode.
        None if choice.option_id.is_some() => {
            Err(anyhow!("the agent no longer offers this option"))
        }
        None if offers_mode(&state, &value) => {
            let request = v1::SetSessionModeRequest::new(session_id.to_string(), value.clone());
            rpc.call("session/set_mode", request).await.map(|_| ())
        }
        None => Err(anyhow!("the agent no longer offers this mode")),
    };
    if result.is_ok() {
        // The user's mode stands after the plan is approved too.
        if is_mode {
            rpc.outbound
                .plan_mode
                .lock()
                .expect("ACP plan mode lock")
                .take();
        }
        // A new model reads the seat brief again, as after a switch.
        if is_model {
            rpc.brief = rpc.seat_brief.clone();
        }
    }
    rpc.sink
        .update_display(
            &json!(session_id),
            &["choices", "config_options", "mode"],
            |state| {
                if let Some(answered) = answered {
                    state.config_options = answered;
                }
                match result {
                    Ok(()) => {
                        state.choices.retain(|held| held.id != choice.id);
                        if is_mode
                            && offers_mode(state, &value)
                            && let Some(modes) = &mut state.mode
                        {
                            modes.current_id = Some(value);
                        }
                    }
                    Err(error) => {
                        if let Some(held) =
                            state.choices.iter_mut().find(|held| held.id == choice.id)
                        {
                            held.error = Some(rpc.sink.without_key(format!("{error:#}")));
                        }
                    }
                }
            },
        )
        .await;
}

/// Claim the delivery a prompt carries, right before the prompt goes out
/// (pull-requests). Answers whether the prompt goes out. A prompt that carries
/// no delivery always does. One whose delivery is claimed already does not: the
/// agent has that text, and the prompt would say it twice. A pull request's
/// news is claimed by writing its told marks.
async fn claim_message(rpc: &Rpc, prompt: &mut Prompt) -> bool {
    let Some(delivery) = &prompt.delivery else {
        return true;
    };
    let sink = &rpc.sink;
    // A goal's attention stays on the queue's ledger for the whole of its
    // turn, and comes off it in `prompt_once` once the turn has confirmed
    // it: what keeps a pass from queuing the same situation again is that
    // ledger, since the store says nothing about it until the turn ends,
    // and the session row still reads idle until the turn's first event
    // lands. Taken off here, a pass in that gap queued it a second time,
    // behind this turn, and the orchestrator heard the same failure twice.
    // Every other delivery is claimed in the store right here, so a second
    // hand-over of it is refused there, and its key comes off now so a
    // later hand-over may queue it again.
    if !matches!(delivery, Delivery::GoalAttention { .. }) {
        sink.runtime
            .dequeue_message(&sink.session_id, &sink.launch_id, &delivery.key());
    }
    let store = &sink.runtime.inner.store;
    let claimed = match delivery {
        Delivery::Step(id) => match store
            .claim_agent_step_briefing(id, Some(&sink.session_id))
            .await
        {
            Ok(Some(true)) => {
                let delivery = Delivery::StepTitle(id.clone());
                prompt.text.insert_str(
                    0,
                    &format!("{}\n\n", crate::agents::prompts::SET_TITLE_INSTRUCTION),
                );
                prompt.delivery = Some(delivery.clone());
                rpc.in_flight.claim(delivery);
                return true;
            }
            Ok(claim) => Ok(claim.is_some()),
            Err(error) => Err(error),
        },
        // Title claims come from delivery or from the relay's recovered turn.
        Delivery::StepTitle(_) | Delivery::GoalTitle(_) | Delivery::Post(_) => Ok(true),
        Delivery::PullRequestNews(news) => {
            store
                .claim_pull_request_news_for_seat(
                    &news.pull_request_id,
                    &news.comment_ids,
                    &news.before,
                    &news.told,
                    news.reviewer,
                )
                .await
        }
        // A retry notice is claimed in the store as its prompt goes out, so
        // a stale read of it queues a prompt that is skipped here.
        Delivery::RetryNotice(id) => store.claim_retry_notice(id).await,
        Delivery::PlanNotice(goal_id) => store.claim_plan_notice(goal_id).await,
        // Nothing to claim ahead of the send: the queue's ledger above keeps
        // this situation from being queued twice, and what this delivery
        // confirms is written only once its own turn ends (`prompt_once`),
        // never before.
        Delivery::GoalAttention { .. } => Ok(true),
    };
    match claimed {
        Ok(true) => {
            rpc.in_flight.claim(delivery.clone());
            true
        }
        // A message a read took first is routine. A column entry is not: it
        // is briefed once, and the agent whose briefing went elsewhere has
        // nothing else to start from.
        Ok(false) if matches!(delivery, Delivery::Step(_)) => {
            tracing::warn!(session = %sink.session_id, delivery = %delivery.key(), "the column entry was briefed first, or is no longer current; its briefing is skipped");
            false
        }
        Ok(false) => {
            tracing::debug!(session = %sink.session_id, delivery = %delivery.key(), "the delivery was taken first, or its news is stale; its prompt is skipped");
            false
        }
        // Unclaimed, so the next scheduler pass hands it again.
        Err(error) => {
            tracing::warn!(session = %sink.session_id, delivery = %delivery.key(), error = %format!("{error:#}"), "claiming the delivery failed");
            false
        }
    }
}

/// The seats of one owner, held by a switch ([`AcpRuntime::hold_seats`]).
/// Every pass that ran in the meantime left the seats alone, so letting go
/// wakes one, also where the switch failed or its caller went away.
pub(crate) struct SeatHold {
    held: Option<tokio::sync::OwnedMutexGuard<()>>,
    wake: Option<(mpsc::UnboundedSender<SchedEvent>, SchedEvent)>,
}

impl Drop for SeatHold {
    fn drop(&mut self) {
        // Let go first: the pass this wakes takes the seats itself.
        self.held.take();
        if let Some((scheduler, event)) = self.wake.take() {
            let _ = scheduler.send(event);
        }
    }
}

/// The delivery whose prompt is going out, and whether that prompt was
/// written. It lives outside the protocol, so the driver still reads it after
/// a failed write or a kill took the protocol down.
#[derive(Clone, Default)]
struct MessageInFlight {
    claimed: Arc<Mutex<Option<Delivery>>>,
    writes: PromptWrites,
}

impl MessageInFlight {
    /// The driver claimed this delivery, and its prompt goes out next.
    fn claim(&self, delivery: Delivery) {
        self.writes.reset();
        *self.claimed.lock().expect("message in flight lock") = Some(delivery);
    }

    /// The prompt's turn ended: the agent had the text.
    fn settle(&self) {
        self.claimed.lock().expect("message in flight lock").take();
    }

    /// The claimed delivery whose prompt the agent's stdin never took whole.
    /// A prompt that was written keeps its claim, whatever came after: the
    /// agent may have read it.
    fn unwritten(&self) -> Option<Delivery> {
        let claimed = self
            .claimed
            .lock()
            .expect("message in flight lock")
            .take()?;
        (!self.writes.written()).then_some(claimed)
    }
}

/// What the daemon tells an agent it is, on `initialize`.
///
/// It reads and writes the worktree itself rather than through the agent, and
/// runs no terminal for it. Its session extensions are the config options
/// that carry the model and effort pins, and the notices and compactions it
/// stores for the trajectory (acp-runtime, "Session state of an agent"). It
/// asks for no compaction: the agent compacts its own conversation and reports
/// it.
///
/// It understands subagents (acp-runtime): `subagents: {}` asks the agent to
/// announce each child and send the child's updates under the child's own
/// session id. It stores plans by id: `plan: {}` asks for `plan_update` and
/// `plan_removed`. The SDK models both fields only behind its unstable
/// features, so they are added to the request's JSON.
fn initialize() -> RawInitialize {
    let capabilities = v1::ClientCapabilities::new()
        .terminal(false)
        .auth(v1::AuthCapabilities::new().terminal(true))
        .session(
            v1::ClientSessionCapabilities::new()
                .config_options(
                    v1::SessionConfigOptionsCapabilities::new()
                        .boolean(v1::BooleanConfigOptionCapabilities::new()),
                )
                .notices(v1::NoticeCapabilities::new())
                .compaction(v1::CompactionCapabilities::new()),
        )
        // Form mode only: a person answers each question in a console.
        .elicitation(
            v1::ElicitationCapabilities::new().form(v1::ElicitationFormCapabilities::new()),
        );
    let request = v1::InitializeRequest::new(ProtocolVersion::V1)
        .client_capabilities(capabilities)
        .client_info(v1::Implementation::new(
            "ariadne",
            env!("CARGO_PKG_VERSION"),
        ));
    let mut params = serde_json::to_value(request).expect("an initialize request is JSON");
    params["clientCapabilities"]["subagents"] = json!({});
    params["clientCapabilities"]["plan"] = json!({});
    params["clientCapabilities"]["_meta"]["terminal-auth"] = json!(true);
    RawInitialize(params)
}

/// `initialize`, as the JSON [`initialize`] builds, answered with the SDK's
/// typed response.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, JsonRpcRequest)]
#[request(method = "initialize", response = v1::InitializeResponse)]
#[serde(transparent)]
struct RawInitialize(Value);

/// Use the launch's argv for ACP terminal methods. Older agents give a
/// separate command in their method metadata.
fn login_method(method: &v1::AuthMethod, launch: &AcpLaunch) -> Option<LoginMethodDto> {
    use crate::launcher::shell_quote;

    let (id, name, description, command) = match method {
        v1::AuthMethod::Terminal(method) => (
            &method.id,
            &method.name,
            &method.description,
            Some(login_command(
                std::iter::once(&launch.program)
                    .chain(&launch.args)
                    .chain(&method.args)
                    .map(|arg| shell_quote(arg)),
                // The method's own value wins over the same name.
                launch
                    .agent_env
                    .iter()
                    .chain(&method.env)
                    .map(|(key, value)| (key.as_str(), value.as_str())),
            )),
        ),
        v1::AuthMethod::Agent(method) => {
            let legacy = method
                .meta
                .as_ref()
                .and_then(|meta| meta.get("terminal-auth"));
            let command = legacy.and_then(|legacy| {
                let program = legacy.get("command")?.as_str()?;
                let args = legacy["args"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str);
                let env = legacy["env"]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .filter_map(|(key, value)| Some((key.as_str(), value.as_str()?)));
                Some(login_command(
                    std::iter::once(program).chain(args).map(shell_quote),
                    env,
                ))
            });
            (&method.id, &method.name, &method.description, command)
        }
        _ => return None,
    };
    Some(LoginMethodDto {
        id: id.0.to_string(),
        name: name.clone(),
        description: description.clone(),
        kind: if command.is_some() {
            LoginMethodKind::Terminal
        } else {
            LoginMethodKind::Agent
        },
        command,
    })
}

fn login_command<'a>(
    argv: impl IntoIterator<Item = String>,
    env: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> String {
    use crate::launcher::shell_quote;

    let env: BTreeMap<_, _> = env.into_iter().collect();
    let mut command = Vec::new();
    if !env.is_empty() {
        command.push("env --".into());
        command.extend(
            env.into_iter()
                .map(|(key, value)| shell_quote(&format!("{key}={value}"))),
        );
    }
    command.extend(argv);
    command.join(" ")
}

/// One typed ACP request as the `params` object the transport sends.
///
/// The SDK's request types serialize to exactly the protocol's shape, so this
/// is where a typed value becomes wire JSON and the only place the two meet.
pub(crate) fn to_params<T: serde::Serialize>(request: &T) -> Result<Value> {
    serde_json::to_value(request).context("building an ACP request")
}

/// A session the agent opened, however it was opened: the id it runs under
/// and the options it offers, which is all a launch reads off the answer.
struct OpenedSession {
    session_id: String,
    config_options: Vec<v1::SessionConfigOption>,
    /// The ACP session modes, where the agent offers them.
    modes: Option<v1::SessionModeState>,
}

async fn session_setup(
    rpc: &mut Rpc,
    cwd: &Path,
    config: &LaunchConfig,
    initialized: &v1::InitializeResponse,
    system_prompt: Option<&str>,
) -> Result<OpenedSession> {
    let mcp_servers = crate::acp_schema::mcp_servers(config);
    let system_prompt = system_prompt
        .map(|brief| v1::SystemPrompt::new(vec![v1::ContentBlock::from(brief.to_string())]));
    let Some(session_id) = &config.resume_session_id else {
        let request = v1::NewSessionRequest::new(cwd)
            .mcp_servers(mcp_servers)
            .system_prompt(system_prompt);
        let opened = rpc.call("session/new", request).await?;
        return Ok(OpenedSession {
            session_id: opened.session_id.to_string(),
            config_options: opened.config_options.unwrap_or_default(),
            modes: opened.modes,
        });
    };
    // A resumed conversation is reopened the way the agent says it can be.
    // `session/resume` is the one to ask for: it puts the agent back at its
    // prompt. `session/load` replays the whole conversation on the way in,
    // which every update of costs an event, so it is the fallback and not
    // the choice.
    let capabilities = &initialized.agent_capabilities;
    // Neither answer carries the id it reopened: it is the one that was
    // asked for, and every caller reads one off the result.
    let (config_options, modes) = if capabilities.session_capabilities.resume.is_some() {
        let request = v1::ResumeSessionRequest::new(session_id.clone(), cwd)
            .mcp_servers(mcp_servers)
            .system_prompt(system_prompt);
        let resumed = rpc.call("session/resume", request).await?;
        (resumed.config_options, resumed.modes)
    } else if capabilities.load_session {
        let request = v1::LoadSessionRequest::new(session_id.clone(), cwd)
            .mcp_servers(mcp_servers)
            .system_prompt(system_prompt);
        let loaded = rpc.call("session/load", request).await?;
        (loaded.config_options, loaded.modes)
    } else {
        bail!("ACP agent supports neither session/resume nor session/load")
    };
    Ok(OpenedSession {
        session_id: session_id.clone(),
        config_options: config_options.unwrap_or_default(),
        modes,
    })
}

/// Each config option as the JSON the protocol sends.
fn option_values(options: &[v1::SessionConfigOption]) -> Vec<Value> {
    options
        .iter()
        .map(|option| serde_json::to_value(option).expect("an ACP config option is JSON"))
        .collect()
}

/// Pin one option of a launch, or carry on without it where the pin is not
/// `required`.
///
/// A launch whose pin does not land — the agent offers no such option,
/// refuses the value, fails the call, or settles on another value — runs on
/// whatever the agent runs: its own default, or what the resumed
/// conversation ran on. A `session.pin_fallback` event names the pin and what
/// the agent runs instead. The row keeps the pin, so the next launch asks for
/// it again.
///
/// A `required` pin that does not land is the error of the launch instead.
async fn pin_launch(
    rpc: &mut Rpc,
    session_id: &str,
    options: Vec<v1::SessionConfigOption>,
    categories: &[&str],
    names: &[&str],
    (label, value): (&str, &str),
    required: bool,
) -> Result<Vec<v1::SessionConfigOption>> {
    let Unpinned { options, error } =
        match set_pinned_option(rpc, session_id, options, categories, names, label, value).await {
            Ok(options) => return Ok(options),
            Err(unpinned) => unpinned,
        };
    if required {
        // A new error: the driver reports a protocol error in the agent's
        // words alone, which name neither the option nor the value.
        let why = format!("the agent does not run the {label} `{value}`: {error:#}");
        let why = rpc.sink.without_key(why);
        rpc.sink
            .runtime
            .report_setup(&rpc.sink.session_id, Setup::PinRefused(why.clone()));
        bail!(why);
    }
    let running = find_config_option(&options, categories, names)
        .and_then(current_value)
        .map(str::to_string);
    let error = rpc.sink.without_key(format!("{error:#}"));
    tracing::warn!(session = %rpc.sink.session_id, label, value, ?running, %error, "a pin did not land, running on the agent's own");
    rpc.sink
        .emit(
            "session.pin_fallback",
            json!({
                "session_id": session_id,
                "option": label,
                "asked": value,
                "running": running,
                "error": error,
            }),
        )
        .await;
    Ok(options)
}

/// A pin that did not land, and the options as the agent last reported
/// them: what a launch carries on from. Where the pin must land — a switch —
/// it is the error alone.
#[derive(Debug)]
struct Unpinned {
    options: Vec<v1::SessionConfigOption>,
    error: anyhow::Error,
}

impl std::fmt::Display for Unpinned {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:#}", self.error)
    }
}

impl std::error::Error for Unpinned {}

async fn set_pinned_option(
    rpc: &mut Rpc,
    session_id: &str,
    options: Vec<v1::SessionConfigOption>,
    categories: &[&str],
    names: &[&str],
    label: &str,
    value: &str,
) -> std::result::Result<Vec<v1::SessionConfigOption>, Unpinned> {
    let Some(option) = find_config_option(&options, categories, names) else {
        let error = anyhow!("ACP agent did not offer a {label} configuration option");
        return Err(Unpinned { options, error });
    };
    let config_id = option.id.clone();
    // The value rides flattened into the request, which is what puts a
    // select option's id at `value` and a boolean's `type` beside it.
    let request = v1::SetSessionConfigOptionRequest::new(
        session_id.to_string(),
        config_id,
        v1::SessionConfigOptionValue::value_id(value.to_string()),
    );
    let response = match rpc
        .call("session/set_config_option", request)
        .await
        .with_context(|| format!("setting ACP {label} to `{value}`"))
    {
        Ok(response) => response,
        Err(error) => return Err(Unpinned { options, error }),
    };
    let options = match response.config_options.is_empty() {
        true => options,
        false => {
            rpc.answered_options = Some(response.config_options.clone());
            response.config_options
        }
    };
    // An agent that took the option answers with it set. One that did not —
    // it read the value and made nothing of it — answers the same way, and
    // the session would run on the agent's own model at the agent's own
    // effort while Ariadne believed it was pinned. It is an error instead,
    // so a pin that does not land is heard about rather than paid for.
    let option = find_config_option(&options, categories, names);
    match option.and_then(current_value) {
        Some(settled) if settled == value => Ok(options),
        Some(settled) if option.is_some_and(|option| respelled(option, value, settled)) => {
            Ok(options)
        }
        Some(settled) => {
            let error = anyhow!("ACP agent kept {label} on `{settled}` when asked for `{value}`");
            Err(Unpinned { options, error })
        }
        // Nothing to check against: an agent that reports no current value
        // is taken at its word, as it was before this was checked at all.
        None => Ok(options),
    }
}

/// Whether `settled` is `asked` under the spelling the agent offers it by
/// now: the same id without its context hint (`claude-fable-5-1` for
/// `claude-fable-5-1[1m]`), on an option that no longer offers `asked` at all.
///
/// Claude's agent lists a model without the hint on a resumed conversation
/// that it lists with the hint on a new one — the same row of its picker,
/// under another id — and settles a pin of the hinted id on that row. Where
/// the hinted id is still offered beside the bare one, the bare one is a
/// smaller context window, and a pin that lands on it did not land.
fn respelled(option: &v1::SessionConfigOption, asked: &str, settled: &str) -> bool {
    let unhinted = asked
        .strip_suffix(']')
        .and_then(|rest| rest.rsplit_once('['))
        .map(|(model, _)| model);
    unhinted == Some(settled) && !select_values(option).contains(&asked)
}

/// Every value a select option offers, across its groups.
fn select_values(option: &v1::SessionConfigOption) -> Vec<&str> {
    let v1::SessionConfigKind::Select(select) = &option.kind else {
        return Vec::new();
    };
    match &select.options {
        v1::SessionConfigSelectOptions::Ungrouped(options) => {
            options.iter().map(|o| o.value.0.as_ref()).collect()
        }
        v1::SessionConfigSelectOptions::Grouped(groups) => groups
            .iter()
            .flat_map(|group| group.options.iter())
            .map(|o| o.value.0.as_ref())
            .collect(),
        _ => Vec::new(),
    }
}

/// Every value a user may choose for an option: a boolean one takes `true`
/// and `false`.
fn offered_values(option: &v1::SessionConfigOption) -> Vec<&str> {
    match option.kind {
        v1::SessionConfigKind::Boolean(_) => vec!["true", "false"],
        _ => select_values(option),
    }
}

/// What an option is set to, a boolean one as `true` or `false`.
fn settled_value(option: &v1::SessionConfigOption) -> Option<&str> {
    match &option.kind {
        v1::SessionConfigKind::Boolean(boolean) => Some(if boolean.current_value {
            "true"
        } else {
            "false"
        }),
        _ => current_value(option),
    }
}

/// What a select option is set to. A boolean one has no id to compare, and
/// neither pin Ariadne sets is one.
pub(crate) fn current_value(option: &v1::SessionConfigOption) -> Option<&str> {
    match &option.kind {
        v1::SessionConfigKind::Select(select) => Some(select.current_value.0.as_ref()),
        _ => None,
    }
}

/// Find a session configuration option by its ACP category, then by the
/// identifying names agents used before categories were consistently set.
pub(crate) fn find_config_option<'a>(
    options: &'a [v1::SessionConfigOption],
    categories: &[&str],
    names: &[&str],
) -> Option<&'a v1::SessionConfigOption> {
    options
        .iter()
        .find(|option| {
            option
                .category
                .as_ref()
                .is_some_and(|category| categories.contains(&category_name(category)))
        })
        .or_else(|| {
            options.iter().find(|option| {
                [option.id.0.as_ref(), option.name.as_str()]
                    .into_iter()
                    .any(|candidate| {
                        names
                            .iter()
                            .any(|name| candidate.eq_ignore_ascii_case(name))
                    })
            })
        })
}

/// A category as the protocol spells it. One the SDK does not name is an
/// `Other` carrying the agent's own word for it, which is compared as it
/// came.
fn category_name(category: &v1::SessionConfigOptionCategory) -> &str {
    use v1::SessionConfigOptionCategory as C;
    match category {
        C::Mode => "mode",
        C::Model => "model",
        C::ModelConfig => "model_config",
        C::ThoughtLevel => "thought_level",
        C::Other(name) => name,
        _ => "",
    }
}

/// Whether `tool_name` is `mcp__<server>__<tool>`, with `<tool>` holding no
/// `__`: a tool of another server whose name only starts the same way has a
/// further `__` in the rest (acp-runtime, "Name of an Ariadne tool").
fn names_server_tool(server: &str, tool_name: &str) -> bool {
    tool_name
        .strip_prefix("mcp__")
        .and_then(|rest| rest.strip_prefix(server))
        .and_then(|rest| rest.strip_prefix("__"))
        .is_some_and(|tool| !tool.is_empty() && !tool.contains("__"))
}

/// The id of the mode in which Claude's agent asks for each permission.
const DEFAULT_MODE: &str = "default";

/// The id of the mode an orchestrator plans in (acp-runtime, "Detection of plan
/// mode").
const PLAN_MODE: &str = "plan";

/// The tool an agent calls to leave its plan mode. A planning orchestrator
/// leaves it when the user approves the plan instead (acp-runtime,
/// "ExitPlanMode of a planning orchestrator").
const EXIT_PLAN_MODE: &str = "ExitPlanMode";

/// How an agent offers a mode, and so how the daemon sets it.
#[derive(Debug, Clone, PartialEq)]
enum ModeSwitch {
    /// A session configuration option of category `mode`, by its id.
    ConfigOption(String),
    /// An ACP session mode, set with `session/set_mode`.
    SessionMode,
}

/// A mode an agent offers: how it is set, the mode the session runs in now,
/// and every mode the agent offers.
#[derive(Debug, Clone, PartialEq)]
struct ModeOffer {
    switch: ModeSwitch,
    before: Option<String>,
    offered: Vec<String>,
    /// The agent's own id of the session the mode was set on.
    agent_session: String,
}

impl ModeOffer {
    /// The mode the session goes back to once planning ends: the one it ran
    /// in before the daemon set `plan`. Where that is unknown or is `plan`
    /// itself, `default`, else the first offered mode that is not `plan`.
    fn mode_after(&self) -> Option<String> {
        self.before
            .clone()
            .filter(|mode| mode != PLAN_MODE)
            .or_else(|| {
                self.offered
                    .iter()
                    .find(|mode| *mode == "default")
                    .or_else(|| self.offered.iter().find(|mode| *mode != PLAN_MODE))
                    .cloned()
            })
    }
}

/// The mode `wanted`, if the agent offers it: a configuration option of
/// category `mode` with that value, else an ACP session mode with that id.
/// Codex offers no `plan` either way, and runs as it always has.
fn mode_offer(
    options: &[v1::SessionConfigOption],
    modes: Option<&v1::SessionModeState>,
    agent_session: &str,
    wanted: &str,
) -> Option<ModeOffer> {
    if let Some(option) = find_config_option(options, &["mode"], &[]) {
        let offered: Vec<String> = select_values(option)
            .into_iter()
            .map(str::to_string)
            .collect();
        if offered.iter().any(|mode| mode == wanted) {
            return Some(ModeOffer {
                switch: ModeSwitch::ConfigOption(option.id.0.to_string()),
                before: current_value(option).map(str::to_string),
                offered,
                agent_session: agent_session.to_string(),
            });
        }
    }
    let modes = modes?;
    let offered: Vec<String> = modes
        .available_modes
        .iter()
        .map(|mode| mode.id.0.to_string())
        .collect();
    offered
        .iter()
        .any(|mode| mode == wanted)
        .then(|| ModeOffer {
            switch: ModeSwitch::SessionMode,
            before: Some(modes.current_mode_id.0.to_string()),
            offered,
            agent_session: agent_session.to_string(),
        })
}

/// Set the session's mode to `mode`, which `offer` says how to do.
///
/// A refused or failed call does not stop the launch: the session runs in
/// the agent's own mode, and a `session.pin_fallback` event names the mode
/// and the reason, as for a pin. Answers whether the mode landed.
async fn set_offered_mode(
    rpc: &mut Rpc,
    session_id: &str,
    options: Vec<v1::SessionConfigOption>,
    offer: &ModeOffer,
    mode: &str,
) -> (Vec<v1::SessionConfigOption>, bool) {
    let (options, error) = match &offer.switch {
        ModeSwitch::ConfigOption(_) => {
            match set_pinned_option(rpc, session_id, options, &["mode"], &[], "mode", mode).await {
                Ok(options) => (options, None),
                Err(Unpinned { options, error }) => (options, Some(error)),
            }
        }
        ModeSwitch::SessionMode => {
            let request = v1::SetSessionModeRequest::new(session_id.to_string(), mode.to_string());
            let error = rpc
                .call("session/set_mode", request)
                .await
                .with_context(|| format!("setting ACP mode to `{mode}`"))
                .err();
            (options, error)
        }
    };
    let Some(error) = error else {
        return (options, true);
    };
    let error = rpc.sink.without_key(format!("{error:#}"));
    tracing::warn!(session = %rpc.sink.session_id, mode, %error, "the mode did not land, running in the agent's own mode");
    rpc.sink
        .emit(
            "session.pin_fallback",
            json!({
                "session_id": session_id,
                "option": "mode",
                "asked": mode,
                "running": offer.before,
                "error": error,
            }),
        )
        .await;
    (options, false)
}

/// Set the session's mode to `default`, where the agent offers it and runs
/// in another, so that its permission requests reach the daemon and the
/// repository's permission mode decides them (acp-runtime, "Default mode of
/// Claude").
///
/// It goes before the plan mode, which then goes back to `default` and not
/// to the mode the agent started in.
///
/// Errs, and so ends the launch before its first prompt, where the agent
/// stays in another mode and the repository's permission mode is not `auto`:
/// the agent would approve calls that the repository wants decided here.
async fn enter_default_mode(
    rpc: &mut Rpc,
    session_id: &str,
    options: Vec<v1::SessionConfigOption>,
    modes: Option<&mut v1::SessionModeState>,
) -> Result<Vec<v1::SessionConfigOption>> {
    let permission_mode = rpc.permission_mode;
    let Some(running) =
        current_mode(&options, modes.as_deref()).filter(|mode| mode != DEFAULT_MODE)
    else {
        return Ok(options);
    };
    let refuse = || {
        anyhow!(
            "Claude stayed in its `{running}` mode, where it can approve tool calls itself, but the repository's permission mode is `{}`",
            permission_mode.as_str()
        )
    };
    let Some(offer) = mode_offer(&options, modes.as_deref(), session_id, DEFAULT_MODE) else {
        return match permission_mode {
            PermissionMode::Auto => Ok(options),
            _ => Err(refuse()),
        };
    };
    let (options, landed) = set_offered_mode(rpc, session_id, options, &offer, DEFAULT_MODE).await;
    if !landed && permission_mode != PermissionMode::Auto {
        return Err(refuse());
    }
    if landed && let Some(modes) = modes {
        modes.current_mode_id = DEFAULT_MODE.to_string().into();
    }
    Ok(options)
}

/// The mode the session runs in: the value of the configuration option of
/// category `mode`, else the ACP session mode. None where the agent reports
/// neither.
fn current_mode(
    options: &[v1::SessionConfigOption],
    modes: Option<&v1::SessionModeState>,
) -> Option<String> {
    find_config_option(options, &["mode"], &[])
        .and_then(current_value)
        .map(str::to_string)
        .or_else(|| modes.map(|modes| modes.current_mode_id.0.to_string()))
}

/// Set the session's `plan` mode, where the agent offers one, before the
/// first prompt of a launch whose goal is in planning (acp-runtime, "Launches
/// with plan mode"). A mode that landed is kept for
/// [`AcpRuntime::end_plan_mode`].
async fn enter_plan_mode(
    rpc: &mut Rpc,
    session_id: &str,
    options: Vec<v1::SessionConfigOption>,
    modes: Option<&v1::SessionModeState>,
) -> Vec<v1::SessionConfigOption> {
    let Some(plan) = mode_offer(&options, modes, session_id, PLAN_MODE) else {
        return options;
    };
    let (options, landed) = set_offered_mode(rpc, session_id, options, &plan, PLAN_MODE).await;
    if landed {
        *rpc.outbound.plan_mode.lock().expect("ACP plan mode lock") = Some(plan);
    }
    options
}

/// Whether the goal of the session is no longer in planning.
async fn planning_ended(sink: &EventSink) -> bool {
    let store = &sink.runtime.inner.store;
    let Ok(session) = store.get_session(&sink.session_id).await else {
        return false;
    };
    let Some(goal_id) = &session.goal_id else {
        return false;
    };
    store
        .get_goal(goal_id)
        .await
        .is_ok_and(|goal| goal.status() != GoalStatus::Planning)
}

/// Whether the agent accepts `systemPrompt` on `session/new`, `session/resume`
/// and `session/load`.
fn takes_system_prompt(initialized: &v1::InitializeResponse) -> bool {
    let session = &initialized.agent_capabilities.session_capabilities;
    session.system_prompt.is_some()
}

/// The brief that the first prompt of the session with one recorded. Only the
/// prompt events are read, so no other payload is unpacked.
async fn recorded_brief(sink: &EventSink) -> Result<Option<String>> {
    let store = &sink.runtime.inner.store;
    let ids: Vec<String> = store
        .session_event_heads(&sink.session_id, None, None, &["user_prompt_submit"])
        .await?
        .into_iter()
        .map(|head| head.id)
        .collect();
    let prompts = store.events_by_ids(&ids).await?;
    Ok(prompts
        .iter()
        .filter_map(|event| serde_json::from_str::<Value>(&event.payload).ok())
        .find_map(|payload| brief_of(&payload)))
}

/// The seat brief of a launch, None where it has none. The MCP server's
/// instructions carry it too, but no adapter is proven to keep them in its
/// real system prompt through a compaction
/// (prompts-and-simplified-technical-english, "MCP instructions as a second
/// copy"). So the daemon sends it itself.
fn seat_brief_of(system_prompt: &str) -> Option<String> {
    (!system_prompt.is_empty()).then(|| system_prompt.to_string())
}

/// One turn: the prompt out, the turn's chunks as they come — each run of
/// text stored once the next thing the agent reports arrives — and, once the
/// response is in, the last run stored, then the `stop`. A turn that fails
/// stores its last run too, before the error ends the driver.
///
/// A turn sends its own text alone. For an agent that takes no system prompt,
/// the first turn after a launch or a model switch carries the
/// seat brief ahead of it; a slash command the agent offers never carries it.
async fn prompt_once(
    rpc: &mut Rpc,
    session_id: &str,
    prompt: &Prompt,
    review: Option<PlanReviewGuard>,
) -> Result<()> {
    rpc.sink.effect = None;
    let command = rpc.turn.lock().await.is_command(&prompt.text);
    let full = match rpc.brief.take_if(|_| !command) {
        Some(brief) => format!("{brief}\n\n{}", prompt.text),
        None => prompt.text.clone(),
    };
    // A prompt typed at the console after a cancel is the user's own word on
    // it, and a slash command carries nothing of ours.
    let full = if std::mem::take(&mut rpc.after_cancel)
        && prompt.source == PromptSource::Daemon
        && !command
    {
        format!(
            "{}\n\n{full}",
            ariadne_store::defaults::cancelled_turn_note()
        )
    } else {
        full
    };
    let (turn_id, full) = if let Some(active) = rpc.active_turn.take() {
        rpc.brief = active.brief_after;
        (active.turn_id, active.full)
    } else {
        (new_id(), full)
    };
    if let Some(settings) = rpc
        .effects
        .as_ref()
        .and_then(|_| rpc.sink.runtime.inner.places.as_ref())
    {
        save_relay_metadata(
            &settings
                .home
                .join("relays")
                .join(format!("{}.turn.json", rpc.sink.session_id)),
            &PersistedTurn {
                version: 1,
                launch_id: rpc.sink.launch_id.clone(),
                turn_id: turn_id.clone(),
                prompt: prompt.clone(),
                full: full.clone(),
                brief_after: rpc.brief.clone(),
                plan_review: review.as_ref().map(|guard| PersistedPlanReview {
                    goal_id: guard.goal_id.clone(),
                    revision: guard.revision,
                }),
            },
        )?;
        rpc.sink.effect = Some(crate::acp_recovery::Effect {
            seq: 0,
            source: format!("turn:{turn_id}"),
            ordinal: Default::default(),
        });
    }
    {
        let mut turn = rpc.turn.lock().await;
        turn.running = true;
        turn.owed = true;
        turn.agent_session = Some(session_id.to_string());
        turn.text = None;
        // A call the last turn left open is not this turn's to finish: one
        // whose end the store refused then is tried again now.
        abandon_calls(&mut turn, &rpc.sink, "turn_ended").await;
    }
    let content = prompt_content(&full, &prompt.attachments);
    {
        rpc.sink
            .emit(
                "user_prompt_submit",
                json!({
                    "session_id": session_id,
                    "prompt": full,
                    // The turn's own id, which a relay reconnect keeps.
                    "item_id": turn_id,
                    "content": stored_prompt(&content),
                    "text": prompt.text,
                    "source": prompt.source.as_str(),
                    "prompt_kind": prompt.kind.map(|kind| kind.as_str()),
                    // The brief that `session/new` carried, for the trajectory.
                    "brief": rpc.system_brief.take(),
                }),
            )
            .await;
        if let Some(id) = &prompt.queued {
            rpc.sink.unqueue(&json!(session_id), id).await;
        }
    }
    // The transcript is read again while the turn runs, so a long turn's
    // figure moves before its `stop`.
    let sink = rpc.sink.clone();
    *sink.spend.reported.lock().expect("reported cost") = None;
    // Antigravity's transcript tells this turn's requests by the count of the
    // prompts before its own, which is recorded by now
    // (http-api-event-stream-and-usage, "Claude requests").
    if sink.runs_antigravity().await {
        let prompts = sink.prompts_of(session_id).await;
        sink.spend.begin_turn(prompts.saturating_sub(1)).await;
    }
    let every = sink.runtime.inner.timeouts.transcript_poll;
    let response = loop {
        let response: Result<Value> = async {
            let prompt = v1::PromptRequest::new(session_id.to_string(), content.clone());
            // The enqueue happens under the lock a cancel also takes, so a
            // `session/cancel` cannot be written between a turn being seen
            // running and this prompt starting one. The wait below does not hold
            // it: a turn runs for minutes, and a cancel has to reach it.
            let sent = {
                let _sending = rpc.outbound.sending.lock().await;
                rpc.connection.send_request(PromptTurn(to_params(&prompt)?))
            };
            let request_id = serde_json::to_value(sent.id())?;
            let request = async { sent.block_task().await.context("ACP session/prompt failed") };
            tokio::pin!(request);
            let mut ticks = tokio::time::interval_at(tokio::time::Instant::now() + every, every);
            ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            // One message at a time goes into the turn, so they keep their order.
            // Only a reconnect starts with more, which were sent that way.
            let mut steering = VecDeque::new();
            for (text, attachments, id) in std::mem::take(&mut rpc.recovered) {
                let prompt = QueuedPrompt {
                    prompt: Prompt {
                        text,
                        attachments,
                        source: PromptSource::Console,
                        delivery: None,
                        kind: None,
                        queued: id,
                    },
                    work: Work::new(&rpc.pending, &rpc.sink.runtime.inner),
                    review: None,
                };
                steering.push_back(rpc.steer(session_id, prompt)?);
            }
            let closing = rpc.closing.clone();
            let response = loop {
                // In order: a turn that has ended takes no message and no cancel,
                // whatever else is ready with its end.
                tokio::select! {
                    biased;
                    response = &mut request => break response,
                    Some(prompt) = rpc.now.recv(),
                        if steering.is_empty() && !closing.load(Ordering::SeqCst) =>
                    {
                        steering.extend(rpc.deliver_now(session_id, prompt).await?);
                    }
                    answer = async {
                        match steering.front_mut() {
                            Some(steering) => (&mut steering.answer).await,
                            None => std::future::pending().await,
                        }
                    } => {
                        // No answer means the connection is gone, and the
                        // prompt's own error follows.
                        if let (Some(Steering { prompt, .. }), Ok(outcome)) = (steering.pop_front(), answer) {
                            rpc.settle_steering(prompt, outcome, true).await?;
                        }
                    }
                    _ = ticks.tick() => sink.record_spend(None).await,
                }
            };
            // The message belongs to this turn, so its record comes before the
            // turn's `stop`.
            let blocked = response.as_ref().is_err_and(auth_required);
            if blocked || response.is_ok() {
                for steering in steering {
                    rpc.finish_steering(session_id, steering).await?;
                }
            }
            rpc.sink.effect = rpc
                .effects
                .as_ref()
                .and_then(|effects| effects.response(&request_id));
            response
        }
        .await;
        match response {
            Err(error) if auth_required(&error) => {
                rpc.end_turn(&mut *rpc.turn.clone().lock().await);
                rpc.wait_for_login(error).await?;
                rpc.turn.lock().await.running = true;
            }
            response => break response,
        }
    };
    {
        let turn = rpc.turn.clone();
        let mut turn = turn.lock().await;
        if let Some((kind, payload)) = turn.end_text() {
            rpc.sink.emit(kind, payload).await;
        }
        // A call the turn leaves open ends with it. A failed turn — an
        // error, or a response that reports a model limit — ends the
        // session, which closes its calls as `session_ended`.
        if let Some(response) = response
            .as_ref()
            .ok()
            .filter(|response| !hit_a_limit(response))
        {
            let reason = match response.get("stopReason").and_then(Value::as_str) {
                Some("cancelled") => "cancelled",
                _ => "turn_ended",
            };
            abandon_calls(&mut turn, &rpc.sink, reason).await;
        }
        rpc.end_turn(&mut turn);
    }
    let response = response?;
    if hit_a_limit(&response) {
        return Err(anyhow::Error::new(
            agent_client_protocol::Error::new(
                -32603,
                "the prompt failed because the model limit was reached",
            )
            .data(response),
        ))
        .context("ACP session/prompt failed");
    }
    rpc.after_cancel = response.get("stopReason").and_then(Value::as_str) == Some("cancelled");
    let mut stop = json!({
        "session_id": session_id,
        "stop_reason": response.get("stopReason"),
    });
    // The transcript's figure where there is one, else the prompt
    // responses': both report under this launch, so only one of them may. A
    // resumed conversation's transcript that holds nothing of this launch,
    // while the response does, is not the one the agent writes now.
    let spent = |usage: &TokenUsage| usage.input_tokens + usage.output_tokens > 0;
    let turn_usage = usage_for_prompt_response(&response);
    let from_response = turn_usage.map(|usage| {
        rpc.launch_usage += usage;
        BTreeMap::from([(String::new(), rpc.launch_usage)])
    });
    rpc.sink
        .spend
        .end_turn(turn_usage.unwrap_or_default(), rpc.launch_usage)
        .await;
    let from_transcript = rpc
        .sink
        .spend
        .usage()
        .await
        .filter(|models| models.values().any(spent) || !spent(&rpc.launch_usage));
    // Antigravity's transcript can appear after a turn ends, so its reader
    // stays (http-api-event-stream-and-usage, "Antigravity reader with no
    // transcript").
    if from_transcript.is_none() && !rpc.sink.runs_antigravity().await {
        *rpc.sink.spend.transcript.lock().expect("launch transcript") = None;
    }
    let models = from_transcript.or(from_response);
    let reported = rpc
        .sink
        .spend
        .reported
        .lock()
        .expect("reported cost")
        .take();
    if models.is_some() || reported.is_some() {
        let models = models.unwrap_or_default();
        let usage: TokenUsage = models.values().sum();
        stop["ariadne_usage"] = json!({
            "source": rpc.sink.launch_id,
            "input_tokens": usage.input_tokens,
            "cached_input_tokens": usage.cached_input_tokens,
            "cache_write_input_tokens": usage.cache_write_input_tokens,
            "output_tokens": usage.output_tokens,
            "models": rpc.sink.priced(models).await,
            "reported": reported,
        });
    }
    // This exact delivery's own turn just ended — not merely some turn on
    // this session, which could be an unrelated one that landed first.
    // Confirmed here, directly from what this prompt carried, rather than
    // from any side record a later pass could race against — and before the
    // `stop` below, which marks the session idle and wakes the scheduler:
    // a pass woken by the stop reads the session idle and the failure
    // confirmed together, so it has nothing to say again. Written after the
    // `stop`, the gap between the two was a window in which that pass told
    // the orchestrator the same thing twice.
    //
    // Held under the same lock `tell_orchestrator` takes for its own read
    // of this goal's confirmed list and its own send: on this daemon's
    // multi-threaded runtime, neither task's lack of an intervening
    // `await` keeps the other from running on a different worker at the
    // same moment, so nothing short of a lock either one actually waits
    // on closes the gap between a pass reading "not confirmed yet" and
    // this turn confirming it. Whichever of the two acquires it first
    // runs to completion — the whole confirm-and-dequeue here, or the
    // whole read-and-send there — before the other even starts its own
    // read.
    if let Some(
        delivery @ Delivery::GoalAttention {
            goal_id,
            failed_tasks,
        },
    ) = &prompt.delivery
    {
        let lock = rpc.sink.runtime.goal_attention_lock();
        let _guard = lock.lock().await;
        let _ = rpc
            .sink
            .runtime
            .inner
            .store
            .confirm_goal_orchestrator_answered(goal_id, failed_tasks)
            .await;
        // Taken off the ledger whether or not the write above landed: the
        // key's only job is to keep this one in-flight attempt from being
        // queued twice, and once this turn is over there is no attempt
        // left for it to protect. Whether to tell the orchestrator again
        // is answered on the next pass by a fresh read of the store
        // itself, under this same lock — not by this delivery's own write
        // having failed, which a key kept open here would otherwise make
        // permanent: a failed write already leaves the store reading
        // unconfirmed, which is what makes the next pass retry; a key
        // still held over it would instead have refused the retry's own
        // attempt to queue, keeping the failure stuck unconfirmed for the
        // rest of this launch despite the store being free to correct it.
        rpc.sink.runtime.dequeue_message(
            &rpc.sink.session_id,
            &rpc.sink.launch_id,
            &delivery.key(),
        );
    }
    // A retry notice is forgotten once its own turn has ended.
    if let Some(Delivery::RetryNotice(id)) = &prompt.delivery {
        let _ = rpc.sink.runtime.inner.store.retry_notice_told(id).await;
    }
    if let Some(Delivery::PlanNotice(goal_id)) = &prompt.delivery {
        let _ = rpc.sink.runtime.inner.store.plan_notice_told(goal_id).await;
    }
    // End any plan review before emitting `stop`, so a client or test that
    // waits for the session to become idle sees the review already cleared.
    if let Some(guard) = review {
        guard.finish().await;
    }
    rpc.sink.emit("stop", stop).await;
    if let (Some(effects), Some(effect)) = (&rpc.effects, &rpc.sink.effect) {
        effects.processed(effect.seq).await?;
    }
    if let Some(settings) = rpc
        .effects
        .as_ref()
        .and_then(|_| rpc.sink.runtime.inner.places.as_ref())
    {
        let _ = std::fs::remove_file(
            settings
                .home
                .join("relays")
                .join(format!("{}.turn.json", rpc.sink.session_id)),
        );
    }

    rpc.turn.lock().await.owed = false;
    rpc.sink.runtime.agent_stopped();
    rpc.turn_ended.notify_waiters();
    report(&rpc.reports, TurnReport::TurnEnded);
    Ok(())
}

/// What one turn spent, as its ACP prompt response reports it — a cancelled
/// turn's included. Adapter quota totals include subagents, so use them where
/// their shape is complete.
fn usage_for_prompt_response(response: &Value) -> Option<TokenUsage> {
    response
        .pointer("/_meta/quota/token_count")
        .and_then(|usage| adapter_usage(usage, "cachedInputTokens"))
        .or_else(|| {
            response
                .get("usage")
                .and_then(|usage| adapter_usage(usage, "cachedReadTokens"))
        })
}

/// Map one ACP usage object into Ariadne's counters. Input holds every prompt
/// token: fresh, cache read and cache written. Cached input holds only the
/// cache reads, named by `read_field`: a cache write is a token the model read
/// for the first time, not a cache hit. Codex's quota names the cache writes
/// `cacheWriteInputTokens`; every other object names them `cachedWriteTokens`.
///
/// Output holds the reasoning. OpenCode reports it apart, in `thoughtTokens`,
/// and Codex reports there a part of its output: the total says which.
fn adapter_usage(usage: &Value, read_field: &str) -> Option<TokenUsage> {
    let input_tokens = usage.get("inputTokens").and_then(Value::as_u64)?;
    let output_tokens = usage.get("outputTokens").and_then(Value::as_u64)?;
    let cached_input_tokens = usage.get(read_field).and_then(Value::as_u64).unwrap_or(0);
    let cache_write_input_tokens = usage
        .get("cachedWriteTokens")
        .or_else(|| usage.get("cacheWriteInputTokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let input_tokens = input_tokens
        .checked_add(cached_input_tokens)?
        .checked_add(cache_write_input_tokens)?;
    let with_thoughts = usage
        .get("thoughtTokens")
        .and_then(Value::as_u64)
        .and_then(|thoughts| output_tokens.checked_add(thoughts))
        .filter(|output| {
            let total = usage.get("totalTokens").and_then(Value::as_u64);
            total.is_some() && total == input_tokens.checked_add(*output)
        });
    Some(TokenUsage {
        input_tokens,
        cached_input_tokens,
        cache_write_input_tokens,
        output_tokens: with_thoughts.unwrap_or(output_tokens),
        ..TokenUsage::default()
    })
}

/// A tool call update's id, and the update as a record of the call: what it
/// says about the call, without the `sessionUpdate` that said which kind of
/// message it came in.
/// Where an open call is kept in the turn: by its `toolCallId`, under the
/// child's id for a child's call, so that two agents' ids never meet.
/// Whether a prompt response that came back reports a failed turn: the
/// model limit JetBrains Air answers with (acp-runtime, "Exhausted prompt").
fn hit_a_limit(response: &Value) -> bool {
    response
        .pointer("/_meta/jetbrains/air/sessionFailure/category")
        .and_then(Value::as_str)
        == Some("limit")
}

/// Store one `tool_call_abandoned` for each call still open, in the order
/// they opened, under the turn lock the caller holds. A call closes once the
/// store holds its event. A call whose write failed, or was cut off, stays
/// open, and a later try stores it once (acp-runtime, "Retry of a refused
/// abandonment").
async fn abandon_calls(turn: &mut Turn, ends: &impl CallEnds, reason: &'static str) {
    for (key, identity, payload) in turn.abandonments(reason) {
        if ends
            .store_once(payload, &format!("tool_call_abandoned:{identity}"))
            .await
        {
            turn.abandoned(&key);
        }
    }
}

/// [`abandon_calls`], taking the turn lock itself.
async fn abandon_open_calls(
    turn: &tokio::sync::Mutex<Turn>,
    sink: &EventSink,
    reason: &'static str,
) {
    let mut turn = turn.lock().await;
    abandon_calls(&mut turn, sink, reason).await;
}

/// A `plan_update`'s plan as it is stored: `{type: "items", plan_id,
/// entries}` or `{type: "markdown", plan_id, content, path}`. A plan of
/// another type is stored as the agent sent it.
fn plan_payload(plan: &Value) -> Value {
    let field = |name: &str| plan.get(name).cloned().unwrap_or(Value::Null);
    match plan["type"].as_str() {
        Some("items") => json!({
            "type": "items",
            "plan_id": field("planId"),
            "entries": plan.get("entries").cloned().unwrap_or_else(|| json!([])),
        }),
        Some("markdown") => json!({
            "type": "markdown",
            "plan_id": field("planId"),
            "content": field("content"),
            "path": field("path"),
        }),
        _ => plan.clone(),
    }
}

fn tool_key(id: &str, subagent: Option<&Value>) -> String {
    match subagent.and_then(|subagent| subagent["id"].as_str()) {
        Some(child) => format!("{child}/{id}"),
        None => id.to_string(),
    }
}

fn tool_call_of(update: &Value) -> (String, Value) {
    let id = update
        .get("toolCallId")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let mut call = update.clone();
    if let Some(fields) = call.as_object_mut() {
        fields.remove("sessionUpdate");
    }
    (id, call)
}

/// Fold one update into the call it is about: every field the update sets
/// replaces the one on record, `content` included — an ACP update carries the
/// whole collection, never a delta of it.
fn merge_tool_call(call: &mut Value, update: &Value) {
    let (Some(call), Some(update)) = (call.as_object_mut(), update.as_object()) else {
        return;
    };
    for (key, value) in update {
        if value.is_null() {
            continue;
        }
        if key == "_meta" {
            let held = call.remove(key).unwrap_or_default();
            call.insert(key.clone(), merge_meta(held, value.clone()));
        } else {
            call.insert(key.clone(), value.clone());
        }
    }
}

/// The `_meta` of a call after an update's. It replaces the one on record,
/// except for the terminal of the call: an agent sends its directory, each
/// piece of its output and its exit in updates of their own. The pieces
/// join under `terminal_output`, which keeps their end up to
/// [`MAX_STORED_BLOCK`] and says `truncated` once some was cut.
fn merge_meta(held: Value, mut meta: Value) -> Value {
    let Some(next) = meta.as_object_mut() else {
        return meta;
    };
    let mut output = held
        .get("terminal_output")
        .or_else(|| held.get("terminal_output_delta"))
        .cloned();
    for key in ["terminal_info", "terminal_exit"] {
        if !next.contains_key(key)
            && let Some(value) = held.get(key)
        {
            next.insert(key.into(), value.clone());
        }
    }
    for key in ["terminal_output_delta", "terminal_output"] {
        let Some(piece) = next.remove(key) else {
            continue;
        };
        let Some(data) = piece["data"].as_str() else {
            continue;
        };
        let held = output.take().unwrap_or_default();
        let mut joined = held["data"].as_str().unwrap_or_default().to_string();
        joined.push_str(data);
        let mut start = joined.len().saturating_sub(MAX_STORED_BLOCK);
        while !joined.is_char_boundary(start) {
            start += 1;
        }
        let truncated = start > 0 || held["truncated"] == true;
        output = Some(json!({
            "terminal_id": piece["terminal_id"],
            "data": joined.split_off(start),
            "truncated": truncated,
        }));
    }
    if let Some(output) = output {
        next.insert("terminal_output".into(), output);
    }
    meta
}

fn tool_payload(session_id: Value, call: &Value) -> Value {
    let name = call
        .get("title")
        .or_else(|| call.get("toolCallId"))
        .cloned()
        .unwrap_or_else(|| Value::String("ACP tool".into()));
    json!({
        "session_id": session_id,
        "tool_name": name,
        "metric_tool_name": metric_tool_name_of(call),
        "tool_input": call.get("rawInput").cloned().unwrap_or_default(),
        "acp": call,
    })
}

/// The terminal event keeps the call whole: its input as `tool_input`, and
/// the raw output beside the content. The input is stored once, as
/// `tool_input`, and not again under `acp`.
fn completed_tool_payload(session_id: Value, call: &Value) -> Value {
    let mut payload = tool_payload(session_id, call);
    if let Some(call) = payload.get_mut("acp").and_then(Value::as_object_mut) {
        call.remove("rawInput");
    }
    payload
}

fn terminal_tool_status(update: &Value) -> bool {
    matches!(
        update.get("status").and_then(Value::as_str),
        Some("completed" | "failed")
    )
}

/// The agent's own name for the tool: `/name`, `/_meta/claudeCode/toolName`,
/// `/title`, `/toolCallId`, in order; `"ACP tool"` where the call names none.
/// Used by [`permission_signature`] to name a tool consistently.
pub(crate) fn tool_name_of(tool_call: &Value) -> String {
    [
        "/name",
        "/_meta/claudeCode/toolName",
        "/title",
        "/toolCallId",
    ]
    .into_iter()
    .find_map(|pointer| tool_call.pointer(pointer).and_then(Value::as_str))
    .unwrap_or("ACP tool")
    .to_string()
}

/// The bounded identity metric labels use: an agent-provided tool name, the
/// ACP tool category, or `unknown`. Titles and call ids describe individual
/// calls, so they remain transcript-only fields.
fn metric_tool_name_of(tool_call: &Value) -> &str {
    ["/name", "/_meta/claudeCode/toolName"]
        .into_iter()
        .find_map(|pointer| tool_call.pointer(pointer).and_then(Value::as_str))
        .filter(|name| !name.is_empty())
        .or_else(|| {
            tool_call
                .get("kind")
                .and_then(Value::as_str)
                .filter(|kind| !kind.is_empty())
        })
        .unwrap_or("unknown")
}

/// The option that approves a permission request: the first the agent marks
/// as allowing, and the first of any kind where it marks none. `None` only
/// where there is nothing to select, which the reply spells as cancelled.
fn approved_option(params: &Value) -> Option<String> {
    let options = params.get("options").and_then(Value::as_array)?;
    let option_id = |option: &Value| {
        option
            .get("optionId")
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    options
        .iter()
        .find(|option| {
            option
                .get("kind")
                .and_then(Value::as_str)
                .is_some_and(|kind| kind.starts_with("allow"))
        })
        .and_then(option_id)
        .or_else(|| options.first().and_then(option_id))
}

/// Prefer a one-time agent approval for a console or learned answer.
fn allowing_agent_option(params: &Value) -> Option<String> {
    let options = params.get("options").and_then(Value::as_array)?;
    for kind in ["allow_once", "allow_always"] {
        if let Some(id) = options
            .iter()
            .find(|option| option.get("kind").and_then(Value::as_str) == Some(kind))
            .and_then(|option| option.get("optionId"))
            .and_then(Value::as_str)
        {
            return Some(id.to_string());
        }
    }
    None
}

/// The choices Ariadne offers when a request in `learn` or `ai` reaches the console.
fn learned_choices(params: &Value, family: &str) -> Value {
    let mut choices = Vec::new();
    if allowing_agent_option(params).is_some() {
        choices.extend([
            json!({"optionId": "once", "name": "Allow once", "kind": "allow_once"}),
            json!({"optionId": "command", "name": "Allow this command", "kind": "allow_always"}),
            json!({"optionId": "family", "name": format!("Allow every {family} call"), "kind": "allow_always"}),
        ]);
    }
    if console_rejecting_option(params).is_some() {
        choices.push(json!({"optionId": "reject", "name": "Reject", "kind": "reject_once"}));
    }
    Value::Array(choices)
}

/// The first one-time rejection. A permanent rejection is never selected by
/// the model because it changes future requests too.
fn rejecting_option(params: &Value) -> Option<String> {
    params
        .get("options")
        .and_then(Value::as_array)?
        .iter()
        .find(|option| option.get("kind").and_then(Value::as_str) == Some("reject_once"))?
        .get("optionId")
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// Keep a rejection available to a person when the agent offers only a
/// permanent rejection. A model still uses [`rejecting_option`] alone.
fn console_rejecting_option(params: &Value) -> Option<String> {
    rejecting_option(params).or_else(|| {
        params
            .get("options")
            .and_then(Value::as_array)?
            .iter()
            .find(|option| option.get("kind").and_then(Value::as_str) == Some("reject_always"))?
            .get("optionId")
            .and_then(Value::as_str)
            .map(str::to_string)
    })
}

/// The key of a learned permission, with the repository the request came
/// from: the tool name and the tool's input.
struct PermissionSignature {
    tool_name: String,
    raw_input: Option<Value>,
}

/// The tool name is the agent's own name for the tool where it sends one
/// (`Bash`, `Read`, `mcp__ariadne__create_task`), else the title.
fn permission_signature(tool_call: &Value) -> PermissionSignature {
    let tool_name = tool_name_of(tool_call);
    let raw_input = tool_call
        .get("rawInput")
        .filter(|raw_input| !raw_input.is_null())
        .cloned();
    PermissionSignature {
        tool_name,
        raw_input,
    }
}

/// Resolve a console answer to an option. Option ids are the stable answer
/// the API exposes; names make a terminal reply readable too. An unknown
/// answer cancels the request, which is a denial and is never learned.
fn permission_option(params: &Value, answer: &str) -> Option<String> {
    params
        .get("options")
        .and_then(Value::as_array)?
        .iter()
        .find(|option| {
            ["optionId", "name"].into_iter().any(|key| {
                option
                    .get(key)
                    .and_then(Value::as_str)
                    .is_some_and(|value| value.eq_ignore_ascii_case(answer))
            })
        })?
        .get("optionId")
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// Whether the selected option is an approval, rather than a denial: its
/// kind is `allow_once` or `allow_always`.
fn allowing_option(params: &Value, option_id: &str) -> bool {
    params
        .get("options")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|option| option.get("optionId").and_then(Value::as_str) == Some(option_id))
        .and_then(|option| option.get("kind").and_then(Value::as_str))
        .is_some_and(|kind| matches!(kind, "allow_once" | "allow_always"))
}

/// The normalized outcome of a permission answer. The option is authoritative
/// where it names an agent choice; a decision label fills the AI case.
fn permission_answer(option_id: Option<&str>, label: Option<&str>, params: &Value) -> &'static str {
    let kind = option_id.and_then(|id| {
        params
            .get("options")
            .and_then(Value::as_array)?
            .iter()
            .find(|option| option.get("optionId").and_then(Value::as_str) == Some(id))?
            .get("kind")
            .and_then(Value::as_str)
    });
    if kind.is_some_and(|kind| kind.starts_with("allow")) || label == Some("allow") {
        "allow"
    } else if option_id.is_none() {
        "cancelled"
    } else {
        "deny"
    }
}

async fn relay_bridge(
    mut link: crate::relay_link::RelayLink,
    stream: tokio::io::DuplexStream,
    session: String,
    effects: Arc<crate::acp_recovery::RelayEffects>,
    recovery: Option<crate::acp_recovery::RecoveryHistory>,
    // The key of the AI gateway the agent runs on, which no log shows.
    key: Option<String>,
) {
    use tokio::io::AsyncWriteExt;
    let (reader, mut writer) = tokio::io::split(stream);
    let mut input = BufReader::new(reader).lines();
    let mut cached = recovery
        .as_ref()
        .map(crate::acp_recovery::RecoveryHistory::setup_requests)
        .unwrap_or_default();
    let old_responses: HashSet<_> = recovery
        .as_ref()
        .map(|history| {
            history
                .requests
                .iter()
                // An answer to a message of an earlier turn has no reader.
                .filter(|request| {
                    request.response.is_some() || request.message["method"] == "_session/steering"
                })
                .map(|request| request.message["id"].to_string())
                .collect()
        })
        .unwrap_or_default();
    let mut steered: VecDeque<_> = recovery
        .as_ref()
        .map(|history| {
            let steered = history.steered().into_iter();
            steered
                .map(|request| request.message["id"].to_string())
                .collect()
        })
        .unwrap_or_default();
    let mut pending = recovery
        .as_ref()
        .and_then(|history| history.pending_prompt())
        .cloned();
    let cursor = recovery
        .as_ref()
        .map(|history| history.replay_after())
        .unwrap_or(0);
    let mut replay: std::collections::VecDeque<_> = recovery
        .as_ref()
        .map(|history| {
            history
                .outputs
                .iter()
                .map(|output| output.frame.clone())
                .collect()
        })
        .unwrap_or_default();
    let mut seen = HashSet::new();
    let mut ids = HashMap::<String, Value>::new();
    let epoch = new_id();
    let result: Result<()> = async {
        loop {
            tokio::select! {
                line = input.next_line() => {
                    let Some(line) = line? else { return Ok(()); };
                    let mut message: Value = serde_json::from_str(&line)?;
                    if message.get("method").is_some() && message.get("id").is_some() {
                        let sdk_id = message["id"].clone();
                        if let Some(previous) = cached.pop_front() {
                            if previous.message["method"] != message["method"] { bail!("ACP recovery setup differs from the retained launch"); }
                            if let Some(mut response) = previous.response {
                                response["id"] = sdk_id;
                                writer.write_all(format!("{response}\n").as_bytes()).await?;
                            } else { ids.insert(previous.message["id"].to_string(), sdk_id); }
                            continue;
                        }
                        if message["method"] == "session/prompt" && let Some(previous) = pending.take() {
                            ids.insert(previous.message["id"].to_string(), sdk_id);
                            continue;
                        }
                        if message["method"] == "_session/steering" && let Some(previous) = steered.pop_front() {
                            ids.insert(previous, sdk_id);
                            continue;
                        }
                        let wire_id = Value::String(format!("{epoch}-{}", sdk_id));
                        ids.insert(wire_id.to_string(), sdk_id);
                        message["id"] = wire_id;
                    }
                    let already_sent = recovery.as_ref().is_some_and(|history| message.get("method").is_none()
                        && message.get("id").is_some_and(|id| history.answered_permissions.get(&id.to_string()) == message.get("result")));
                    if !already_sent { link.send(&message.to_string()).await?; }
                    if message.get("method").is_none() && let Some(id) = message.get("id") { effects.reply_sent(id).await?; }
                }
                frame = async {
                    if let Some(frame) = replay.pop_front() { serde_json::from_str(&frame).map_err(anyhow::Error::from) }
                    else { link.receive().await }
                }, if cached.is_empty() && pending.is_none() && steered.is_empty() => {
                    let frame = frame?;
                    let seq = frame["seq"].as_u64().context("relay output has no sequence")?;
                    if !seen.insert(seq) || seq <= cursor { continue; }
                    if frame["type"] == "exit" { return Ok(()); }
                    let data = frame["data"].as_str().context("relay message has no data")?;
                    if frame["stream"] == "stdout" {
                        let mut message: Value = serde_json::from_str(data)?;
                        if message.get("method").is_none() && let Some(id) = message.get("id") {
                            let key = id.to_string();
                            if let Some(sdk_id) = ids.remove(&key) { message["id"] = sdk_id; }
                            else if old_responses.contains(&key) { continue; }
                        }
                        effects.track(&frame, &message)?;
                        writer.write_all(format!("{message}\n").as_bytes()).await?;
                    } else {
                        let data = without_key(key.as_deref(), data.to_owned());
                        tracing::debug!(%session, "acp agent stderr: {data}");
                    }
                }
            }
        }
    }.await;
    if let Err(error) = result {
        tracing::warn!(%session, %error, "relay transport ended");
    }
}

async fn cleanup_relay(settings: &Places, session: &str, old_place: Option<&str>) -> Result<()> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let path = settings.home.join("relays").join(format!("{session}.sock"));
    if let Ok(mut socket) = tokio::net::UnixStream::connect(&path).await {
        tokio::time::timeout(settings.probe, async {
            socket.write_all(b"{\"type\":\"stop\"}\n").await?;
            socket.read_to_end(&mut Vec::new()).await?;
            std::io::Result::Ok(())
        })
        .await
        .context("waiting for the old relay to stop")??;
    }
    if let Some(old @ ("tmux" | "herdr")) = old_place
        && let Ok(place) = settings.find(Some(old))
    {
        for pane in place
            .live_panes(&settings.home, settings.probe)
            .await?
            .into_iter()
            .filter(|pane| pane.session_id == session)
        {
            place
                .stop_pane(&settings.home, &pane, settings.probe)
                .await?;
        }
    }
    for extension in ["sock", "jsonl", "transcript.json", "turn.json"] {
        let path = settings
            .home
            .join("relays")
            .join(format!("{session}.{extension}"));
        match std::fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

async fn existing_relay_pane(
    settings: &Places,
    launch: &AcpLaunch,
    stored_place: Option<&str>,
) -> Result<(crate::place::Place, crate::place::Pane)> {
    let path = settings
        .home
        .join("relays")
        .join(format!("{}.pane.json", launch.session_id));
    match std::fs::read(&path) {
        Ok(bytes) => return serde_json::from_slice(&bytes).context("reading relay pane metadata"),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error).context("reading relay pane metadata"),
    }
    // The daemon can stop after the multiplexer creates the pane and before metadata publication.
    // Reconnect still uses the stored place when its executable is no longer discoverable.
    let place = if stored_place == Some("herdr") {
        settings.find(Some("herdr"))?
    } else {
        settings
            .find(Some("tmux"))
            .unwrap_or_else(|_| crate::place::Place::Tmux(PathBuf::from("tmux")))
    };
    let name = format!("ariadne-{}", launch.launch_id);
    let mut pane = place
        .live_panes(&settings.home, settings.probe)
        .await
        .unwrap_or_default()
        .into_iter()
        .find(|pane| pane.name == name)
        .unwrap_or(crate::place::Pane {
            id: String::new(),
            name,
            session_id: launch.session_id.clone(),
        });
    pane.session_id = launch.session_id.clone();
    save_relay_metadata(&path, &(place.clone(), pane.clone()))?;
    Ok((place, pane))
}

fn save_relay_metadata(path: &Path, value: &impl serde::Serialize) -> Result<()> {
    use std::io::Write;
    let mut temporary =
        tempfile::NamedTempFile::new_in(path.parent().context("relay metadata directory")?)?;
    temporary.write_all(&serde_json::to_vec(value)?)?;
    temporary.as_file().sync_all()?;
    temporary
        .persist(path)
        .context("publishing relay metadata")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{CallEnds, OpenToolCall, Turn, abandon_calls};
    use super::{
        acp_error_detail, apply_agent_launch_environment, approved_option, completed_tool_payload,
        exhausted_reason, metric_tool_name_of, permission_signature, usage_for_prompt_response,
    };

    use ariadne_core::{Seat, TokenUsage};
    use serde_json::{Value, json};

    /// An open call in a turn, as the dispatcher records it.
    fn open_call(id: &str, order: u64, opened: bool) -> OpenToolCall {
        OpenToolCall {
            call: json!({"toolCallId": id}),
            id: id.to_string(),
            subagent: None,
            order,
            stored_at: None,
            identity: format!("opened-{id}"),
            abandoning: None,
            opened,
        }
    }

    /// A store for the end of abandoned calls that refuses every write while
    /// `refusing` holds, and keeps one event per source as the store does.
    #[derive(Default)]
    struct Ends {
        refusing: std::sync::atomic::AtomicBool,
        stored: std::sync::Mutex<std::collections::BTreeMap<String, Value>>,
    }

    impl CallEnds for Ends {
        async fn store_once(&self, payload: Value, source: &str) -> bool {
            if self.refusing.load(std::sync::atomic::Ordering::SeqCst) {
                return false;
            }
            self.stored
                .lock()
                .unwrap()
                .entry(source.to_string())
                .or_insert(payload);
            true
        }
    }

    /// A call whose abandonment the store refused stays open, out of the
    /// snapshot, and the next try stores it once under its first reason. A
    /// call with no stored event is never shown open, nor abandoned
    /// (acp-runtime, "Retry of a refused abandonment").
    #[tokio::test]
    async fn a_call_whose_abandonment_the_store_refused_is_stored_on_the_next_try() {
        let mut turn = Turn {
            running: true,
            ..Turn::default()
        };
        turn.tools.insert("b".into(), open_call("b", 1, true));
        turn.tools.insert("a".into(), open_call("a", 0, true));
        turn.tools.insert("c".into(), open_call("c", 2, false));
        // A call with no stored event, as when its opener failed to store,
        // is not shown open.
        let shown: Vec<Value> = turn
            .so_far("session", &None)
            .into_iter()
            .map(|event| event.payload["tool_call_id"].clone())
            .collect();
        assert_eq!(shown, [json!("a"), json!("b")]);
        let ends = Ends::default();
        ends.refusing
            .store(true, std::sync::atomic::Ordering::SeqCst);

        abandon_calls(&mut turn, &ends, "cancelled").await;
        assert!(ends.stored.lock().unwrap().is_empty());
        let mut open: Vec<&str> = turn.tools.keys().map(String::as_str).collect();
        open.sort_unstable();
        assert_eq!(
            open,
            ["a", "b"],
            "the refused calls stay; the unopened one goes"
        );
        assert!(
            turn.so_far("session", &None).is_empty(),
            "a call being abandoned is not shown open"
        );

        ends.refusing
            .store(false, std::sync::atomic::Ordering::SeqCst);
        abandon_calls(&mut turn, &ends, "session_ended").await;
        abandon_calls(&mut turn, &ends, "session_ended").await;
        assert!(turn.tools.is_empty());
        let stored = ends.stored.lock().unwrap();
        let reasons: Vec<(&str, &Value)> = stored
            .iter()
            .map(|(source, payload)| (source.as_str(), &payload["reason"]))
            .collect();
        assert_eq!(
            reasons,
            [
                ("tool_call_abandoned:opened-a", &json!("cancelled")),
                ("tool_call_abandoned:opened-b", &json!("cancelled")),
            ]
        );
    }

    /// A relay turn file that the last release wrote names the request its
    /// prompt answered. It still loads, and the turn keeps its prompt.
    #[test]
    fn a_turn_file_of_the_last_release_still_loads() {
        let written = json!({
            "version": 1,
            "launch_id": "launch",
            "turn_id": "turn",
            "prompt": {
                "text": "Main",
                "source": "Console",
                "delivery": null,
                "kind": null,
                "answers": "01RQ"
            },
            "full": "Main",
            "brief_after": null
        });
        let turn: super::PersistedTurn = serde_json::from_value(written).unwrap();
        assert_eq!(turn.turn_id, "turn");
        assert_eq!(turn.prompt.text, "Main");
        assert_eq!(turn.prompt.source, super::PromptSource::Console);
    }

    /// A relay turn file that the last release wrote for an agent message
    /// names a delivery and a kind that are gone. It still loads, with no
    /// delivery to claim, and the turn keeps its prompt.
    #[test]
    fn a_turn_file_of_an_agent_message_still_loads() {
        let written = json!({
            "version": 1,
            "launch_id": "launch",
            "turn_id": "turn",
            "prompt": {
                "text": "Message from your orchestrator",
                "source": "Daemon",
                "delivery": { "Message": "01MSG" },
                "kind": "incoming_message"
            },
            "full": "Message from your orchestrator",
            "brief_after": null
        });
        let turn: super::PersistedTurn = serde_json::from_value(written).unwrap();
        assert_eq!(turn.turn_id, "turn");
        assert_eq!(turn.prompt.text, "Message from your orchestrator");
        assert!(turn.prompt.delivery.is_none());
    }

    /// A turn file keeps the delivery and the kind this build knows.
    #[test]
    fn a_turn_file_keeps_a_known_delivery() {
        let written = json!({
            "version": 1,
            "launch_id": "launch",
            "turn_id": "turn",
            "prompt": {
                "text": "Brief",
                "source": "Daemon",
                "delivery": { "Step": "01STEP" },
                "kind": "step_briefing"
            },
            "full": "Brief",
            "brief_after": null
        });
        let turn: super::PersistedTurn = serde_json::from_value(written).unwrap();
        assert!(matches!(turn.prompt.delivery, Some(super::Delivery::Step(id)) if id == "01STEP"));
        assert_eq!(
            turn.prompt.kind,
            Some(ariadne_core::PromptKind::StepBriefing)
        );
    }

    #[test]
    fn opencode_config_content_matches_the_acp_mcp_entry() {
        for (agent_id, resume) in [
            ("opencode", false),
            ("opencode-acp", true),
            ("opencode-v2", false),
            ("opencode-v2", true),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let ctx = crate::agents::SpawnCtx {
                session_id: "01sessionxxxxxxxxxxxxxxxxx".into(),
                launch_id: "01launchxxxxxxxxxxxxxxxxxx".into(),
                goal_id: Some("01goalxxxxxxxxxxxxxxxxxxxx".into()),
                task_id: Some("01taskxxxxxxxxxxxxxxxxxxxx".into()),
                pull_request_id: None,
                explanation_id: None,
                seat: Seat::Agent,
                run_dir: dir.path().into(),
                cwd: std::path::PathBuf::from("/tmp/worktree"),
                socket_path: std::path::PathBuf::from("/tmp/ariadne.sock"),
                cli_bin: "/usr/local/bin/ariadne".into(),
                system_prompt: "SYSTEM PROMPT".into(),
                skill_index: "SKILL INDEX".into(),
                skill_supplements: "SKILL SUPPLEMENTS".into(),
                user_requester: false,
                tool_env: Vec::new(),
                skills_dir: None,
                initial_prompt: "DO THE TASK".into(),
                model: "test-model".into(),
                effort: None,
                extra_flags: Vec::new(),
                plan_mode: false,
            };
            let plan = if resume {
                crate::agents::plan_resume(&ctx, "acp-session-1", "continue").unwrap()
            } else {
                crate::agents::plan_spawn(&ctx).unwrap()
            };
            let launch: serde_json::Value = serde_json::from_str(
                &std::fs::read_to_string(dir.path().join("acp.json")).unwrap(),
            )
            .unwrap();
            let server = &launch["mcpServers"][0];
            let mut command = tokio::process::Command::new("ignored");
            apply_agent_launch_environment(&mut command, agent_id, Some(&plan.config), None);
            let content = command
                .as_std()
                .get_envs()
                .find(|(name, _)| *name == "OPENCODE_CONFIG_CONTENT")
                .and_then(|(_, value)| value)
                .expect("OpenCode config environment")
                .to_string_lossy();
            let content: serde_json::Value = serde_json::from_str(&content).unwrap();
            let expected_environment: serde_json::Map<String, serde_json::Value> = server["env"]
                .as_array()
                .unwrap()
                .iter()
                .map(|variable| {
                    (
                        variable["name"].as_str().unwrap().into(),
                        variable["value"].clone(),
                    )
                })
                .collect();
            assert_eq!(
                content,
                json!({
                    "mcp": { "ariadne": {
                        "type": "local",
                        "command": [server["command"].clone(), "mcp", "serve"],
                        "environment": expected_environment,
                    }}
                })
            );
        }

        let mut command = tokio::process::Command::new("ignored");
        apply_agent_launch_environment(&mut command, "stub", None, None);
        assert!(
            command
                .as_std()
                .get_envs()
                .all(|(name, _)| name != "OPENCODE_CONFIG_CONTENT")
        );
    }

    #[test]
    fn exhaustion_signals_are_classified_and_a_plain_error_is_not() {
        let patterns = crate::config::default_exhausted_patterns();
        assert_eq!(
            exhausted_reason(
                "stopped",
                Some(
                    &json!({"_meta": {"jetbrains": {"air": {"sessionFailure": {"category": "limit"}}}}})
                ),
                &patterns,
            ),
            Some("limit".into())
        );
        assert_eq!(
            exhausted_reason("RATE LIMIT reached", Some(&json!({})), &patterns),
            Some("rate limit".into())
        );
        assert_eq!(
            exhausted_reason(
                "You've hit your session limit",
                Some(&json!({"errorKind": "rate_limit"})),
                &patterns,
            ),
            Some("rate_limit".into())
        );
        assert_eq!(
            exhausted_reason(
                "Internal error",
                Some(
                    &json!({"details": "API error: 429 This request would exceed your account's rate limit."})
                ),
                &patterns,
            ),
            Some("rate limit".into())
        );
        assert_eq!(
            exhausted_reason(
                "authentication failed",
                Some(&json!({"kept": true})),
                &patterns,
            ),
            None
        );
    }

    #[test]
    fn common_error_detail_fields_and_long_json_are_readable() {
        for (data, expected) in [
            (json!({"details": "X"}), "X"),
            (json!({"detail": "X"}), "X"),
            (json!({"error": {"message": "X"}}), "X"),
            (json!({"details": "", "reason": "X"}), "X"),
            (json!("X"), "X"),
            (json!({"unknown": 7}), "{\"unknown\":7}"),
        ] {
            assert_eq!(acp_error_detail(&data), expected, "{data}");
        }
        let detail = acp_error_detail(&json!({"unknown": "x".repeat(500)}));
        assert!(detail.starts_with("{\"unknown\":\""));
        assert!(detail.ends_with('…'));
        assert!(detail.chars().count() <= 201);
    }

    /// The tool name is the first string among `name`, the Claude tool name
    /// and the title: a null candidate does not hide the next one.
    #[test]
    fn the_tool_name_is_the_first_string_candidate() {
        let name = |tool_call| permission_signature(&tool_call).tool_name;
        assert_eq!(name(json!({"name": "Bash", "title": "ls"})), "Bash");
        assert_eq!(
            name(
                json!({"name": null, "_meta": {"claudeCode": {"toolName": "Read"}},
                        "title": "Read /a"})
            ),
            "Read"
        );
        assert_eq!(name(json!({"name": null, "title": "ls"})), "ls");
        assert_eq!(name(json!({"toolCallId": "call-1"})), "call-1");
        assert_eq!(name(json!({})), "ACP tool");
    }

    /// Metric labels identify a provider tool or its category, never a title,
    /// call id, or request input that would create one series per call.
    #[test]
    fn metric_tool_names_do_not_fall_back_to_call_details() {
        assert_eq!(
            metric_tool_name_of(&json!({
                "name": "Read", "title": "Read Cargo.toml", "toolCallId": "call-1",
                "rawInput": {"path": "Cargo.toml"}, "kind": "read",
            })),
            "Read"
        );
        assert_eq!(
            metric_tool_name_of(&json!({
                "title": "Read Cargo.toml", "toolCallId": "call-2", "kind": "read",
            })),
            "read"
        );
        assert_eq!(
            metric_tool_name_of(&json!({
                "title": "Read Cargo.toml", "toolCallId": "call-3",
                "rawInput": {"path": "Cargo.toml"},
            })),
            "unknown"
        );
    }

    /// Empty content does not replace the raw output a finished call needs.
    #[test]
    fn empty_content_text_keeps_the_raw_output() {
        let payload = completed_tool_payload(
            json!("session"),
            &json!({
                "title": "Bash", "rawInput": {"command": "make"},
                "content": [{"type": "content", "content": {"type": "text", "text": ""}}],
                "rawOutput": {"stdout": "built"},
            }),
        );

        assert_eq!(payload["acp"]["rawOutput"], json!({"stdout": "built"}));
    }

    /// Every permission request is allowed: the allowing option wins
    /// wherever the agent put it, an unmarked list falls back to its first
    /// option, and only an empty one is answered with nothing to select.
    /// A live event takes its id and goes out under the store's event lock,
    /// the one a stored event holds from its id to its publication. A live
    /// event that has to wait for it takes its id after the one that held
    /// it, so it cannot pass a stored event with a lower id.
    #[tokio::test]
    async fn a_live_event_that_waits_for_the_event_lock_takes_its_id_after_the_one_that_held_it() {
        let dir = tempfile::tempdir().unwrap();
        let store = ariadne_store::Store::open(dir.path().join("test.db"))
            .await
            .unwrap();
        let runtime = super::AcpRuntime::new(store.clone());
        let (console, mut rx) = tokio::sync::broadcast::channel(8);
        let sink = super::EventSink {
            effect: None,
            runtime,
            session_id: "session".into(),
            launch_id: "launch".into(),
            task_id: None,
            agent_session: std::sync::Arc::new(std::sync::OnceLock::new()),
            spend: std::sync::Arc::default(),
            console,
        };
        let held = store.event_order().lock().await;
        let emitter = tokio::spawn(async move {
            sink.emit_live("agent_message_chunk", json!({"text": "late"}))
                .await;
        });
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
        let meanwhile = ariadne_core::id::new_id();
        drop(held);
        emitter.await.unwrap();

        let event = rx.recv().await.unwrap();
        assert!(
            event.id > meanwhile,
            "the waiting live event took its id after the lock was released: {} > {meanwhile}",
            event.id
        );
    }

    /// A kill's gate holds the session's next launch back: the launch waits
    /// for it as it waits for an agent still ending, and goes on once the
    /// gate is dropped. Here the launch then fails, on a program that is not
    /// there, which is the proof that it got past the wait.
    #[tokio::test]
    async fn a_launch_waits_for_the_gate_of_a_kill() {
        let (store, dir) = crate::test_store::open().await;
        let runtime = super::AcpRuntime::new(store);
        let (reaped, gate) = runtime.kill_gated("session");
        reaped.await;
        let launching = runtime.clone();
        let launch = tokio::spawn(async move {
            launching
                .launch(super::AcpLaunch {
                    session_id: "session".into(),
                    launch_id: "launch".into(),
                    program: dir.path().join("no-such-agent").display().to_string(),
                    agent_id: "stub".into(),
                    args: vec![],
                    env: vec![],
                    agent_env: Default::default(),
                    cwd: dir.path().to_path_buf(),
                    config: ariadne_core::acp::LaunchConfig {
                        version: 1,
                        system_prompt: String::new(),
                        initial_prompt: None,
                        model: "stub:test-model".into(),
                        effort: None,
                        resume_session_id: None,
                        mcp_servers: vec![],
                        plan_mode: false,
                        pin_required: false,
                    },
                    repository_id: "repo".into(),
                    repository_path: String::new(),
                    permission_mode: ariadne_core::PermissionMode::Auto,
                    orchestrated_goal: None,
                    default_mode: false,
                    gateway: None,
                })
                .await
        });
        for _ in 0..50 {
            tokio::task::yield_now().await;
        }
        assert!(!launch.is_finished(), "the launch went past the gate");

        drop(gate);
        let launched = tokio::time::timeout(std::time::Duration::from_secs(10), launch)
            .await
            .expect("the launch goes on once the gate is dropped")
            .unwrap();
        assert!(launched.is_err(), "the program is not there");
    }

    /// The SDK builds `initialize`, so what goes on the pipe is the SDK's
    /// shape and not one this crate writes. An agent reads it once, and what
    /// it reads decides whether the session can be pinned or compacted at
    /// all — so the shape is asserted here rather than left to the stub,
    /// which echoes whatever it is sent.
    #[test]
    fn initialize_tells_the_agent_what_the_daemon_supports() {
        let params = super::to_params(&super::initialize()).unwrap();
        assert_eq!(params["protocolVersion"], json!(1));
        assert_eq!(params["clientInfo"]["name"], json!("ariadne"));

        let capabilities = &params["clientCapabilities"];
        assert_eq!(
            capabilities["fs"],
            json!({"readTextFile": false, "writeTextFile": false}),
            "the daemon reads and writes the worktree itself: {capabilities}"
        );
        assert_eq!(capabilities["terminal"], json!(false));
        assert_eq!(
            capabilities["subagents"],
            json!({}),
            "the agent announces its children and sends their updates: {capabilities}"
        );
        assert!(
            capabilities["session"]["configOptions"].is_object(),
            "config options carry the model and effort pins: {capabilities}"
        );
        assert_eq!(
            capabilities["session"]["compaction"],
            json!({}),
            "the daemon stores each compaction the agent reports: {capabilities}"
        );
        assert_eq!(
            capabilities["session"]["notices"],
            json!({}),
            "the daemon stores each notice the agent sends: {capabilities}"
        );
        assert_eq!(
            capabilities["plan"],
            json!({}),
            "the daemon stores plans by id: {capabilities}"
        );
        assert_eq!(
            capabilities["elicitation"],
            json!({"form": {}}),
            "an agent asks the user with a form, and with no other mode: {capabilities}"
        );
    }

    /// Codex asks the user in its default mode only with this feature on,
    /// and the configuration the daemon was given is kept beside it.
    #[test]
    fn codex_runs_with_the_question_feature_on() {
        let config: serde_json::Value = serde_json::from_str(&super::codex_config(None)).unwrap();
        assert_eq!(
            config,
            json!({"features": {"default_mode_request_user_input": true}})
        );
        let given = r#"{"model": "o3", "features": {"web_search": true}}"#;
        let config: serde_json::Value =
            serde_json::from_str(&super::codex_config(Some(given))).unwrap();
        assert_eq!(
            config,
            json!({"model": "o3", "features": {"web_search": true,
                                               "default_mode_request_user_input": true}})
        );
    }

    /// What a `session/set_config_option` puts on the wire.
    ///
    /// The value is flattened into the request, so a select option's id is
    /// `value` itself and a boolean carries a `type` beside it. Read off the
    /// value type alone it looks like an object, `{"value": "<id>"}`, and it
    /// is not: an agent sent that answers `Invalid params` and refuses the
    /// option, as claude-agent-acp, codex-acp and `opencode acp` all three
    /// did when asked on 2026-09-20. The shapes are asserted here so the
    /// difference is a failing test rather than a launch that pins nothing.
    #[test]
    fn a_config_option_is_set_by_its_value_flattened_into_the_request() {
        use agent_client_protocol::v1::schema::{
            SessionConfigOptionValue as Value, SetSessionConfigOptionRequest as Request,
        };

        let select = Request::new("sess", "model", Value::value_id("gpt-5.6"));
        assert_eq!(
            super::to_params(&select).unwrap(),
            json!({"sessionId": "sess", "configId": "model", "value": "gpt-5.6"}),
            "a select option's value is the id itself"
        );

        let boolean = Request::new("sess", "brave_mode", Value::boolean(true));
        assert_eq!(
            super::to_params(&boolean).unwrap(),
            json!({
                "sessionId": "sess", "configId": "brave_mode",
                "type": "boolean", "value": true
            }),
            "a boolean option carries its type beside the value"
        );
    }

    /// A tool is Ariadne's only as `mcp__<server>__<tool>`, for the server
    /// the daemon passed (acp-runtime, "Name of an Ariadne tool").
    #[test]
    fn an_ariadne_tool_is_named_by_the_server_the_daemon_passed() {
        use super::names_server_tool as named;
        assert!(named("ariadne", "mcp__ariadne__create_task"));
        assert!(!named("ariadne", "mcp__other__create_task"));
        assert!(!named("ariadne", "mcp__ariadne__create__task"));
        assert!(!named("ariadne", "mcp__ariadne__"));
        assert!(!named("ariadne", "mcp__ariadne2__create_task"));
        assert!(!named("ariadne", "create_task"));
    }

    /// A launch an earlier release retained names no default mode. Its relay
    /// holds a setup without that call, and a reconnect refuses any other.
    #[test]
    fn a_launch_retained_by_an_earlier_release_sets_no_default_mode() {
        let mut launch = serde_json::to_value(super::AcpLaunch {
            session_id: "s".into(),
            launch_id: "l".into(),
            program: "claude-agent-acp".into(),
            agent_id: "claude-acp".into(),
            args: Vec::new(),
            env: Vec::new(),
            agent_env: Default::default(),
            cwd: "/".into(),
            config: ariadne_core::acp::LaunchConfig {
                version: 1,
                system_prompt: String::new(),
                initial_prompt: None,
                model: "claude-acp:test-model".into(),
                effort: None,
                resume_session_id: None,
                mcp_servers: vec![],
                plan_mode: false,
                pin_required: false,
            },
            repository_id: String::new(),
            repository_path: String::new(),
            permission_mode: ariadne_core::PermissionMode::Ask,
            orchestrated_goal: None,
            default_mode: true,
            gateway: None,
        })
        .unwrap();
        let read = |launch: &Value| {
            serde_json::from_value::<super::AcpLaunch>(launch.clone())
                .unwrap()
                .default_mode
        };
        assert!(read(&launch));
        launch.as_object_mut().unwrap().remove("default_mode");
        assert!(!read(&launch));
    }

    /// A session whose mode before `plan` is unknown goes back to
    /// `default`, else to the first offered mode that is not `plan`
    /// (acp-runtime, "Mode after the approval").
    #[test]
    fn an_unknown_mode_before_plan_mode_ends_in_default() {
        let plan = |offered: &[&str]| super::ModeOffer {
            switch: super::ModeSwitch::SessionMode,
            before: None,
            offered: offered.iter().map(|mode| mode.to_string()).collect(),
            agent_session: "s".into(),
        };
        assert_eq!(
            plan(&["plan", "acceptEdits", "default"])
                .mode_after()
                .as_deref(),
            Some("default")
        );
        assert_eq!(
            plan(&["plan", "acceptEdits"]).mode_after().as_deref(),
            Some("acceptEdits")
        );
        assert_eq!(plan(&["plan"]).mode_after(), None);
    }

    #[test]
    fn the_allowing_option_is_selected_wherever_it_stands() {
        let request = json!({"options": [
            {"optionId": "no", "name": "Reject", "kind": "reject_once"},
            {"optionId": "yes", "name": "Allow", "kind": "allow_once"},
        ]});
        assert_eq!(approved_option(&request).as_deref(), Some("yes"));

        let unmarked = json!({"options": [
            {"optionId": "first", "name": "Only"},
        ]});
        assert_eq!(approved_option(&unmarked).as_deref(), Some("first"));

        assert_eq!(approved_option(&json!({"options": []})), None);
        assert_eq!(approved_option(&json!({})), None);
    }

    /// The standard and quota shapes name cache reads differently, and the
    /// quota figure wins because it includes the adapter's subagents. Both
    /// keep cache writes in input and out of cached input.
    #[test]
    fn prompt_usage_maps_each_adapter_shape_and_prefers_quota() {
        let standard = json!({"usage": {
            "inputTokens": 10,
            "cachedReadTokens": 20,
            "cachedWriteTokens": 30,
            "outputTokens": 40,
        }});
        assert_eq!(
            usage_for_prompt_response(&standard),
            Some(TokenUsage {
                input_tokens: 60,
                cached_input_tokens: 20,
                cache_write_input_tokens: 30,
                output_tokens: 40,
                ..TokenUsage::default()
            })
        );

        let quota = json!({
            "usage": {"inputTokens": 100, "outputTokens": 200},
            "_meta": {"quota": {"token_count": {
                "inputTokens": 4,
                "cachedInputTokens": 5,
                "cachedWriteTokens": 6,
                "outputTokens": 7,
            }}},
        });
        assert_eq!(
            usage_for_prompt_response(&quota),
            Some(TokenUsage {
                input_tokens: 15,
                cached_input_tokens: 5,
                cache_write_input_tokens: 6,
                output_tokens: 7,
                ..TokenUsage::default()
            })
        );

        // A turn measured on claude-agent-acp 0.79.0: its transcript agrees.
        let measured = json!({"_meta": {"quota": {"token_count": {
            "inputTokens": 10,
            "cachedInputTokens": 90232,
            "cachedWriteTokens": 10189,
            "outputTokens": 291,
        }}}});
        assert_eq!(
            usage_for_prompt_response(&measured),
            Some(TokenUsage {
                input_tokens: 100431,
                cached_input_tokens: 90232,
                cache_write_input_tokens: 10189,
                output_tokens: 291,
                ..TokenUsage::default()
            })
        );

        // Cache reads alone are cached input; a write stays in input only.
        let written = json!({"usage": {
            "inputTokens": 1,
            "cachedWriteTokens": 4,
            "outputTokens": 2,
        }});
        assert_eq!(
            usage_for_prompt_response(&written),
            Some(TokenUsage {
                input_tokens: 5,
                cached_input_tokens: 0,
                cache_write_input_tokens: 4,
                output_tokens: 2,
                ..TokenUsage::default()
            })
        );

        // Codex's quota names its cache writes in another way.
        let codex = json!({"_meta": {"quota": {"token_count": {
            "inputTokens": 8019,
            "cachedInputTokens": 2674159,
            "cacheWriteInputTokens": 11,
            "outputTokens": 2844,
            "reasoningOutputTokens": 761,
        }}}});
        assert_eq!(
            usage_for_prompt_response(&codex),
            Some(TokenUsage {
                input_tokens: 2682189,
                cached_input_tokens: 2674159,
                cache_write_input_tokens: 11,
                output_tokens: 2844,
                ..TokenUsage::default()
            })
        );

        let malformed_quota = json!({
            "usage": {"inputTokens": 8, "outputTokens": 9},
            "_meta": {"quota": {"token_count": {"inputTokens": "bad"}}},
        });
        assert_eq!(
            usage_for_prompt_response(&malformed_quota),
            Some(TokenUsage {
                input_tokens: 8,
                cached_input_tokens: 0,
                output_tokens: 9,
                ..TokenUsage::default()
            })
        );
        assert_eq!(usage_for_prompt_response(&json!({})), None);
    }

    /// OpenCode 2.5.1 counts the reasoning apart from the output, and Codex
    /// inside it. Only the total tells the two apart.
    #[test]
    fn reasoning_apart_from_the_output_is_output() {
        let output = |total: u64| {
            usage_for_prompt_response(&json!({"usage": {
                "totalTokens": total,
                "inputTokens": 123,
                "cachedReadTokens": 5952,
                "outputTokens": 30,
                "thoughtTokens": 11,
            }}))
            .unwrap()
            .output_tokens
        };
        assert_eq!(output(6116), 41, "the total holds the reasoning apart");
        assert_eq!(output(6105), 30, "the output holds the reasoning");
    }
}
