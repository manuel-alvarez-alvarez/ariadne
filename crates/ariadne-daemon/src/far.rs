//! Far tasks (hosts): tasks that the orchestrator creates on another host.
//!
//! The goal's daemon keeps each far task in its own task list. A far task
//! stays `pending` here until every task it depends on has merged, on any
//! host. Then the daemon sends it to its host: the linked goal of the goal on
//! that host, and the task in it. The host answers both requests again with
//! what it made, so a send whose answer was lost is safe to repeat. From then
//! on the daemon mirrors the far task's status, step, branch, request URL and
//! merge commit from the host's event stream, until its state is final here.
//!
//! One worker per host does all of this. It follows the host's status from
//! the `host_updated` events of this daemon. While the host is not `ready`,
//! each far task on it keeps its last known state and is `host_unreachable`.
//! On the next `ready`, the worker opens the host's event stream, reads each
//! far task again, and clears `host_unreachable`. A [`Link`] epoch makes a
//! return at the same endpoint a next `ready` too.
//!
//! A host that lists `link-stream-v1` gets the link of `daemon-link`, part A,
//! instead ([`link`]): a filtered stream that resumes from a cursor, one
//! batched read where it cannot, and requests only for the actions that are
//! due.

mod link;
pub(crate) mod parent;
mod posts;

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use ariadne_api::explanations::{ExplanationDto, ExplanationSubjectKind};
use ariadne_api::goals::{CreateGoalRequest, GoalDto, LinkedGoalDto};
use ariadne_api::hosts::HostDto;
use ariadne_api::stream::{DomainEvent, TaskUpdatedDto};
use ariadne_api::tasks::{AgentAssignment, CreateTaskRequest, LOCAL_HOST, TaskDto};
use ariadne_client::{Client, ClientError, SseEvent};
use ariadne_core::{Actor, GoalStatus, TaskStatus};
use ariadne_store::{FarTaskState, Repository, Store, Task};
use axum::http::StatusCode;
use tokio::sync::broadcast::{self, error::RecvError};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep_until};
use tracing::{info, warn};

use crate::bus::BusEvent;
use crate::hosts::{Hosts, client_for, host_repositories, ready_endpoint};
use crate::http::AppState;
use crate::http::convert::{repository_dto, task_dto_of};
use crate::scheduler::SchedEvent;
use crate::timeouts::Timeouts;

/// The far task workers of this daemon. Cheap to clone: every clone is the
/// same.
#[derive(Clone)]
pub struct FarTasks(Arc<Mutex<Vec<JoinHandle<()>>>>);

impl FarTasks {
    /// Stop every worker: the daemon is stopping.
    pub async fn shutdown(&self) {
        let tasks = std::mem::take(&mut *self.0.lock().unwrap());
        for task in tasks {
            task.abort();
            let _ = task.await;
        }
    }
}

/// Start a worker for each host of `state`, and one for each host added
/// later, until [`FarTasks::shutdown`].
pub fn start(state: &AppState, timeouts: Timeouts) -> FarTasks {
    // Subscribed here, not in the task: a change made after `start` returns
    // is on the receiver, however late the task runs.
    let events = state.events.subscribe();
    let landings = state.events.subscribe();
    let ctx = Ctx {
        hosts: state.hosts.clone(),
        cursors: Arc::default(),
        ended: Arc::default(),
        sending: Arc::default(),
        holds: Arc::default(),
        reopen: Arc::default(),
        store: state.store.clone(),
        state: state.clone(),
        events: state.events.clone(),
        sched: state.sched_tx.clone(),
        launcher: state.launcher.clone(),
        timeouts,
        pushes: Arc::default(),
    };
    let hosts = state.hosts.clone();
    FarTasks(Arc::new(Mutex::new(vec![
        tokio::spawn(parent::take_landings(ctx.clone(), landings)),
        tokio::spawn(supervise(ctx, hosts, events)),
    ])))
}

/// A host name and the id of a task: of the source, or of the host.
type HostTask = (String, String);

/// Frames that a link stream holds for a replay (daemon-link, "Ring positions",
/// "Cursor that only grows").
struct Hold {
    /// The ring position of the first frame held. `None` where the replay
    /// could not send it again (a new boot, or out of the ring): the send
    /// that ends records the host's task as it is then, from its own look
    /// for what the host made.
    position: Option<String>,
    /// The local tasks whose send under way may have made the task of a
    /// held frame.
    tasks: HashSet<String>,
    /// The newest frame held of each host task, by its id: a send that
    /// records the task with the same snapshot, or a newer one, covers it.
    frames: HashMap<String, HeldFrame>,
    /// A send recorded a task with an answer older than a held frame of
    /// it: the stream opens again for the replay once the sends are over.
    replay: bool,
}

/// What a held frame says of its host task.
#[derive(Clone)]
struct HeldFrame {
    updated_at: String,
    /// The fields a far task mirrors, as the frame had them. A wait that
    /// changes moves no `updated_at`, so the time alone proves nothing.
    snapshot: String,
}

impl HeldFrame {
    fn of(far: &TaskDto) -> Self {
        Self {
            updated_at: far.updated_at.clone(),
            snapshot: serde_json::json!([
                far.status,
                far.step,
                far.branch,
                far.pr_url,
                far.merge_commit,
                far.reason,
            ])
            .to_string(),
        }
    }

    /// Whether the answer `far` holds what this frame says: it is newer,
    /// or as new with the same snapshot.
    fn covered_by(&self, far: &TaskDto) -> bool {
        let answer = Self::of(far);
        self.updated_at < answer.updated_at
            || (self.updated_at == answer.updated_at && self.snapshot == answer.snapshot)
    }
}

/// What every worker shares.
#[derive(Clone)]
struct Ctx {
    /// Where a link stream stands in for the health checks of its host.
    hosts: Hosts,
    /// The cursor of the link stream of each host, by host name (daemon-link,
    /// "Cursor of the source"): a new worker of the same host uses it.
    cursors: Arc<Mutex<HashMap<String, String>>>,
    /// The legacy linked goals, by host and id, whose end the host took
    /// (daemon-link, "End of a legacy linked goal").
    ended: Arc<Mutex<HashSet<(String, String)>>>,
    /// The sends of legacy far tasks, by host and task id, that went out and
    /// whose answer this daemon has not recorded, with the linked goal where
    /// its answer came (daemon-link, "End of a legacy linked goal", "Retry of
    /// an unanswered request").
    sending: Arc<Mutex<HashMap<HostTask, Option<String>>>>,
    /// For each host, the first frame that the link stream could not write
    /// while sends to the host were under way, and the sends that may have
    /// made its task: the cursor stays before the frame (daemon-link, "Send
    /// under way at a failed resume").
    holds: Arc<Mutex<HashMap<String, Hold>>>,
    /// The hosts whose link stream opens again: the sends of a hold are
    /// over, and the replay brings the held frames to the tasks they made
    /// (daemon-link, "Ring positions", "Replay after a resume").
    reopen: Arc<Mutex<HashSet<String>>>,
    store: Store,
    /// What the send of a legacy far task as a worker draft needs.
    state: AppState,
    events: crate::bus::EventBus,
    sched: Option<mpsc::UnboundedSender<SchedEvent>>,
    /// Where a worker agent's post reaches the orchestrator session
    /// (posts-to-a-session).
    launcher: Arc<crate::launcher::Launcher>,
    timeouts: Timeouts,
    /// When the branch of a parent is pushed again, by the id of the far
    /// subtask that waits for it: git can word one failure in many ways, so an
    /// event of the wait must not start the next push.
    pushes: Arc<Mutex<HashMap<String, Instant>>>,
}

impl Ctx {
    fn wake(&self, task_id: &str) {
        if let Some(sched) = &self.sched {
            let _ = sched.send(SchedEvent::TaskChanged(task_id.into()));
        }
    }

    async fn unreachable(&self, host: &str, unreachable: bool) {
        if let Err(error) = self.store.set_host_unreachable(host, unreachable).await {
            warn!(host, %error, "cannot record whether the host of far tasks is reachable");
        }
    }
}

/// What a worker knows of its host: the endpoint while the host is `ready`,
/// and an epoch that each change of the endpoint moves. A worker that was
/// busy when the host left `ready` and came back at the same endpoint sees
/// the same endpoint, but a later epoch: it opens the stream again and reads
/// each far task again.
#[derive(Debug, Clone, Default)]
struct Link {
    epoch: u64,
    endpoint: Option<String>,
}

/// What a local event asks of a worker.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Kick {
    /// Look at every far task and source reference of the host.
    All,
    /// A local task changed: act on it, and on each task of the host that
    /// depends on it (daemon-link, "Dispatch of a task event").
    Task(String),
    /// A local goal changed: act on its far tasks and source references on
    /// the host, and on its linked goal there.
    Goal(String),
    /// A reservation of no goal was made: send each request of the host
    /// that no answer has cleared. Reads the local store only.
    Reserved,
}

/// One host's worker: its [`Link`], and a nudge to look for far tasks that
/// are free to start.
struct Worker {
    ready: watch::Sender<Link>,
    kick: mpsc::UnboundedSender<Kick>,
    /// Whether the worker follows a link stream (daemon-link): it then gets
    /// only the events of `daemon-link`, "Dispatch of a task event".
    linked: Arc<AtomicBool>,
    task: JoinHandle<()>,
}

impl Worker {
    fn kick(&self, kick: Kick) {
        let _ = self.kick.send(kick);
    }

    fn linked(&self) -> bool {
        self.linked.load(Ordering::SeqCst)
    }
}

async fn supervise(ctx: Ctx, hosts: Hosts, mut events: broadcast::Receiver<BusEvent>) {
    let mut workers: HashMap<String, Worker> = HashMap::new();
    for host in hosts.list() {
        see(&ctx, &mut workers, &host);
    }
    loop {
        match events.recv().await {
            Ok(event) => match event.event {
                DomainEvent::HostUpdated(host) => see(&ctx, &mut workers, &host),
                // The worker sees its endpoint go, marks its tasks and ends.
                DomainEvent::HostDeleted(host) => drop(workers.remove(&host.name)),
                DomainEvent::TaskCreated(task) => {
                    route_task(&ctx, &workers, &task.id, &task.host).await
                }
                DomainEvent::TaskUpdated(update) => {
                    route_task(&ctx, &workers, &update.task.id, &update.task.host).await;
                }
                DomainEvent::GoalUpdated(goal) => route_goal(&ctx, &workers, &goal.id).await,
                DomainEvent::GoalDeleted(goal) => route_goal(&ctx, &workers, &goal.id).await,
                // A reservation of no goal publishes only this event
                // (daemon-link, "Retry of an unanswered request"): its worker
                // sends the request, and tries again.
                DomainEvent::AttentionChanged(_) => {
                    for worker in workers.values() {
                        worker.kick(if worker.linked() {
                            Kick::Reserved
                        } else {
                            Kick::All
                        });
                    }
                }
                _ => {}
            },
            Err(RecvError::Lagged(_)) => {
                // A host may have left `ready` and come back among the lost
                // events: every worker follows its host again.
                for worker in workers.values() {
                    worker.ready.send_modify(|link| link.epoch += 1);
                }
                for host in hosts.list() {
                    see(&ctx, &mut workers, &host);
                }
                workers.values().for_each(|worker| worker.kick(Kick::All));
            }
            Err(RecvError::Closed) => break,
        }
    }
    for (_, worker) in workers {
        worker.task.abort();
    }
}

/// Send a local task event to the worker of the task's host and of each
/// host with a task that depends on it (daemon-link, "Dispatch of a task
/// event"). A worker that follows no link stream gets every event, as in
/// `hosts`.
async fn route_task(ctx: &Ctx, workers: &HashMap<String, Worker>, id: &str, host: &str) {
    let mut to: HashSet<String> = HashSet::new();
    if workers.values().any(Worker::linked) {
        to.insert(host.to_string());
        match ctx.store.far_dependents(id).await {
            Ok(dependents) => to.extend(dependents.into_iter().map(|(_, host)| host)),
            Err(error) => {
                warn!(task = id, %error, "cannot read the tasks that depend on a task");
                workers.values().for_each(|worker| worker.kick(Kick::All));
                return;
            }
        }
        // The pass of the fan-out step starts the far subtasks of the task
        // (daemon-link, "Dispatch of an event of a parent").
        match ctx.store.far_subtask_hosts(id).await {
            Ok(subtasks) => to.extend(subtasks.into_iter().map(|(_, host)| host)),
            Err(error) => {
                warn!(task = id, %error, "cannot read the far subtasks of a task");
                workers.values().for_each(|worker| worker.kick(Kick::All));
                return;
            }
        }
    }
    for (name, worker) in workers {
        if !worker.linked() {
            worker.kick(Kick::All);
        } else if to.contains(name) {
            worker.kick(Kick::Task(id.to_string()));
        }
    }
}

/// Send a local goal event to the worker of each host with a far task or a
/// source reference in the goal (daemon-link, "Dispatch of a goal event").
async fn route_goal(ctx: &Ctx, workers: &HashMap<String, Worker>, id: &str) {
    let mut to: HashSet<String> = HashSet::new();
    if workers.values().any(Worker::linked) {
        match ctx.store.far_hosts_of_goal(id).await {
            Ok(hosts) => to.extend(hosts),
            Err(error) => {
                warn!(goal = id, %error, "cannot read the hosts of a goal");
                workers.values().for_each(|worker| worker.kick(Kick::All));
                return;
            }
        }
    }
    for (name, worker) in workers {
        if !worker.linked() {
            worker.kick(Kick::All);
        } else if to.contains(name) {
            worker.kick(Kick::Goal(id.to_string()));
        }
    }
}

/// Give a host's worker the host as it stands now, and start the worker of
/// a host seen for the first time.
fn see(ctx: &Ctx, workers: &mut HashMap<String, Worker>, host: &HostDto) {
    if host.name == LOCAL_HOST {
        return;
    }
    let endpoint = ready_endpoint(host);
    if let Some(worker) = workers.get(&host.name) {
        worker.ready.send_if_modified(|link| {
            if link.endpoint == endpoint {
                return false;
            }
            link.epoch += 1;
            link.endpoint = endpoint;
            true
        });
        return;
    }
    let (ready, ready_rx) = watch::channel(Link { epoch: 0, endpoint });
    let (kick, kicks) = mpsc::unbounded_channel();
    let linked = Arc::new(AtomicBool::new(false));
    let task = tokio::spawn(work(
        ctx.clone(),
        host.name.clone(),
        ready_rx,
        kicks,
        linked.clone(),
    ));
    workers.insert(
        host.name.clone(),
        Worker {
            ready,
            kick,
            linked,
            task,
        },
    );
}

/// Why a worker stopped following a host.
enum Lost {
    /// The host is gone, or the daemon stops.
    Closed,
    /// The host left `ready`, or changed its endpoint.
    Left,
    /// The host's event stream ended, or the host did not answer.
    Stream,
    /// The host's link stream lost frames: open it again at once.
    Resync,
}

async fn work(
    ctx: Ctx,
    host: String,
    mut ready: watch::Receiver<Link>,
    mut kicks: mpsc::UnboundedReceiver<Kick>,
    linked: Arc<AtomicBool>,
) {
    loop {
        let Link { epoch, endpoint } = ready.borrow_and_update().clone();
        let Some(endpoint) = endpoint else {
            ctx.unreachable(&host, true).await;
            tokio::select! {
                changed = ready.changed() => if changed.is_err() { return },
                kick = kicks.recv() => if kick.is_none() { return },
            }
            // The next `ready` looks at every far task: no nudge that waits
            // adds to it.
            while kicks.try_recv().is_ok() {}
            continue;
        };
        // One agreement and one client for each `ready` (daemon-link, "One read
        // of the protocol for each ready"): a stream that opens again in it
        // uses both.
        let mut follower = Follower {
            ctx: &ctx,
            host: &host,
            client: client_for(&endpoint).with_request_timeout(ctx.timeouts.far_call),
            epoch,
            link: ready.clone(),
            worker_id: None,
            named_base: false,
        };
        let agreed = follower.agree().await;
        let lost = loop {
            let lost = match agreed {
                Agreed::Link => {
                    linked.store(true, Ordering::SeqCst);
                    follower.follow_link(&mut ready, &mut kicks).await
                }
                Agreed::Old => {
                    linked.store(false, Ordering::SeqCst);
                    follower.follow(epoch, &mut ready, &mut kicks).await
                }
                Agreed::Left => break Lost::Left,
                Agreed::Unanswered => break Lost::Stream,
            };
            ctx.unreachable(&host, true).await;
            match lost {
                Lost::Stream => {
                    // The host may still be `ready`: open its stream again
                    // after a wait, unless it changes first.
                    let again = Instant::now() + ctx.timeouts.far_retry;
                    tokio::select! {
                        changed = ready.changed() => if changed.is_err() { return },
                        _ = sleep_until(again) => {}
                    }
                }
                Lost::Resync => {}
                lost => break lost,
            }
            if !follower.current() {
                break Lost::Left;
            }
        };
        ctx.unreachable(&host, true).await;
        match lost {
            Lost::Closed => return,
            Lost::Left | Lost::Resync => {}
            Lost::Stream => {
                // The host did not agree: ask again after a wait, unless it
                // changes first.
                let again = Instant::now() + ctx.timeouts.far_retry;
                tokio::select! {
                    changed = ready.changed() => if changed.is_err() { return },
                    _ = sleep_until(again) => {}
                }
            }
        }
    }
}

/// Why a far task did not reach its host.
enum Unsent {
    /// The host refused it. The far task fails with the reason.
    Refused(String),
    /// The host did not answer. The far task is sent again later.
    Unanswered(String),
    /// The host left `ready` during the send. Nothing it answered is
    /// written, and the send starts again on its next `ready`.
    Left,
}

impl From<ClientError> for Unsent {
    fn from(error: ClientError) -> Self {
        match &error {
            ClientError::Api {
                status, message, ..
            } if status.is_client_error() => Self::Refused(message.clone()),
            _ => Self::Unanswered(error.to_string()),
        }
    }
}

impl From<ariadne_store::StoreError> for Unsent {
    fn from(error: ariadne_store::StoreError) -> Self {
        Self::Unanswered(format!("the local store: {error}"))
    }
}

/// A worker while its host is `ready`.
struct Follower<'a> {
    ctx: &'a Ctx,
    host: &'a str,
    client: Client,
    /// The epoch this follower follows, and the host's link as it is now.
    epoch: u64,
    link: watch::Receiver<Link>,
    /// The daemon ID of the host, where it lists `link-stream-v1`: read once
    /// for each `ready` (daemon-link, "One read of the protocol for each
    /// ready").
    worker_id: Option<String>,
    named_base: bool,
}

/// What a follower found the host to speak.
#[derive(Clone, Copy)]
enum Agreed {
    /// The link of `daemon-link`, part A.
    Link,
    /// The stream, health checks and dispatch of `hosts`.
    Old,
    /// The host left `ready` meanwhile.
    Left,
    /// The host did not answer.
    Unanswered,
}

impl Follower<'_> {
    /// Whether the host is still in the `ready` this follower follows. An
    /// answer that arrives after the host left it writes nothing: the far
    /// task keeps its last known state while the host is away.
    fn current(&self) -> bool {
        self.link.borrow().epoch == self.epoch
    }

    /// Run one call to the host, unless the host leaves this `ready` first.
    /// `None` where it left: the call is dropped, and nothing it answers is
    /// written. So the follower sees the host leave while a call is under
    /// way, and marks its far tasks unreachable without waiting on it.
    async fn fenced<T>(&self, call: impl Future<Output = T>) -> Option<T> {
        let mut link = self.link.clone();
        let epoch = self.epoch;
        let answer = tokio::select! {
            answer = call => answer,
            _ = link.wait_for(|link| link.epoch != epoch) => return None,
        };
        self.current().then_some(answer)
    }

    fn check_named_base(&self, named_base: bool) -> Result<(), Unsent> {
        if named_base && !self.named_base {
            return Err(Unsent::Refused(format!(
                "upgrade Ariadne on host {}: {} is required",
                self.host,
                ariadne_api::tasks::NAMED_BASE,
            )));
        }
        Ok(())
    }

    /// Read `GET /v1/remote-tasks/protocol` once for this `ready` (daemon-link,
    /// "Host without part A"). A host that answers `404`, or lists no
    /// `link-stream-v1`, speaks `hosts`.
    async fn agree(&mut self) -> Agreed {
        let protocol = self
            .fenced(
                self.client
                    .get_json::<ariadne_api::tasks::RemoteTaskProtocol>(
                        "/v1/remote-tasks/protocol",
                    ),
            )
            .await;
        match protocol {
            None => Agreed::Left,
            Some(Ok(protocol)) => {
                self.named_base = protocol
                    .capabilities
                    .iter()
                    .any(|c| c == ariadne_api::tasks::NAMED_BASE);
                if protocol
                    .capabilities
                    .iter()
                    .any(|c| c == ariadne_api::tasks::LINK_STREAM)
                {
                    self.worker_id = Some(protocol.daemon_id);
                    Agreed::Link
                } else {
                    Agreed::Old
                }
            }
            Some(Err(ClientError::Api { status, .. })) if status == StatusCode::NOT_FOUND => {
                Agreed::Old
            }
            Some(Err(error)) => {
                warn!(host = self.host, %error, "cannot read the protocol of the host");
                Agreed::Unanswered
            }
        }
    }

    async fn follow(
        &self,
        epoch: u64,
        ready: &mut watch::Receiver<Link>,
        kicks: &mut mpsc::UnboundedReceiver<Kick>,
    ) -> Lost {
        // The stream opens before the far tasks are read again, so no change
        // of the host falls between the read and the stream.
        // Fenced as each call is: a host that leaves `ready` while the stream
        // opens does not hold back its far tasks' `host_unreachable`.
        // The stream names this daemon as the source, so the worker sends on
        // it the posts of its agents to the orchestrator here
        // (posts-to-a-session).
        let path = match self.ctx.store.daemon_id().await {
            Ok(daemon_id) => format!("/v1/events/stream?source={daemon_id}"),
            Err(error) => {
                warn!(host = self.host, %error, "cannot read the daemon ID of this daemon");
                return Lost::Stream;
            }
        };
        let mut stream = match self.fenced(self.client.stream(&path)).await {
            None => return Lost::Left,
            Some(Ok(stream)) => stream,
            Some(Err(error)) => {
                warn!(host = self.host, %error, "cannot open the event stream of the host");
                return Lost::Stream;
            }
        };
        if let Err(error) = self.refresh().await {
            warn!(host = self.host, %error, "cannot read the far tasks of the host");
            return Lost::Stream;
        }
        let mut retry = self.dispatch_all().await;
        loop {
            tokio::select! {
                changed = ready.changed() => {
                    if changed.is_err() {
                        return Lost::Closed;
                    }
                    if ready.borrow_and_update().epoch != epoch {
                        return Lost::Left;
                    }
                }
                kick = kicks.recv() => {
                    if kick.is_none() {
                        return Lost::Closed;
                    }
                    // One pass answers each nudge that waits: it reads every
                    // far task.
                    while kicks.try_recv().is_ok() {}
                    retry = self.dispatch_all().await;
                }
                _ = sleep_until(retry.unwrap_or_else(Instant::now)), if retry.is_some() => {
                    retry = self.dispatch_all().await;
                }
                frame = stream.next() => match frame {
                    Some(Ok(frame)) => {
                        if let Err(error) = self.on_frame(frame).await {
                            warn!(host = self.host, %error, "cannot read the far tasks of the host");
                            return Lost::Stream;
                        }
                    }
                    Some(Err(error)) => {
                        warn!(host = self.host, %error, "the event stream of the host broke");
                        return Lost::Stream;
                    }
                    None => return Lost::Stream,
                },
            }
        }
    }

    /// Read each far task that went to the host again, whatever its state,
    /// then clear `host_unreachable` on every far task of the host. A far
    /// task whose state is final here keeps it ([`ariadne_store::is_final`]).
    /// A host that left `ready` meanwhile stops the reads, and nothing is
    /// cleared.
    async fn refresh(&self) -> Result<(), ClientError> {
        let tasks = self
            .ctx
            .store
            .list_sent_far_tasks(self.host)
            .await
            .map_err(|e| ClientError::Unreachable {
                endpoint: "the local store".into(),
                source: Box::new(e),
            })?;
        for task in tasks {
            let Some(far_id) = &task.far_task_id else {
                continue;
            };
            let read = self
                .fenced(
                    self.client
                        .get_json::<TaskDto>(&format!("/v1/tasks/{far_id}")),
                )
                .await;
            let Some(read) = read else {
                return Ok(());
            };
            match read {
                Ok(far) => self.mirror(&task.id, &far).await,
                Err(ClientError::Api { status, .. }) if status == StatusCode::NOT_FOUND => {
                    warn!(host = self.host, task = %task.id, far_task = %far_id, "the host has no such task any more");
                }
                Err(error) => return Err(error),
            }
        }
        if self.source_references().await.is_err() {
            return Err(ClientError::Unreachable {
                endpoint: self.host.into(),
                source: Box::new(std::io::Error::other("source reference refresh failed")),
            });
        }
        if self.current() {
            self.ctx.unreachable(self.host, false).await;
        }
        Ok(())
    }

    async fn on_frame(&self, frame: SseEvent) -> Result<(), ClientError> {
        match frame.event.as_str() {
            "task_updated" => {
                let update: TaskUpdatedDto = serde_json::from_str(&frame.data)?;
                if let Some(reference) = self
                    .ctx
                    .store
                    .source_task_reference(&update.task.id)
                    .await
                    .map_err(local_store)?
                {
                    if reference.host == self.host {
                        let Some(task) = self
                            .fenced(
                                self.client
                                    .get_json::<TaskDto>(&format!("/v1/tasks/{}", reference.id)),
                            )
                            .await
                        else {
                            return Ok(());
                        };
                        self.mirror(&reference.id, &task?).await;
                    }
                    return Ok(());
                }
                match self
                    .ctx
                    .store
                    .far_task_by_far_id(self.host, &update.task.id)
                    .await
                {
                    Ok(Some(task)) => self.mirror(&task.id, &update.task).await,
                    Ok(None) => {}
                    Err(error) => warn!(host = self.host, %error, "cannot find a far task"),
                }
                Ok(())
            }
            "session_created" | "session_updated" => {
                let mut session: ariadne_api::sessions::SessionDto =
                    serde_json::from_str(&frame.data)?;
                if let Some(task_id) = &session.task_id
                    && let Some(reference) = self
                        .ctx
                        .store
                        .source_task_reference(task_id)
                        .await
                        .map_err(local_store)?
                    && reference.host == self.host
                {
                    let Some(task) = self
                        .fenced(
                            self.client
                                .get_json::<TaskDto>(&format!("/v1/tasks/{task_id}")),
                        )
                        .await
                    else {
                        return Ok(());
                    };
                    self.mirror(task_id, &task?).await;
                    if !self.current() {
                        return Ok(());
                    }
                    session.id = format!("far~{task_id}~{}", session.id);
                    session.switched_from = session
                        .switched_from
                        .map(|id| format!("far~{task_id}~{id}"));
                    session.host = self.host.to_string();
                    session.host_daemon_id = reference.worker_id.clone();
                    let event = if frame.event == "session_created" {
                        DomainEvent::SessionCreated(session)
                    } else {
                        DomainEvent::SessionUpdated(session)
                    };
                    self.ctx.events.publish(BusEvent {
                        goal_id: (!reference.goal_id.is_empty()).then_some(reference.goal_id),
                        task_id: Some(reference.id),
                        recorded: None,
                        event,
                    });
                }
                Ok(())
            }
            "task_branch_updated" => {
                let branch: ariadne_api::stream::TaskBranchDto = serde_json::from_str(&frame.data)?;
                if let Some(reference) = self
                    .ctx
                    .store
                    .source_task_reference(&branch.task_id)
                    .await
                    .map_err(local_store)?
                    && reference.host == self.host
                    && self.current()
                {
                    self.ctx.events.publish(BusEvent {
                        goal_id: (!reference.goal_id.is_empty()).then_some(reference.goal_id),
                        task_id: Some(reference.id),
                        recorded: None,
                        event: DomainEvent::TaskBranchUpdated(branch),
                    });
                }
                Ok(())
            }
            "explanation_updated" => {
                self.relay_explanation(serde_json::from_str(&frame.data)?)
                    .await
            }
            "source_post" => self.on_post(serde_json::from_str(&frame.data)?).await,
            // The stream lost events: read every far task again.
            "resync" => self.refresh().await,
            _ => Ok(()),
        }
    }

    /// Publish an explanation of a far task here, with its explainer under
    /// the `far~` id (explanations). One of a pull request is the host's own.
    async fn relay_explanation(&self, mut explanation: ExplanationDto) -> Result<(), ClientError> {
        if explanation.subject_kind != ExplanationSubjectKind::Task {
            return Ok(());
        }
        if let Some(reference) = self
            .ctx
            .store
            .source_task_reference(&explanation.subject_id)
            .await
            .map_err(local_store)?
            && reference.host == self.host
            && self.current()
        {
            explanation.session_id = format!("far~{}~{}", reference.id, explanation.session_id);
            self.ctx.events.publish(BusEvent {
                goal_id: (!reference.goal_id.is_empty()).then_some(reference.goal_id),
                task_id: Some(reference.id),
                recorded: None,
                event: DomainEvent::ExplanationUpdated(explanation),
            });
        }
        Ok(())
    }

    /// Write what the host reports of a far task, and wake the scheduler
    /// when its status moved: a task that depends on it may start now.
    async fn mirror(&self, task_id: &str, far: &TaskDto) {
        if let Err(error) = self.write(task_id, far, true).await {
            warn!(host = self.host, task = task_id, %error, "cannot mirror a far task");
        }
    }

    /// Write what the host reports of a far task or source reference, and
    /// wake the scheduler when its status moved: a task that depends on it
    /// may start now. Where `fresh`, the task is no longer
    /// `host_unreachable`. A snapshot of a legacy far task older than the
    /// newest one written writes nothing (daemon-link, "Older snapshot after
    /// the batched read").
    async fn write(
        &self,
        task_id: &str,
        far: &TaskDto,
        fresh: bool,
    ) -> Result<(), ariadne_store::StoreError> {
        if let Some(reference) = self.ctx.store.source_task_reference(task_id).await? {
            return match self.cache_reference_as(&reference, far, fresh).await {
                Ok(()) | Err(Unsent::Left) => Ok(()),
                // Another worker or another source: nothing of it is
                // written, and the task stays stale.
                Err(Unsent::Refused(_)) => {
                    self.ctx.unreachable(self.host, true).await;
                    Ok(())
                }
                Err(Unsent::Unanswered(error)) => Err(ariadne_store::StoreError::Invalid(error)),
            };
        }
        if !self.current() {
            return Ok(());
        }
        let state = FarTaskState {
            status: far.status,
            step: far.step.clone(),
            branch: far.branch.clone(),
            pr_url: far.pr_url.clone(),
            merge_commit: far.merge_commit.clone(),
            reason: far.reason.clone(),
        };
        if self
            .ctx
            .store
            .mirror_far_task(task_id, &state, fresh, Some(&far.updated_at))
            .await?
        {
            self.ctx.wake(task_id);
        }
        Ok(())
    }

    /// Send each far task that is free to start to the host. Answers when to
    /// try again, where the host did not answer.
    async fn dispatch_all(&self) -> Option<Instant> {
        // A host that left `ready` gets nothing until it is back.
        if !self.current() {
            return None;
        }
        let tasks = match self.ctx.store.list_far_tasks(self.host).await {
            Ok(tasks) => tasks,
            Err(error) => {
                warn!(host = self.host, %error, "cannot list the far tasks of the host");
                return Some(Instant::now() + self.ctx.timeouts.far_retry);
            }
        };
        let source_retry = self.source_references().await.is_err();
        let mut retry = if self.close_goals().await && !source_retry {
            None
        } else {
            Some(Instant::now() + self.ctx.timeouts.far_retry)
        };
        for task in tasks {
            // The host of a legacy subtask ends no goal with its parent.
            if task.is_subtask()
                && task.status() == TaskStatus::Cancelled
                && let Some(far_id) = &task.far_task_id
            {
                match self.owes_cancel(&task, far_id).await {
                    Ok(()) => {}
                    Err(Unsent::Left) => return None,
                    Err(_) => retry = Some(Instant::now() + self.ctx.timeouts.far_retry),
                }
                continue;
            }
            match self.free(&task).await {
                Ok(true) => {}
                Ok(false) => continue,
                Err(error) => {
                    warn!(task = %task.id, %error, "cannot read the dependencies of a far task");
                    continue;
                }
            }
            match self.dispatch(&task).await {
                Ok(()) => info!(host = self.host, task = %task.id, "sent a far task to its host"),
                Err(Unsent::Refused(reason)) => self.refused(&task, &reason).await,
                Err(Unsent::Left) => return None,
                Err(Unsent::Unanswered(error)) => {
                    warn!(host = self.host, task = %task.id, %error, "the host did not take a far task");
                    retry = Some(Instant::now() + self.ctx.timeouts.far_retry);
                }
            }
        }
        retry
    }

    /// Cancel legacy far task `task`, cancelled here, on its host, which knows
    /// it as `far_id`, unless the host ended it already.
    async fn owes_cancel(&self, task: &Task, far_id: &str) -> Result<(), Unsent> {
        let status = self.ctx.store.far_task_host_status(&task.id).await?;
        if status.is_some_and(|status| status.is_terminal()) {
            return Ok(());
        }
        self.cancel_far(&task.id, far_id).await
    }

    async fn close_goals(&self) -> bool {
        // Older hosts answer without the current repository field.
        #[derive(serde::Deserialize)]
        struct LinkedGoal {
            id: String,
            status: GoalStatus,
            linked: Option<LinkedGoalDto>,
        }

        let goals: Vec<LinkedGoal> = match self.fenced(self.client.get_json("/v1/goals")).await {
            Some(Ok(goals)) => goals,
            _ => return false,
        };
        for far in goals {
            let Some(link) = &far.linked else { continue };
            let goal = match self.ctx.store.get_goal(&link.origin_goal_id).await {
                Ok(goal) => goal,
                Err(ariadne_store::StoreError::NotFound { .. }) => continue,
                Err(_) => return false,
            };
            let action = match goal.status() {
                GoalStatus::Completed => "complete",
                GoalStatus::Cancelled => "cancel",
                _ => continue,
            };
            if far.status.is_terminal() {
                continue;
            }
            let path = format!("/v1/goals/{}", far.id);
            let result: Option<Result<LinkedGoal, ClientError>> = self
                .fenced(
                    self.client
                        .post_json(&format!("{path}/{action}"), &serde_json::json!({})),
                )
                .await;
            if !matches!(result, Some(Ok(_))) {
                return false;
            }
        }
        true
    }

    /// Whether a far task is free to start: not yet sent, `pending` in an
    /// `active` goal or under a parent that waits for its subtasks, and every
    /// task it depends on merged, on any host.
    async fn free(&self, task: &Task) -> ariadne_store::Result<bool> {
        if task.far_task_id.is_some() || task.status() != TaskStatus::Pending {
            return Ok(false);
        }
        let store = &self.ctx.store;
        let starts = match store.parent_of(task).await? {
            Some(parent) => parent.waits_for_subtasks() && parent.step == task.parent_step,
            None => {
                let goal = task.goal_id.as_deref().unwrap_or_default();
                store.get_goal(goal).await?.status() == GoalStatus::Active
            }
        };
        Ok(starts && store.task_dependencies_merged(&task.id).await?)
    }

    async fn refused(&self, task: &Task, reason: &str) {
        if !self.current() {
            return;
        }
        let reason = format!("host {} refused the task: {reason}", self.host);
        warn!(task = %task.id, %reason, "a far task failed");
        match self
            .ctx
            .store
            .transition_task(
                &task.id,
                TaskStatus::Failed,
                Actor::Daemon,
                Some(&reason),
                None,
            )
            .await
        {
            Ok(_) => self.ctx.wake(&task.id),
            Err(error) => warn!(task = %task.id, %error, "cannot fail a far task"),
        }
    }

    /// Create the task on the host, in the linked goal of its goal there. A
    /// subtask goes as a worker draft, and makes no linked goal.
    async fn dispatch(&self, task: &Task) -> Result<(), Unsent> {
        let store = &self.ctx.store;
        let local = store
            .list_repositories()
            .await?
            .into_iter()
            .map(repository_dto)
            .collect();
        // The send is under way from its first request: a frame of a task
        // that the host made before, which comes while an answer is on its
        // way, is held for this send; and a send that recovers what the host
        // made needs to know (daemon-link, "Send under way at a failed
        // resume").
        let sending = (self.host.to_string(), task.id.clone());
        self.ctx
            .sending
            .lock()
            .unwrap()
            .entry(sending.clone())
            .or_insert(None);
        // What the host already made of this task, in whatever goal and
        // status: a send whose answer was lost, even where the linked goal
        // ended since, finds it and makes nothing again.
        let made = self
            .fenced(task_made_of(&self.client, &task.id))
            .await
            .ok_or(Unsent::Left)??;
        if let Some(far) = made {
            return self.remember(task, &far).await;
        }
        if task.is_subtask() {
            return self.send_draft(task).await;
        }
        let goal = store
            .get_goal(task.goal_id.as_deref().unwrap_or_default())
            .await?;
        self.check_named_base(goal.base_branch.is_some())?;
        let paired = self
            .fenced(host_repositories(local, &self.client))
            .await
            .ok_or(Unsent::Left)??;
        let Some(far_repo) = paired.get(&task.repo_id).cloned() else {
            let repo = store.get_repository(&task.repo_id).await?;
            return Err(Unsent::Refused(lacks_repository(self.host, &repo)));
        };
        let dto = task_dto_of(store, task.clone()).await?;
        let agents: Vec<AgentAssignment> = dto
            .agents
            .iter()
            .map(|agent| AgentAssignment {
                step: Some(agent.step.clone()).filter(|step| !step.is_empty()),
                skills: agent.skills.clone(),
                model: agent.model.clone(),
                effort: agent.effort.clone(),
                brief: agent.brief.clone(),
            })
            .collect();
        // A linked goal is shared by the origin goal's tasks. Send the
        // checkout of this task so the host can create the goal if needed.
        let model = agents
            .first()
            .map(|agent| agent.model.clone())
            .unwrap_or_else(|| goal.model.clone());
        let goal_request = CreateGoalRequest {
            base_branch: goal.base_branch.clone(),
            linked: LinkedGoalDto {
                origin_goal_id: goal.id.clone(),
            },
            workflow: Some(goal.workflow.clone()),
            title: Some(goal.title.clone()),
            description: goal.description.clone(),
            issue_url: goal.issue_url.clone(),
            repository_id: far_repo.clone(),
            model,
            effort: None,
        };
        let linked: GoalDto = self
            .fenced(self.client.post_json("/v1/goals", &goal_request))
            .await
            .ok_or(Unsent::Left)??;
        self.ctx
            .sending
            .lock()
            .unwrap()
            .insert(sending, Some(linked.id.clone()));
        let task_request = CreateTaskRequest {
            title: task.title.clone(),
            description: task.description.clone(),
            repo_id: Some(far_repo),
            agents,
            depends_on: Vec::new(),
            host: None,
            origin_task_id: Some(task.id.clone()),
        };
        let far: TaskDto = self
            .fenced(
                self.client
                    .post_json(&format!("/v1/goals/{}/tasks", linked.id), &task_request),
            )
            .await
            .ok_or(Unsent::Left)??;
        // The goal of the task the host answers: a repeated create answers
        // the task it already holds, in the goal it is in.
        self.remember(task, &far).await
    }

    /// Send legacy far task `task`, which the host never got, as a worker draft
    /// (goal-and-task-lifecycle, "Unsent linked task at the upgrade"). The send
    /// runs to its end also where the host leaves `ready` meanwhile: it records
    /// the draft first, and gives up one that it cannot finish.
    async fn send_draft(&self, task: &Task) -> Result<(), Unsent> {
        let (state, legacy) = (self.ctx.state.clone(), task.clone());
        let send =
            tokio::spawn(async move { crate::http::moves::send_legacy(&state, &legacy).await });
        let sent = self
            .fenced(send)
            .await
            .ok_or(Unsent::Left)?
            .map_err(|error| Unsent::Unanswered(error.to_string()))?;
        if let Err(error) = sent {
            let message = error.body.error.message;
            return Err(match error.status.is_client_error() {
                true => Unsent::Refused(message),
                false => Unsent::Unanswered(message),
            });
        }
        self.send_ended(&task.id, true).await;
        Ok(())
    }

    async fn remember(&self, task: &Task, far: &TaskDto) -> Result<(), Unsent> {
        if !self.current() {
            return Err(Unsent::Left);
        }
        // A host without part A: the send of `hosts` ends here.
        if self.worker_id.is_none() {
            self.ctx
                .store
                .set_far_task(
                    &task.id,
                    far.goal_id.as_deref().unwrap_or_default(),
                    &far.id,
                )
                .await?;
            self.ctx
                .sending
                .lock()
                .unwrap()
                .remove(&(self.host.to_string(), task.id.clone()));
            self.mirror(&task.id, far).await;
            return Ok(());
        }
        self.record_answer(&task.id, far).await?;
        // A cancel made here while the send was under way goes to the task
        // the host made. A cancel that lands after this check is due on its
        // own event: the host's status is recorded with the snapshot.
        if self.ctx.store.get_task(&task.id).await?.status() == TaskStatus::Cancelled
            && !far.status.is_terminal()
        {
            self.cancel_far(&task.id, &far.id).await?;
        }
        Ok(())
    }

    /// Record what the host made of the send of legacy far task `task_id`.
    /// The answer and the mapping commit together: each frame that finds
    /// the mapping comes after the answer, and the version check lets it
    /// win at the same time too. A frame that came before the mapping is held:
    /// where it says more than the answer, the send ends with a replay, and
    /// the task stays stale until then (daemon-link, "Held snapshots after a
    /// failed resume").
    async fn record_answer(&self, task_id: &str, far: &TaskDto) -> Result<(), Unsent> {
        if !self.current() {
            return Err(Unsent::Left);
        }
        // The answer and the mapping in one transaction: a send cut off at
        // any await leaves both, or neither, and a frame that finds the
        // mapping finds the answer written.
        let state = FarTaskState {
            status: far.status,
            step: far.step.clone(),
            branch: far.branch.clone(),
            pr_url: far.pr_url.clone(),
            merge_commit: far.merge_commit.clone(),
            reason: far.reason.clone(),
        };
        if self
            .ctx
            .store
            .record_far_task(
                task_id,
                far.goal_id.as_deref().unwrap_or_default(),
                &far.id,
                &state,
                &far.updated_at,
            )
            .await?
        {
            self.ctx.wake(task_id);
        }
        let covered = self.cover(far);
        self.send_ended(task_id, covered).await;
        Ok(())
    }

    /// Whether the answer `far` of a send is as new as each held frame of
    /// its task: those frames go. Else the hold waits for a replay.
    fn cover(&self, far: &TaskDto) -> bool {
        let mut holds = self.ctx.holds.lock().unwrap();
        let Some(hold) = holds.get_mut(self.host) else {
            return true;
        };
        match hold.frames.get(&far.id) {
            Some(held) if !held.covered_by(far) => {
                hold.replay = true;
                false
            }
            _ => {
                hold.frames.remove(&far.id);
                true
            }
        }
    }

    /// The send of legacy far task `task_id` is over: the host answered,
    /// refused it, or made nothing of it. Once no send of a hold is under
    /// way, the frames it still holds are of no task of this daemon, or
    /// newer than an answer: then the link stream opens again for the
    /// replay. Where `fresh`, nothing held is newer than what is written
    /// of the task, and it is stale no more on account of the send.
    async fn send_ended(&self, task_id: &str, fresh: bool) {
        // Under the lock of the sends: a frame that holds for the sends
        // under way sees this send either under way or over, not between.
        {
            let _sending = {
                let mut sending = self.ctx.sending.lock().unwrap();
                sending.remove(&(self.host.to_string(), task_id.to_string()));
                sending
            };
            let mut holds = self.ctx.holds.lock().unwrap();
            if let Some(hold) = holds.get_mut(self.host) {
                hold.tasks.remove(task_id);
                if hold.tasks.is_empty() {
                    if hold.replay && hold.position.is_some() {
                        self.ctx
                            .reopen
                            .lock()
                            .unwrap()
                            .insert(self.host.to_string());
                    } else {
                        holds.remove(self.host);
                    }
                }
            }
        }
        if fresh
            && self.current()
            && let Err(error) = self
                .ctx
                .store
                .set_far_task_unreachable(task_id, false)
                .await
        {
            warn!(host = self.host, task = task_id, %error, "cannot clear host_unreachable");
        }
    }

    /// Send the cancel of legacy far task `task_id`, which the host knows
    /// as `far_id`, that was made here during its send. A `409` reads that
    /// one task (daemon-link, "Conflict reads one object"): the host ended it
    /// first.
    async fn cancel_far(&self, task_id: &str, far_id: &str) -> Result<(), Unsent> {
        let path = format!("/v1/tasks/{far_id}");
        let answer = match self
            .fenced(self.client.post_empty::<TaskDto>(&format!("{path}/cancel")))
            .await
            .ok_or(Unsent::Left)?
        {
            Ok(answer) => answer,
            Err(ClientError::Api { status, .. }) if status == StatusCode::CONFLICT => self
                .fenced(self.client.get_json(&path))
                .await
                .ok_or(Unsent::Left)??,
            Err(ClientError::Api { status, .. }) if status == StatusCode::NOT_FOUND => {
                // The host has no such task: nothing runs to cancel.
                self.ctx.store.far_task_gone(task_id).await?;
                return Ok(());
            }
            Err(error) => return Err(Unsent::Unanswered(error.to_string())),
        };
        // The host's status, recorded: the cancel is due no more.
        self.write(task_id, &answer, true).await?;
        Ok(())
    }
}

/// The refusal for a repository that the host has no checkout of. It names
/// the repository, the host, and the setup step that adds it (hosts, "Far task
/// on a host with no checkout").
pub(crate) fn lacks_repository(host: &str, repo: &Repository) -> String {
    let name = repository_name(repo);
    format!(
        "host {host} lacks repository {name} ({id}); add it with the `repository:{id}` step of \
         the host's setup: `ariadne host setup {host}` with `{id}` in `repositories`",
        id = repo.id,
    )
}

/// A repository as a user knows it: its forge name, else its folder.
fn repository_name(repo: &Repository) -> String {
    match &repo.forge {
        Some(forge) => format!("{}/{}", forge.owner, forge.name),
        None => std::path::Path::new(&repo.path)
            .file_name()
            .map_or_else(|| repo.path.clone(), |name| name.to_string_lossy().into()),
    }
}

impl Follower<'_> {
    /// Reconcile source references, including reservations whose create response was lost.
    async fn source_references(&self) -> Result<(), Unsent> {
        let store = &self.ctx.store;
        let waits = match self.settle_moves(None).await {
            Ok(waits) => waits,
            Err(Unsent::Left) => return Err(Unsent::Left),
            Err(Unsent::Refused(reason) | Unsent::Unanswered(reason)) => {
                warn!(host = self.host, %reason, "cannot settle the moves that wait for the host");
                true
            }
        };
        let kept = match self.revoked_copies().await {
            Ok(kept) => kept,
            Err(Unsent::Left) => return Err(Unsent::Left),
            // Tried again at the next pass; the references go on meanwhile.
            Err(Unsent::Refused(reason) | Unsent::Unanswered(reason)) => {
                warn!(host = self.host, %reason, "cannot cancel the copies of moved tasks");
                true
            }
        };
        // A move that still waits, or a copy still to revoke, is tried again
        // at the next pass.
        let waits = || {
            if waits || kept {
                Err(Unsent::Unanswered(
                    "a move or a revoke waits for the host".into(),
                ))
            } else {
                Ok(())
            }
        };
        let references = store.source_task_references(self.host).await?;
        if references.is_empty() {
            return waits();
        }
        let protocol: ariadne_api::tasks::RemoteTaskProtocol = self
            .fenced(self.client.get_json("/v1/remote-tasks/protocol"))
            .await
            .ok_or(Unsent::Left)??;
        let mut unpushed = false;
        for reference in references {
            // A task that moved to another host meanwhile is that host's,
            // and a move under way decides first.
            let Some(reference) = store
                .source_task_reference(&reference.id)
                .await?
                .filter(|current| current.host == self.host && current.moving.is_none())
            else {
                continue;
            };
            if reference.worker_id != protocol.daemon_id
                || protocol.protocol != "remote-tasks-v1"
                || !protocol
                    .capabilities
                    .iter()
                    .any(|c| c == ariadne_api::tasks::SOURCE_DEPENDENCY_CONTROLS)
            {
                store.source_tasks_unreachable(self.host, true).await?;
                return Err(Unsent::Refused(
                    "worker identity changed; restore the original worker or upgrade Ariadne"
                        .into(),
                ));
            }
            let mut far: TaskDto = if let Some(request) = &reference.request {
                if reference.base_branch.is_some()
                    && !protocol
                        .capabilities
                        .iter()
                        .any(|c| c == ariadne_api::tasks::NAMED_BASE)
                {
                    // A replay still needs the capability that the first send checked.
                    continue;
                }
                let request: serde_json::Value =
                    serde_json::from_str(request).map_err(|e| Unsent::Refused(e.to_string()))?;
                self.fenced(
                    self.client
                        .put_json(&format!("/v1/remote-tasks/{}", reference.id), &request),
                )
                .await
                .ok_or(Unsent::Left)??
            } else {
                self.fenced(self.client.get_json(&format!("/v1/tasks/{}", reference.id)))
                    .await
                    .ok_or(Unsent::Left)??
            };
            self.cache_reference(&reference, &far).await?;
            let Some(current_reference) = store.source_task_reference(&reference.id).await? else {
                continue;
            };
            let goal = store.get_goal(&reference.goal_id).await;
            let cancel = (!reference.goal_id.is_empty() && goal.is_err())
                || current_reference.cancel_requested != 0
                || goal
                    .as_ref()
                    .is_ok_and(|g| g.status() == GoalStatus::Cancelled);
            if cancel && !far.status.is_terminal() {
                // Completion can win this race. Read the authoritative outcome after a conflict.
                match self
                    .fenced(
                        self.client
                            .post_empty::<TaskDto>(&format!("/v1/tasks/{}/cancel", reference.id)),
                    )
                    .await
                    .ok_or(Unsent::Left)?
                {
                    Ok(task) => far = task,
                    Err(ClientError::Api { status, .. }) if status == StatusCode::CONFLICT => {
                        far = self
                            .fenced(self.client.get_json(&format!("/v1/tasks/{}", reference.id)))
                            .await
                            .ok_or(Unsent::Left)??;
                    }
                    Err(error) => return Err(error.into()),
                }
            } else if !cancel
                && let (Some(reason), Some(operation), Some(revision)) = (
                    &current_reference.dependency_failure,
                    &current_reference.failure_operation_id,
                    current_reference.failure_revision,
                )
            {
                let request = ariadne_api::tasks::FailRemoteDependencyRequest {
                    revision,
                    operation_id: operation.clone(),
                    reason: reason.clone(),
                };
                match self
                    .fenced(self.client.post_json(
                        &format!("/v1/remote-tasks/{}/dependency-failure", reference.id),
                        &request,
                    ))
                    .await
                    .ok_or(Unsent::Left)?
                {
                    Ok(task) => far = task,
                    Err(ClientError::Api { status, .. }) if status == StatusCode::CONFLICT => {
                        store
                            .clear_source_dependency_request(&reference.id, operation)
                            .await?;
                        continue;
                    }
                    Err(error) => return Err(error.into()),
                }
            } else if !cancel
                && current_reference.retry_requested != 0
                && far.status == TaskStatus::Failed
                && store.task_dependencies_merged(&reference.id).await?
            {
                far = if !far.execution_context.as_ref().is_some_and(|c| c.authorized)
                    && let Some(operation) = &current_reference.failure_operation_id
                {
                    let request = ariadne_api::tasks::RetryRemoteDependencyRequest {
                        revision: far.execution_context.as_ref().unwrap().revision,
                        operation_id: operation.clone(),
                    };
                    self.fenced(self.client.post_json(
                        &format!("/v1/remote-tasks/{}/retry-dependency", reference.id),
                        &request,
                    ))
                    .await
                    .ok_or(Unsent::Left)??
                } else {
                    self.fenced(
                        self.client
                            .post_empty(&format!("/v1/tasks/{}/retry", reference.id)),
                    )
                    .await
                    .ok_or(Unsent::Left)??
                };
            } else if !cancel
                && (reference.goal_id.is_empty()
                    || goal
                        .as_ref()
                        .is_ok_and(|g| g.status() == GoalStatus::Active))
                && current_reference.dependency_failure.is_none()
                && !far.execution_context.as_ref().is_some_and(|c| c.authorized)
                // The worker starts a subtask that it made.
                && !crate::http::source_tasks::made_by_worker(&far, &reference)
                && far.status == TaskStatus::Pending
                && store.task_dependencies_merged(&reference.id).await?
                && match self.parent_lets_start(&current_reference).await {
                    Ok(lets_start) => lets_start,
                    // The push goes again at the next pass.
                    Err(Unsent::Unanswered(_)) => {
                        unpushed = true;
                        false
                    }
                    Err(error) => return Err(error),
                }
            {
                let revision = far
                    .execution_context
                    .as_ref()
                    .ok_or_else(|| {
                        Unsent::Refused("worker omitted execution context; upgrade Ariadne".into())
                    })?
                    .revision;
                if !store
                    .source_authorization(&reference.id, self.host, &reference.worker_id, revision)
                    .await?
                {
                    continue;
                }
                far = self
                    .fenced(self.client.post_json(
                        &format!("/v1/remote-tasks/{}/authorize", reference.id),
                        &ariadne_api::tasks::AuthorizeRemoteTaskRequest {
                            revision,
                            move_id:
                                (!reference.move_id.is_empty()).then(|| reference.move_id.clone()),
                        },
                    ))
                    .await
                    .ok_or(Unsent::Left)??;
            }
            self.cache_reference(&reference, &far).await?;
            if !reference.goal_id.is_empty() && goal.is_err() && far.status.is_terminal() {
                store.remove_source_task_reference(&reference.id).await?;
            }
        }
        if unpushed {
            return Err(Unsent::Unanswered(
                "the branch of a parent is not on the remote".into(),
            ));
        }
        waits()
    }

    /// Cancel each copy of a moved task that the worker of this host still
    /// holds (hosts). A copy that has ended there, or that the worker never
    /// made, is forgotten too. A host that now names another worker keeps
    /// the copies of the old one.
    /// Finish or end each move that waits for this host (hosts): ask the old
    /// worker again to revoke its copy, by the move, and settle the move by
    /// the answer. `only` narrows it to one task. Answers whether a move still
    /// waits.
    pub(crate) async fn settle_moves(&self, only: Option<&str>) -> Result<bool, Unsent> {
        use crate::http::moves::{Settled, revoke_for_move, settle};
        let store = &self.ctx.store;
        let moves: Vec<_> = store
            .waiting_source_moves(self.host)
            .await?
            .into_iter()
            .filter(|reference| only.is_none_or(|id| reference.id == id))
            .collect();
        if moves.is_empty() {
            return Ok(false);
        }
        let protocol: ariadne_api::tasks::RemoteTaskProtocol = self
            .fenced(self.client.get_json("/v1/remote-tasks/protocol"))
            .await
            .ok_or(Unsent::Left)??;
        let mut waits = false;
        for reference in moves {
            // Another worker at this host cannot answer for the copy.
            if reference.worker_id != protocol.daemon_id {
                waits = true;
                continue;
            }
            let revoke = self
                .fenced(revoke_for_move(&self.client, &protocol, &reference))
                .await
                .ok_or(Unsent::Left)?;
            match settle(store, &reference, revoke).await {
                Ok(Settled::Moved { task, .. }) => {
                    info!(host = self.host, task = %task.id, "finished a move that waited for the host");
                    self.ctx.wake(&task.id);
                }
                Ok(Settled::Ended(reason)) => {
                    info!(host = self.host, task = %reference.id, %reason, "ended a move that waited for the host");
                    self.ctx.wake(&reference.id);
                }
                Ok(Settled::Pending) => waits = true,
                Err(error) => {
                    warn!(host = self.host, task = %reference.id, error = %error.body.error.message, "cannot settle a move");
                    waits = true;
                }
            }
        }
        Ok(waits)
    }

    /// Revoke each copy that the source does not own and that the worker of
    /// this host still holds (hosts). Answers whether a record stays, for the
    /// next pass to try again.
    pub(crate) async fn revoked_copies(&self) -> Result<bool, Unsent> {
        let store = &self.ctx.store;
        let copies = store.revoked_task_copies(self.host).await?;
        if copies.is_empty() {
            return Ok(false);
        }
        let protocol: ariadne_api::tasks::RemoteTaskProtocol = self
            .fenced(self.client.get_json("/v1/remote-tasks/protocol"))
            .await
            .ok_or(Unsent::Left)??;
        let moves = takes_moves(&protocol);
        let mut kept = false;
        for copy in copies {
            if copy.worker_id != protocol.daemon_id {
                kept = true;
                continue;
            }
            // The source owns the copy no more: it is cancelled even where
            // it started.
            match self
                .fenced(revoke_copy(&self.client, moves, &copy, true))
                .await
                .ok_or(Unsent::Left)??
            {
                CopyRevoke::Done(outcome) => {
                    store.remove_revoked_task_copy(&copy).await?;
                    info!(host = self.host, task = %copy.task_id, ?outcome, "revoked the copy of a moved task");
                }
                CopyRevoke::Keep => kept = true,
            }
        }
        Ok(kept)
    }

    async fn cache_reference(
        &self,
        reference: &ariadne_store::SourceTaskReference,
        far: &TaskDto,
    ) -> Result<(), Unsent> {
        self.cache_reference_as(reference, far, true).await
    }

    /// [`Self::cache_reference`], fresh or not (daemon-link, "Unreachable flag
    /// after a resume").
    async fn cache_reference_as(
        &self,
        reference: &ariadne_store::SourceTaskReference,
        far: &TaskDto,
        fresh: bool,
    ) -> Result<(), Unsent> {
        if !self.current() {
            return Err(Unsent::Left);
        }
        // A task that moved off this worker meanwhile takes nothing from it.
        if !self
            .ctx
            .store
            .source_task_reference(&reference.id)
            .await?
            .is_some_and(|current| {
                current.host == self.host && current.worker_id == reference.worker_id
            })
        {
            return Ok(());
        }
        self.ctx
            .store
            .cache_source_task(
                &reference.id,
                &reference.worker_id,
                &serde_json::to_value(far).map_err(|e| Unsent::Refused(e.to_string()))?,
                fresh,
            )
            .await
            .map_err(|error| match error {
                ariadne_store::StoreError::Conflict(reason) => Unsent::Refused(reason),
                error => Unsent::from(error),
            })?;
        self.ctx.wake(&reference.id);
        // A goal-less task (hosts, "No goal wake") has no goal to reconcile:
        // waking one for the empty id fails on every refresh of its cache.
        if let Some(sched) = &self.ctx.sched
            && !reference.goal_id.is_empty()
        {
            let _ = sched.send(SchedEvent::GoalChanged(reference.goal_id.clone()));
        }
        Ok(())
    }
}

/// The task that the host runs for the far task `origin`, whole, if it made
/// one. The list only names it: its rows are short, so the task is read alone.
async fn task_made_of(client: &Client, origin: &str) -> Result<Option<TaskDto>, ClientError> {
    /// A host of an older version answers the list with no page around it.
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Listed {
        Page { tasks: Vec<Made> },
        All(Vec<Made>),
    }
    #[derive(serde::Deserialize)]
    struct Made {
        id: String,
    }
    let listed = client
        .get_json(&format!("/v1/tasks?origin_task_id={origin}"))
        .await?;
    let (Listed::Page { tasks } | Listed::All(tasks)) = listed;
    let Some(made) = tasks.into_iter().next() else {
        return Ok(None);
    };
    match client.get_json(&format!("/v1/tasks/{}", made.id)).await {
        Ok(task) => Ok(Some(task)),
        // It went between the two reads.
        Err(ClientError::Api { status, .. }) if status == StatusCode::NOT_FOUND => Ok(None),
        Err(error) => Err(error),
    }
}

/// Whether the worker that `protocol` describes takes moved tasks and
/// revokes their copies (hosts).
pub(crate) fn takes_moves(protocol: &ariadne_api::tasks::RemoteTaskProtocol) -> bool {
    protocol
        .capabilities
        .iter()
        .any(|c| c == ariadne_api::tasks::TASK_MOVES)
}

/// What a revoke of a recorded copy came to.
pub(crate) enum CopyRevoke {
    /// The worker of the copy answered: the record can go.
    Done(ariadne_api::tasks::RevokeOutcome),
    /// The record stays: another worker answered at the endpoint, or an
    /// older worker holds no copy now but could still get the create of it.
    Keep,
}

/// Revoke `copy` on its worker through `client` (hosts). The revoke names the
/// worker, and a worker that `moves` revokes only the copy that the copy's
/// move made, and records the revoke. An older worker gets no request: its
/// record stays until it lists `task-moves-v1`.
pub(crate) async fn revoke_copy(
    client: &Client,
    moves: bool,
    copy: &ariadne_store::RevokedTaskCopy,
    force: bool,
) -> Result<CopyRevoke, ClientError> {
    use ariadne_api::tasks::{RevokeOutcome, RevokeRemoteTaskRequest, RevokeRemoteTaskResponse};
    if moves {
        let answer: Result<RevokeRemoteTaskResponse, _> = client
            .post_json(
                &format!("/v1/remote-tasks/{}/revoke", copy.task_id),
                &RevokeRemoteTaskRequest {
                    move_id: copy.move_id.clone(),
                    by: String::new(),
                    updated_at: None,
                    force,
                    worker_id: Some(copy.worker_id.clone()),
                },
            )
            .await;
        return match answer {
            Ok(answer) if answer.worker_id == copy.worker_id => {
                Ok(CopyRevoke::Done(answer.outcome))
            }
            Ok(_) => Ok(CopyRevoke::Keep),
            Err(ClientError::Api { status, .. }) if status == StatusCode::CONFLICT => {
                Ok(CopyRevoke::Keep)
            }
            Err(error) => Err(error),
        };
    }
    // An older worker never got a moved copy.
    if !copy.move_id.is_empty() {
        return Ok(CopyRevoke::Done(RevokeOutcome::Missing));
    }
    // An older worker cannot check which worker a cancel is for, nor record
    // the revoke of a copy it does not hold. Its copy has no authorization,
    // so it cannot start: the record stays until the worker lists
    // `task-moves-v1`, and the named revoke then cancels it.
    Ok(CopyRevoke::Keep)
}

fn local_store(error: ariadne_store::StoreError) -> ClientError {
    ClientError::Unreachable {
        endpoint: "the local store".into(),
        source: Box::new(error),
    }
}

#[cfg(test)]
mod tests {
    use axum::routing::get;
    use axum::{Json, Router};
    use serde_json::{Value, json};

    use super::*;

    /// The task that a host whose list answer is `list` made of `origin`.
    async fn made(list: Value) -> Option<TaskDto> {
        let far = json!({
            "id": "far", "goal_id": "goal", "repo_id": "repo", "title": "t",
            "description": "whole", "status": "pending", "branch": "b",
            "worktree_path": null, "step": null, "stalled": false, "agents": [],
            "depends_on": [], "merge_commit": null, "pr_url": null, "reason": null,
            "usage": {"total": {"input_tokens": 0, "cached_input_tokens": 0,
                                "output_tokens": 0}, "agents": []},
            "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z",
        });
        let app = Router::new()
            .route("/v1/tasks", get(async move || Json(list)))
            .route("/v1/tasks/far", get(async move || Json(far)));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = Client::tcp(format!("http://{}", listener.local_addr().unwrap()));
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let made = task_made_of(&client, "origin").await.unwrap();
        server.abort();
        made
    }

    #[tokio::test]
    async fn the_task_a_host_made_is_read_whole_from_a_page_and_from_a_bare_list() {
        let row = json!({"id": "far"});
        for list in [
            json!({"tasks": [row], "next_cursor": null, "total": 1}),
            json!([row]),
        ] {
            assert_eq!(made(list).await.unwrap().description, "whole");
        }
        for list in [
            json!({"tasks": [], "next_cursor": null, "total": 0}),
            json!([]),
        ] {
            assert!(made(list).await.is_none());
        }
    }

    #[tokio::test]
    async fn a_task_that_went_after_the_list_named_it_was_not_made() {
        let gone = json!({"tasks": [{"id": "gone"}], "next_cursor": null, "total": 1});
        assert!(made(gone).await.is_none());
    }
}
