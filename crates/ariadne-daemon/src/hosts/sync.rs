//! The push of this daemon's catalogs and settings to each host (hosts).
//!
//! One task per configured host. When the host is `ready` it pushes every
//! skill, workflow and learned permission, the AI permission settings and the
//! settings of each repository the host has a checkout of. The host clones
//! and registers each forge repository it lacks first. After that it
//! pushes each local change as the bus carries it. Every push goes through
//! the host's own API, so the host checks it as it checks any other write.
//! A failed push is tried again on its own with a capped backoff for as long
//! as the host stays `ready`, and holds back no other push. Nothing is ever read back from the host into this
//! daemon: writes go to the local daemon, and flow one way.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use ariadne_api::agents::{
    AcpAgentDto, AgentOperationPhase, AgentOperationState, AgentSetDto, AgentSetRowDto,
    AgentSetState, AgentSetStatusDto,
};
use ariadne_api::ai_gateways::{
    AiGatewayDto, DecisionModelDto, SetCodingModelsRequest, UpdateAiGatewayRequest,
};
use ariadne_api::dashboards::{CreateDashboardRequest, DashboardDto, UpdateDashboardRequest};
use ariadne_api::hosts::{
    ConfigSyncDto, HostLimitsDto, MissingRepositoryDto, PortableConfigDto, SyncDigestDto,
    SyncProblemDto, SyncProblemKind, SyncState,
};
use ariadne_api::models::{SyncModelEntry, SyncModelsRequest};
use ariadne_api::permissions::{
    AiPermissionsStatusDto, LearnedPermissionDto, LearnedPermissionLevel,
    LearnedPermissionsResponse, RecordLearnedPermissionRequest, UpdateAiPermissionsRequest,
};
use ariadne_api::repositories::{
    CloneRepositoryRequest, ForgeTunnelDto, ForgeUpdate, RepositoryDto, SetTunnelRequest,
    UpdateRepositoryRequest,
};
use ariadne_api::skills::{CreateSkillRequest, SkillDto, UpdateSkillRequest};
use ariadne_api::stream::DomainEvent;
use ariadne_api::tasks::{RemoteTaskProtocol, TASK_TREE};
use ariadne_api::workflows::{
    CreateWorkflowRequest, UpdateWorkflowRequest, WorkflowDto, WorkflowEntryDto,
};
use ariadne_client::{Client, ClientError};
use ariadne_core::models::ModelRank;
use ariadne_store::AiPermissionSettings;
use axum::http::{Method, StatusCode};
use serde::de::DeserializeOwned;
use tokio::sync::broadcast::{self, error::RecvError, error::TryRecvError};
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep_until};
use tracing::warn;

use super::clone::{known_host_entries, ssh_host};
use super::scan::Change;
use super::{Inner, Reconnect};
use crate::bus::BusEvent;
use crate::http::convert::{
    dashboard_dto, learned_permission_dto, repository_dto, skill_dto, workflow_dto,
};
use crate::portable::machine_path;

/// The longest wait between two tries of one push.
const BACKOFF_CAP: Duration = Duration::from_secs(60);

/// How much longer than its own clone bound the sync waits for a host to
/// answer a clone.
const CLONE_ANSWER: Duration = Duration::from_secs(60);

/// Reapply settings and permissions after an explicit repository population.
/// A connection that is not ready gets the normal initial push when it connects.
/// It clones nothing: the sync task of the host clones what is still missing.
pub(super) async fn after_registration(hosts: &super::Hosts, name: &str) -> Result<(), String> {
    let owner = hosts
        .0
        .extra
        .lock()
        .unwrap()
        .iter()
        .find(|h| h.0.cfg.hosts.iter().any(|(n, _)| n == name))
        .cloned()
        .unwrap_or_else(|| hosts.clone());
    let Some(index) = owner.0.cfg.hosts.iter().position(|(n, _)| n == name) else {
        return Ok(());
    };
    let Some(endpoint) = owner.0.ready[index].borrow().clone() else {
        return Ok(());
    };
    let mut pusher = Pusher::new(
        &owner.0,
        index,
        owner.0.client(&owner.0.cfg.hosts[index].0, &endpoint),
        None,
        ModelSettings::default(),
        false,
    );
    let mut pushes = Pushes::default();
    for push in pusher.everything(false).await? {
        pusher.push(&push, &mut pushes).await?;
    }
    Ok(())
}

/// Where a host takes the set of agents, and tells how far it is with it.
const AGENT_SET: &str = "/v1/acp-agents/installed";

fn agent_set_digest(set: &AgentSetDto) -> String {
    let agents = set.agents.iter();
    crate::sync_digest::agent_set(agents.map(|a| (a.id.as_str(), a.version.as_str())))
}

/// One thing to push to a host.
#[derive(Clone)]
enum Push {
    /// Everything: the host has just become `ready`, or this task fell
    /// behind the bus and cannot tell what it missed. Run as a push of each
    /// item.
    All,
    Skill(SkillDto),
    SkillDeleted(String),
    Workflow(WorkflowDto),
    WorkflowDeleted(String),
    /// The settings of the repositories of a scope. The host repository list
    /// is read afresh when pushed.
    Repositories(Scope),
    /// The settings of one repository, to the host repository of its pair
    /// (daemon-link, "Push of an updated repository").
    Repository(String),
    /// Read the digest of the host and push what differs (daemon-link, "Digest
    /// read before the push"). `bool`: the read follows a push, and is not the
    /// periodic one.
    Drift(bool),
    Learned(LearnedPermissionDto),
    LearnedDeleted(LearnedPermissionDto),
    Ai(AiChoice),
    Config,
    /// The ranks and disabled flags of the models, diffed against what the
    /// host last took. Read afresh when pushed.
    Models,
    /// The ranks and disabled flags of these models, each with what the
    /// digest found different: `(id, rank, disabled)`.
    ModelEntries(Vec<(String, bool, bool)>),
    Dashboard(DashboardDto),
    DashboardDeleted(String),
    /// The local tunnel switch. Only the switch goes: the host opens its own
    /// channel and registers its own hooks (webhooks-and-tunnel).
    Tunnel(bool),
    /// The AI gateway of this name. Read afresh when pushed, since no event
    /// carries its key (ai-gateways).
    AiGateway(String),
    AiGatewayDeleted(String),
    DecisionModel,
    /// The installed agents (agent-install, "Digest item of the set"). Read
    /// afresh when pushed.
    Agents,
    /// The same, where a record can have changed: it sends nothing where the
    /// host took the same set last.
    AgentsMoved,
    /// Read how far the host is with the set it took (agent-install, "Status
    /// read of the source").
    AgentStatus,
    /// One agent that the host failed to install. It is never queued: it is
    /// the problem of that agent, which the push of the set tries again.
    Agent(String),
    /// The one push that stands for each workflow and each repository option
    /// of a host of the release before, which takes none. It fails until the
    /// host is updated (hosts, "Problem of a host of the release before").
    HostUpdate,
}

/// Which repositories a push of the repositories covers.
#[derive(Clone, Debug, PartialEq)]
enum Scope {
    /// Each paired repository.
    All,
    /// This repository, and each other one whose pair moved since the last
    /// read (daemon-link, "Pairing again").
    Moved(String),
    /// These repositories, whose digest differs.
    Ids(Vec<String>),
    /// Only the repositories that the host has just cloned.
    Missing,
}

/// The item a push is about: a later push of the same item replaces a
/// failed one.
#[derive(PartialEq)]
enum Item<'a> {
    All,
    Drift,
    Skill(&'a str),
    Workflow(&'a str),
    Repositories,
    Repository(&'a str),
    ModelEntries,
    Learned(&'a str, &'a str, LearnedPermissionLevel, &'a str),
    Ai,
    Config,
    Models,
    Dashboard(&'a str),
    Tunnel,
    AiGateway(&'a str),
    DecisionModel,
    Agents,
    AgentStatus,
    Agent(&'a str),
    HostUpdate,
}

impl Push {
    fn is_deletion(&self) -> bool {
        matches!(
            self,
            Self::SkillDeleted(_)
                | Self::WorkflowDeleted(_)
                | Self::LearnedDeleted(_)
                | Self::DashboardDeleted(_)
                | Self::AiGatewayDeleted(_)
        )
    }

    /// The item of a reason that names none.
    fn label(&self) -> String {
        match self {
            Push::All => "full push".into(),
            Push::Drift(_) => "sync digest".into(),
            Push::Skill(skill) => format!("skill {}", skill.name),
            Push::SkillDeleted(name) => format!("skill {name}"),
            Push::Workflow(workflow) => format!("workflow {}", workflow.name),
            Push::WorkflowDeleted(name) => format!("workflow {name}"),
            Push::Repositories(_) => "repositories".into(),
            Push::Repository(id) => format!("repository {id}"),
            Push::Learned(row) | Push::LearnedDeleted(row) => {
                format!("learned permission {}", row.id)
            }
            Push::Ai(_) => "AI permission settings".into(),
            Push::Config => "daemon configuration".into(),
            Push::Models | Push::ModelEntries(_) => "model settings".into(),
            Push::Dashboard(dashboard) => format!("dashboard {}", dashboard.name),
            Push::DashboardDeleted(name) => format!("dashboard {name}"),
            Push::Tunnel(_) => "tunnel switch".into(),
            Push::AiGateway(name) | Push::AiGatewayDeleted(name) => format!("AI gateway {name}"),
            Push::DecisionModel => "default decision model".into(),
            Push::Agents | Push::AgentsMoved => "installed agents".into(),
            Push::AgentStatus => "agent status".into(),
            Push::Agent(id) => format!("agent {id}"),
            Push::HostUpdate => "workflows".into(),
        }
    }

    fn item(&self) -> Item<'_> {
        match self {
            Push::All => Item::All,
            Push::Skill(skill) => Item::Skill(&skill.name),
            Push::SkillDeleted(name) => Item::Skill(name),
            Push::Workflow(workflow) => Item::Workflow(&workflow.name),
            Push::WorkflowDeleted(name) => Item::Workflow(name),
            Push::Repositories(_) => Item::Repositories,
            Push::Repository(id) => Item::Repository(id),
            Push::Drift(_) => Item::Drift,
            Push::ModelEntries(_) => Item::ModelEntries,
            Push::Learned(row) | Push::LearnedDeleted(row) => {
                Item::Learned(&row.repository_id, &row.tool_name, row.level, &row.key)
            }
            Push::Ai(_) => Item::Ai,
            Push::Config => Item::Config,
            Push::Models => Item::Models,
            Push::Dashboard(dashboard) => Item::Dashboard(&dashboard.name),
            Push::DashboardDeleted(name) => Item::Dashboard(name),
            Push::Tunnel(_) => Item::Tunnel,
            Push::AiGateway(name) | Push::AiGatewayDeleted(name) => Item::AiGateway(name),
            Push::DecisionModel => Item::DecisionModel,
            Push::Agents | Push::AgentsMoved => Item::Agents,
            Push::AgentStatus => Item::AgentStatus,
            Push::Agent(id) => Item::Agent(id),
            Push::HostUpdate => Item::HostUpdate,
        }
    }
}

/// Whether the record of `agent` can have changed: an install writes it
/// before its probe, and every other operation at its end.
fn record_can_have_moved(agent: &AcpAgentDto) -> bool {
    agent.operation.as_ref().is_none_or(|operation| {
        operation.state == AgentOperationState::Running
            && operation.phase == AgentOperationPhase::Probing
    })
}

/// What the user chose for the AI permission model.
#[derive(Debug, Clone, PartialEq)]
struct AiChoice {
    enabled: bool,
    allow_threshold: f64,
    deny_threshold: f64,
    gateway: Option<String>,
    model: Option<String>,
}

impl From<&AiPermissionsStatusDto> for AiChoice {
    fn from(status: &AiPermissionsStatusDto) -> Self {
        Self {
            enabled: status.enabled,
            allow_threshold: status.allow_threshold,
            deny_threshold: status.deny_threshold,
            gateway: status.gateway.clone(),
            model: status.model.clone(),
        }
    }
}

impl From<AiPermissionSettings> for AiChoice {
    fn from(settings: AiPermissionSettings) -> Self {
        Self {
            enabled: settings.enabled,
            allow_threshold: settings.allow_threshold,
            deny_threshold: settings.deny_threshold,
            gateway: settings.gateway,
            model: settings.model,
        }
    }
}

/// Keep host `index` in sync until the bus closes.
pub(super) async fn run(
    inner: Arc<Inner>,
    index: usize,
    mut events: broadcast::Receiver<BusEvent>,
    mut changes: broadcast::Receiver<Change>,
    mut requests: mpsc::UnboundedReceiver<Reconnect>,
) {
    let mut ready = inner.ready[index].subscribe();
    let base = inner.timeouts.host_sync_retry;
    let name = inner.cfg.hosts[index].0.clone();
    // What the host last took of the models. It outlives a recovery, so the
    // next push can still send a clear that was made while the host was
    // away. `None` until the first push.
    let mut models_sent: Option<ModelSettings> = None;
    let mut pushes = Pushes::default();
    let mut warnings = HashMap::new();
    loop {
        // Until the host is ready, a change waits for the push of
        // everything that its readiness starts.
        let endpoint = loop {
            if let Some(endpoint) = ready.borrow_and_update().clone() {
                break endpoint;
            }
            tokio::select! {
                changed = ready.changed() => if changed.is_err() { return },
                // The host is not `ready`: there is nothing to push now.
                Some(done) = requests.recv() => { let _ = done.send(()); }
                event = events.recv() => match event {
                    Ok(event) => pushes.enqueue(&event.event),
                    Err(RecvError::Lagged(_)) => pushes.enqueue_all(),
                    Err(RecvError::Closed) => return,
                },
            }
        };
        // What the files and the flags did meanwhile is in the push of
        // everything.
        while matches!(changes.try_recv(), Ok(_) | Err(TryRecvError::Lagged(_))) {}
        let client = inner.client(&name, &endpoint);
        let mut pusher = Pusher::new(
            &inner,
            index,
            client.clone(),
            Some(client.with_request_timeout(inner.timeouts.repository_clone + CLONE_ANSWER)),
            models_sent.clone().unwrap_or_default(),
            models_sent.is_some(),
        );
        pusher.warnings = std::mem::take(&mut warnings);
        pushes.failed.clear();
        pushes.agents_tried_again = false;
        pushes.verify = false;
        pushes.after_drift = false;
        pushes.enqueue_all();
        let mut models_tick = tokio::time::interval(inner.timeouts.host_check);
        models_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut backoff = base;
        // When the failed pushes are next tried; `None` while none failed.
        let mut retry_at: Option<Instant> = None;
        pushes.next_retry_at = None;
        // A sync asked on `requests`: answered once the push of everything
        // starts again.
        let mut requested: Option<Reconnect> = None;
        'ready: loop {
            if ready.has_changed().unwrap_or(true) {
                break 'ready;
            }
            loop {
                match events.try_recv() {
                    Ok(event) => pushes.enqueue(&event.event),
                    Err(TryRecvError::Lagged(_)) => pushes.enqueue_all(),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Closed) => return,
                }
            }
            loop {
                match changes.try_recv() {
                    Ok(change) => pusher.on_change(&mut pushes, change).await,
                    Err(TryRecvError::Lagged(_)) => pushes.enqueue_all(),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Closed) => return,
                }
            }
            // The pushes of a queue are done: read the digest again, to see
            // that they landed (daemon-link, "Digest read after the queue
            // empties").
            if pushes.queue.is_empty() && pushes.verify && pusher.digest.supported() {
                pushes.verify = false;
                pushes.queue.push_back(Push::Drift(true));
            }
            pushes.show(&inner, index, &pusher.warnings, pusher.pending_restart);
            if let Some(push) = pushes.queue.pop_front() {
                tokio::select! {
                    biased;
                    _ = ready.changed() => break 'ready,
                    Some(done) = requests.recv() => {
                        requested = Some(done);
                        break 'ready;
                    }
                    () = pushes.run(&mut pusher, push) => {}
                }
                if pushes.settled() {
                    backoff = base;
                }
                if pushes.failed.is_empty() {
                    retry_at = None;
                } else if retry_at.is_none() {
                    retry_at = Some(Instant::now() + backoff);
                }
                pushes.next_retry_at = retry_at.map(wall_time);
                pushes.show(&inner, index, &pusher.warnings, pusher.pending_restart);
                continue;
            }
            let far = Instant::now() + Duration::from_secs(86_400);
            tokio::select! {
                _ = models_tick.tick() => {
                    pushes.agents_tick();
                    pusher.models_tick(&mut pushes).await;
                }
                () = sleep_until(retry_at.unwrap_or(far)), if retry_at.is_some() => {
                    tokio::select! {
                        biased;
                        _ = ready.changed() => break 'ready,
                        Some(done) = requests.recv() => {
                            requested = Some(done);
                            break 'ready;
                        }
                        () = pushes.retry(&mut pusher) => {}
                    }
                    backoff = (backoff * 2).min(BACKOFF_CAP);
                    retry_at = (!pushes.failed.is_empty()).then(|| Instant::now() + backoff);
                    pushes.next_retry_at = retry_at.map(wall_time);
                    if pushes.settled() {
                        backoff = base;
                    }
                }
                // A sync asked now: the push of everything starts again, with
                // the first wait of the backoff (hosts).
                Some(done) = requests.recv() => {
                    requested = Some(done);
                    break 'ready;
                }
                () = sleep_until(pusher.next_digest.unwrap_or(far)), if pusher.next_digest.is_some() => {
                    pusher.next_digest = None;
                    pushes.supersede(&Push::Drift(false));
                    pushes.queue.push_back(Push::Drift(false));
                }
                changed = ready.changed() => {
                    if changed.is_err() { return }
                    if ready.borrow().as_deref() != Some(endpoint.as_str()) { break 'ready }
                }
                event = events.recv() => match event {
                    Ok(event) => pushes.enqueue(&event.event),
                    Err(RecvError::Lagged(_)) => pushes.enqueue_all(),
                    Err(RecvError::Closed) => return,
                },
                change = changes.recv() => match change {
                    Ok(change) => pusher.on_change(&mut pushes, change).await,
                    Err(broadcast::error::RecvError::Lagged(_)) => pushes.enqueue_all(),
                    Err(broadcast::error::RecvError::Closed) => return,
                },
            }
        }
        warnings = pusher.warnings;
        if pusher.models_known {
            models_sent = Some(pusher.models_sent.clone());
        }
        // The host left `ready`, or a sync was asked: what is left waits for
        // the next push of everything. The problems stay until a push repairs
        // them.
        pushes.next_retry_at = None;
        // A cut retry round published nothing: its repairs go out here.
        let problems = pushes.failures();
        inner.set_sync(index, |sync| {
            sync.state = SyncState::Pending;
            sync.error = None;
            sync.problems = problems;
            sync.next_retry_at = None;
        });
        if let Some(done) = requested {
            let _ = done.send(());
        }
    }
}

/// Each local workflow, by name, but an included one before each workflow that
/// includes it: a host refuses an include that it does not have (hosts, "Order
/// of the workflow push").
async fn workflows_to_push(
    store: &ariadne_store::Store,
) -> Result<Vec<WorkflowDto>, ariadne_store::StoreError> {
    fn place(name: &str, left: &mut BTreeMap<String, WorkflowDto>, ordered: &mut Vec<WorkflowDto>) {
        // Taken out before its includes, so a cycle ends.
        if let Some(workflow) = left.remove(name) {
            for include in includes(&workflow.steps) {
                place(include, left, ordered);
            }
            ordered.push(workflow);
        }
    }
    fn includes(entries: &[WorkflowEntryDto]) -> Vec<&str> {
        entries
            .iter()
            .flat_map(|entry| match entry {
                WorkflowEntryDto::Include(include) => vec![include.workflow.as_str()],
                WorkflowEntryDto::Step(step) => includes(step.subflow.as_deref().unwrap_or(&[])),
            })
            .collect()
    }
    let mut left: BTreeMap<String, WorkflowDto> = store
        .list_workflows()
        .await?
        .into_iter()
        .map(|row| (row.name.clone(), workflow_dto(row)))
        .collect();
    let names: Vec<String> = left.keys().cloned().collect();
    let mut ordered = Vec::new();
    for name in names {
        place(&name, &mut left, &mut ordered);
    }
    Ok(ordered)
}

/// The time now, as RFC 3339.
fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// The wall time of the instant `at`, as RFC 3339.
fn wall_time(at: Instant) -> String {
    let wait = chrono::Duration::from_std(at.saturating_duration_since(Instant::now()))
        .unwrap_or_default();
    (chrono::Utc::now() + wait).to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// A push that failed and that no push has repaired yet.
struct Problem {
    /// The last push of the item that failed.
    push: Push,
    item: String,
    message: String,
    /// When it last failed, as RFC 3339.
    at: String,
    attempts: u32,
}

/// What is left to push to a `ready` host.
#[derive(Default)]
struct Pushes {
    /// The pushes not tried yet, in the order of the changes.
    queue: VecDeque<Push>,
    /// The pushes that failed, each with why, tried again on their own
    /// after the backoff. A failed push holds back no other one.
    failed: Vec<(Push, String)>,
    /// Deletes cannot be reconstructed from the current catalog after reconnect.
    /// Keep them until delivered or superseded, including during a cancelled retry.
    pending_deletions: Vec<Push>,
    /// A push has run since the last read of the digest, so the next read
    /// checks that it landed (daemon-link, "Digest read after the queue
    /// empties").
    verify: bool,
    /// A read of the digest found items and pushed them, and no later change
    /// came. The read after those pushes checks them, but if the host still
    /// differs it pushes nothing: the next timed read does. So a host that
    /// never agrees is written once for each interval, not in a loop.
    after_drift: bool,
    /// Each failed push that no push has repaired yet, in the order they
    /// first failed. They outlive a recovery.
    problems: Vec<Problem>,
    /// When the failed pushes are next tried, as RFC 3339.
    next_retry_at: Option<String>,
    /// How far the host is with the set it took, as it said last.
    agents: Vec<AgentSetRowDto>,
    /// When each agent of `agents` became blocked, as RFC 3339.
    blocked_at: HashMap<String, String>,
    /// The set went to the host again after an agent failed, and the host is
    /// not done with it. The wait of the retries keeps growing meanwhile.
    agents_tried_again: bool,
    /// The agents that failed since the set went to the host last. Each read
    /// of the host names them again, and that is no new attempt.
    agents_failed: HashSet<String>,
}

impl Pushes {
    /// Whether nothing failed, so that the next failure waits the first wait.
    fn settled(&self) -> bool {
        self.failed.is_empty() && !self.agents_tried_again
    }

    fn agents_pending(&self) -> bool {
        self.agents
            .iter()
            .any(|agent| agent.state == AgentSetState::Pending)
    }

    /// Ask the host again while it installs an agent.
    fn agents_tick(&mut self) {
        let asked = |push: &Push| push.item() == Item::AgentStatus;
        if self.agents_pending()
            && !self.queue.iter().any(asked)
            && !self.failed.iter().any(|(push, _)| asked(push))
        {
            self.queue.push_back(Push::AgentStatus);
        }
    }

    /// Take what the host says of each agent of its set. An agent that it
    /// failed to install fails the push of the set, which is tried again as
    /// any other one.
    fn take_agents(&mut self, pusher: &Pusher<'_>, agents: Vec<AgentSetRowDto>) {
        self.problems.retain(|problem| match &problem.push {
            Push::Agent(id) => agents.iter().any(|agent| {
                agent.id == *id
                    && matches!(agent.state, AgentSetState::Failed | AgentSetState::Pending)
            }),
            _ => true,
        });
        let mut before = std::mem::take(&mut self.blocked_at);
        for agent in &agents {
            if agent.state == AgentSetState::Blocked {
                let at = before.remove(&agent.id).unwrap_or_else(now);
                self.blocked_at.insert(agent.id.clone(), at);
            }
        }
        self.agents = agents;
        let failed: Vec<(String, String)> = self
            .agents
            .iter()
            .filter(|agent| agent.state == AgentSetState::Failed)
            .map(|agent| {
                let cause = agent.error.clone().unwrap_or_default();
                (agent.id.clone(), format!("agent {}: {cause}", agent.id))
            })
            .collect();
        if failed.is_empty() {
            self.agents_tried_again &= self.agents_pending();
            return;
        }
        self.agents_tried_again = true;
        // Where the set waits for its retry already, an agent that fails later
        // joins that wait.
        let waits = |(push, _): &(Push, String)| push.item() == Item::Agents;
        if !self.failed.iter().any(waits) {
            self.agents_failed.clear();
        }
        let mut reasons = Vec::new();
        let mut later = false;
        for (id, reason) in failed {
            if self.agents_failed.insert(id.clone()) {
                self.record_problem(&Push::Agent(id), &reason);
                later = true;
            }
            reasons.push(reason);
        }
        if later {
            self.retry_failed(pusher, Push::Agents, reasons.join("; "));
        }
    }

    /// Read how far the host is with its set.
    async fn agent_status(&mut self, pusher: &Pusher<'_>) {
        self.supersede(&Push::AgentStatus);
        match pusher.agent_status().await {
            Ok(agents) => {
                self.repair(&Push::AgentStatus);
                self.take_agents(pusher, agents);
            }
            Err(error) => self.fail(pusher, Push::AgentStatus, error),
        }
    }

    /// Queue the push a local change asks for, if it asks for one. A newer
    /// push of the same item replaces a failed one, here and again when it
    /// runs.
    fn enqueue(&mut self, event: &DomainEvent) {
        let push = match event {
            DomainEvent::SkillCreated(skill) | DomainEvent::SkillUpdated(skill) => {
                Push::Skill(skill.clone())
            }
            DomainEvent::SkillDeleted(deleted) => Push::SkillDeleted(deleted.id.clone()),
            DomainEvent::WorkflowCreated(workflow) | DomainEvent::WorkflowUpdated(workflow) => {
                Push::Workflow(workflow.clone())
            }
            DomainEvent::WorkflowDeleted(deleted) => Push::WorkflowDeleted(deleted.id.clone()),
            DomainEvent::RepositoryUpdated(repository) => Push::Repository(repository.id.clone()),
            DomainEvent::RepositoryCreated(RepositoryDto { id, .. })
            | DomainEvent::RepositoryDeleted(ariadne_api::stream::DeletedDto { id, .. }) => {
                Push::Repositories(Scope::Moved(id.clone()))
            }
            DomainEvent::LearnedPermissionCreated(row)
            | DomainEvent::LearnedPermissionUpdated(row) => Push::Learned(row.clone()),
            DomainEvent::LearnedPermissionDeleted(row) => Push::LearnedDeleted(row.clone()),
            DomainEvent::AiPermissionsUpdated(status) => Push::Ai(AiChoice::from(status)),
            DomainEvent::DashboardCreated(dashboard) | DomainEvent::DashboardUpdated(dashboard) => {
                Push::Dashboard(dashboard.clone())
            }
            DomainEvent::DashboardDeleted(dashboard) => {
                Push::DashboardDeleted(dashboard.name.clone())
            }
            DomainEvent::DecisionModelUpdated(_) => Push::DecisionModel,
            DomainEvent::AiGatewayUpdated(gateway) => Push::AiGateway(gateway.name.clone()),
            DomainEvent::AiGatewayDeleted(gateway) => Push::AiGatewayDeleted(gateway.name.clone()),
            DomainEvent::ForgeSettingsUpdated(tunnel) => Push::Tunnel(tunnel.enabled),
            DomainEvent::AcpAgentUpdated(agent) => {
                // No newer value comes with it, so it ends no failed push.
                let covered = |push: &Push| matches!(push, Push::All | Push::AgentsMoved);
                if record_can_have_moved(agent) && !self.queue.iter().any(covered) {
                    self.queue.push_back(Push::AgentsMoved);
                }
                return;
            }
            _ => return,
        };
        self.after_drift = false;
        self.pending_deletions
            .retain(|pending| pending.item() != push.item());
        // A deletion that still waits in the queue is superseded too: it
        // would delete what this push is about to write (hosts, "Change that
        // supersedes a deletion").
        self.queue
            .retain(|queued| !(queued.is_deletion() && queued.item() == push.item()));
        if push.is_deletion() {
            self.pending_deletions.push(push.clone());
        }
        self.supersede(&push);
        // A push that reads its state afresh covers a later one of its kind.
        let covered = matches!(push, Push::Repositories(_) | Push::Repository(_))
            && self
                .queue
                .iter()
                .any(|queued| matches!(queued, Push::All | Push::Repositories(Scope::All)));
        if !covered {
            self.queue.push_back(push);
        }
    }

    /// Push everything again: this task fell behind the bus and cannot tell
    /// what it missed.
    fn enqueue_all(&mut self) {
        self.queue.clear();
        self.queue.push_back(Push::All);
        self.queue.extend(self.pending_deletions.iter().cloned());
    }

    /// Drop the failed push of the item `push` is about.
    fn supersede(&mut self, push: &Push) {
        let item = push.item();
        self.failed.retain(|(failed, _)| failed.item() != item);
    }

    /// Run one push. The push of everything puts a push of each item at the
    /// head of the queue, so one item the host refuses holds back no other.
    async fn run(&mut self, pusher: &mut Pusher<'_>, push: Push) {
        if let Push::AgentStatus = push {
            self.agent_status(pusher).await;
            return;
        }
        if let Push::All = push {
            self.after_drift = false;
            // The host has the set of an agent that it failed to install, so
            // the digest alone asks for no new try.
            let failed = |problem: &Problem| matches!(problem.push, Push::Agent(_));
            let agents_again = self.problems.iter().any(failed);
            match pusher.everything(agents_again).await {
                Ok(items) => {
                    self.repair(&push);
                    // An updated host takes each item again.
                    if pusher.task_tree == Some(true) {
                        self.repair(&Push::HostUpdate);
                    }
                    for item in items.into_iter().rev() {
                        self.supersede(&item);
                        self.queue.push_front(item);
                    }
                    if pusher.agents_taken {
                        self.agent_status(pusher).await;
                    }
                }
                Err(error) => self.fail(pusher, push, error),
            }
            return;
        }
        if let Push::Drift(after_push) = push {
            self.supersede(&push);
            if !after_push {
                self.after_drift = false;
            }
            match pusher.drift().await {
                Ok(mut items) => {
                    self.repair(&push);
                    // A change of the bus that is queued is about to push
                    // the same item.
                    for queued in &self.queue {
                        match queued {
                            Push::Repository(id) => {
                                for item in &mut items {
                                    if let Push::Repositories(Scope::Ids(ids)) = item {
                                        ids.retain(|other| other != id);
                                    }
                                }
                            }
                            other => items.retain(|item| item.item() != other.item()),
                        }
                    }
                    items.retain(|item| !matches!(item, Push::Repositories(Scope::Ids(ids)) if ids.is_empty()));
                    // A failed push belongs to the retry timer.
                    for (failed, _) in &self.failed {
                        if let Push::Repository(id) = failed {
                            for item in &mut items {
                                if let Push::Repositories(Scope::Ids(ids)) = item {
                                    ids.retain(|other| other != id);
                                }
                            }
                        }
                    }
                    items.retain(|item| {
                        !matches!(item, Push::Repositories(Scope::Ids(ids)) if ids.is_empty())
                    });
                    items.retain(|item| {
                        !self
                            .failed
                            .iter()
                            .any(|(failed, _)| failed.item() == item.item())
                    });
                    if items.is_empty() {
                        self.after_drift = false;
                    } else if after_push && self.after_drift {
                        // The repair did not hold: the timed read tries again.
                        items.clear();
                    } else {
                        self.after_drift = true;
                    }
                    for item in items.into_iter().rev() {
                        self.supersede(&item);
                        self.queue.push_front(item);
                    }
                    if pusher.agents_taken {
                        self.agent_status(pusher).await;
                    }
                }
                Err(error) => self.fail(pusher, push, error),
            }
            return;
        }
        // A push that waited, for a retry or in the queue, carries the
        // value of its time. The item is read again, so no old value goes
        // over a newer one.
        let push = match pusher.fresh(push.clone()).await {
            Ok(Some(fresh)) => {
                // A deletion that the item made again superseded is spent.
                if push.is_deletion() && !fresh.is_deletion() {
                    self.pending_deletions
                        .retain(|pending| pending.item() != fresh.item());
                }
                fresh
            }
            Ok(None) => return,
            Err(error) => {
                self.fail(pusher, push, error);
                return;
            }
        };
        // The item's older failed push is spent: this one carries the newer
        // state, and a retry of the older would write it back over this.
        self.supersede(&push);
        pusher.refused_repositories.clear();
        pusher.refused_clones = false;
        let result = pusher.push(&push, self).await;
        // A repository the host has just registered takes its learned
        // permissions, also when another repository failed.
        for row in pusher.registered_rows().await.into_iter().rev() {
            let learned = Push::Learned(row);
            self.supersede(&learned);
            self.queue.push_front(learned);
        }
        // The read of a restart that waits is no push that needs a check.
        let restart_read =
            pusher.pending_restart && matches!(push, Push::Config) && !pusher.config_sent;
        if result.is_ok() && !restart_read && pusher.digest.supported() {
            self.verify = true;
        }
        if result.is_ok() {
            self.repair(&push);
        }
        match result {
            Ok(()) if push.is_deletion() => self
                .pending_deletions
                .retain(|pending| pending.item() != push.item()),
            Ok(()) => {}
            Err(error) if matches!(push, Push::Repositories(_)) => {
                // Each refused repository fails on its own, so its retry holds
                // back no repair of another (daemon-link, "Digest read after
                // the queue empties").
                let refused = std::mem::take(&mut pusher.refused_repositories);
                let no_refused_settings = refused.is_empty();
                for (id, why) in refused {
                    self.retry_failed(pusher, Push::Repository(id), why);
                }
                if pusher.refused_clones {
                    // The batch retries cloning, while each clone owns its problem.
                    self.retry_failed(pusher, push, error);
                } else if no_refused_settings {
                    self.fail(pusher, push, error);
                }
            }
            Err(error) if pusher.refused_clones || !pusher.refused_repositories.is_empty() => {
                self.retry_failed(pusher, push, error);
            }
            Err(error) => self.fail(pusher, push, error),
        }
    }

    fn fail(&mut self, pusher: &Pusher<'_>, push: Push, error: String) {
        self.record_problem(&push, &error);
        self.retry_failed(pusher, push, error);
    }

    fn retry_failed(&mut self, pusher: &Pusher<'_>, push: Push, error: String) {
        warn!(host = %pusher.inner.cfg.hosts[pusher.index].0, %error, "host sync failed");
        self.supersede(&push);
        self.failed.push((push, error));
    }

    fn record_problem(&mut self, push: &Push, error: &str) {
        // The item is the prefix of the reason, else the push's own.
        let (item, message) = match error.split_once(": ") {
            Some((item, message)) => (item.to_string(), message.to_string()),
            None => (push.label(), error.to_owned()),
        };
        match self
            .problems
            .iter_mut()
            .find(|problem| problem.push.item() == push.item())
        {
            Some(problem) => {
                problem.push = push.clone();
                problem.item = item;
                problem.message = message;
                problem.at = now();
                problem.attempts += 1;
            }
            None => self.problems.push(Problem {
                push: push.clone(),
                item,
                message,
                at: now(),
                attempts: 1,
            }),
        }
    }

    /// Drop the problem of the item that landed.
    fn repair(&mut self, push: &Push) {
        let item = push.item();
        self.problems.retain(|problem| problem.push.item() != item);
    }

    /// Try each failed push again, on its own and in the order they failed.
    async fn retry(&mut self, pusher: &mut Pusher<'_>) {
        for (push, _) in std::mem::take(&mut self.failed) {
            self.run(pusher, push).await;
        }
    }

    /// Each failed push that no push has repaired yet, as a problem.
    fn failures(&self) -> Vec<SyncProblemDto> {
        self.problems
            .iter()
            .map(|problem| SyncProblemDto {
                kind: SyncProblemKind::Failure,
                item: problem.item.clone(),
                message: problem.message.clone(),
                at: problem.at.clone(),
                attempts: problem.attempts,
            })
            .collect()
    }

    /// Publish where the sync stands: `failed` while any push has failed,
    /// else `pending` while one waits, else `in_sync`. Each unrepaired
    /// failure is a problem, and so is each warning of a host whose
    /// every push landed.
    fn show(
        &mut self,
        inner: &Inner,
        index: usize,
        warnings: &HashMap<String, (String, Vec<String>)>,
        pending_restart: bool,
    ) {
        let mut warned = Vec::new();
        let (state, error) = match self.failed.last() {
            Some((_, error)) => (SyncState::Failed, Some(error.clone())),
            None if self.queue.iter().all(|push| {
                // The read of a restart that waits is no new push.
                matches!(push, Push::Drift(false))
                    || (pending_restart && matches!(push, Push::Config))
            }) && !self.verify
                && !self.agents_pending()
                && (!self.after_drift || pending_restart) =>
            {
                // Every push landed: no failure is left to repair.
                self.problems.clear();
                let mut messages: Vec<_> = warnings
                    .iter()
                    .flat_map(|(name, (_, rows))| {
                        rows.iter().map(move |row| format!("skill {name}: {row}"))
                    })
                    .collect();
                let blocked = || {
                    let agents = self.agents.iter();
                    agents.filter(|agent| agent.state == AgentSetState::Blocked)
                };
                messages.extend(blocked().map(|agent| {
                    let cause = agent.error.as_deref().unwrap_or_default();
                    format!("agent {}: {cause}", agent.id)
                }));
                messages.sort();
                warned = warnings
                    .iter()
                    .flat_map(|(name, (at, rows))| {
                        rows.iter().map(move |row| SyncProblemDto {
                            kind: SyncProblemKind::Warning,
                            item: format!("skill {name}"),
                            message: row.clone(),
                            at: at.clone(),
                            attempts: 0,
                        })
                    })
                    .chain(blocked().map(|agent| SyncProblemDto {
                        kind: SyncProblemKind::Warning,
                        item: format!("agent {}", agent.id),
                        message: agent.error.clone().unwrap_or_default(),
                        at: self.blocked_at.get(&agent.id).cloned().unwrap_or_default(),
                        attempts: 0,
                    }))
                    .collect();
                warned.sort_by(|a, b| (&a.item, &a.message).cmp(&(&b.item, &b.message)));
                (
                    if pending_restart {
                        SyncState::PendingRestart
                    } else {
                        SyncState::InSync
                    },
                    (!messages.is_empty()).then(|| messages.join("; ")),
                )
            }
            None => (SyncState::Pending, None),
        };
        let mut problems = self.failures();
        problems.extend(warned);
        let next_retry_at = (state == SyncState::Failed)
            .then(|| self.next_retry_at.clone())
            .flatten();
        inner.set_sync(index, |sync| {
            if state == SyncState::InSync && sync.state != SyncState::InSync {
                sync.last_in_sync_at = Some(now());
            }
            sync.state = state;
            sync.error = error;
            sync.problems = problems;
            sync.next_retry_at = next_retry_at;
        });
    }
}

/// Whether a skip of the host no longer answers `desired`: the agent names
/// another executable, or a path that needs a worker mapping (hosts, "Clear of
/// a skipped agent report").
fn skip_is_stale(status: &ConfigSyncDto, desired: &PortableConfigDto) -> bool {
    status.skipped_agents.iter().any(|skipped| {
        desired.acp_agents.iter().any(|agent| {
            agent.id == skipped.id
                && (agent.command.first() != Some(&skipped.command)
                    || agent.command.iter().any(|arg| machine_path(arg)))
        })
    })
}

/// The ranks and the disabled models of this daemon.
#[derive(Debug, Default, Clone, PartialEq)]
struct ModelSettings {
    ranks: BTreeMap<String, ModelRank>,
    disabled: BTreeSet<String>,
}

/// Pushes to one `ready` host.
struct Pusher<'a> {
    inner: &'a Inner,
    index: usize,
    client: Client,
    /// The client that asks the host for a clone, with a request timeout
    /// that covers the clone. `None` where this push clones nothing.
    clone_client: Option<Client>,
    /// The local ids of the repositories the last push of the repositories
    /// registered on the host: their learned permissions go next.
    registered: Vec<String>,
    /// The AI choice the host last took.
    last_ai: Option<AiChoice>,
    last_config: Option<PortableConfigDto>,
    /// Whether this connection has received a configuration status.
    config_status_received: bool,
    /// The tunnel switch the host last took.
    last_tunnel: Option<bool>,
    /// The digest of the set of agents the host last took.
    last_agents: Option<String>,
    /// Whether the last read of the digest found the set of this daemon on
    /// the host.
    agents_taken: bool,
    /// The model ranks and disabled models the host last took.
    models_sent: ModelSettings,
    /// Whether `models_sent` is what a push left, not a guess: the host has
    /// had a push of the models since this daemon started.
    models_known: bool,
    /// Set by a full push: send every local entry again, beside the clears.
    models_resend: bool,
    pending_restart: bool,
    /// Whether the last configuration push sent a `PUT`, not a status read.
    config_sent: bool,
    /// The repositories the last push of the repositories could not write,
    /// each with why: each one is a failed push of its own.
    refused_repositories: Vec<(String, String)>,
    /// Whether the last repository batch failed to clone a repository.
    refused_clones: bool,
    /// The local repository ids paired with the host's, as the last push
    /// of the repositories read them.
    pairs: Option<HashMap<String, String>>,
    /// The forge repository and base branch of each local repository at the
    /// last read of the host repositories (daemon-link, "Pair of the last
    /// read").
    pair_keys: HashMap<String, PairKey>,
    /// The host repositories as the last read or push left them, by id.
    remotes: HashMap<String, RepositoryDto>,
    /// The warnings of each skill the host took, with when they first
    /// appeared, as RFC 3339.
    warnings: HashMap<String, (String, Vec<String>)>,
    digest: Digest,
    /// Whether the host lists `task-tree-v1`, or `None` until it is read.
    task_tree: Option<bool>,
    /// When the digest is next read, while the host has one.
    next_digest: Option<Instant>,
}

/// What a pair rests on: the forge repository (kind, host, owner, name) and
/// the base branch.
type PairKey = (
    Option<(ariadne_core::ForgeKind, String, String, String)>,
    String,
);

fn pair_key(repository: &RepositoryDto) -> PairKey {
    (
        repository.forge.as_ref().map(|forge| {
            (
                forge.kind,
                forge.host.clone(),
                forge.owner.clone(),
                forge.name.clone(),
            )
        }),
        repository.base_branch.clone(),
    )
}

/// Whether the host answers the digest of `daemon-link`, "Digest route".
#[derive(Default)]
struct Digest {
    mode: Mode,
    /// The `ETag` and the items of the last answer.
    last: Option<(Option<String>, BTreeMap<String, String>)>,
}

#[derive(Default, PartialEq)]
enum Mode {
    /// Not asked yet.
    #[default]
    Unknown,
    Supported,
    /// A `404`, or a format this daemon does not know: the full push of
    /// `hosts`, "Push on ready" (daemon-link, "Host without the digest route",
    /// "Unknown digest format").
    Absent,
}

impl Digest {
    fn supported(&self) -> bool {
        self.mode == Mode::Supported
    }
}

impl<'a> Pusher<'a> {
    fn new(
        inner: &'a Inner,
        index: usize,
        client: Client,
        clone_client: Option<Client>,
        models_sent: ModelSettings,
        models_known: bool,
    ) -> Self {
        Self {
            inner,
            index,
            client,
            clone_client,
            registered: Vec::new(),
            last_ai: None,
            last_config: None,
            config_status_received: false,
            last_tunnel: None,
            last_agents: None,
            agents_taken: false,
            models_sent,
            models_known,
            models_resend: false,
            pending_restart: false,
            config_sent: false,
            refused_repositories: Vec::new(),
            refused_clones: false,
            pairs: None,
            pair_keys: HashMap::new(),
            remotes: HashMap::new(),
            warnings: HashMap::new(),
            digest: Digest::default(),
            task_tree: None,
            next_digest: None,
        }
    }
}

impl Pusher<'_> {
    /// Queue what a change that the scan or an agent write found asks for
    /// (daemon-link, "Queue of a changed skill").
    async fn on_change(&mut self, pushes: &mut Pushes, change: Change) {
        match change {
            Change::Config => {
                if !pushes.queue.iter().any(|push| push.item() == Item::Config) {
                    pushes.supersede(&Push::Config);
                    pushes.queue.push_back(Push::Config);
                }
            }
            Change::Models => self.models_tick(pushes).await,
            Change::Skills(names) => {
                for name in names {
                    let skill = match self.inner.store.get_skill(&name).await {
                        Ok(skill) => skill,
                        // Deleted since: its deletion event goes to the host.
                        Err(ariadne_store::StoreError::NotFound { .. }) => continue,
                        // The change cannot be read now: push everything, so
                        // no change is lost.
                        Err(_) => {
                            pushes.enqueue_all();
                            return;
                        }
                    };
                    let push = Push::Skill(skill_dto(skill));
                    if !pushes
                        .queue
                        .iter()
                        .any(|queued| queued.item() == push.item())
                    {
                        pushes.supersede(&push);
                        pushes.queue.push_back(push);
                    }
                }
            }
        }
    }

    /// Queue the push of the models where they moved since the host took them.
    async fn models_tick(&mut self, pushes: &mut Pushes) {
        if let Ok(local) = self.local_models().await
            && local != self.models_sent
            && !pushes.queue.iter().any(|push| push.item() == Item::Models)
            && !pushes
                .failed
                .iter()
                .any(|(push, _)| push.item() == Item::Models)
        {
            pushes.queue.push_back(Push::Models);
        }
    }

    async fn push(&mut self, push: &Push, pushes: &mut Pushes) -> Result<(), String> {
        match push {
            Push::All | Push::Drift(_) | Push::AgentStatus | Push::Agent(_) => {
                unreachable!("this one runs as pushes of their own, or not at all")
            }
            Push::Skill(skill) => match self.skill(skill).await {
                // Deleted before the push ended: the push of the deletion
                // follows, so this one did not fail (hosts, "Skill deleted
                // during its push").
                Err(_)
                    if matches!(
                        self.inner.store.get_skill(&skill.name).await,
                        Err(ariadne_store::StoreError::NotFound { .. })
                    ) =>
                {
                    Ok(())
                }
                result => result,
            },
            Push::SkillDeleted(name) => {
                self.delete(&format!("/v1/skills/{name}"))
                    .await
                    .map_err(|error| format!("skill {name}: {error}"))?;
                self.warnings.remove(name);
                Ok(())
            }
            Push::Workflow(workflow) => {
                let takes = self
                    .takes_task_tree()
                    .await
                    .map_err(|error| format!("workflow {}: {error}", workflow.name))?;
                // A host of the release before takes none: `HostUpdate`
                // says it once for all of them.
                if takes {
                    self.workflow(workflow).await
                } else {
                    Ok(())
                }
            }
            Push::WorkflowDeleted(name) => {
                let named = |error: ClientError| format!("workflow {name}: {error}");
                if self.takes_task_tree().await.map_err(named)? {
                    self.delete(&format!("/v1/workflows/{name}"))
                        .await
                        .map_err(named)
                } else {
                    Ok(())
                }
            }
            Push::HostUpdate => self.host_update(pushes).await,
            Push::Repositories(scope) => self.repositories(scope.clone(), pushes).await,
            Push::Repository(id) => self.repository(id, pushes).await,
            Push::Learned(row) => {
                let pairs = self.paired().await?;
                self.learned(row, &pairs).await?;
                self.count_skipped(&pairs).await
            }
            Push::LearnedDeleted(row) => {
                let pairs = self.paired().await?;
                self.learned_deleted(row, &pairs).await?;
                self.count_skipped(&pairs).await
            }
            Push::Ai(choice) => self.ai(choice).await,
            Push::Config => self.config().await,
            Push::Models => self.models().await,
            Push::ModelEntries(entries) => self.model_entries(entries).await,
            Push::Dashboard(dashboard) => self.dashboard(dashboard).await,
            Push::DashboardDeleted(name) => self
                .delete(&format!("/v1/dashboards/{}", path_segment(name)))
                .await
                .map_err(|error| format!("dashboard {name}: {error}")),
            Push::Tunnel(enabled) => self.tunnel(*enabled).await,
            Push::AiGateway(name) => self.ai_gateway(name).await,
            Push::AiGatewayDeleted(name) => self
                .delete(&format!("/v1/ai-gateways/{}", path_segment(name)))
                .await
                .map_err(|error| format!("AI gateway {name}: {error}")),
            Push::DecisionModel => self.decision_model().await,
            Push::Agents | Push::AgentsMoved => self.agents(pushes).await,
        }
    }

    /// Whether the host takes the task tree (hosts, "Task tree capability").
    /// A host that does not is a host of the release before: it gets no
    /// workflow, neither repository option and no default workflow. Read
    /// once for each `ready`: a daemon changes its release with a restart.
    async fn takes_task_tree(&mut self) -> Result<bool, ClientError> {
        if let Some(takes) = self.task_tree {
            return Ok(takes);
        }
        let takes = match self
            .client
            .get_json::<RemoteTaskProtocol>("/v1/remote-tasks/protocol")
            .await
        {
            Ok(protocol) => protocol.capabilities.iter().any(|c| c == TASK_TREE),
            Err(error) if not_found(&error) => false,
            Err(error) => return Err(error),
        };
        self.task_tree = Some(takes);
        Ok(takes)
    }

    /// The one failed push of a host of the release before. Each try reads the
    /// protocol again: a host that takes the tree now gets everything.
    async fn host_update(&mut self, pushes: &mut Pushes) -> Result<(), String> {
        self.task_tree = None;
        let takes = self
            .takes_task_tree()
            .await
            .map_err(|error| format!("workflows: {error}"))?;
        if !takes {
            return Err(format!(
                "workflows: update Ariadne on host {}: it takes no workflow and neither repository option",
                self.inner.cfg.hosts[self.index].0
            ));
        }
        self.digest = Digest::default();
        pushes.enqueue_all();
        Ok(())
    }

    /// A push of each item, in the order one item can need another: skills
    /// before the workflows that name them, workflows before the
    /// repositories that default to them, and repositories before their
    /// learned permissions. The settings follow in the order of `hosts`, "Push
    /// on ready": models, dashboards, tunnel, AI gateways, default decision
    /// model, agents, AI permissions, configuration.
    async fn everything(&mut self, agents_again: bool) -> Result<Vec<Push>, String> {
        let takes_tree = self
            .takes_task_tree()
            .await
            .map_err(|error| format!("protocol: {error}"))?;
        if !takes_tree {
            // A host of the release before gets the full push, with no read
            // of its digest.
            self.digest.mode = Mode::Absent;
            self.next_digest = None;
        }
        if self.digest.mode != Mode::Absent
            && let Some(items) = self.drift_pushes(agents_again).await?
        {
            return Ok(items);
        }
        let store = &self.inner.store;
        let local = |error: ariadne_store::StoreError| format!("reading the local store: {error}");
        let mut pushes: Vec<Push> = Vec::new();
        for skill in store.list_skills().await.map_err(local)? {
            pushes.push(Push::Skill(skill_dto(skill)));
        }
        if takes_tree {
            for workflow in workflows_to_push(store).await.map_err(local)? {
                pushes.push(Push::Workflow(workflow));
            }
        } else {
            pushes.push(Push::HostUpdate);
        }
        pushes.push(Push::Repositories(Scope::All));
        for row in store.list_learned_permissions(None).await.map_err(local)? {
            pushes.push(Push::Learned(learned_permission_dto(row)));
        }
        pushes.push(Push::Models);
        self.models_resend = true;
        for dashboard in store.list_dashboards().await.map_err(local)? {
            pushes.push(Push::Dashboard(dashboard_dto(dashboard)));
        }
        let tunnel = store.forge_settings().await.map_err(local)?.tunnel_enabled;
        self.last_tunnel = None;
        pushes.push(Push::Tunnel(tunnel));
        for gateway in store.list_ai_gateways().await.map_err(local)? {
            pushes.push(Push::AiGateway(gateway.name));
        }
        pushes.push(Push::DecisionModel);
        pushes.push(Push::Agents);
        let settings = store.ai_permission_settings().await.map_err(local)?;
        self.last_ai = None;
        pushes.push(Push::Ai(settings.into()));
        pushes.push(Push::Config);
        Ok(pushes)
    }

    /// `push` with the current local value of its item, or `None` where the
    /// item is gone: its deletion is queued. A failed read of the store is an
    /// error, so the push stays failed and is tried again.
    async fn fresh(&self, push: Push) -> Result<Option<Push>, String> {
        use ariadne_store::StoreError;
        let store = &self.inner.store;
        let read = |error: StoreError| format!("reading the local store: {error}");
        // `Ok(None)` for an item that is not there.
        fn gone<T>(row: Result<T, StoreError>) -> Result<Option<T>, StoreError> {
            match row {
                Ok(row) => Ok(Some(row)),
                Err(StoreError::NotFound { .. }) => Ok(None),
                Err(error) => Err(error),
            }
        }
        Ok(Some(match push {
            Push::Workflow(old) => {
                match gone(store.get_workflow(&old.name).await).map_err(read)? {
                    Some(row) => Push::Workflow(workflow_dto(row)),
                    None => return Ok(None),
                }
            }
            Push::Dashboard(old) => {
                match gone(store.get_dashboard(&old.name).await).map_err(read)? {
                    Some(row) => Push::Dashboard(dashboard_dto(row)),
                    None => return Ok(None),
                }
            }
            Push::Learned(old) => {
                match gone(store.get_learned_permission(&old.id).await).map_err(read)? {
                    Some(row) => Push::Learned(learned_permission_dto(row)),
                    None => return Ok(None),
                }
            }
            Push::Tunnel(_) => {
                Push::Tunnel(store.forge_settings().await.map_err(read)?.tunnel_enabled)
            }
            Push::Ai(_) => Push::Ai(store.ai_permission_settings().await.map_err(read)?.into()),
            // A deletion holds only while the item is still gone. An item
            // made again supersedes it (hosts, "Change that supersedes a
            // deletion"): its current value goes.
            Push::SkillDeleted(name) => match gone(store.get_skill(&name).await).map_err(read)? {
                Some(row) => Push::Skill(skill_dto(row)),
                None => Push::SkillDeleted(name),
            },
            Push::WorkflowDeleted(name) => {
                match gone(store.get_workflow(&name).await).map_err(read)? {
                    Some(row) => Push::Workflow(workflow_dto(row)),
                    None => Push::WorkflowDeleted(name),
                }
            }
            Push::DashboardDeleted(name) => {
                match gone(store.get_dashboard(&name).await).map_err(read)? {
                    Some(row) => Push::Dashboard(dashboard_dto(row)),
                    None => Push::DashboardDeleted(name),
                }
            }
            Push::AiGatewayDeleted(name) => {
                match gone(store.get_ai_gateway(&name).await).map_err(read)? {
                    Some(row) => Push::AiGateway(row.name),
                    None => Push::AiGatewayDeleted(name),
                }
            }
            Push::AgentsMoved => {
                let now = agent_set_digest(&self.agent_set().await?);
                if self.last_agents.as_ref() == Some(&now) {
                    return Ok(None);
                }
                Push::Agents
            }
            Push::LearnedDeleted(old) => {
                let again = store
                    .list_learned_permissions(Some(&old.repository_id))
                    .await
                    .map_err(read)?
                    .into_iter()
                    .map(learned_permission_dto)
                    .find(|row| {
                        row.tool_name == old.tool_name
                            && row.level == old.level
                            && row.key == old.key
                    });
                match again {
                    Some(row) => Push::Learned(row),
                    None => Push::LearnedDeleted(old),
                }
            }
            other => other,
        }))
    }

    /// Read the digest of the host and answer the pushes of the items whose
    /// digest differs from the host's (daemon-link, "Push of a differing item",
    /// "Digest read before the push"). Nothing is pushed for a key that only
    /// the host has.
    async fn drift(&mut self) -> Result<Vec<Push>, String> {
        Ok(self.drift_pushes(false).await?.unwrap_or_default())
    }

    /// [`Pusher::drift`], or `None` for a host that has no digest, or one of
    /// a format this daemon does not know (daemon-link, "Host without the
    /// digest route", "Unknown digest format").
    async fn drift_pushes(&mut self, agents_again: bool) -> Result<Option<Vec<Push>>, String> {
        use crate::sync_digest as digest;
        self.next_digest = Some(Instant::now() + self.inner.timeouts.sync_digest_interval);
        let held = self.digest.last.as_ref().and_then(|(tag, _)| tag.clone());
        let read = self
            .client
            .get_json_if_none_match::<SyncDigestDto>("/v1/sync/digest", held.as_deref())
            .await;
        let (tag, host) = match read {
            Err(error) if not_found(&error) => {
                self.digest.mode = Mode::Absent;
                self.next_digest = None;
                return Ok(None);
            }
            Err(error) => return Err(format!("sync digest: {error}")),
            Ok(None) => match &self.digest.last {
                Some((tag, items)) => (tag.clone(), items.clone()),
                None => return Err("sync digest: the host answered 304 to no tag".into()),
            },
            Ok(Some((answer, _))) if answer.format != digest::FORMAT => {
                self.digest.mode = Mode::Absent;
                self.next_digest = None;
                return Ok(None);
            }
            Ok(Some((answer, tag))) => (tag, answer.items),
        };
        self.digest.mode = Mode::Supported;
        self.digest.last = Some((tag, host.clone()));

        let first = self.pairs.is_none();
        let store = &self.inner.store;
        let local = |error: ariadne_store::StoreError| format!("reading the local store: {error}");
        let mut unpaired = false;
        if first {
            unpaired = self
                .refresh_pairs()
                .await?
                .iter()
                .any(|pair| pair.remote.is_none());
        }
        let pairs = self.pairs.clone().unwrap_or_default();
        let differs = |key: &str, mine: &str| host.get(key).map(String::as_str) != Some(mine);
        let mut pushes: Vec<Push> = Vec::new();
        for skill in store.list_skills().await.map_err(local)? {
            let dto = skill_dto(skill);
            let files = {
                let _guard = crate::agents::SKILLS_SYNC_LOCK.lock().await;
                crate::skill_bundle::snapshot(&self.inner.cfg.skills_dir.join(&dto.name))
            };
            // A bundle that cannot be read is pushed, so its failure shows.
            let mine = files
                .map(|files| digest::skill(&dto, &files))
                .unwrap_or_default();
            if differs(&format!("skill:{}", dto.name), &mine) {
                pushes.push(Push::Skill(dto));
            }
        }
        for dto in workflows_to_push(store).await.map_err(local)? {
            if differs(
                &format!("workflow:{}", dto.name),
                &digest::workflow(&dto.document),
            ) {
                pushes.push(Push::Workflow(dto));
            }
        }
        let mut repositories = Vec::new();
        for row in store.list_repositories().await.map_err(local)? {
            let dto = repository_dto(row);
            if let Some(host_id) = pairs.get(&dto.id)
                && differs(&format!("repository:{host_id}"), &digest::repository(&dto))
            {
                repositories.push(dto.id);
            }
        }
        // A repository that the host lacks is cloned on each `ready`.
        if unpaired {
            pushes.push(Push::Repositories(Scope::Missing));
        }
        if !repositories.is_empty() {
            pushes.push(Push::Repositories(Scope::Ids(repositories)));
        }
        for row in store.list_learned_permissions(None).await.map_err(local)? {
            let dto = learned_permission_dto(row);
            if let Some(host_id) = pairs.get(&dto.repository_id)
                && differs(&digest::learned_key(host_id, &dto), &digest::learned(&dto))
            {
                pushes.push(Push::Learned(dto));
            }
        }
        let now = self
            .local_models()
            .await
            .map_err(|error| format!("reading the local store: {error}"))?;
        if !self.models_known {
            self.models_sent = now.clone();
            self.models_known = true;
        } else if self.models_sent != now {
            pushes.push(Push::Models);
        }
        let mut entries: BTreeMap<String, (bool, bool)> = BTreeMap::new();
        for (id, rank) in &now.ranks {
            if differs(&format!("model_rank:{id}"), &digest::model_rank(rank)) {
                entries.entry(id.clone()).or_default().0 = true;
            }
        }
        for id in &now.disabled {
            if differs(&format!("model_disabled:{id}"), &digest::model_disabled()) {
                entries.entry(id.clone()).or_default().1 = true;
            }
        }
        if !entries.is_empty() {
            pushes.push(Push::ModelEntries(
                entries
                    .into_iter()
                    .map(|(id, (rank, disabled))| (id, rank, disabled))
                    .collect(),
            ));
        }
        for dashboard in store.list_dashboards().await.map_err(local)? {
            let dto = dashboard_dto(dashboard);
            if differs(&format!("dashboard:{}", dto.name), &digest::dashboard(&dto)) {
                pushes.push(Push::Dashboard(dto));
            }
        }
        let tunnel = store.forge_settings().await.map_err(local)?.tunnel_enabled;
        if differs("tunnel", &digest::tunnel(tunnel)) {
            self.last_tunnel = None;
            pushes.push(Push::Tunnel(tunnel));
        }
        for gateway in store.list_ai_gateways().await.map_err(local)? {
            // A host with the route digests an empty list too. A missing key
            // is a host that predates the route, or that lacks the gateway.
            let models = host.get(&format!("coding_models:{}", gateway.name));
            if differs(
                &format!("ai_gateway:{}", gateway.name),
                &digest::ai_gateway(&gateway),
            ) || models.is_some_and(|theirs| *theirs != digest::coding_models(&gateway))
            {
                pushes.push(Push::AiGateway(gateway.name));
            }
        }
        // A host with the route digests even a cleared selection. A missing
        // key means this host predates the route, so there is no drift to fix.
        if let Some(current) = host.get("decision_model") {
            let selection = store.default_decision_model().await.map_err(local)?.into();
            if *current != digest::decision_model(&selection) {
                pushes.push(Push::DecisionModel);
            }
        }
        // A set that cannot be read is pushed, so its failure shows.
        let agents = self.agent_set().await.ok();
        let agents = agents.as_ref().map(agent_set_digest);
        self.agents_taken = !agents_again
            && agents
                .as_ref()
                .is_some_and(|mine| !differs("acp_agents", mine));
        self.last_agents = agents.filter(|_| self.agents_taken);
        if !self.agents_taken {
            pushes.push(Push::Agents);
        }
        let settings = store.ai_permission_settings().await.map_err(local)?;
        if differs("ai", &digest::ai(&settings)) {
            self.last_ai = None;
            pushes.push(Push::Ai(settings.into()));
        }
        // A configuration that cannot be read is pushed, so its failure shows.
        let read_status = !self.config_status_received;
        let config_differs = match self.source_config().await {
            Ok(desired) => {
                let different = differs("config", &digest::config(&desired));
                if read_status && !different {
                    self.last_config = Some(desired);
                }
                different
            }
            Err(_) => true,
        };
        if config_differs {
            self.last_config = None;
        }
        // A restart that waits is read with each digest (daemon-link,
        // "Configuration status read while pending").
        if config_differs || self.pending_restart || read_status {
            pushes.push(Push::Config);
        }
        Ok(Some(pushes))
    }

    /// The pairs of the last push of the repositories, else read afresh.
    async fn paired(&mut self) -> Result<HashMap<String, String>, String> {
        if let Some(pairs) = &self.pairs {
            return Ok(pairs.clone());
        }
        let pairs = self.pairs().await?.0;
        self.pairs = Some(pairs.clone());
        Ok(pairs)
    }

    /// Write the skill's document over the host's, or create it there.
    async fn skill(&mut self, skill: &SkillDto) -> Result<(), String> {
        let current = self
            .inner
            .store
            .get_skill(&skill.name)
            .await
            .map_err(|e| e.to_string())?;
        let skill = &skill_dto(current);
        let files = {
            let _guard = crate::agents::SKILLS_SYNC_LOCK.lock().await;
            crate::skill_bundle::snapshot(&self.inner.cfg.skills_dir.join(&skill.name))
                .map_err(|e| format!("skill {}: {e}", skill.name))?
        };
        let path = format!("/v1/skills/{}", skill.name);
        // A shipped skill at its default resets the host's document. A host
        // that does not ship it falls back to the document push.
        let reset = skill.builtin
            && skill.document_is_default
            && match self
                .client
                .post_json::<SkillDto, _>(&format!("{path}/document/reset"), &serde_json::json!({}))
                .await
            {
                Ok(_) => true,
                Err(ClientError::Api { status, .. })
                    if status == StatusCode::NOT_FOUND || status == StatusCode::CONFLICT =>
                {
                    false
                }
                Err(error) => return Err(format!("skill {}: {error}", skill.name)),
            };
        let update = UpdateSkillRequest {
            document: (!reset).then(|| skill.document.clone()),
            files: Some(files.clone()),
        };
        // A host of an older release refuses a create that names a scope.
        let scope = match skill.scope {
            Some(scope) if self.takes_task_tree().await.map_err(|e| e.to_string())? => Some(scope),
            _ => None,
        };
        let create = CreateSkillRequest {
            name: skill.name.clone(),
            document: skill.document.clone(),
            scope,
        };
        let skill_error = |error: ClientError| {
            if matches!(&error, ClientError::Api { status, message, .. } if *status == StatusCode::UNPROCESSABLE_ENTITY && message.contains("unknown field `files`"))
            {
                format!(
                    "host {} has an incompatible skill API for skill {}; upgrade its remote daemon",
                    self.inner.cfg.hosts[self.index].0, skill.name
                )
            } else {
                format!("skill {}: {error}", skill.name)
            }
        };
        match self.client.put_json::<SkillDto, _>(&path, &update).await {
            Err(error) if not_found(&error) => {
                self.client
                    .post_json::<SkillDto, _>("/v1/skills", &create)
                    .await
                    .map_err(|e| e.to_string())?;
                self.client
                    .put_json::<SkillDto, _>(&path, &update)
                    .await
                    .map_err(skill_error)?;
            }
            other => {
                other.map_err(skill_error)?;
            }
        }
        let root = self.inner.cfg.skills_dir.join(&skill.name);
        let latest = {
            let _guard = crate::agents::SKILLS_SYNC_LOCK.lock().await;
            crate::skill_bundle::snapshot(&root)?
        };
        let current = self
            .inner
            .store
            .get_skill(&skill.name)
            .await
            .map_err(|e| e.to_string())?;
        if latest != files || current.document_text() != skill.document {
            return Err(format!("skill {} changed during transfer", skill.name));
        }
        let rows = crate::skill_bundle::warnings(&root, &skill.document, &files);
        let at = match self.warnings.get(&skill.name) {
            Some((at, old)) if *old == rows => at.clone(),
            _ => now(),
        };
        self.warnings.insert(skill.name.clone(), (at, rows));
        Ok(())
    }

    /// Write the workflow's document over the host's, or create it there.
    async fn workflow(&self, workflow: &WorkflowDto) -> Result<(), String> {
        let update = UpdateWorkflowRequest {
            document: Some(workflow.document.clone()),
        };
        let create = CreateWorkflowRequest {
            name: workflow.name.clone(),
            document: workflow.document.clone(),
        };
        self.upsert::<WorkflowDto, _, _>(
            &format!("/v1/workflows/{}", workflow.name),
            &update,
            "/v1/workflows",
            &create,
        )
        .await
        .map_err(|error| format!("workflow {}: {error}", workflow.name))
    }

    /// `PUT path`, and `POST create_path` where the host has no such item.
    async fn upsert<T: DeserializeOwned, U: serde::Serialize, C: serde::Serialize>(
        &self,
        path: &str,
        update: &U,
        create_path: &str,
        create: &C,
    ) -> Result<(), ClientError> {
        match self.client.put_json::<T, _>(path, update).await {
            Err(error) if not_found(&error) => {
                self.client.post_json::<T, _>(create_path, create).await?;
                Ok(())
            }
            other => other.map(drop),
        }
    }

    /// `DELETE path`. An item the host does not have is already gone.
    async fn delete(&self, path: &str) -> Result<(), ClientError> {
        match self
            .client
            .send_no_content(Method::DELETE, path, None::<&()>)
            .await
        {
            Err(error) if not_found(&error) => Ok(()),
            other => other,
        }
    }

    /// The local repositories paired with the host's, and the host's
    /// repositories as read.
    async fn pairs(&self) -> Result<(HashMap<String, String>, Vec<Pair>), String> {
        let (local, remote) = self.listed().await?;
        Ok(pairing(local, remote))
    }

    /// The local repositories, and the host's as one read of its list
    /// gives them.
    async fn listed(&self) -> Result<(Vec<RepositoryDto>, Vec<RepositoryDto>), String> {
        let local: Vec<RepositoryDto> = self
            .inner
            .store
            .list_repositories()
            .await
            .map_err(|error| format!("reading the local store: {error}"))?
            .into_iter()
            .map(repository_dto)
            .collect();
        let remote: Vec<RepositoryDto> = self
            .client
            .get_json("/v1/repositories")
            .await
            .map_err(|error| format!("listing repositories: {error}"))?;
        Ok((local, remote))
    }

    /// Read the host repositories and pair them (daemon-link, "Pairing again"):
    /// the pairs, the forge repository and base branch each pair rests on, and
    /// the count of the missing repositories and of the skipped permissions.
    async fn refresh_pairs(&mut self) -> Result<Vec<Pair>, String> {
        let (ids, pairs) = self.pairs().await?;
        self.remember(&pairs);
        self.inner.set_sync(self.index, |sync| {
            sync.missing_repositories = missing(&pairs)
        });
        self.count_skipped(&ids).await?;
        self.pairs = Some(ids);
        Ok(pairs)
    }

    fn remember(&mut self, pairs: &[Pair]) {
        self.pair_keys = pairs
            .iter()
            .map(|pair| (pair.local.id.clone(), pair_key(&pair.local)))
            .collect();
        self.remotes = pairs
            .iter()
            .filter_map(|pair| pair.remote.clone())
            .map(|remote| (remote.id.clone(), remote))
            .collect();
    }

    /// The `PUT` body of one paired repository: its settings, and the base
    /// branch and forge fields only where they differ from the host's.
    fn repository_request(
        local: &RepositoryDto,
        remote: &RepositoryDto,
        takes_tree: bool,
    ) -> UpdateRepositoryRequest {
        // Sent only where it moves: turning the integration on asks the
        // host's forge CLI who is signed in.
        let forge = local.forge.as_ref().and_then(|local| {
            let host = remote.forge.as_ref();
            let update = ForgeUpdate {
                enabled: (Some(local.enabled) != host.map(|forge| forge.enabled))
                    .then_some(local.enabled),
                webhook: (Some(local.webhook_enabled) != host.map(|forge| forge.webhook_enabled))
                    .then_some(local.webhook_enabled),
                poll_interval_minutes: (Some(local.poll_interval_minutes)
                    != host.map(|forge| forge.poll_interval_minutes))
                .then_some(local.poll_interval_minutes),
            };
            (update.enabled.is_some()
                || update.webhook.is_some()
                || update.poll_interval_minutes.is_some())
            .then_some(update)
        });
        UpdateRepositoryRequest {
            // Sent only where it moves, so a host that predates the setting
            // still takes every other repository setting.
            auto_merge: (local.auto_merge != remote.auto_merge).then_some(local.auto_merge),
            // Nor the two options below: a host of the release before can
            // lack the workflow that the default names.
            default_workflow: takes_tree.then(|| local.default_workflow.clone()),
            path: None,
            // Sent only where it moves: a sent branch is checked against
            // the host's checkout.
            base_branch: (local.base_branch != remote.base_branch)
                .then(|| local.base_branch.clone()),
            // An empty description clears the host's.
            description: Some(local.description.clone().unwrap_or_default()),
            permission_mode: Some(local.permission_mode),
            forge,
            landing: takes_tree.then(|| local.landing.as_str().to_string()),
            specification: takes_tree.then(|| local.specification.as_str().to_string()),
        }
    }

    /// Push one repository to the host repository of its pair, with no read of
    /// the host list while the pair still rests on the same forge repository
    /// and base branch (daemon-link, "Pair of the last read"). Else read, pair
    /// again and push.
    async fn repository(&mut self, id: &str, pushes: &mut Pushes) -> Result<(), String> {
        let local = match self.inner.store.get_repository(id).await {
            Ok(row) => repository_dto(row),
            // Deleted since: its deletion event pairs again.
            Err(ariadne_store::StoreError::NotFound { .. }) => return Ok(()),
            // The push stays failed, and is tried again.
            Err(error) => {
                return Err(format!("repository {id}: reading the local store: {error}"));
            }
        };
        let host_id = self.pairs.as_ref().and_then(|pairs| pairs.get(id)).cloned();
        let unchanged = self.pair_keys.get(id) == Some(&pair_key(&local));
        let remote = host_id.as_ref().and_then(|host| self.remotes.get(host));
        let (Some(host_id), Some(remote), true) = (host_id.as_ref(), remote, unchanged) else {
            return self
                .repositories(Scope::Moved(id.to_string()), pushes)
                .await;
        };
        let remote = remote.clone();
        let takes_tree = self
            .takes_task_tree()
            .await
            .map_err(|error| format!("repository {id}: {error}"))?;
        let request = Self::repository_request(&local, &remote, takes_tree);
        let updated = self
            .client
            .put_json::<RepositoryDto, _>(&format!("/v1/repositories/{host_id}"), &request)
            .await
            .map_err(|error| format!("repository {id}: {error}"))?;
        self.remotes.insert(updated.id.clone(), updated);
        Ok(())
    }

    /// Register each forge repository the host has no checkout of, then push
    /// the settings of each paired repository of the scope, and record the
    /// local ones the host still lacks. Keeps the local id of each paired
    /// repository with the host's id for it.
    async fn repositories(&mut self, scope: Scope, pushes: &mut Pushes) -> Result<(), String> {
        let takes_tree = self
            .takes_task_tree()
            .await
            .map_err(|error| format!("repositories: {error}"))?;
        let before = self.pairs.take();
        // One read of the host list for the push (daemon-link, "Cloned
        // repository in the list"). A clone answers its registration, which
        // joins that list.
        let (local, mut listed) = self.listed().await?;
        let (mut ids, mut pairs) = pairing(local.clone(), listed.clone());
        self.inner.set_sync(self.index, |sync| {
            sync.missing_repositories = missing(&pairs)
        });
        // A host may refuse one repository's clone or settings: the others
        // still go, and the missing checkouts are still recorded.
        let mut refused = Vec::new();
        let mut cloned = false;
        if !matches!(scope, Scope::Ids(_)) {
            for Pair { local, remote } in &pairs {
                if remote.is_some() {
                    continue;
                }
                match self.clone(local).await {
                    Ok(Some(registered)) => {
                        listed.push(registered);
                        cloned = true;
                    }
                    Ok(None) => {}
                    Err(error) => {
                        self.refused_clones = true;
                        pushes.record_problem(&Push::Repository(local.id.clone()), &error);
                        refused.push(error);
                    }
                }
            }
        }
        if cloned {
            // The new checkouts pair as any other does (hosts, "Forge
            // repository match").
            let known = ids;
            (ids, pairs) = pairing(local, listed);
            self.registered = ids
                .keys()
                .filter(|id| !known.contains_key(*id))
                .cloned()
                .collect();
            self.inner.set_sync(self.index, |sync| {
                sync.missing_repositories = missing(&pairs)
            });
        }
        self.remember(&pairs);
        let registered = self.registered.clone();
        let wanted = |id: &String| match &scope {
            Scope::All => true,
            Scope::Moved(changed) => {
                id == changed
                    || before
                        .as_ref()
                        .is_none_or(|before| before.get(id) != ids.get(id))
            }
            Scope::Ids(only) => only.contains(id),
            Scope::Missing => registered.contains(id),
        };
        for Pair { local, remote } in &pairs {
            let Some(remote) = remote else {
                continue;
            };
            if !wanted(&local.id) {
                continue;
            }
            let push = Push::Repository(local.id.clone());
            let request = Self::repository_request(local, remote, takes_tree);
            match self
                .client
                .put_json::<RepositoryDto, _>(&format!("/v1/repositories/{}", remote.id), &request)
                .await
            {
                Ok(updated) => {
                    self.remotes.insert(updated.id.clone(), updated);
                    pushes.repair(&push);
                    pushes.supersede(&push);
                }
                Err(error) => {
                    let why = format!("repository {}: {error}", local.id);
                    pushes.record_problem(&push, &why);
                    self.refused_repositories
                        .push((local.id.clone(), why.clone()));
                    refused.push(why);
                }
            }
        }
        self.count_skipped(&ids).await?;
        self.pairs = Some(ids);
        if refused.is_empty() {
            Ok(())
        } else {
            // A refused repository is retried on its own, with these pairs.
            // A clone that failed makes the next push read and pair again.
            if self.refused_clones {
                self.pairs = None;
            }
            Err(refused.join("; "))
        }
    }

    /// Ask the host to clone `local` into its workspace and register it
    /// (hosts, "Clone of a missing repository"). Answers the repository the
    /// host registered, if any. A repository with no forge remote is left
    /// alone: it stays missing, and nothing fails.
    async fn clone(&self, local: &RepositoryDto) -> Result<Option<RepositoryDto>, String> {
        let (Some(client), Some(forge)) = (&self.clone_client, &local.forge) else {
            return Ok(None);
        };
        let Some(url) = crate::forge::configured_url(Path::new(&local.path), &forge.remote).await
        else {
            return Ok(None);
        };
        let names_the_forge = crate::forge::Remote::parse(&url).is_some_and(|remote| {
            remote.host.eq_ignore_ascii_case(&forge.host)
                && remote.owner.eq_ignore_ascii_case(&forge.owner)
                && remote.name.eq_ignore_ascii_case(&forge.name)
        });
        if !names_the_forge {
            return Ok(None);
        }
        let known_hosts = match ssh_host(&url) {
            Some(host) => {
                let entries = known_host_entries(
                    self.inner.cfg.ssh_bin.as_deref(),
                    self.inner.timeouts.worker_setup_command,
                    &host,
                )
                .await;
                (!entries.is_empty()).then_some(entries)
            }
            None => None,
        };
        let request = CloneRepositoryRequest {
            url,
            base_branch: local.base_branch.clone(),
            forge_host: forge.host.clone(),
            owner: forge.owner.clone(),
            name: forge.name.clone(),
            known_hosts,
            // The push of the settings that follows sends the two options.
            landing: None,
            specification: None,
        };
        let named = format!("repository {}/{}", forge.owner, forge.name);
        match client
            .post_json::<RepositoryDto, _>("/v1/repositories/clone", &request)
            .await
        {
            Ok(registered) => Ok(Some(registered)),
            Err(ClientError::Api { status, .. })
                if status == StatusCode::NOT_FOUND || status == StatusCode::METHOD_NOT_ALLOWED =>
            {
                Err(format!(
                    "{named}: the host cannot clone a repository; update the host, or add the repository with `ariadne host setup`"
                ))
            }
            Err(ClientError::Api { message, .. }) => Err(format!("{named}: {message}")),
            Err(error) => Err(format!("{named}: {error}")),
        }
    }

    /// The local learned permissions of the repositories the last push of
    /// the repositories registered on the host. Takes the list.
    async fn registered_rows(&mut self) -> Vec<LearnedPermissionDto> {
        let registered = std::mem::take(&mut self.registered);
        if registered.is_empty() {
            return Vec::new();
        }
        let Ok(rows) = self.inner.store.list_learned_permissions(None).await else {
            return Vec::new();
        };
        rows.into_iter()
            .filter(|row| registered.contains(&row.repository_id))
            .map(learned_permission_dto)
            .collect()
    }

    /// Record how many local learned permissions are on a repository the
    /// host has no checkout of. They are not pushed, and leave the state as
    /// it is.
    async fn count_skipped(&self, pairs: &HashMap<String, String>) -> Result<(), String> {
        let rows = self
            .inner
            .store
            .list_learned_permissions(None)
            .await
            .map_err(|error| format!("reading the local store: {error}"))?;
        let skipped = rows
            .iter()
            .filter(|row| !pairs.contains_key(&row.repository_id))
            .count();
        let skipped = u32::try_from(skipped).unwrap_or(u32::MAX);
        self.inner
            .set_sync(self.index, |sync| sync.skipped_permissions = skipped);
        Ok(())
    }

    /// Record the row on the host's checkout of its repository. A row whose
    /// repository the host has no checkout of is skipped, and counted.
    async fn learned(
        &self,
        row: &LearnedPermissionDto,
        pairs: &HashMap<String, String>,
    ) -> Result<(), String> {
        let Some(repository_id) = pairs.get(&row.repository_id) else {
            return Ok(());
        };
        let request = RecordLearnedPermissionRequest {
            repository_id: repository_id.clone(),
            tool_name: row.tool_name.clone(),
            key: row.key.clone(),
            level: row.level,
            family: row.family.clone(),
            risk_tags: row.risk_tags.clone(),
            scope: row.scope,
            tool_call: row.tool_call.clone(),
            options: row.options.clone(),
            selected_option: row.selected_option.clone(),
            target: row.target,
            output: row.output.clone(),
        };
        self.client
            .post_json::<LearnedPermissionDto, _>("/v1/permissions/learned", &request)
            .await
            .map(drop)
            .map_err(|error| format!("learned permission {}: {error}", row.id))
    }

    /// Delete the host's row with the same repository, tool name, level and
    /// key.
    async fn learned_deleted(
        &self,
        row: &LearnedPermissionDto,
        pairs: &HashMap<String, String>,
    ) -> Result<(), String> {
        let Some(repository_id) = pairs.get(&row.repository_id) else {
            return Ok(());
        };
        let failed = |error: ClientError| format!("learned permission {}: {error}", row.id);
        let rows: LearnedPermissionsResponse = self
            .client
            .get_json(&format!(
                "/v1/permissions/learned?repository={repository_id}"
            ))
            .await
            .map_err(failed)?;
        let Some(remote) = rows.items.iter().find(|remote| {
            remote.tool_name == row.tool_name && remote.level == row.level && remote.key == row.key
        }) else {
            return Ok(());
        };
        self.delete(&format!("/v1/permissions/learned/{}", remote.id))
            .await
            .map_err(failed)
    }

    async fn source_config(&self) -> Result<PortableConfigDto, String> {
        let cfg = crate::config::Config::load(Some(self.inner.cfg.root.clone()))
            .map_err(|e| format!("daemon configuration: {e}"))?;
        let mut desired = cfg.live_settings();
        for row in self
            .inner
            .store
            .list_agent_configs()
            .await
            .map_err(|e| e.to_string())?
        {
            desired
                .agent_flags
                .insert(row.agent_id.clone(), row.extra_flags());
        }
        Ok(desired)
    }

    async fn config(&mut self) -> Result<(), String> {
        let desired = self.source_config().await;
        let desired = desired?;
        self.config_sent = self.last_config.as_ref() != Some(&desired);
        let failed = |e: ClientError| format!("daemon configuration: {e}");
        let mut status: ConfigSyncDto = if !self.config_sent {
            self.client.get_json("/v1/config/sync").await
        } else {
            self.put_config(&desired).await
        }
        .map_err(failed)?;
        // The digest leaves out commands, so it can agree on a skip of an
        // older command (daemon-link, "Values left out of the configuration
        // digest").
        if !self.config_sent && skip_is_stale(&status, &desired) {
            self.config_sent = true;
            status = self.put_config(&desired).await.map_err(failed)?;
        }
        self.config_status_received = true;
        self.inner.set_sync(self.index, |sync| {
            sync.skipped_agents = status.skipped_agents.clone()
        });
        self.pending_restart = status.state == SyncState::PendingRestart;
        if status.state == SyncState::Failed {
            self.last_config = None;
            return Err(format!(
                "daemon configuration: {}",
                status.error.unwrap_or_else(|| "application failed".into())
            ));
        }
        self.last_config = Some(desired);
        Ok(())
    }

    /// `PUT /v1/config/sync` with the host limits. A worker of an older
    /// version refuses the field. It gets the settings without the default
    /// limits, and the push fails for limits it cannot apply.
    async fn put_config(&self, desired: &PortableConfigDto) -> Result<ConfigSyncDto, ClientError> {
        match self.client.put_json("/v1/config/sync", desired).await {
            Err(error) if sent_again_without_limits(&error, &desired.host_limits) => {
                let mut older = serde_json::to_value(desired)?;
                if let Some(fields) = older.as_object_mut() {
                    fields.remove("host_limits");
                }
                self.client.put_json("/v1/config/sync", &older).await
            }
            other => other,
        }
    }

    async fn local_models(&self) -> Result<ModelSettings, ariadne_store::StoreError> {
        Ok(ModelSettings {
            ranks: self.inner.store.model_ranks().await?,
            disabled: self.inner.store.disabled_models().await?,
        })
    }

    /// Send each rank and disabled flag that moved since the host last took
    /// them, and each one local has, on a full push. A rank or a flag that
    /// local cleared goes as a clear. What only the host has stays.
    async fn models(&mut self) -> Result<(), String> {
        let now = self
            .local_models()
            .await
            .map_err(|error| format!("reading the local store: {error}"))?;
        let before = &self.models_sent;
        let resend = self.models_resend;
        let ids: BTreeSet<&String> = now
            .ranks
            .keys()
            .chain(&now.disabled)
            .chain(before.ranks.keys())
            .chain(&before.disabled)
            .collect();
        let models: Vec<SyncModelEntry> = ids
            .into_iter()
            .filter_map(|id| {
                let rank = now.ranks.get(id).copied();
                let off = now.disabled.contains(id);
                // A full push sends each local entry again, whatever the
                // host last took, and still clears what local dropped.
                let had_rank = (!resend || rank.is_none())
                    .then(|| before.ranks.get(id).copied())
                    .flatten();
                let was_off = before.disabled.contains(id) && (!resend || !off);
                let entry = SyncModelEntry {
                    id: id.clone(),
                    rank: (rank != had_rank).then_some(rank),
                    enabled: (off != was_off).then_some(!off),
                };
                (entry.rank.is_some() || entry.enabled.is_some()).then_some(entry)
            })
            .collect();
        if !models.is_empty() {
            self.client
                .send_no_content(
                    Method::PUT,
                    "/v1/models/sync",
                    Some(&SyncModelsRequest { models }),
                )
                .await
                .map_err(|error| format!("model settings: {error}"))?;
        }
        self.models_sent = now;
        self.models_known = true;
        self.models_resend = false;
        Ok(())
    }

    /// Send the entries of these models that the digest found different,
    /// with the local value, and note them as taken (daemon-link, "Digest of a
    /// model rank", "Push of a differing item").
    async fn model_entries(&mut self, entries: &[(String, bool, bool)]) -> Result<(), String> {
        let now = self
            .local_models()
            .await
            .map_err(|error| format!("reading the local store: {error}"))?;
        let models: Vec<SyncModelEntry> = entries
            .iter()
            .map(|(id, rank, disabled)| SyncModelEntry {
                id: id.clone(),
                rank: rank.then(|| now.ranks.get(id).copied()),
                enabled: disabled.then(|| !now.disabled.contains(id)),
            })
            .collect();
        if models.is_empty() {
            return Ok(());
        }
        self.client
            .send_no_content(
                Method::PUT,
                "/v1/models/sync",
                Some(&SyncModelsRequest { models }),
            )
            .await
            .map_err(|error| format!("model settings: {error}"))?;
        for (id, rank, disabled) in entries {
            if *rank {
                match now.ranks.get(id) {
                    Some(value) => self.models_sent.ranks.insert(id.clone(), *value),
                    None => self.models_sent.ranks.remove(id),
                };
            }
            if *disabled {
                if now.disabled.contains(id) {
                    self.models_sent.disabled.insert(id.clone());
                } else {
                    self.models_sent.disabled.remove(id);
                }
            }
        }
        Ok(())
    }

    /// Write the dashboard's document over the host's, or create it there.
    /// A shipped dashboard that is at its default resets the host's.
    async fn dashboard(&self, dashboard: &DashboardDto) -> Result<(), String> {
        let name = &dashboard.name;
        let failed = |error: ClientError| format!("dashboard {name}: {error}");
        if dashboard.builtin && dashboard.document_is_default {
            return self
                .client
                .post_json::<DashboardDto, _>(
                    &format!("/v1/dashboards/{}/reset", path_segment(name)),
                    &serde_json::json!({}),
                )
                .await
                .map(drop)
                .map_err(failed);
        }
        let update = UpdateDashboardRequest {
            document: dashboard.document.clone(),
        };
        let create = CreateDashboardRequest {
            name: name.clone(),
            document: dashboard.document.clone(),
        };
        self.upsert::<DashboardDto, _, _>(
            &format!("/v1/dashboards/{}", path_segment(name)),
            &update,
            "/v1/dashboards",
            &create,
        )
        .await
        .map_err(failed)
    }

    /// Send the tunnel switch. The host opens or closes its own channel.
    async fn tunnel(&mut self, enabled: bool) -> Result<(), String> {
        if self.last_tunnel == Some(enabled) {
            return Ok(());
        }
        self.client
            .put_json::<ForgeTunnelDto, _>("/v1/forge/tunnel", &SetTunnelRequest { enabled })
            .await
            .map_err(|error| format!("tunnel switch: {error}"))?;
        self.last_tunnel = Some(enabled);
        Ok(())
    }

    /// Write the gateway with its key over the host's, or add it there. A
    /// gateway with no key sends an empty one, which clears the host's. Its
    /// coding models follow where the host has others.
    async fn ai_gateway(&self, name: &str) -> Result<(), String> {
        let failed = |error: String| format!("AI gateway {name}: {error}");
        let gateway = match self.inner.store.get_ai_gateway(name).await {
            Ok(row) => row,
            // Deleted since: its deletion event goes to the host.
            Err(ariadne_store::StoreError::NotFound { .. }) => return Ok(()),
            Err(error) => return Err(failed(format!("reading the local store: {error}"))),
        };
        let request = UpdateAiGatewayRequest {
            base_url: gateway.base_url,
            api_key: Some(gateway.api_key.unwrap_or_default()),
        };
        let path = format!("/v1/ai-gateways/{}", path_segment(name));
        let held = match self
            .client
            .put_json::<AiGatewayDto, _>(&path, &request)
            .await
        {
            Ok(held) => held,
            // The route adds what is absent, so only its own absence is a 404.
            Err(error) if not_found(&error) => {
                return Err(failed(
                    "the host has no AI gateways; update the host".into(),
                ));
            }
            Err(error) => return Err(failed(error.to_string())),
        };
        if held.coding_models == gateway.coding_models {
            return Ok(());
        }
        let request = SetCodingModelsRequest {
            models: gateway.coding_models,
            synced: true,
        };
        match self
            .client
            .put_json::<AiGatewayDto, _>(&format!("{path}/coding-models"), &request)
            .await
        {
            Ok(_) => Ok(()),
            // The gateway is there, so a 404 is a host that lacks the route.
            Err(error) if not_found(&error) => Ok(()),
            Err(error) => Err(failed(format!("coding models: {error}"))),
        }
    }

    /// Read the current selection so a retry sends the latest set or clear.
    async fn decision_model(&self) -> Result<(), String> {
        let selection: DecisionModelDto = self
            .inner
            .store
            .default_decision_model()
            .await
            .map_err(|error| format!("default decision model: reading the local store: {error}"))?
            .into();
        match self
            .client
            .put_json::<DecisionModelDto, _>("/v1/decision-model", &selection)
            .await
        {
            Ok(_) => Ok(()),
            // This route uses 400 for an unknown gateway. A 404 is an older host.
            Err(error) if not_found(&error) => Ok(()),
            Err(error) => Err(format!("default decision model: {error}")),
        }
    }

    /// The agents that this daemon installed, and that no configured agent
    /// replaces.
    async fn agent_set(&self) -> Result<AgentSetDto, String> {
        let custom = &self.inner.cfg.acp_agents;
        let custom: Vec<&str> = custom.iter().map(|agent| agent.id.as_str()).collect();
        crate::agent_install::set_of(&self.inner.store, &custom)
            .await
            .map_err(|error| format!("installed agents: reading the local store: {error}"))
    }

    /// Send the whole set. The host answers before it works on it.
    async fn agents(&mut self, pushes: &mut Pushes) -> Result<(), String> {
        let set = self.agent_set().await?;
        match self
            .client
            .put_json::<AgentSetStatusDto, _>(AGENT_SET, &set)
            .await
        {
            Ok(status) => {
                self.last_agents = Some(agent_set_digest(&set));
                pushes.take_agents(self, status.agents);
                Ok(())
            }
            Err(error) => {
                self.last_agents = None;
                if not_found(&error) {
                    pushes.take_agents(self, Vec::new());
                    return Err(
                        "installed agents: the host cannot install agents; update the host".into(),
                    );
                }
                Err(format!("installed agents: {error}"))
            }
        }
    }

    async fn agent_status(&self) -> Result<Vec<AgentSetRowDto>, String> {
        let status: AgentSetStatusDto = self
            .client
            .get_json(AGENT_SET)
            .await
            .map_err(|error| format!("agent status: {error}"))?;
        Ok(status.agents)
    }

    /// The switch to send with `choice`. A host refuses `enabled: true` where
    /// the model cannot answer there, so a host that is on already is not sent
    /// the switch: it takes the rest, and its status says what that leaves.
    async fn ai_switch(&self, choice: &AiChoice) -> Result<Option<bool>, String> {
        if !choice.enabled {
            return Ok(Some(false));
        }
        let host: AiPermissionsStatusDto = self
            .client
            .get_json("/v1/permissions/ai")
            .await
            .map_err(|error| format!("AI permission settings: {error}"))?;
        Ok((!host.enabled).then_some(true))
    }

    async fn ai(&mut self, choice: &AiChoice) -> Result<(), String> {
        if self.last_ai.as_ref() == Some(choice) {
            return Ok(());
        }
        let request = UpdateAiPermissionsRequest {
            enabled: self.ai_switch(choice).await?,
            allow_threshold: Some(choice.allow_threshold),
            deny_threshold: Some(choice.deny_threshold),
            gateway: Some(choice.gateway.clone()),
            model: Some(choice.model.clone()),
        };
        self.client
            .put_json::<AiPermissionsStatusDto, _>("/v1/permissions/ai", &request)
            .await
            .map_err(|error| format!("AI permission settings: {error}"))?;
        self.last_ai = Some(choice.clone());
        Ok(())
    }
}

/// Whether a host refused a body because it does not know `host_limits`,
/// and the limits are the defaults, so the push can leave them out.
fn sent_again_without_limits(error: &ClientError, limits: &HostLimitsDto) -> bool {
    *limits == HostLimitsDto::default()
        && matches!(error, ClientError::Api { code, message, .. }
            if code == "invalid_request" && message.contains("unknown field `host_limits`"))
}

/// The pairs of `local` with `remote`, and the host id of each paired local id.
fn pairing(
    local: Vec<RepositoryDto>,
    remote: Vec<RepositoryDto>,
) -> (HashMap<String, String>, Vec<Pair>) {
    let pairs = pair(local, remote);
    let ids = pairs
        .iter()
        .filter_map(|pair| Some((pair.local.id.clone(), pair.remote.as_ref()?.id.clone())))
        .collect();
    (ids, pairs)
}

/// The local repositories with no pair: those the host lacks.
fn missing(pairs: &[Pair]) -> Vec<MissingRepositoryDto> {
    pairs
        .iter()
        .filter(|pair| pair.remote.is_none())
        .map(|Pair { local, .. }| MissingRepositoryDto {
            id: local.id.clone(),
            forge: local
                .forge
                .as_ref()
                .map(|forge| format!("{}/{}", forge.owner, forge.name)),
        })
        .collect()
}

fn not_found(error: &ClientError) -> bool {
    matches!(error, ClientError::Api { status, .. } if *status == StatusCode::NOT_FOUND)
}

/// A local repository and the host's checkout of the same forge repository.
#[derive(Debug)]
pub(super) struct Pair {
    pub(super) local: RepositoryDto,
    pub(super) remote: Option<RepositoryDto>,
}

/// Pair each local repository with a host repository on the same forge
/// repository: one on the same base branch first, else the first one left.
/// Each host repository pairs once. A repository with no forge pairs with
/// none.
pub(super) fn pair(local: Vec<RepositoryDto>, mut remote: Vec<RepositoryDto>) -> Vec<Pair> {
    let forge = |repository: &RepositoryDto| {
        repository.forge.as_ref().map(|forge| {
            (
                forge.kind,
                forge.host.clone(),
                forge.owner.clone(),
                forge.name.clone(),
            )
        })
    };
    // Same base branch first, so a looser match cannot take a closer one's
    // checkout.
    let mut matched: Vec<Option<usize>> = vec![None; local.len()];
    for exact in [true, false] {
        for (at, repository) in local.iter().enumerate() {
            if matched[at].is_some() || forge(repository).is_none() {
                continue;
            }
            let taken = |candidate: &usize| matched.contains(&Some(*candidate));
            let found = (0..remote.len()).find(|candidate| {
                !taken(candidate)
                    && forge(&remote[*candidate]) == forge(repository)
                    && (!exact || remote[*candidate].base_branch == repository.base_branch)
            });
            matched[at] = found;
        }
    }
    let mut taken: Vec<Option<RepositoryDto>> = remote.drain(..).map(Some).collect();
    local
        .into_iter()
        .zip(matched)
        .map(|(local, at)| Pair {
            local,
            remote: at.and_then(|at| taken[at].take()),
        })
        .collect()
}

/// A name written by a user is free text: `#`, `?`, `/` and a space must reach
/// the host as data in one path segment, never as a fragment, a query or a
/// second segment. Everything outside the unreserved set (RFC 3986 §2.3) is
/// escaped.
fn path_segment(value: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(byte as char);
            }
            _ => {
                out.push('%');
                out.push(HEX[(byte >> 4) as usize] as char);
                out.push(HEX[(byte & 0xf) as usize] as char);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_segment_escapes_everything_that_is_not_unreserved() {
        assert_eq!(path_segment("victim#other"), "victim%23other");
        assert_eq!(path_segment("a b/c?d"), "a%20b%2Fc%3Fd");
        assert_eq!(path_segment("plain-name_1.~"), "plain-name_1.~");
    }
    use ariadne_api::repositories::{ForgeDto, WebhookDto};
    use ariadne_core::{ForgeKind, PermissionMode};

    fn repository(id: &str, branch: &str, forge: Option<(&str, &str)>) -> RepositoryDto {
        RepositoryDto {
            auto_merge: false,
            landing: Default::default(),
            specification: Default::default(),
            default_workflow: "develop-review-merge".into(),
            id: id.into(),
            path: format!("/src/{id}"),
            base_branch: branch.into(),
            description: None,
            permission_mode: PermissionMode::Auto,
            forge: forge.map(|(owner, name)| ForgeDto {
                webhook: WebhookDto {
                    state: "none".into(),
                    url: None,
                    error: None,
                    last_delivery_at: None,
                    fetch_error: None,
                    rights_refused: false,
                },
                kind: ForgeKind::Github,
                host: "github.com".into(),
                owner: owner.into(),
                name: name.into(),
                remote: "origin".into(),
                enabled: false,
                login: None,
                webhook_enabled: true,
                poll_interval_minutes: None,
            }),
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    fn paired(pairs: &[Pair]) -> Vec<(&str, Option<&str>)> {
        pairs
            .iter()
            .map(|pair| {
                (
                    pair.local.id.as_str(),
                    pair.remote.as_ref().map(|remote| remote.id.as_str()),
                )
            })
            .collect()
    }

    #[test]
    fn a_repository_pairs_by_forge_and_prefers_its_own_base_branch() {
        let local = vec![
            repository("main", "main", Some(("acme", "widgets"))),
            repository("next", "next", Some(("acme", "widgets"))),
            repository("other", "main", Some(("acme", "gadgets"))),
            repository("plain", "main", None),
        ];
        let remote = vec![
            repository("far-next", "next", Some(("acme", "widgets"))),
            repository("far-main", "main", Some(("acme", "widgets"))),
            repository("far-plain", "main", None),
        ];
        assert_eq!(
            paired(&pair(local, remote)),
            [
                ("main", Some("far-main")),
                ("next", Some("far-next")),
                ("other", None),
                ("plain", None),
            ]
        );
    }

    #[test]
    fn a_forge_repository_on_another_branch_pairs_once() {
        let local = vec![
            repository("main", "main", Some(("acme", "widgets"))),
            repository("next", "next", Some(("acme", "widgets"))),
        ];
        let remote = vec![repository("far", "trunk", Some(("acme", "widgets")))];
        assert_eq!(
            paired(&pair(local, remote)),
            [("main", Some("far")), ("next", None)]
        );
    }

    /// A push sends the default limits too, so a worker whose own defaults
    /// differ takes this daemon's.
    #[test]
    fn a_push_sends_the_default_host_limits() {
        let config: PortableConfigDto = serde_json::from_value(serde_json::json!({
            "delete_merged_branches": false,
            "delete_merged_worktrees": false,
            "auto_switch": false,
            "exhausted_patterns": [],
            "log_filter": "info",
            "telemetry_samples_days": 1,
            "telemetry_logs_days": 1,
            "telemetry_rollups_days": 1,
            "acp_registry_url": "",
            "acp_agents": [],
            "agent_flags": {},
        }))
        .unwrap();
        assert_eq!(config.host_limits, Default::default());
        let sent = serde_json::to_value(&config).unwrap();
        assert_eq!(sent["host_limits"]["cpu_percent"]["hold"], 90.0);
    }

    /// The settings `PortableConfigDto` of a worker of an older version, which
    /// refuses a field it does not know.
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    #[allow(dead_code)]
    struct OlderConfig {
        delete_merged_branches: bool,
        delete_merged_worktrees: bool,
        auto_switch: bool,
        exhausted_patterns: Vec<String>,
        log_filter: String,
        telemetry_samples_days: i64,
        telemetry_logs_days: i64,
        telemetry_rollups_days: i64,
        acp_registry_url: String,
        acp_agents: Vec<serde_json::Value>,
        agent_flags: std::collections::BTreeMap<String, Vec<String>>,
        host_limits: HostLimitsDto,
        ai_failure_diagnosis: bool,
    }

    /// A push names the agent limit only where it is set, so a worker of an
    /// older version takes the push of a daemon that keeps the default. It
    /// refuses a set limit, which it cannot apply, by its name.
    #[test]
    fn an_older_worker_accepts_a_push_with_the_default_agent_limit() {
        let mut config = ariadne_api::hosts::PortableConfigDto {
            delete_merged_branches: true,
            delete_merged_worktrees: true,
            auto_switch: true,
            exhausted_patterns: Vec::new(),
            log_filter: "info".into(),
            telemetry_samples_days: 1,
            telemetry_logs_days: 1,
            telemetry_rollups_days: 1,
            acp_registry_url: String::new(),
            acp_agents: Vec::new(),
            agent_flags: Default::default(),
            host_limits: HostLimitsDto::default(),
            host_agent_limit: None,
            ai_failure_diagnosis: false,
        };
        let push = |config: &PortableConfigDto| {
            serde_json::from_str::<OlderConfig>(&serde_json::to_string(config).unwrap())
        };
        assert!(push(&config).is_ok());
        config.host_agent_limit = Some(3);
        let refused = push(&config).err().unwrap().to_string();
        assert!(
            refused.contains("unknown field `host_agent_limit`"),
            "{refused}"
        );
    }

    /// Only the refusal of an older worker that does not know `host_limits`
    /// sends the default limits again without them. Custom limits fail.
    #[test]
    fn only_the_default_limits_are_sent_again_without_the_field() {
        let refusal = |code: &str, message: &str| ClientError::Api {
            status: StatusCode::UNPROCESSABLE_ENTITY,
            code: code.into(),
            message: message.into(),
            details: None,
        };
        let unknown = refusal(
            "invalid_request",
            "unknown field `host_limits`, expected one of `auto_switch`, `log_filter` at line 1 column 20",
        );
        let defaults = HostLimitsDto::default();
        assert!(sent_again_without_limits(&unknown, &defaults));
        let mut custom = defaults;
        custom.memory_percent.hold = Some(50.0);
        assert!(!sent_again_without_limits(&unknown, &custom));
        assert!(!sent_again_without_limits(
            &refusal(
                "invalid_request",
                "unknown field `log_level`, expected one of `host_limits`",
            ),
            &defaults,
        ));
        assert!(!sent_again_without_limits(
            &refusal(
                "bad_request",
                "host_limits.load_per_core.hold must be a number of zero or more",
            ),
            &defaults,
        ));
    }
}
