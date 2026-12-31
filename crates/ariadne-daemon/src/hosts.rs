//! The hosts a client can address (hosts), and the SSH forward of each
//! `ssh://` host: one `ssh -N -L` child per host, kept up with a capped
//! backoff, and its state on `GET /v1/hosts`. The health of each host is
//! checked again and again, so its status stays true. Each host is also kept
//! in sync with this daemon's catalogs and settings ([`sync`]).
//!
//! The forward is the user's own `ssh`, so their keys, agent and
//! `~/.ssh/config` apply. It carries requests, event streams and answers both
//! ways: a client on this machine talks to the far daemon through the local
//! port as if it were here.

use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ariadne_api::HealthResponse;
use ariadne_api::hosts::{
    HostDto, HostKind, HostPressureDto, HostStatsDto, HostStatus, HostSyncDto, SyncProblemKind,
    SyncState,
};
use ariadne_client::Client;
use ariadne_client::endpoint::HostConfig;
use ariadne_store::Store;
use rustix::process::{Pid, Signal, kill_process_group, test_kill_process_group};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::net::TcpListener;
use tokio::process::{Child, Command};
use tokio::sync::{broadcast, mpsc, oneshot, watch};
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep, sleep_until, timeout};
use tracing::{info, warn};
use url::Url;

use crate::bus::EventBus;
use crate::config::Config;
use crate::timeouts::Timeouts;

mod clone;
pub(crate) use clone::{CloneRefusal, clone_into_workspace};
mod setup;
pub(crate) use setup::{DiscardError, SkipError};
mod fleet;
mod scan;
mod sync;

/// The last number given to a `ready` of a host (`Inner::entered`).
static NEXT_READY: AtomicU64 = AtomicU64::new(0);

/// The longest wait between two starts of one forward.
const BACKOFF_CAP: Duration = Duration::from_secs(60);

/// The wait before a forward is started again: `base` at first, doubled
/// after each wait that ran out, up to [`BACKOFF_CAP`], and back to `base`
/// where a forward came up or a reconnect cut the wait (hosts, "Backoff after a
/// reconnect").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Backoff {
    base: Duration,
    wait: Duration,
}

impl Backoff {
    fn new(base: Duration) -> Self {
        Self { base, wait: base }
    }

    fn grow(&mut self) {
        self.wait = (self.wait * 2).min(BACKOFF_CAP);
    }

    fn reset(&mut self) {
        self.wait = self.base;
    }

    /// Wait the backoff out, then grow it: `None`. A reconnect asked on
    /// `requests` cuts the wait and resets it: its reply.
    async fn rest(
        &mut self,
        requests: &mut mpsc::UnboundedReceiver<Reconnect>,
    ) -> Option<Reconnect> {
        tokio::select! {
            () = sleep(self.wait) => {
                self.grow();
                None
            }
            Some(reply) = requests.recv() => {
                self.reset();
                Some(reply)
            }
        }
    }
}

/// A reconnect asked of one host: answered once the host has acted on it.
type Reconnect = oneshot::Sender<()>;

/// Why [`Hosts::reconnect`] refused a name.
#[derive(Debug, PartialEq, Eq)]
pub enum ReconnectError {
    /// `local` is this daemon: there is nothing to reconnect.
    Local,
    /// No configured host has the name.
    Unknown,
}

/// Why [`Hosts::sync_now`] refused a name.
#[derive(Debug, PartialEq, Eq)]
pub enum SyncRequestError {
    /// `local` is this daemon: there is nothing to push to.
    Local,
    /// No configured host has the name.
    Unknown,
    /// The host is not `ready`, with its status.
    NotReady(HostStatus),
}

/// The daemon's configured hosts. Cheap to clone: every clone is the same.
#[derive(Clone)]
pub struct Hosts(Arc<Inner>);

struct Inner {
    cfg: Arc<Config>,
    colors: Mutex<std::collections::HashMap<String, ariadne_api::hosts::HostColor>>,
    local_icon: Mutex<Option<String>>,
    setup: Mutex<std::collections::BTreeMap<String, setup::Record>>,
    extra: Mutex<Vec<Hosts>>,
    store: Store,
    mutations: tokio::sync::Mutex<()>,
    events: EventBus,
    timeouts: Timeouts,
    /// The configured hosts, in database insertion order, as `GET /v1/hosts` lists them.
    hosts: Mutex<Vec<HostDto>>,
    /// The endpoint of each configured host while it is `ready`, else
    /// `None`: what its sync waits on.
    ready: Vec<watch::Sender<Option<String>>>,
    /// The link stream that a far worker holds open on each configured
    /// host, and when its last frame came (daemon-link, "Frame as an answer").
    links: Vec<watch::Sender<Option<Beat>>>,
    /// For each configured host, which `ready` it is in: a number that no
    /// other `ready` of any host has, set where the host enters `ready` and
    /// kept while it stays. The fleet pusher tells a new `ready` at the same
    /// endpoint by it, whatever events it lost (daemon-link).
    entered: Vec<AtomicU64>,
    /// The reconnects asked of each configured host.
    reconnects: Vec<mpsc::UnboundedSender<Reconnect>>,
    /// The other end of each of `reconnects`, until [`Hosts::start`] gives
    /// it to the task of its host.
    asked: Mutex<Vec<Option<mpsc::UnboundedReceiver<Reconnect>>>>,
    /// The syncs asked of each configured host, answered once the push of
    /// everything starts again.
    sync_requests: Vec<mpsc::UnboundedSender<Reconnect>>,
    /// The other end of each of `sync_requests`, until [`Hosts::start`]
    /// gives it to the sync of its host.
    sync_asked: Mutex<Vec<Option<mpsc::UnboundedReceiver<Reconnect>>>>,
    started: AtomicBool,
    tasks: Mutex<Vec<JoinHandle<()>>>,
    /// What every host of this daemon shares.
    shared: Shared,
    /// Whether this one runs the scan: the daemon's own, not a child's.
    scans: bool,
}

/// What the children of one [`Hosts`] share.
#[derive(Clone)]
struct Shared {
    /// The one client of each host, with the endpoint it was made for
    /// (daemon-link, "Connection pool of a host").
    clients: Arc<Mutex<std::collections::HashMap<String, (String, Client)>>>,
    /// The changes of the files that the one scan of this daemon finds, and
    /// of the agent flags (daemon-link, "Queue of a changed skill"). Each host
    /// sync follows it.
    changes: broadcast::Sender<scan::Change>,
    /// How many passes the scan has made.
    scans: Arc<std::sync::atomic::AtomicU64>,
}

impl Shared {
    fn new() -> Self {
        Self {
            clients: Default::default(),
            changes: broadcast::channel(64).0,
            scans: Default::default(),
        }
    }
}

impl Hosts {
    /// The configured hosts, with no forward and no sync started yet.
    pub async fn new(cfg: Arc<Config>, store: Store, events: EventBus, timeouts: Timeouts) -> Self {
        let mut cfg = (*cfg).clone();
        let records = setup::load(&cfg.root);
        let stored = store.list_hosts().await.expect("read stored hosts");
        cfg.hosts = stored
            .iter()
            .filter_map(|row| {
                row.endpoint.as_ref().map(|endpoint| {
                    (
                        row.name.clone(),
                        HostConfig {
                            endpoint: endpoint.clone(),
                            remote: row.remote.clone(),
                        },
                    )
                })
            })
            .collect();
        let root_cfg = Arc::new(cfg.clone());
        let mut root = cfg;
        root.hosts.clear();
        let shared = Shared::new();
        let result = Self::configured(
            Arc::new(root),
            store.clone(),
            events.clone(),
            timeouts,
            records,
            shared.clone(),
            true,
        );
        for entry in &root_cfg.hosts {
            let mut child = (*root_cfg).clone();
            child.hosts = vec![entry.clone()];
            result.0.extra.lock().unwrap().push(Self::configured(
                Arc::new(child),
                store.clone(),
                events.clone(),
                timeouts,
                Default::default(),
                shared.clone(),
                false,
            ));
        }
        let icons: std::collections::HashMap<_, _> = stored
            .iter()
            .filter_map(|row| {
                row.icon
                    .as_ref()
                    .map(|icon| (row.name.clone(), icon.clone()))
            })
            .collect();
        *result.0.local_icon.lock().unwrap() = icons.get("local").cloned();
        *result.0.colors.lock().unwrap() = stored
            .into_iter()
            .filter_map(|r| {
                r.color.map(|c| {
                    (
                        r.name,
                        serde_json::from_value(serde_json::Value::String(c))
                            .expect("stored host colour"),
                    )
                })
            })
            .collect();
        for child in result.0.extra.lock().unwrap().iter() {
            for host in child.0.hosts.lock().unwrap().iter_mut() {
                host.color = result.0.colors.lock().unwrap().get(&host.name).copied();
                host.icon = icons.get(&host.name).cloned();
            }
        }
        result
    }

    fn configured(
        cfg: Arc<Config>,
        store: Store,
        events: EventBus,
        timeouts: Timeouts,
        records: std::collections::BTreeMap<String, setup::Record>,
        shared: Shared,
        scans: bool,
    ) -> Self {
        let hosts: Vec<HostDto> = cfg
            .hosts
            .iter()
            .map(|(name, host)| initial(name, host))
            .collect();
        let ready = hosts
            .iter()
            .map(|host| watch::Sender::new(ready_endpoint(host)))
            .collect();
        let (reconnects, asked) = hosts
            .iter()
            .map(|_| {
                let (send, receive) = mpsc::unbounded_channel();
                (send, Some(receive))
            })
            .unzip();
        let (sync_requests, sync_asked) = hosts
            .iter()
            .map(|_| {
                let (send, receive) = mpsc::unbounded_channel();
                (send, Some(receive))
            })
            .unzip();
        let links = hosts.iter().map(|_| watch::Sender::new(None)).collect();
        let entered = hosts.iter().map(|_| AtomicU64::new(0)).collect();
        Self(Arc::new(Inner {
            links,
            cfg,
            colors: Mutex::new(Default::default()),
            local_icon: Mutex::new(None),
            setup: Mutex::new(records),
            extra: Mutex::new(Vec::new()),
            store,
            mutations: tokio::sync::Mutex::new(()),
            events,
            timeouts,
            hosts: Mutex::new(hosts),
            entered,
            ready,
            reconnects,
            asked: Mutex::new(asked),
            sync_requests,
            sync_asked: Mutex::new(sync_asked),
            started: AtomicBool::new(false),
            tasks: Mutex::new(Vec::new()),
            shared,
            scans,
        }))
    }

    /// Start and supervise the forward of every `ssh://` host, the health
    /// checks of every configured host, and the sync of every configured
    /// host, until [`Hosts::shutdown`]. A second call does nothing.
    pub fn start(&self) {
        if self.0.started.swap(true, Ordering::SeqCst) {
            return;
        }
        for host in self.0.extra.lock().unwrap().iter() {
            host.start();
        }
        let mut tasks = self.0.tasks.lock().unwrap();
        if self.0.scans {
            tasks.push(tokio::spawn(scan::run(
                self.0.cfg.clone(),
                self.0.store.clone(),
                self.0.shared.changes.clone(),
                self.0.shared.scans.clone(),
                self.0.timeouts.host_check,
            )));
        }
        for index in 0..self.0.cfg.hosts.len() {
            // Subscribed here, not in the task: a change made after `start`
            // returns is on the receiver, however late the task runs.
            let events = self.0.events.subscribe();
            let changes = self.0.shared.changes.subscribe();
            let requests = self.0.sync_asked.lock().unwrap()[index]
                .take()
                .expect("the sync requests of an unstarted host");
            let inner = self.0.clone();
            tasks.push(tokio::spawn(sync::run(
                inner, index, events, changes, requests,
            )));
        }
        // The root of the hosts has none of its own: its children hold them.
        if self.0.cfg.hosts.is_empty() {
            let events = self.0.events.subscribe();
            tasks.push(tokio::spawn(fleet::run(self.clone(), events)));
        }
        let mut asked = self.0.asked.lock().unwrap();
        for (index, (_, host)) in self.0.cfg.hosts.iter().enumerate() {
            let inner = self.0.clone();
            let asked = asked[index]
                .take()
                .expect("the reconnects of an unstarted host");
            tasks.push(if host.endpoint.starts_with("ssh://") {
                tokio::spawn(async move { inner.supervise(index, asked).await })
            } else {
                tokio::spawn(async move { inner.direct(index, asked).await })
            });
        }
    }

    /// End every forward and every health check: the daemon is stopping.
    /// Each child is killed with the task that holds it.
    pub async fn shutdown(&self) {
        self.stop_own().await;
        let extra = self.0.extra.lock().unwrap().clone();
        for host in extra {
            host.stop_own().await;
        }
    }

    async fn stop_own(&self) {
        let tasks = std::mem::take(&mut *self.0.tasks.lock().unwrap());
        for task in &tasks {
            task.abort();
        }
        for task in tasks {
            let _ = task.await;
        }
    }

    /// This daemon as a host, with the latest sample of its machine.
    fn local(&self) -> HostDto {
        let (stats, pressure) = self.0.cfg.load.latest();
        let mut local = HostDto {
            color: self.0.colors.lock().unwrap().get("local").copied(),
            icon: self.0.local_icon.lock().unwrap().clone(),
            name: "local".into(),
            kind: HostKind::Local,
            endpoint: Some(match self.0.cfg.tcp_listen {
                Some(address) => format!("http://{address}"),
                None => self.0.cfg.socket_path.display().to_string(),
            }),
            status: HostStatus::Ready,
            error: None,
            remote: None,
            sync: HostSyncDto::in_sync(),
            stats: None,
            pressure: None,
            held: false,
            held_reason: None,
        };
        with_load(&mut local, stats, pressure);
        local
    }

    /// Sample this daemon's machine at each `host_check`, until
    /// [`Hosts::shutdown`], and publish `local` where its stats, pressure
    /// or hold changed. The scheduler reads the hold
    /// (scheduler-attention-and-watchdogs). The sample blocks, so it runs off
    /// the async runtime.
    pub async fn start_load(&self) {
        // The first sample is in before this returns: the scheduler starts
        // after it and never reads a machine that has not been measured.
        let mut sampler = self
            .sample_load(crate::host_load::Sampler::new(&self.0.cfg.root))
            .await;
        let hosts = self.clone();
        let task = tokio::spawn(async move {
            loop {
                sleep(hosts.0.timeouts.host_check).await;
                // A sample that failed took its sampler with it. The next
                // check makes a new one: paced work waits for a newer sample
                // (scheduler-attention-and-watchdogs, "Starts that are paced").
                let next = sampler
                    .take()
                    .unwrap_or_else(|| crate::host_load::Sampler::new(&hosts.0.cfg.root));
                sampler = hosts.sample_load(next).await;
            }
        });
        self.0.tasks.lock().unwrap().push(task);
    }

    /// One machine sample, recorded and published where it changed
    /// anything. Gives the sampler back; `None` where the sample failed.
    async fn sample_load(
        &self,
        mut sampler: crate::host_load::Sampler,
    ) -> Option<crate::host_load::Sampler> {
        let cfg = &self.0.cfg;
        let sampled = tokio::task::spawn_blocking(move || {
            let stats = sampler.sample();
            (sampler, stats)
        })
        .await;
        let Ok((back, stats)) = sampled else {
            warn!("the machine sample failed");
            return None;
        };
        let limits = cfg.live_settings().host_limits;
        if cfg.load.record(
            stats,
            &limits,
            self.0.timeouts.host_hold_settle,
            Instant::now(),
        ) {
            self.0.events.host_updated(self.local());
        }
        Some(back)
    }

    /// The `ready` each configured host is in now, by host name: a number
    /// that is new for each time a host enters `ready`, also at the same
    /// endpoint. Zero for a host that has not been `ready`.
    pub(crate) fn ready_numbers(&self) -> std::collections::HashMap<String, u64> {
        let mut numbers: std::collections::HashMap<String, u64> = self
            .0
            .cfg
            .hosts
            .iter()
            .zip(&self.0.entered)
            .map(|((name, _), entered)| (name.clone(), entered.load(Ordering::SeqCst)))
            .collect();
        for child in self.0.extra.lock().unwrap().iter() {
            numbers.extend(child.ready_numbers());
        }
        numbers
    }

    /// `local` first, then the configured hosts in database insertion order.
    pub fn list(&self) -> Vec<HostDto> {
        let local = self.local();
        let configured = self.0.hosts.lock().unwrap().clone();
        let extra = self.0.extra.lock().unwrap().clone();
        let colors = self.0.colors.lock().unwrap();
        std::iter::once(local)
            .chain(configured)
            .chain(extra.iter().flat_map(|h| h.0.hosts.lock().unwrap().clone()))
            .map(|mut host| {
                host.color = colors.get(&host.name).copied();
                host
            })
            .collect()
    }

    /// Make host `name` reconnect at once, and answer the host once it has
    /// acted on it. A `down` or `connecting` `ssh` host starts a new
    /// forward with the first wait of its backoff. A `ready` `ssh` host and
    /// a `direct` host take one health check; a failed check makes the host
    /// `down`, and an `ssh` host then starts a new forward.
    pub async fn reconnect(&self, name: &str) -> Result<HostDto, ReconnectError> {
        let extra = self
            .0
            .extra
            .lock()
            .unwrap()
            .iter()
            .find(|h| h.0.cfg.hosts[0].0 == name)
            .cloned();
        if let Some(host) = extra {
            return host.reconnect_own(name).await;
        }
        self.reconnect_own(name).await
    }

    async fn reconnect_own(&self, name: &str) -> Result<HostDto, ReconnectError> {
        if name == "local" {
            return Err(ReconnectError::Local);
        }
        let index = self
            .0
            .cfg
            .hosts
            .iter()
            .position(|(host, _)| host == name)
            .ok_or(ReconnectError::Unknown)?;
        let (done, acted) = oneshot::channel();
        // Before `start` no task reads the request, and after `shutdown`
        // none is left: the host answers as it stands.
        if self.0.started.load(Ordering::SeqCst) && self.0.reconnects[index].send(done).is_ok() {
            let _ = acted.await;
        }
        Ok(self.0.hosts.lock().unwrap()[index].clone())
    }

    /// Start the push of everything to the `ready` host `name` now, with the
    /// first wait of its backoff, and answer the host once it has started.
    pub async fn sync_now(&self, name: &str) -> Result<HostDto, SyncRequestError> {
        let extra = self
            .0
            .extra
            .lock()
            .unwrap()
            .iter()
            .find(|h| h.0.cfg.hosts[0].0 == name)
            .cloned();
        if let Some(host) = extra {
            return host.sync_own(name).await;
        }
        self.sync_own(name).await
    }

    async fn sync_own(&self, name: &str) -> Result<HostDto, SyncRequestError> {
        if name == "local" {
            return Err(SyncRequestError::Local);
        }
        let index = self
            .0
            .cfg
            .hosts
            .iter()
            .position(|(host, _)| host == name)
            .ok_or(SyncRequestError::Unknown)?;
        let status = self.0.hosts.lock().unwrap()[index].status;
        if status != HostStatus::Ready {
            return Err(SyncRequestError::NotReady(status));
        }
        let (done, acted) = oneshot::channel();
        // Before `start` no sync reads the request, and after `shutdown`
        // none is left: the host answers as it stands.
        if self.0.started.load(Ordering::SeqCst) && self.0.sync_requests[index].send(done).is_ok() {
            let _ = acted.await;
        }
        Ok(self.0.hosts.lock().unwrap()[index].clone())
    }
}

/// A host as it stands before any forward, check or sync runs: nothing is
/// pushed to it yet, and a `direct` host is `connecting` until its first
/// good health answer.
fn initial(name: &str, host: &HostConfig) -> HostDto {
    let sync = HostSyncDto {
        state: SyncState::Pending,
        error: None,
        missing_repositories: Vec::new(),
        skipped_permissions: 0,
        skipped_agents: Vec::new(),
        problems: Vec::new(),
        last_in_sync_at: None,
        next_retry_at: None,
    };
    if host.endpoint.starts_with("ssh://") {
        HostDto {
            color: None,
            icon: None,
            name: name.into(),
            kind: HostKind::Ssh,
            endpoint: None,
            status: HostStatus::Down,
            error: Some("ssh forward not started".into()),
            remote: host.remote.clone(),
            sync,
            stats: None,
            pressure: None,
            held: false,
            held_reason: None,
        }
    } else {
        HostDto {
            color: None,
            icon: None,
            name: name.into(),
            kind: HostKind::Direct,
            endpoint: Some(host.endpoint.clone()),
            status: HostStatus::Connecting,
            error: None,
            remote: None,
            sync,
            stats: None,
            pressure: None,
            held: false,
            held_reason: None,
        }
    }
}

/// Put the stats and pressure a host reported on `host`, with the hold they
/// give. A host that sends no stats has none of the four.
fn with_load(host: &mut HostDto, stats: Option<HostStatsDto>, pressure: Option<HostPressureDto>) {
    let (stats, pressure) = match (stats, pressure) {
        (Some(stats), Some(pressure)) => (Some(stats), Some(pressure)),
        _ => (None, None),
    };
    host.held_reason = crate::host_load::held_reason(stats.as_ref(), pressure.as_ref());
    host.held = host.held_reason.is_some();
    host.stats = stats;
    host.pressure = pressure;
}

/// An open link stream of a host: which open it is, and when its last frame
/// came.
#[derive(Debug, Clone, Copy)]
struct Beat {
    open: u64,
    last: Instant,
}

/// Tells each open of a link stream from the one before.
static NEXT_LINK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A link stream that a far worker holds open on a host (daemon-link, "Health
/// checks after a closed link stream"). Its drop starts the health checks of
/// the host again.
pub(crate) struct LinkGuard {
    inner: Arc<Inner>,
    index: usize,
    open: u64,
}

impl LinkGuard {
    /// A frame came on the stream: the host answered.
    pub(crate) fn beat(&self) {
        self.inner.links[self.index].send_if_modified(|beat| match beat {
            Some(beat) if beat.open == self.open => {
                beat.last = Instant::now();
                true
            }
            _ => false,
        });
    }

    /// The host published its own load (daemon-link, "Publication of a changed
    /// host load").
    pub(crate) fn load(&self, local: &HostDto) {
        self.inner
            .set_load_of(self.index, local.stats.clone(), local.pressure);
    }
}

impl Drop for LinkGuard {
    fn drop(&mut self) {
        self.inner.links[self.index].send_if_modified(|beat| {
            let ours = beat.is_some_and(|beat| beat.open == self.open);
            if ours {
                *beat = None;
            }
            ours
        });
    }
}

/// The endpoint a sync pushes to, where the host is `ready`.
pub(crate) fn ready_endpoint(host: &HostDto) -> Option<String> {
    match host.status {
        HostStatus::Ready => host.endpoint.clone(),
        HostStatus::Connecting | HostStatus::Down => None,
    }
}

/// A host that is not `ready` has no push under way: its sync is `pending`,
/// with no error and no retry (hosts, "Pending sync of a host that leaves
/// ready"). Its failures stay and its warnings go (hosts, "Problems of a host
/// that leaves ready").
fn hold_unready(host: &mut HostDto) {
    if host.status != HostStatus::Ready {
        host.sync.state = SyncState::Pending;
        host.sync.error = None;
        host.sync.next_retry_at = None;
        host.sync
            .problems
            .retain(|problem| problem.kind == SyncProblemKind::Failure);
    }
}

/// The host's id for each of the `local` repositories that has a checkout
/// on the host, by the pairing of `hosts`, "Forge repository match". A local
/// repository with none is not in the map.
pub(crate) async fn host_repositories(
    local: Vec<ariadne_api::repositories::RepositoryDto>,
    client: &Client,
) -> Result<std::collections::HashMap<String, String>, ariadne_client::ClientError> {
    let remote = client.get_json("/v1/repositories").await?;
    Ok(sync::pair(local, remote)
        .into_iter()
        .filter_map(|pair| Some((pair.local.id, pair.remote?.id)))
        .collect())
}

/// A client for the endpoint of a host: an `http://` address, else a
/// socket path.
pub(crate) fn client_for(endpoint: &str) -> Client {
    if endpoint.starts_with("http://") || endpoint.starts_with("https://") {
        Client::tcp(endpoint)
    } else {
        Client::unix(endpoint)
    }
}

impl Hosts {
    /// The one client of the host `name` at `endpoint`: every call to the
    /// host goes through it, and so through its open connections. A changed
    /// endpoint gets a new client (daemon-link, "Client of a changed
    /// endpoint").
    pub(crate) fn client(&self, name: &str, endpoint: &str) -> Client {
        self.0.client(name, endpoint)
    }

    /// How many passes the one scan of this daemon has made (daemon-link, "One
    /// scan for each daemon").
    pub fn scan_passes(&self) -> u64 {
        self.0.shared.scans.load(Ordering::SeqCst)
    }

    /// An agent's flags changed in the store, which no file shows: each
    /// `ready` host gets the configuration push (daemon-link, "Queue of an
    /// agent flag write").
    pub(crate) fn config_changed(&self) {
        let _ = self.0.shared.changes.send(scan::Change::Config);
    }

    /// A model's rank or enabled flag changed in the store: each `ready`
    /// host gets the model push now, not at the next `host_check` (hosts).
    pub(crate) fn models_changed(&self) {
        let _ = self.0.shared.changes.send(scan::Change::Models);
    }
}

impl Inner {
    fn client(&self, name: &str, endpoint: &str) -> Client {
        let mut clients = self.shared.clients.lock().unwrap();
        match clients.get(name) {
            Some((made_for, client)) if made_for == endpoint => client.clone(),
            _ => {
                let client = client_for(endpoint);
                clients.insert(name.to_string(), (endpoint.to_string(), client.clone()));
                client
            }
        }
    }
}

/// One health check of a host: `GET /v1/health` through `client`, bounded
/// by `bound`. Answers the health, or why the check failed.
pub(crate) async fn check(client: &Client, bound: Duration) -> Result<HealthResponse, String> {
    match timeout(bound, client.health()).await {
        Err(_) => Err(format!("no answer in {bound:?}")),
        Ok(Err(error)) => Err(error.to_string()),
        Ok(Ok(health)) if health.status == "ok" => Ok(health),
        Ok(Ok(health)) => Err(format!("health status {:?}", health.status)),
    }
}

/// The part of an `ssh` command line that names the far machine: its port
/// and `[user@]host`.
fn ssh_peer(endpoint: &str) -> Result<Vec<String>, String> {
    let url = Url::parse(endpoint).map_err(|error| format!("{endpoint}: {error}"))?;
    let host = url
        .host_str()
        .ok_or_else(|| format!("{endpoint}: no host"))?
        .trim_start_matches('[')
        .trim_end_matches(']');
    let mut peer = Vec::new();
    if let Some(port) = url.port() {
        peer.extend(["-p".into(), port.to_string()]);
    }
    peer.push(match url.username() {
        "" => host.to_string(),
        user => format!("{user}@{host}"),
    });
    Ok(peer)
}

/// The arguments of one forward from `127.0.0.1:port` to `remote` on the
/// host of the `ssh://` `endpoint`.
fn ssh_args(endpoint: &str, remote: &str, port: u16) -> Result<Vec<String>, String> {
    let mut args: Vec<String> = [
        "-N",
        "-L",
        &format!("127.0.0.1:{port}:{remote}"),
        "-o",
        "ServerAliveInterval=15",
        "-o",
        "ServerAliveCountMax=3",
        "-o",
        "ExitOnForwardFailure=yes",
        "-o",
        "BatchMode=yes",
    ]
    .map(String::from)
    .into();
    args.extend(ssh_peer(endpoint)?);
    Ok(args)
}

// Close the pipe on exec or process exit, including an idle restart.
// The watcher ends the forward's process group when that happens.
// Only SSH owns the stderr pipe; shell job notices must not replace its error.
const GUARD: &str = r#"exec 3<&0 4>&2 2>/dev/null
"$@" </dev/null 3<&- 2>&4 4>&- &
forward=$!
exec 4>&-
(read -r _ <&3; kill -s KILL 0) &
watcher=$!
wait "$forward"
status=$?
kill "$watcher" 2>/dev/null
exit "$status"
"#;

/// `ssh` with `args` under `GUARD`, in a process group of its own, with a
/// piped stdin and stderr. The caller keeps the stdin pipe open for as long as
/// `ssh` may run: closing it, also by an `exec` of the daemon, ends the group.
fn guarded_ssh(ssh: &str, args: &[String]) -> Command {
    let mut command = Command::new("/bin/sh");
    command
        .args(["-c", GUARD, "ariadne-ssh-guard", ssh])
        .args(args)
        .stdin(Stdio::piped())
        .process_group(0)
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    command
}

/// The command that prints the far user's `$HOME`.
const HOME_COMMAND: &str = r#"printf %s "$HOME""#;

/// The last non-empty line of `text`, ended or not.
fn last_line(text: &[u8]) -> Option<String> {
    String::from_utf8_lossy(text)
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())
        .map(str::to_string)
}

/// How one run of a forward ended.
enum Ended {
    /// The forward is down for this reason: the next one waits the backoff.
    Down(String),
    /// A reconnect cut the run: the next one starts at once.
    Again(Reconnect),
}

/// Answer the reconnect in `asked`, if any: the host has acted on it.
fn acted(asked: &mut Option<Reconnect>) {
    if let Some(reply) = asked.take() {
        let _ = reply.send(());
    }
}

/// A loopback port nothing listens on now.
async fn free_port() -> std::io::Result<u16> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    Ok(listener.local_addr()?.port())
}

impl Inner {
    /// Move host `index`, and publish it where its status, endpoint or error
    /// changed.
    fn set(
        &self,
        index: usize,
        status: HostStatus,
        endpoint: Option<String>,
        error: Option<String>,
    ) {
        self.set_with(index, status, endpoint, error, None);
    }

    /// [`Self::set`] with the health answer that makes the host `ready`: its
    /// stats, pressure and hold are published with the status, so a host
    /// over its limits is never `ready` and clear.
    fn set_with(
        &self,
        index: usize,
        status: HostStatus,
        endpoint: Option<String>,
        error: Option<String>,
        health: Option<HealthResponse>,
    ) {
        let changed = {
            let mut hosts = self.hosts.lock().unwrap();
            let host = &mut hosts[index];
            let before = (host.stats.clone(), host.pressure);
            let mut changed =
                host.status != status || host.endpoint != endpoint || host.error != error;
            host.status = status;
            host.endpoint = endpoint;
            host.error = error;
            // In the same publish: no one reads this status with the sync of
            // a `ready` host.
            hold_unready(host);
            // A link stream of a host that left `ready` answers for nothing.
            if status != HostStatus::Ready {
                self.links[index].send_if_modified(|beat| beat.take().is_some());
            }
            // A host that is not `ready` reports nothing about its machine.
            match health {
                Some(health) if status == HostStatus::Ready => {
                    with_load(host, health.stats, health.pressure);
                }
                _ if status != HostStatus::Ready => with_load(host, None, None),
                _ => {}
            }
            changed |= (host.stats.clone(), host.pressure) != before;
            self.ready[index].send_if_modified(|ready| {
                let now = ready_endpoint(host);
                let moved = *ready != now;
                if moved && now.is_some() {
                    self.entered[index].store(
                        NEXT_READY.fetch_add(1, Ordering::SeqCst) + 1,
                        Ordering::SeqCst,
                    );
                }
                *ready = now;
                moved
            });
            changed.then(|| host.clone())
        };
        if let Some(host) = changed {
            self.events.host_updated(host);
        }
    }

    /// Keep what host `index` reported about its machine in `health`, and
    /// publish the host where its stats, pressure or hold changed.
    fn set_load(&self, index: usize, health: HealthResponse) {
        self.set_load_of(index, health.stats, health.pressure);
    }

    /// [`Self::set_load`] from the stats and pressure alone.
    fn set_load_of(
        &self,
        index: usize,
        stats: Option<HostStatsDto>,
        pressure: Option<HostPressureDto>,
    ) {
        let changed = {
            let mut hosts = self.hosts.lock().unwrap();
            let host = &mut hosts[index];
            if host.status != HostStatus::Ready {
                return;
            }
            let before = (host.stats.clone(), host.pressure);
            with_load(host, stats, pressure);
            ((host.stats.clone(), host.pressure) != before).then(|| host.clone())
        };
        if let Some(host) = changed {
            self.events.host_updated(host);
        }
    }

    /// Move the sync of host `index`, and publish the host where it changed.
    fn set_sync(&self, index: usize, change: impl FnOnce(&mut HostSyncDto)) {
        let changed = {
            let mut hosts = self.hosts.lock().unwrap();
            let host = &mut hosts[index];
            let before = host.sync.clone();
            change(&mut host.sync);
            // A sync task that has not seen its host leave `ready` yet. No
            // one saw its `in_sync`, so its time is not recorded.
            if host.status != HostStatus::Ready {
                host.sync.last_in_sync_at = before.last_in_sync_at.clone();
            }
            hold_unready(host);
            (host.sync != before).then(|| host.clone())
        };
        if let Some(host) = changed {
            self.events.host_updated(host);
        }
    }

    /// Keep the status of `direct` host `index` true: `connecting` until
    /// its first good answer or `host_connect`, then `ready` while it
    /// answers and `down` while it does not. A reconnect asked on
    /// `requests` checks it at once, and its status follows the answer.
    async fn direct(&self, index: usize, mut requests: mpsc::UnboundedReceiver<Reconnect>) {
        let (name, host) = &self.cfg.hosts[index];
        let endpoint = &host.endpoint;
        let client = client_for(endpoint);
        let probe = self.timeouts.ssh_probe;
        let mut asked: Option<Reconnect> = None;
        let first = tokio::select! {
            answered = self.answer_within(&client) => answered,
            Some(reply) = requests.recv() => {
                asked = Some(reply);
                check(&client, probe).await
            }
        };
        let mut ready = match first {
            Ok(health) => Some(health),
            Err(why) => {
                self.direct_down(index, name, format!("{endpoint} does not answer: {why}"));
                acted(&mut asked);
                None
            }
        };
        loop {
            let health = match ready.take() {
                Some(health) => health,
                None => tokio::select! {
                    health = self.until_answered(&client, self.timeouts.host_check) => health,
                    Some(reply) = requests.recv() => {
                        match check(&client, probe).await {
                            Ok(health) => {
                                asked = Some(reply);
                                health
                            }
                            Err(why) => {
                                self.direct_down(index, name, format!("{endpoint} does not answer: {why}"));
                                let _ = reply.send(());
                                continue;
                            }
                        }
                    }
                },
            };
            info!(host = %name, "host ready");
            self.set_with(
                index,
                HostStatus::Ready,
                Some(endpoint.clone()),
                None,
                Some(health),
            );
            acted(&mut asked);
            let error = loop {
                tokio::select! {
                    error = self.until_silent(index, &client, endpoint) => break error,
                    Some(reply) = requests.recv() => match check(&client, probe).await {
                        Ok(health) => {
                            self.set_load(index, health);
                            let _ = reply.send(());
                        }
                        Err(why) => {
                            asked = Some(reply);
                            break format!("{endpoint} does not answer: {why}");
                        }
                    },
                }
            };
            self.direct_down(index, name, error);
            acted(&mut asked);
        }
    }

    /// Make `direct` host `index` `down` with `error`. It keeps its
    /// configured endpoint.
    fn direct_down(&self, index: usize, name: &str, error: String) {
        warn!(host = %name, %error, "host down");
        let endpoint = self.cfg.hosts[index].1.endpoint.clone();
        self.set(index, HostStatus::Down, Some(endpoint), Some(error));
    }

    /// Keep the forward of `ssh` host `index` up. A forward that ends is
    /// started again after the backoff. A reconnect asked on `requests`
    /// cuts the wait or the current try, and puts the backoff back to its
    /// first value.
    async fn supervise(&self, index: usize, mut requests: mpsc::UnboundedReceiver<Reconnect>) {
        let (name, host) = &self.cfg.hosts[index];
        let mut backoff = Backoff::new(self.timeouts.ssh_retry);
        let mut asked: Option<Reconnect> = None;
        loop {
            let ended = self
                .forward(
                    index,
                    &host.endpoint,
                    &host.remote,
                    &mut backoff,
                    &mut requests,
                    &mut asked,
                )
                .await;
            let error = match ended {
                Ended::Again(reply) => {
                    asked = Some(reply);
                    backoff.reset();
                    continue;
                }
                Ended::Down(error) => error,
            };
            warn!(host = %name, %error, "ssh forward down");
            self.set(index, HostStatus::Down, None, Some(error));
            acted(&mut asked);
            asked = backoff.rest(&mut requests).await;
        }
    }

    /// One run of the forward, from its start to its end. A forward that
    /// came up resets `backoff` to `base`. A forward whose far daemon does
    /// not answer in `host_connect` is killed. A reconnect asked on
    /// `requests` while it connects kills it. One asked while it is ready
    /// checks the host at once, and a failed check kills it with the host
    /// `down`. The reconnect in `asked` is answered once the host is
    /// `connecting`.
    #[allow(clippy::too_many_arguments)]
    async fn forward(
        &self,
        index: usize,
        endpoint: &str,
        remote: &Option<String>,
        backoff: &mut Backoff,
        requests: &mut mpsc::UnboundedReceiver<Reconnect>,
        asked: &mut Option<Reconnect>,
    ) -> Ended {
        let port = match free_port().await {
            Ok(port) => port,
            Err(error) => return Ended::Down(format!("cannot pick a loopback port: {error}")),
        };
        let ssh = self.cfg.ssh_bin.as_deref().unwrap_or("ssh");
        self.set(index, HostStatus::Connecting, None, None);
        let remote = match remote {
            Some(remote) => remote.clone(),
            None => {
                acted(asked);
                let home = tokio::select! {
                    home = self.far_home(ssh, endpoint) => home,
                    Some(reply) = requests.recv() => return Ended::Again(reply),
                };
                match home {
                    Ok(home) => format!("{home}/.ariadne/ariadne.sock"),
                    Err(error) => return Ended::Down(error),
                }
            }
        };
        let args = match ssh_args(endpoint, &remote, port) {
            Ok(args) => args,
            Err(error) => return Ended::Down(error),
        };
        let mut child = match guarded_ssh(ssh, &args).stdout(Stdio::null()).spawn() {
            Ok(child) => child,
            Err(error) => return Ended::Down(format!("cannot run {ssh}: {error}")),
        };
        let group = Pid::from_raw(child.id().expect("a spawned SSH process").cast_signed())
            .expect("a positive process ID");
        // Child::wait closes its stdin. Keep this end until the forward ends.
        let _lifetime = child.stdin.take();
        acted(asked);
        // The last line the process wrote is why it ended.
        let stderr = child.stderr.take().map(|stderr| {
            tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                let mut last = None;
                while let Ok(Some(line)) = lines.next_line().await {
                    if !line.trim().is_empty() {
                        last = Some(line.trim().to_string());
                    }
                }
                last
            })
        });
        let local = format!("http://127.0.0.1:{port}");
        let client = client_for(&local);
        let answered = tokio::select! {
            status = child.wait() => Err(status),
            answered = self.answer_within(&client) => Ok(answered),
            Some(reply) = requests.recv() => {
                self.finish_forward(index, &mut child, group).await;
                return Ended::Again(reply);
            }
        };
        let status = match answered {
            Err(status) => status,
            Ok(Err(why)) => {
                self.finish_forward(index, &mut child, group).await;
                let mut error =
                    format!("the far daemon does not answer through the forward: {why}");
                if let Some(line) = self.last_stderr(stderr).await {
                    error = format!("{error}: {line}");
                }
                return Ended::Down(error);
            }
            Ok(Ok(health)) => {
                backoff.reset();
                info!(endpoint = %local, "ssh forward ready");
                self.set_with(
                    index,
                    HostStatus::Ready,
                    Some(local.clone()),
                    None,
                    Some(health),
                );
                loop {
                    tokio::select! {
                        status = child.wait() => break status,
                        error = self.until_silent(index, &client, &local) => {
                            self.finish_forward(index, &mut child, group).await;
                            return Ended::Down(error);
                        }
                        Some(reply) = requests.recv() => {
                            match check(&client, self.timeouts.ssh_probe).await {
                                Ok(health) => {
                                    self.set_load(index, health);
                                    let _ = reply.send(());
                                }
                                Err(why) => {
                                    self.finish_forward(index, &mut child, group).await;
                                    let error = format!("{local} does not answer: {why}");
                                    warn!(endpoint = %local, %error, "ssh forward down");
                                    self.set(index, HostStatus::Down, None, Some(error));
                                    return Ended::Again(reply);
                                }
                            }
                        }
                    }
                }
            }
        };
        self.finish_forward(index, &mut child, group).await;
        let last = self.last_stderr(stderr).await;
        Ended::Down(last.unwrap_or_else(|| match status {
            Ok(status) => format!("{ssh} exited: {status}"),
            Err(error) => format!("{ssh} could not be waited on: {error}"),
        }))
    }

    /// The last line the ended forward wrote to stderr, if it wrote one.
    async fn last_stderr(&self, task: Option<JoinHandle<Option<String>>>) -> Option<String> {
        let task = task?;
        timeout(self.timeouts.ssh_probe, task)
            .await
            .ok()
            .and_then(Result::ok)
            .flatten()
    }

    /// The far user's `$HOME`, from one SSH call with the forward's `ssh_bin`,
    /// user, host, port and `BatchMode=yes`. The call ends in `ssh_home`, and
    /// its process ends with the call, also when this future is dropped.
    /// Answers why it failed.
    async fn far_home(&self, ssh: &str, endpoint: &str) -> Result<String, String> {
        let mut args = vec!["-o".to_string(), "BatchMode=yes".into()];
        args.extend(ssh_peer(endpoint)?);
        args.push(HOME_COMMAND.into());
        let fail = |why: String| format!("the far home lookup failed: {why}");
        let mut child = guarded_ssh(ssh, &args)
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|error| fail(format!("cannot run {ssh}: {error}")))?;
        // Child::wait closes its stdin. Keep this end until the call ends.
        let _lifetime = child.stdin.take();
        let mut stdout = child.stdout.take().expect("a piped stdout");
        let stderr = child.stderr.take().expect("a piped stderr");
        // The last line SSH wrote so far, kept for a call that times out.
        let last = Mutex::new(None::<String>);
        let call = async {
            let read_out = async {
                let mut home = String::new();
                let _ = stdout.read_to_string(&mut home).await;
                home
            };
            let read_err = async {
                // The whole last line, also one SSH has not ended yet: a
                // timeout may cut it.
                let mut stderr = stderr;
                let mut ended = None;
                let mut open = Vec::new();
                let mut chunk = [0u8; 1024];
                while let Ok(read @ 1..) = stderr.read(&mut chunk).await {
                    let mut rest = &chunk[..read];
                    while let Some(at) = rest.iter().position(|byte| *byte == b'\n') {
                        open.extend_from_slice(&rest[..at]);
                        ended = last_line(&open).or(ended);
                        open.clear();
                        rest = &rest[at + 1..];
                    }
                    open.extend_from_slice(rest);
                    *last.lock().unwrap() = last_line(&open).or_else(|| ended.clone());
                }
            };
            let (home, (), status) = tokio::join!(read_out, read_err, child.wait());
            (home, status)
        };
        let stderr = || last.lock().unwrap().clone();
        let with_stderr = |why: String| match stderr() {
            Some(line) => fail(format!("{why}: {line}")),
            None => fail(why),
        };
        let Ok((home, status)) = timeout(self.timeouts.ssh_home, call).await else {
            return Err(with_stderr(format!(
                "no answer in {:?}",
                self.timeouts.ssh_home
            )));
        };
        let status = status.map_err(|error| fail(format!("cannot wait for {ssh}: {error}")))?;
        let home = home.trim().to_string();
        if status.success() && home.starts_with('/') {
            return Ok(home.trim_end_matches('/').to_string());
        }
        Err(with_stderr(if !status.success() {
            format!("{ssh} exited: {status}")
        } else if home.is_empty() {
            "the far $HOME is empty".to_string()
        } else {
            format!("the far $HOME {home:?} is not an absolute path")
        }))
    }

    /// Keep ownership through cleanup failures. A replacement needs ESRCH,
    /// including reaping by the OS after the guard's own wait completes.
    async fn finish_forward(&self, index: usize, child: &mut Child, group: Pid) {
        let mut attempt = 1u64;
        loop {
            match end_forward(child, group, &self.timeouts).await {
                Ok(()) => return,
                Err(error) => {
                    let error = format!("SSH forward cleanup attempt {attempt}: {error}");
                    warn!(%error, "SSH cleanup will retry");
                    self.set(index, HostStatus::Connecting, None, Some(error));
                }
            }
            attempt = attempt.saturating_add(1);
            sleep(self.timeouts.ssh_forward_poll).await;
        }
    }

    /// Check a `connecting` host every `ssh_probe_interval` until its first
    /// good answer. Answers why it failed once `host_connect` ran out
    /// with no good answer.
    async fn answer_within(&self, client: &Client) -> Result<HealthResponse, String> {
        let deadline = Instant::now() + self.timeouts.host_connect;
        let mut why = String::from("no answer yet");
        let checks = async {
            loop {
                match check(client, self.timeouts.ssh_probe).await {
                    Ok(health) => return health,
                    Err(error) => why = error,
                }
                sleep(self.timeouts.ssh_probe_interval).await;
            }
        };
        tokio::select! {
            health = checks => Ok(health),
            () = sleep_until(deadline) => Err(why),
        }
    }

    /// Check a host every `interval` until its first good answer.
    async fn until_answered(&self, client: &Client, interval: Duration) -> HealthResponse {
        loop {
            if let Ok(health) = check(client, self.timeouts.ssh_probe).await {
                return health;
            }
            sleep(interval).await;
        }
    }

    /// Check a `ready` host every `host_check` until it has given no good
    /// answer for `host_unanswered`, and keep what each good answer says
    /// about the machine of host `index`. Answers why it is `down`. While a
    /// far worker holds the link stream of the host open, no check runs: a
    /// stream with no frame for `host_unanswered` makes the host `down`
    /// (daemon-link, "Silent link stream").
    async fn until_silent(&self, index: usize, client: &Client, endpoint: &str) -> String {
        let unanswered = self.timeouts.host_unanswered;
        let mut answered = Instant::now();
        let mut why = String::from("no answer");
        let mut link = self.links[index].subscribe();
        loop {
            let open = *link.borrow_and_update();
            if let Some(beat) = open {
                tokio::select! {
                    _ = link.changed() => {
                        // The stream closed: the checks start again, with
                        // the whole of `host_unanswered` before them.
                        if link.borrow().is_none() {
                            answered = Instant::now();
                        }
                    }
                    () = sleep_until(beat.last + unanswered) => {
                        return format!(
                            "{endpoint} has not answered for {unanswered:?}: the event stream is silent"
                        );
                    }
                }
                continue;
            }
            let next = async {
                sleep(self.timeouts.host_check).await;
                check(client, self.timeouts.ssh_probe).await
            };
            tokio::select! {
                checked = next => match checked {
                    Ok(health) => {
                        answered = Instant::now();
                        self.set_load(index, health);
                    }
                    Err(error) => why = error,
                },
                // A link stream opened: its frames answer from now on.
                _ = link.changed() => {}
                () = sleep_until(answered + unanswered) => {
                    return format!("{endpoint} has not answered for {unanswered:?}: {why}");
                }
            }
        }
    }
}

/// End the group before publishing Down or starting its replacement.
/// The lifetime watcher handles exec; normal exits must not depend on it.
async fn end_forward(child: &mut Child, group: Pid, timeouts: &Timeouts) -> Result<(), String> {
    let cleanup = async {
        match kill_process_group(group, Signal::KILL) {
            // macOS reports EPERM for an owned group containing only zombies.
            Ok(()) | Err(rustix::io::Errno::SRCH | rustix::io::Errno::PERM) => (),
            Err(error) => return Err(std::io::Error::from(error)),
        }
        child.wait().await?;
        // Waiting for the guard alone does not reap its SSH grandchild.
        // The group must disappear, including orphaned zombies, before Down.
        loop {
            match test_kill_process_group(group) {
                Err(rustix::io::Errno::SRCH) => return Ok(()),
                Err(rustix::io::Errno::INTR) => continue,
                Ok(()) | Err(rustix::io::Errno::PERM) => sleep(timeouts.ssh_forward_poll).await,
                Err(error) => return Err(std::io::Error::from(error)),
            }
        }
    };
    match timeout(timeouts.ssh_forward_end, cleanup).await {
        Ok(result) => result.map_err(|error| format!("SSH forward cleanup failed: {error}")),
        Err(_) => Err(format!(
            "SSH forward process group {} did not end within {:?}",
            group.as_raw_pid(),
            timeouts.ssh_forward_end
        )),
    }
}

impl Hosts {
    /// The timeouts this daemon's hosts run on.
    pub(crate) fn timeouts(&self) -> &Timeouts {
        &self.0.timeouts
    }

    pub(crate) async fn mutation(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.0.mutations.lock().await
    }

    pub(crate) async fn save_connection(
        &self,
        name: &str,
        endpoint: Option<&str>,
        remote: Option<&str>,
        color: Option<ariadne_api::hosts::HostColor>,
        icon: Option<&str>,
    ) -> Result<HostDto, String> {
        let encoded = color.map(|c| {
            serde_json::to_value(c)
                .unwrap()
                .as_str()
                .unwrap()
                .to_owned()
        });
        self.0
            .store
            .save_host(name, endpoint, remote, encoded.as_deref(), icon)
            .await
            .map_err(|e| e.to_string())?;
        let unchanged = self.connection(name).is_some_and(|c| {
            Some(c.endpoint.as_str()) == endpoint && c.remote.as_deref() == remote
        });
        let replacement = if unchanged { None } else { self.detach(name) };
        let slot = replacement.as_ref().map(|(index, _)| *index);
        if let Some((_, old)) = replacement {
            old.stop_own().await;
        }
        {
            let mut colors = self.0.colors.lock().unwrap();
            colors.remove(name);
            if let Some(color) = color {
                colors.insert(name.into(), color);
            }
        }
        if name == "local" {
            *self.0.local_icon.lock().unwrap() = icon.map(str::to_owned);
        }
        if let Some(endpoint) = endpoint.filter(|_| !unchanged) {
            let mut cfg = (*self.0.cfg).clone();
            cfg.hosts = vec![(
                name.into(),
                HostConfig {
                    endpoint: endpoint.into(),
                    remote: remote.map(str::to_owned),
                },
            )];
            let child = Self::configured(
                Arc::new(cfg),
                self.0.store.clone(),
                self.0.events.clone(),
                self.0.timeouts,
                Default::default(),
                self.0.shared.clone(),
                false,
            );
            {
                let mut hosts = child.0.hosts.lock().unwrap();
                hosts[0].color = color;
                hosts[0].icon = icon.map(str::to_owned);
            }
            child.start();
            let mut extra = self.0.extra.lock().unwrap();
            if let Some(index) = slot {
                extra.insert(index, child);
            } else {
                extra.push(child);
            }
        }
        for child in self.0.extra.lock().unwrap().iter() {
            if child.0.cfg.hosts[0].0 == name {
                let mut hosts = child.0.hosts.lock().unwrap();
                hosts[0].color = color;
                hosts[0].icon = icon.map(str::to_owned);
            }
        }
        let dto = self.list().into_iter().find(|h| h.name == name).unwrap();
        self.0.events.host_updated(dto.clone());
        Ok(dto)
    }

    fn detach(&self, name: &str) -> Option<(usize, Self)> {
        let mut extra = self.0.extra.lock().unwrap();
        let index = extra.iter().position(|h| h.0.cfg.hosts[0].0 == name)?;
        Some((index, extra.remove(index)))
    }

    /// Note that a far worker holds the link stream of host `name` open
    /// (daemon-link): while the guard lives, the frames of the stream stand in
    /// for the health checks of the host. `None` for a name with no host.
    pub(crate) fn open_link(&self, name: &str) -> Option<LinkGuard> {
        let extra: Vec<Arc<Inner>> = self
            .0
            .extra
            .lock()
            .unwrap()
            .iter()
            .map(|h| h.0.clone())
            .collect();
        let inners = std::iter::once(self.0.clone()).chain(extra);
        for inner in inners {
            if let Some(index) = inner.cfg.hosts.iter().position(|(n, _)| n == name) {
                let open = NEXT_LINK.fetch_add(1, Ordering::SeqCst);
                inner.links[index].send_replace(Some(Beat {
                    open,
                    last: Instant::now(),
                }));
                return Some(LinkGuard { inner, index, open });
            }
        }
        None
    }

    pub(crate) fn connection(&self, name: &str) -> Option<HostConfig> {
        self.0
            .extra
            .lock()
            .unwrap()
            .iter()
            .find(|h| h.0.cfg.hosts[0].0 == name)
            .map(|h| h.0.cfg.hosts[0].1.clone())
    }

    pub(crate) async fn remove_connection(&self, name: &str) -> Result<(), String> {
        let dto = self
            .list()
            .into_iter()
            .find(|h| h.name == name)
            .ok_or("unknown host")?;
        self.0
            .store
            .delete_host(name)
            .await
            .map_err(|e| e.to_string())?;
        if let Some((_, old)) = self.detach(name) {
            old.stop_own().await;
        }
        self.0.colors.lock().unwrap().remove(name);
        self.0.events.host_deleted(dto);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ariadne_api::hosts::SyncProblemDto;

    /// A sync task can publish before it sees that its host left `ready`.
    /// The host still reads `pending` (hosts, "Pending sync of a host that
    /// leaves ready").
    #[tokio::test]
    async fn a_late_sync_publish_leaves_a_host_that_is_down_pending() {
        let home = tempfile::tempdir().unwrap();
        let mut cfg = Config::load(Some(home.path().join("home"))).unwrap();
        cfg.hosts = vec![(
            "far".into(),
            HostConfig {
                endpoint: "http://127.0.0.1:1".into(),
                remote: None,
            },
        )];
        let (store, _db) = crate::test_store::open().await;
        let hosts = Hosts::configured(
            Arc::new(cfg),
            store,
            EventBus::new(),
            Timeouts::default(),
            Default::default(),
            Shared::new(),
            false,
        );

        hosts.0.set(0, HostStatus::Down, None, Some("gone".into()));
        hosts.0.set_sync(0, |sync| {
            sync.state = SyncState::Failed;
            sync.error = Some("skill shared: refused".into());
            sync.next_retry_at = Some("2026-01-01T00:00:00.000Z".into());
        });
        // The publish of a push of everything that just landed.
        hosts.0.set_sync(0, |sync| {
            sync.state = SyncState::InSync;
            sync.last_in_sync_at = Some("2026-01-01T00:00:00.000Z".into());
            sync.problems = vec![SyncProblemDto {
                kind: SyncProblemKind::Warning,
                item: "skill shared".into(),
                message: "a link outside the skill".into(),
                at: "2026-01-01T00:00:00.000Z".into(),
                attempts: 0,
            }];
        });

        let sync = hosts.list().pop().unwrap().sync;
        assert_eq!(sync.state, SyncState::Pending);
        assert_eq!(sync.error, None);
        assert_eq!(sync.next_retry_at, None);
        assert_eq!(sync.last_in_sync_at, None);
        assert_eq!(sync.problems, Vec::new());
    }

    /// The wait doubles after each wait that ran out, stops at the cap, and
    /// goes back to the first value at a reconnect: the next wait after one
    /// is `ssh_retry`, not the doubled one it was cut from.
    #[test]
    fn a_reset_backoff_waits_the_first_value_again_and_the_cap_holds() {
        let base = Duration::from_secs(1);
        let mut backoff = Backoff::new(base);
        assert_eq!(backoff.wait, base);
        backoff.grow();
        backoff.grow();
        assert_eq!(backoff.wait, 4 * base);

        backoff.reset();
        assert_eq!(backoff.wait, base);

        for _ in 0..20 {
            backoff.grow();
        }
        assert_eq!(backoff.wait, BACKOFF_CAP);
    }

    /// A reconnect cuts the wait at once and the wait after it is the first
    /// one again: on the paused clock, the time a wait takes is its length.
    #[tokio::test(start_paused = true)]
    async fn a_reconnect_cuts_the_backoff_and_the_wait_after_it_is_the_first_again() {
        let base = Duration::from_secs(1);
        let mut backoff = Backoff::new(base);
        let (ask, mut requests) = mpsc::unbounded_channel();
        let started = Instant::now();
        assert!(backoff.rest(&mut requests).await.is_none());
        assert!(backoff.rest(&mut requests).await.is_none());
        assert!(backoff.rest(&mut requests).await.is_none());
        assert_eq!(started.elapsed(), 7 * base, "1, 2 and 4 bases ran out");
        assert_eq!(backoff.wait, 8 * base);

        let (reply, _answer) = oneshot::channel();
        ask.send(reply).unwrap();
        let cut = Instant::now();
        assert!(backoff.rest(&mut requests).await.is_some());
        assert_eq!(cut.elapsed(), Duration::ZERO, "the reconnect cuts the wait");

        let next = Instant::now();
        assert!(backoff.rest(&mut requests).await.is_none());
        assert_eq!(next.elapsed(), base, "not the 8 bases it was cut from");
    }

    /// The forward also carries the desktop app and agent text, so it never
    /// asks `ssh` for compression (daemon-link, "No Compression on the
    /// forward").
    #[test]
    fn a_forward_does_not_set_compression() {
        let args = ssh_args("ssh://me@box:2222", "/run/a.sock", 4100).unwrap();
        assert!(
            args.iter()
                .all(|arg| !arg.to_lowercase().contains("compression") && arg != "-C"),
            "{args:?}"
        );
    }

    #[test]
    fn a_forward_names_the_user_the_port_and_the_remote() {
        let args = ssh_args("ssh://me@box:2222", "/run/a.sock", 4100).unwrap();
        assert_eq!(
            args,
            [
                "-N",
                "-L",
                "127.0.0.1:4100:/run/a.sock",
                "-o",
                "ServerAliveInterval=15",
                "-o",
                "ServerAliveCountMax=3",
                "-o",
                "ExitOnForwardFailure=yes",
                "-o",
                "BatchMode=yes",
                "-p",
                "2222",
                "me@box",
            ]
        );
    }

    #[test]
    fn a_forward_without_user_or_port_names_the_host_alone() {
        let args = ssh_args("ssh://box", "127.0.0.1:7676", 4100).unwrap();
        assert_eq!(args[2], "127.0.0.1:4100:127.0.0.1:7676");
        assert_eq!(args.last().map(String::as_str), Some("box"));
        assert!(!args.iter().any(|arg| arg == "-p"));
    }
}
