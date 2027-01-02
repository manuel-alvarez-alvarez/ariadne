//! Domain-event bus.
//!
//! The pump sits behind the store's own [`Change`] hook rather than beside the
//! writers, which is why the HTTP handlers, the scheduler and the launcher all
//! feed it without knowing it exists — and why no write can reach the database
//! without reaching a client.
//!
//! Each event carries the whole DTO rather than an id to refetch — but for an
//! agent event, whose payload reaches 1 MB, the stream carries a summary of
//! it — and delivery
//! is history-free: a subscriber that cannot keep up is lagged by the
//! broadcast channel, and the stream tells it to resync over REST rather than
//! leaving it quietly stale (see `http::stream`).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use tokio::sync::{broadcast, mpsc, oneshot};
use tracing::{debug, warn};

use ariadne_api::events::{AgentEventDto, AgentEventSummaryDto};
use ariadne_api::sessions::SessionDto;
use ariadne_api::stream::{DeletedDto, DomainEvent, TaskUpdatedDto};
use ariadne_store::{AgentSession, Change, Result, Store};

use crate::http::convert::{
    dashboard_dto, event_dto, repository_dto, session_dto_of, skill_dto, task_dto_of,
    transition_dto, workflow_dto,
};

/// Events buffered per subscriber before it is considered too slow.
const CAPACITY: usize = 1024;

/// A domain event plus the keys the stream filters match on. The routing keys
/// live in the envelope rather than being read back out of the payload, so
/// filtering works for DTOs that do not carry them (a deletion has no row).
#[derive(Debug, Clone)]
pub struct BusEvent {
    pub event: DomainEvent,
    pub task_id: Option<String>,
    /// The whole agent event, payload included, where `event` is an
    /// [`DomainEvent::AgentEvent`]. The console alone reads it: the domain
    /// stream sends `event` and never this. Shared, so a subscriber's copy
    /// costs a count and not the payload.
    pub recorded: Option<Arc<AgentEventDto>>,
}

impl BusEvent {
    /// Does this event pass the `task` stream filter? An event with no such
    /// association (profiles, repositories) does not pass a set one.
    pub(crate) fn matches(&self, task: Option<&str>) -> bool {
        task.is_none_or(|t| self.task_id.as_deref() == Some(t))
    }
}

/// Asking the pump to publish what it holds: answered once it has.
type Drain = oneshot::Sender<()>;

/// Fan-out handle held by [`AppState`](crate::http::AppState).
#[derive(Clone)]
pub struct EventBus {
    tx: broadcast::Sender<BusEvent>,
    /// Where a drain request reaches the pump. A bus with no pump behind it
    /// — the one a test makes — drops the receiving end where it is made, so
    /// a request finds nobody and the answer is immediate.
    drains: mpsc::UnboundedSender<Drain>,
    /// How many agent events the pump has dropped, per session and in all,
    /// shared by every clone.
    dropped: Dropped,
    /// Each lossless follower of the bus ([`EventBus::tap`]). Held while an
    /// event goes out, so each tap and the broadcast see the same order.
    taps: Arc<Mutex<Vec<mpsc::UnboundedSender<BusEvent>>>>,
}

/// What the pump could not publish, counted for the consoles that lost it.
///
/// A session of its own for each count, because a console follows one
/// session: a hole in another's transcript is none of its business, and
/// ending its stream for one would cost it the turn it is reading. The total
/// is there so that a console can tell that nothing at all was dropped
/// without taking the lock, which is the ordinary case — a drop needs the
/// store to fail, so the map is empty in a run that goes well.
#[derive(Clone, Default)]
struct Dropped {
    total: Arc<AtomicU64>,
    per_session: Arc<Mutex<HashMap<String, u64>>>,
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new()
    }
}

impl EventBus {
    pub(crate) fn new() -> Self {
        Self::with_capacity(CAPACITY)
    }

    /// A bus buffering `capacity` events per subscriber. Tests use a small
    /// one to exercise the lag path without publishing a thousand events.
    pub fn with_capacity(capacity: usize) -> Self {
        Self::behind_pump(capacity, mpsc::unbounded_channel().0)
    }

    fn behind_pump(capacity: usize, drains: mpsc::UnboundedSender<Drain>) -> Self {
        Self {
            tx: broadcast::Sender::new(capacity),
            drains,
            dropped: Dropped::default(),
            taps: Arc::default(),
        }
    }

    /// A bus whose drain requests a test answers itself, with the receiver
    /// the pump would hold. What a test stands in for the pump with where
    /// the order of the two matters: it sees the request, does what the pump
    /// would do, and answers when it chooses.
    #[cfg(test)]
    pub(crate) fn drained_by_hand() -> (Self, mpsc::UnboundedReceiver<oneshot::Sender<()>>) {
        let (drains, requests) = mpsc::unbounded_channel();
        (Self::behind_pump(CAPACITY, drains), requests)
    }

    pub fn subscribe(&self) -> broadcast::Receiver<BusEvent> {
        self.tx.subscribe()
    }

    /// Broadcast an event; dropped when nobody is listening.
    pub fn publish(&self, event: BusEvent) {
        let mut taps = self.taps.lock().unwrap();
        // A tap never gets an agent event: the transcript is the console's.
        if !matches!(event.event, DomainEvent::AgentEvent(_)) {
            taps.retain(|tap| tap.send(event.clone()).is_ok());
        }
        let _ = self.tx.send(event);
    }

    /// Every event from now on but agent events, with no capacity: a tap
    /// that falls behind loses nothing. The link ring follows the bus here
    /// (daemon-link, "Host ring"): a lag would cost it the entries a source
    /// resumes from.
    pub(crate) fn tap(&self) -> mpsc::UnboundedReceiver<BusEvent> {
        let (tap, events) = mpsc::unbounded_channel();
        self.taps.lock().unwrap().push(tap);
        events
    }

    /// Publish the AI permission settings as they now stand
    /// (the-ai-permission-mode).
    ///
    /// The one event the pump does not fatten: the model's status is a store row,
    /// the Python interpreter the daemon just probed and where its server
    /// answers, so only the daemon can build it — and a change is published
    /// from the install as readily as from a write.
    pub fn ai_permissions_updated(&self, status: ariadne_api::permissions::AiPermissionsStatusDto) {
        self.publish(unscoped(DomainEvent::AiPermissionsUpdated(status)));
    }

    /// Publish the forge settings and the tunnel state (webhooks-and-tunnel).
    /// Like the AI permission status, only the daemon can build it: the tunnel
    /// state is no store row.
    pub fn forge_settings_updated(&self, tunnel: ariadne_api::repositories::ForgeTunnelDto) {
        self.publish(unscoped(DomainEvent::ForgeSettingsUpdated(tunnel)));
    }

    /// Publish a host whose status, endpoint or error moved (hosts). The
    /// forward's state is no store row: only the daemon can build it.
    pub fn host_deleted(&self, host: ariadne_api::hosts::HostDto) {
        self.publish(unscoped(DomainEvent::HostDeleted(host)));
    }

    /// Publish the new default decision model (ai-gateways).
    pub fn decision_model_updated(&self, selection: ariadne_api::ai_gateways::DecisionModelDto) {
        self.publish(unscoped(DomainEvent::DecisionModelUpdated(selection)));
    }

    /// Publish an AI gateway that was added or changed (ai-gateways).
    pub fn ai_gateway_updated(&self, gateway: ariadne_api::ai_gateways::AiGatewayDto) {
        self.publish(unscoped(DomainEvent::AiGatewayUpdated(gateway)));
    }

    /// Publish an AI gateway that was removed (ai-gateways).
    pub fn ai_gateway_deleted(&self, gateway: ariadne_api::ai_gateways::AiGatewayDto) {
        self.publish(unscoped(DomainEvent::AiGatewayDeleted(gateway)));
    }

    /// Publish the fleet state a source pushed to this host (daemon-link).
    pub fn fleet_updated(&self, state: ariadne_api::fleet::FleetStateDto) {
        self.publish(unscoped(DomainEvent::FleetUpdated(state)));
    }

    /// Publish an agent whose operation, record or newer version changed
    /// (agent-install).
    pub fn acp_agent_updated(&self, agent: ariadne_api::agents::AcpAgentDto) {
        self.publish(unscoped(DomainEvent::AcpAgentUpdated(Box::new(agent))));
    }

    /// Publish how far the ranking of the unranked models is
    /// (models-effort-and-pins). It is no store row: only the daemon can build
    /// it.
    pub fn model_ranking_updated(&self, ranking: ariadne_api::models::ModelRankingDto) {
        self.publish(unscoped(DomainEvent::ModelRankingUpdated(ranking)));
    }

    pub fn host_updated(&self, host: ariadne_api::hosts::HostDto) {
        self.publish(unscoped(DomainEvent::HostUpdated(host)));
    }

    /// Publish that the open issues of a repository moved on its forge
    /// (issues-and-goals). Issues are no store row: the fetch that read them is
    /// the only one that knows.
    pub fn issues_changed(&self, repository_id: &str) {
        self.publish(unscoped(DomainEvent::IssuesChanged(
            ariadne_api::stream::IssuesChangedDto {
                repository_id: repository_id.to_string(),
            },
        )));
    }

    /// Publish that the requests of a repository moved on its forge
    /// (pull-requests): nothing stores them, so the read that found the move, a
    /// fetch's or a route's, is the only one that knows.
    pub fn pull_requests_changed(&self, repository_id: &str) {
        self.publish(unscoped(DomainEvent::PullRequestsChanged(
            ariadne_api::stream::PullRequestsChangedDto {
                repository_id: repository_id.to_string(),
            },
        )));
    }

    /// Answers once the pump has published every change it had been handed
    /// when this was called.
    ///
    /// A write reaches the bus late: the store commits it and hands it over,
    /// and the pump publishes it once it has loaded what the event carries.
    /// In between, the write is committed and on no stream — which is what a
    /// console's live events overtake ([`crate::http::console`]). The pump
    /// takes its changes and these requests on the one task, and publishes
    /// every change it holds before it answers one, so an answer says that
    /// whatever was committed before the question is on the bus.
    ///
    /// A bus with no pump behind it answers at once: nothing fattens for it,
    /// so nothing of it is ever pending.
    pub(crate) async fn drained(&self) {
        let (answer, answered) = oneshot::channel();
        if self.drains.send(answer).is_ok() {
            let _ = answered.await;
        }
    }

    /// How many of one session's agent events the pump has dropped.
    ///
    /// An event whose payload the pump cannot load reaches no stream, and
    /// nothing publishes it later: it is in the store and nowhere else. A
    /// console of that session reads this count as it opens and again after
    /// each drain — one that has grown is a hole it cannot fill from the
    /// channels, so it tells the client to start again from a snapshot,
    /// which is read from the store and holds the event
    /// ([`crate::http::console`]). A console of any other session reads its
    /// own count, which the drop left where it was.
    pub(crate) fn dropped(&self, session_id: &str) -> u64 {
        // The lock is taken only where something was dropped at all, so an
        // ordinary console asks the atomic and no more.
        if self.dropped.total.load(Ordering::Relaxed) == 0 {
            return 0;
        }
        self.sessions().get(session_id).copied().unwrap_or(0)
    }

    /// Count one agent event of a session that the pump dropped: its own
    /// accounting, and what a test stands in for the pump with.
    pub(crate) fn count_dropped(&self, session_id: &str) {
        *self.sessions().entry(session_id.to_string()).or_default() += 1;
        // Written last: a console that reads a total above zero finds the
        // session's count already there.
        self.dropped.total.fetch_add(1, Ordering::Relaxed);
    }

    /// The counts, past a lock another thread may have poisoned: a panic
    /// while counting a drop is no reason to lose the counts themselves.
    fn sessions(&self) -> std::sync::MutexGuard<'_, HashMap<String, u64>> {
        self.dropped
            .per_session
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Install the store change hook and start the pump. Call once at startup,
/// before anything writes.
pub fn start(store: Store) -> EventBus {
    start_with_capacity(store, CAPACITY)
}

/// [`start`] with a bus that buffers `capacity` events per subscriber. A test
/// uses a small one to make a subscriber lag.
pub fn start_with_capacity(store: Store, capacity: usize) -> EventBus {
    let (drains, requests) = mpsc::unbounded_channel();
    let bus = EventBus::behind_pump(capacity, drains);
    match store.watch_changes() {
        Some(rx) => {
            tokio::spawn(pump(store, rx, requests, bus.clone()));
        }
        None => warn!("store change hook already installed; no domain events will be published"),
    }
    bus
}

/// Fatten changes into domain events, in commit order, and answer the drain
/// requests of whoever waits for that order ([`EventBus::drained`]).
async fn pump(
    store: Store,
    mut rx: mpsc::UnboundedReceiver<Change>,
    mut requests: mpsc::UnboundedReceiver<Drain>,
    bus: EventBus,
) {
    loop {
        tokio::select! {
            // A request first: it publishes what it drains, so the changes
            // lose nothing by being answered second.
            biased;
            request = requests.recv() => {
                // Every change handed over before the request was made is in
                // the queue by now, so what the queue holds is what the
                // answer promises.
                while let Ok(change) = rx.try_recv() {
                    publish(&store, change, &bus).await;
                }
                match request {
                    Some(answer) => { let _ = answer.send(()); }
                    None => break,
                }
            }
            change = rx.recv() => match change {
                Some(change) => publish(&store, change, &bus).await,
                None => break,
            },
        }
    }
}

/// One change, fattened and published. A payload that cannot be loaded costs
/// the event and nothing else.
async fn publish(store: &Store, change: Change, bus: &EventBus) {
    if let Change::SessionUpdated(session) = &change {
        crate::metrics::record_session_update(store, session).await;
    }
    if let Change::TaskUpdated {
        task,
        transition: Some(transition),
    } = &change
    {
        crate::metrics::record_task_transition(store, task, transition).await;
    }
    // An agent event is a session's transcript, and a console follows it on
    // this bus alone: one dropped here leaves a hole no later event fills,
    // so it is counted under the session it belongs to, for that session's
    // consoles to read ([`EventBus::dropped`]). An event of no session is
    // on no console.
    // A task that finishes ends the stacked start of the tasks that started
    // on its branch: their `stacked_on` shrinks, so each is told
    // (goal-and-task-lifecycle, "Event when an upstream finishes"). A task of
    // another host finishes by a cache update with no transition, so the status
    // is what counts. Read before `change` is spent.
    let finished = match &change {
        Change::TaskUpdated { task, .. } if task.status() == ariadne_core::TaskStatus::Finished => {
            Some(task.id.clone())
        }
        _ => None,
    };
    let of_session = match &change {
        Change::AgentEventCreated(event) => event.session_id.clone(),
        _ => None,
    };
    // A change of a subtask moves the counts of its parent, which is told
    // after it (http-api-event-stream-and-usage, "Count of the subtasks in a
    // read").
    let parent = match &change {
        Change::TaskCreated(task) | Change::TaskUpdated { task, .. } => task.parent_id.clone(),
        Change::TaskDeleted { parent_id, .. } => parent_id.clone(),
        _ => None,
    };
    match fatten(store, change).await {
        Ok(event) => {
            debug!(kind = event.event.kind(), "publishing domain event");
            bus.publish(event);
        }
        Err(e) => {
            if let Some(session) = of_session {
                bus.count_dropped(&session);
            }
            warn!(error = %e, "dropping domain event: loading its payload failed");
        }
    }
    // A parent that a delete took with its subtask is gone, and says nothing.
    if let Some(parent) = parent
        && let Ok(task) = store.get_task(&parent).await
    {
        let change = Change::TaskUpdated {
            task,
            transition: None,
        };
        match fatten(store, change).await {
            Ok(event) => bus.publish(event),
            Err(e) => warn!(error = %e, "dropping domain event: loading its payload failed"),
        }
    }
    if let Some(id) = finished {
        match store.started_dependents(&id).await {
            Ok(dependents) => {
                for task in dependents {
                    let change = Change::TaskUpdated {
                        task,
                        transition: None,
                    };
                    match fatten(store, change).await {
                        Ok(event) => bus.publish(event),
                        Err(e) => {
                            warn!(error = %e, "dropping domain event: loading its payload failed")
                        }
                    }
                }
            }
            Err(e) => warn!(error = %e, "reading the dependents of a finished task failed"),
        }
    }
}

/// Load whatever the DTO needs beyond the changed row, and tag the event with
/// its task for filtering.
async fn fatten(store: &Store, change: Change) -> Result<BusEvent> {
    let event = match change {
        Change::TaskDeleted { id, parent_id } => BusEvent {
            task_id: Some(id.clone()),
            recorded: None,
            event: DomainEvent::TaskDeleted(ariadne_api::stream::TaskDeletedDto { id, parent_id }),
        },
        Change::TaskCreated(task) => {
            let task_id = task.id.clone();
            let dto = task_dto_of(store, task).await?;
            BusEvent {
                event: DomainEvent::TaskCreated(dto),
                task_id: Some(task_id),
                recorded: None,
            }
        }
        Change::TaskUpdated { task, transition } => {
            let task_id = task.id.clone();
            let dto = task_dto_of(store, task).await?;
            BusEvent {
                event: DomainEvent::TaskUpdated(TaskUpdatedDto {
                    task: dto,
                    transition: transition.map(transition_dto),
                }),
                task_id: Some(task_id),
                recorded: None,
            }
        }
        Change::SessionCreated(session) => {
            session_event(store, session, DomainEvent::SessionCreated).await?
        }
        Change::SessionUpdated(session) => {
            session_event(store, session, DomainEvent::SessionUpdated).await?
        }
        Change::AgentEventCreated(agent_event) => {
            let task_id = agent_event.task_id.clone();
            let recorded = event_dto(agent_event);
            BusEvent {
                task_id,
                event: DomainEvent::AgentEvent(AgentEventSummaryDto::from(&recorded)),
                recorded: Some(Arc::new(recorded)),
            }
        }
        Change::ExplanationUpdated(explanation) => BusEvent {
            task_id: explanation.task_id.clone(),
            event: DomainEvent::ExplanationUpdated(crate::http::convert::explanation_dto(
                explanation,
            )),
            recorded: None,
        },
        Change::SkillCreated(skill) => unscoped(DomainEvent::SkillCreated(skill_dto(skill))),
        Change::SkillUpdated(skill) => unscoped(DomainEvent::SkillUpdated(skill_dto(skill))),
        Change::SkillDeleted(name) => unscoped(DomainEvent::SkillDeleted(DeletedDto { id: name })),
        Change::WorkflowCreated(workflow) => {
            unscoped(DomainEvent::WorkflowCreated(workflow_dto(workflow)))
        }
        Change::WorkflowUpdated(workflow) => {
            unscoped(DomainEvent::WorkflowUpdated(workflow_dto(workflow)))
        }
        Change::WorkflowDeleted(name) => {
            unscoped(DomainEvent::WorkflowDeleted(DeletedDto { id: name }))
        }
        Change::DashboardCreated(dashboard) => {
            unscoped(DomainEvent::DashboardCreated(dashboard_dto(dashboard)))
        }
        Change::DashboardUpdated(dashboard) => {
            unscoped(DomainEvent::DashboardUpdated(dashboard_dto(dashboard)))
        }
        Change::DashboardDeleted(dashboard) => {
            unscoped(DomainEvent::DashboardDeleted(dashboard_dto(dashboard)))
        }
        Change::AttentionChanged => unscoped(DomainEvent::AttentionChanged(serde_json::json!({}))),
        Change::PullRequestsChanged(repository_id) => unscoped(DomainEvent::PullRequestsChanged(
            ariadne_api::stream::PullRequestsChangedDto { repository_id },
        )),
        Change::RepositoryCreated(repo) => {
            unscoped(DomainEvent::RepositoryCreated(repository_dto(repo)))
        }
        Change::RepositoryUpdated(repo) => {
            unscoped(DomainEvent::RepositoryUpdated(repository_dto(repo)))
        }
        Change::RepositoryDeleted(id) => {
            unscoped(DomainEvent::RepositoryDeleted(DeletedDto { id }))
        }
        Change::LearnedPermissionCreated(row) => unscoped(DomainEvent::LearnedPermissionCreated(
            crate::http::convert::learned_permission_dto(row),
        )),
        Change::LearnedPermissionUpdated(row) => unscoped(DomainEvent::LearnedPermissionUpdated(
            crate::http::convert::learned_permission_dto(row),
        )),
        Change::LearnedPermissionDeleted(row) => unscoped(DomainEvent::LearnedPermissionDeleted(
            crate::http::convert::learned_permission_dto(row),
        )),
    };
    Ok(event)
}

async fn session_event(
    store: &Store,
    session: AgentSession,
    wrap: fn(SessionDto) -> DomainEvent,
) -> Result<BusEvent> {
    let task_id = session.task_id.clone();
    Ok(BusEvent {
        task_id,
        recorded: None,
        event: wrap(session_dto_of(store, session).await?),
    })
}

/// An event that belongs to no task (profiles and repositories are
/// global).
fn unscoped(event: DomainEvent) -> BusEvent {
    BusEvent {
        event,
        task_id: None,
        recorded: None,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use ariadne_store::{NewAgentEvent, NewSession};

    use super::*;

    /// A store of its own, with a session to record events under. Nothing
    /// pumps it yet.
    async fn probe_store() -> (Store, AgentSession, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("test.db")).await.unwrap();
        let session = store
            .create_session(NewSession {
                task_id: None,
                seat: None,
                task_agent_id: None,
                model: "stub:test-model".into(),
                effort: None,
                worktree_path: None,
                pull_request_id: None,
            })
            .await
            .unwrap();
        (store, session, dir)
    }

    /// The same store, with the pump running behind a bus.
    async fn pumped() -> (Store, EventBus, String, tempfile::TempDir) {
        let (store, session, dir) = probe_store().await;
        let bus = start(store.clone());
        (store, bus, session.id, dir)
    }

    /// The pump loads what each event carries before it publishes it, so a
    /// run of commits is on the bus a while after it is in the store. A
    /// drain answers only once the run is published, whole and in commit
    /// order: what the subscriber holds the moment it is answered is every
    /// event committed before it asked.
    #[tokio::test]
    async fn a_drain_answers_once_the_pump_has_published_what_it_was_handed() {
        let (store, bus, session, _dir) = pumped().await;
        let mut subscriber = bus.subscribe();

        let mut committed = Vec::new();
        for _ in 0..50 {
            committed.push(
                store
                    .create_event(NewAgentEvent {
                        session_id: Some(session.clone()),
                        task_id: None,
                        kind: "agent_message".into(),
                        payload: json!({"text": "done"}),
                    })
                    .await
                    .unwrap()
                    .id,
            );
        }

        bus.drained().await;

        // Read without awaiting: an event the pump still held would be
        // missing here rather than late.
        let mut published = Vec::new();
        while let Ok(event) = subscriber.try_recv() {
            if let DomainEvent::AgentEvent(dto) = event.event {
                published.push(dto.id);
            }
        }
        assert_eq!(
            published, committed,
            "the drain answered before the pump had published every commit"
        );
    }

    /// A bus nothing fattens for has nothing pending, and says so rather
    /// than waiting for a pump that will never answer.
    #[tokio::test]
    async fn a_bus_with_no_pump_answers_its_own_drain() {
        EventBus::new().drained().await;
    }

    /// An agent event carries all that its payload holds, so the pump publishes
    /// it also where no query works, and a console loses nothing. A row that
    /// the pump cannot load is no session's transcript, and counts for none.
    #[tokio::test]
    async fn an_agent_event_needs_no_query_to_go_out() {
        let (store, row, _dir) = probe_store().await;
        let session = row.id.clone();
        let bus = EventBus::new();
        let mut published = bus.subscribe();
        let event = store
            .create_event(NewAgentEvent {
                session_id: Some(session.clone()),
                task_id: None,
                kind: "agent_message".into(),
                payload: json!({"text": "done"}),
            })
            .await
            .unwrap();

        // Every query fails from here.
        store.close().await;
        super::publish(&store, Change::SessionUpdated(row), &bus).await;
        super::publish(&store, Change::AgentEventCreated(event.clone()), &bus).await;

        assert_eq!(bus.dropped(&session), 0);
        let heard = published.try_recv().unwrap();
        assert_eq!(heard.recorded.unwrap().id, event.id);
    }
}
