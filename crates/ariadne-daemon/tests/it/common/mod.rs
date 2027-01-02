//! One daemon in a temporary directory, and the scaffolding every integration
//! test in this crate drives it with.
//!
//! A harness is a real store, a real launcher, the axum router the daemon
//! serves and — where a test asks for one — a real scheduler, all pointed at a
//! `TempDir` that goes when the test does. The agents are the scriptable stub
//! ACP agent of [`acp`]: unless a test hands it a home of its own
//! ([`HarnessBuilder::home`]), the harness registers one as the registry
//! agent `stub`, so every session the daemon spawns runs a real stub process
//! driven over the protocol, and [`Harness::agent_runs`] puts one under a
//! session a test seeded itself.
//!

pub(crate) mod acp;
pub(crate) mod daemon;
pub(crate) mod forge;
pub(crate) mod gateway;
pub(crate) mod herdr;
pub(crate) mod release;
pub(crate) mod ssh;

use std::future::{Future, IntoFuture};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use http_body_util::BodyExt;
use serde::de::DeserializeOwned;
use tokio::sync::Notify;
use tokio::sync::broadcast::Receiver;
use tokio::sync::mpsc::UnboundedSender;
use tower::ServiceExt;

use ariadne_api::SESSION_HEADER;
use ariadne_api::error::ErrorBody;
use ariadne_api::events::IngestEventRequest;
use ariadne_api::stream::DomainEvent;
use ariadne_core::acp::LaunchConfig;
use ariadne_core::models::agent_of;
use ariadne_core::{
    Actor, AttentionReason, ForgeKind, Landing, PermissionMode, Seat, SessionStatus, TaskStatus,
    TaskWait,
};
use ariadne_daemon::acp::AcpLaunch;
use ariadne_daemon::acp_discovery::IndexFetch;
use ariadne_daemon::agent_install::{ArchiveFetch, ArchiveLimits, ArchiveResponse};
use ariadne_daemon::branch::BranchWatchers;
use ariadne_daemon::bus::{BusEvent, EventBus};
use ariadne_daemon::config::Config;
use ariadne_daemon::gitwt::GitManager;
use ariadne_daemon::http::{self, AppState};
use ariadne_daemon::launcher::Launcher;
use ariadne_daemon::scheduler::{self, SchedEvent};
use ariadne_daemon::telemetry::{self, Telemetry};
use ariadne_daemon::timeouts::Timeouts;
use ariadne_daemon::transcript::TranscriptHomes;
use ariadne_store::{
    AgentPin, AgentSession, NewAgentEvent, NewRepository, NewSession, NewStandaloneTask,
    NewSubtask, NewTaskAgent, NewWorkflow, Repository, RepositoryUpdate, SessionFilter,
    SetForgeIntegration, Store, Task, TaskAgent,
};

/// How long a test waits for something the daemon does off the request path —
/// a reconciliation, an event, a delivery — before giving up.
///
/// Generous because some of what is waited on is not the daemon thinking: a
/// stub agent is a python process the daemon starts and talks to, and every
/// test in the crate runs beside the others.
pub(crate) const TIMEOUT: Duration = Duration::from_secs(30);

/// How long a test listens for something that must not happen.
///
/// Short, because it cannot fail a test that is right: a longer listen only
/// catches a wrong event that comes later still. Everything it listens for is
/// the daemon reacting inside its own process, and the branch watch, the
/// slowest of those, debounces for 50 ms.
pub(crate) const QUIET: Duration = Duration::from_millis(100);

/// A daemon timeout for a test that is about that timeout running out. The
/// test waits it out, so it is short, and nothing the test needs done in time
/// runs under it.
pub(crate) const RUNS_OUT: Duration = Duration::from_millis(500);

/// The probe time the daemon has by default, for a test that calls the
/// place functions itself and has no daemon to take it from.
pub(crate) fn probe() -> Duration {
    Timeouts::default().probe
}

/// The registry id the harness registers its stub agent under.
pub(crate) const STUB: &str = "stub";

pub(crate) struct Harness {
    pub store: Store,
    pub launcher: Arc<Launcher>,
    pub router: Router,
    pub state: AppState,
    pub bus: EventBus,
    pub telemetry_store: ariadne_store::telemetry::TelemetryStore,
    pub telemetry: Telemetry,
    /// Present when the harness was built with [`HarnessBuilder::scheduler`].
    pub sched: Option<UnboundedSender<SchedEvent>>,
    /// The stub agent the harness registers as [`STUB`] — whatever the home,
    /// and the one [`Harness::agent_runs`] starts.
    pub agent: acp::StubAcpAgent,
    pub dir: tempfile::TempDir,
    /// How long this harness waits on an agent, as the builder was given it:
    /// what a test starting a scheduler of its own hands that scheduler.
    pub timeouts: Timeouts,
    /// One connection of this test's own to the database the store is on, for
    /// the columns a test writes behind the store's back. One, and kept: a
    /// pool per write would be a handful of file descriptors opened and closed
    /// for every clock a test moves, and thirty tests doing that at once run a
    /// machine out of them.
    pub(crate) db: sqlx::SqlitePool,
    /// The same instance the harness's own launcher drives its ACP runtime
    /// with (advisory-failure-diagnosis), for a test about its shutdown.
    pub failure_diagnosis: ariadne_daemon::failure_diagnosis::FailureDiagnosis,
    /// Runs beside the scheduler, and stops with this harness.
    _placer: Option<http::placer::Placer>,
}

/// Stop this test home's relays even when an assertion fails.
pub(crate) struct RelayCleanup(pub PathBuf);
impl Drop for RelayCleanup {
    fn drop(&mut self) {
        use std::io::{Read, Write};
        if let Ok(entries) = std::fs::read_dir(self.0.join("relays")) {
            for entry in entries
                .flatten()
                .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "sock"))
            {
                if let Ok(mut socket) = std::os::unix::net::UnixStream::connect(entry.path()) {
                    let _ = socket.set_read_timeout(Some(TIMEOUT));
                    let _ = socket.write_all(b"{\"type\":\"stop\"}\n");
                    let _ = socket.read_to_end(&mut Vec::new());
                }
            }
        }
        let _ = std::process::Command::new("tmux")
            .arg("-S")
            .arg(self.0.join("tmux.sock"))
            .arg("kill-server")
            .output();
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        // The next harness in this process replaces the global meter provider, and
        // dropping the old one runs its shutdown on that thread. Shut it down here,
        // off the test thread, so a test with two harnesses does not wait for it.
        let telemetry = self.telemetry.clone();
        std::thread::spawn(move || telemetry.shutdown());
    }
}

pub(crate) struct HarnessBuilder {
    session_place: Option<String>,
    herdr: Option<(PathBuf, std::ffi::OsString)>,
    home: Option<PathBuf>,
    scheduler: bool,
    spawns: bool,
    dies: bool,
    discover_agents: bool,
    second_agent: Option<String>,
    pub(crate) timeouts: Timeouts,
    failure_diagnosis_deadline: Option<Arc<Notify>>,
    path: std::ffi::OsString,
    index: String,
    installed: Vec<(String, PathBuf)>,
    archives: Arc<dyn ArchiveFetch>,
    archive_limits: ArchiveLimits,
    platform: String,
    gh_bin: Option<String>,
    ssh_bin: Option<String>,
    daemon_build: Option<ariadne_daemon::build::Build>,
    bus_capacity: Option<usize>,
    index_fetch: Option<Arc<dyn IndexFetch>>,
    host_load: Option<String>,
    database: Option<PathBuf>,
}

/// The pin the fixtures staff an agent on: a model of the registry agent the
/// harness registers. A model is required everywhere, so every seeded row
/// names one, and a test that cares which model it is names its own.
pub(crate) fn test_pin() -> AgentPin {
    AgentPin {
        model: format!("{STUB}:test-model"),
        effort: None,
    }
}

/// The platform that a harness installs for.
pub(crate) const PLATFORM: &str = "linux-x86_64";

/// An archive source for a test that installs nothing.
struct NoArchives;

impl ArchiveFetch for NoArchives {
    fn get<'a>(
        &'a self,
        url: &'a str,
    ) -> futures_util::future::BoxFuture<'a, anyhow::Result<ArchiveResponse>> {
        Box::pin(async move { anyhow::bail!("no archive at {url}") })
    }
}

/// Leave `id` of `index` as an earlier install did: its record, and a version
/// directory whose program is the stub in `stub`.
async fn install(store: &Store, home: &Path, index: &str, id: &str, stub: &Path) {
    let index: serde_json::Value = serde_json::from_str(index).unwrap();
    let agents = index["agents"].as_array().unwrap();
    let entry = agents.iter().find(|entry| entry["id"] == id).unwrap();
    let version = entry["version"].as_str().unwrap();
    acp::stub_at(stub).install_into(&home.join("agents").join(id).join(version));
    record_installed(store, entry).await;
}

/// Record the index entry `entry` as installed, with no files.
pub(crate) async fn record_installed(store: &Store, entry: &serde_json::Value) {
    let ways = &entry["distribution"];
    let (kind, way) = [
        ("binary", &ways["binary"][PLATFORM]),
        ("npx", &ways["npx"]),
        ("uvx", &ways["uvx"]),
    ]
    .into_iter()
    .find(|(_, way)| way.is_object())
    .unwrap_or(("binary", &serde_json::Value::Null));
    let or = |value: &serde_json::Value, empty: &str| match value.is_null() {
        true => empty.to_string(),
        false => value.to_string(),
    };
    store
        .put_installed_agent(&ariadne_store::InstalledAgent {
            id: entry["id"].as_str().unwrap().into(),
            version: entry["version"].as_str().unwrap().into(),
            kind: kind.into(),
            entry: entry.to_string(),
            program: "agent".into(),
            args: or(&way["args"], "[]"),
            env: or(&way["env"], "{}"),
            installed_at: String::new(),
        })
        .await
        .unwrap();
}

/// A daemon in a temporary directory, its registry holding the stub agent,
/// and no scheduler.
///
/// It has no agent of the ACP registry installed unless a test says so
/// ([`HarnessBuilder::installed`]), its platform is [`PLATFORM`] whatever
/// machine runs the tests, its `PATH` for a package runner is empty, and it
/// downloads nothing.
pub(crate) fn harness() -> HarnessBuilder {
    HarnessBuilder {
        session_place: None,
        herdr: None,
        home: None,
        scheduler: false,
        spawns: true,
        dies: false,
        discover_agents: false,
        second_agent: None,
        // A test that does not name the debounce itself must not pay its
        // production wait on every wake. The stub accepts a cancellation at
        // once, so tests that do not inspect the grace itself need not pay
        // the production five seconds to take an ending session down, nor
        // the production thirty for a task's last turn to end.
        // `forge_rate_limit.rs` sets its observable window itself.
        timeouts: Timeouts {
            cancel_grace: RUNS_OUT,
            turn_end_grace: RUNS_OUT,
            forge_wake_debounce: Duration::from_millis(1),
            // Only a test about the price fetch starts its loop.
            price_check: Duration::from_millis(10),
            ..Timeouts::default()
        },
        failure_diagnosis_deadline: None,
        path: std::ffi::OsString::new(),
        index: ariadne_daemon::acp_discovery::SHIPPED_INDEX.to_string(),
        installed: Vec::new(),
        archives: Arc::new(NoArchives),
        archive_limits: ArchiveLimits::default(),
        platform: PLATFORM.into(),
        gh_bin: None,
        ssh_bin: None,
        daemon_build: None,
        bus_capacity: None,
        index_fetch: None,
        host_load: None,
        database: None,
    }
}

impl HarnessBuilder {
    pub(crate) fn failure_diagnosis_deadline(mut self, deadline: Arc<Notify>) -> Self {
        self.failure_diagnosis_deadline = Some(deadline);
        self
    }

    pub(crate) fn session_place(mut self, place: &str) -> Self {
        self.session_place = Some(place.into());
        self
    }

    /// Look for herdr on this stand-in's socket and search path.
    pub(crate) fn herdr(mut self, herdr: &herdr::FakeHerdr) -> Self {
        self.herdr = Some((herdr.socket(), herdr.search_path()));
        self
    }

    /// Register the same stub command under a second agent id.
    pub(crate) fn second_agent(self) -> Self {
        self.second_agent_as("other")
    }

    /// Register the same stub command under the agent id `id` too.
    pub(crate) fn second_agent_as(mut self, id: &str) -> Self {
        self.second_agent = Some(id.to_string());
        self
    }
    /// Build the daemon around an already prepared home directory — a
    /// `config.toml` in it is read as `ariadned` would read it, its registry
    /// included.
    pub(crate) fn home(mut self, home: PathBuf) -> Self {
        self.home = Some(home);
        self
    }

    /// Start on a copy of the store at `path`, such as the one that
    /// [`release::Release::upgrade`] leaves, and not on the template.
    pub(crate) fn database(mut self, path: PathBuf) -> Self {
        self.database = Some(path);
        self
    }

    /// Run a real scheduler behind the router, as the daemon does. No sleep
    /// inhibition: nothing in a test runs long enough to matter.
    pub(crate) fn scheduler(mut self) -> Self {
        self.scheduler = true;
        self
    }

    /// A daemon that cannot start anything: the registry's stub agent names
    /// no executable, so every fresh session dies at the launch.
    pub(crate) fn cannot_spawn(mut self) -> Self {
        self.spawns = false;
        self
    }

    /// A daemon whose agent starts and exits at once: every launch works,
    /// and not one agent is ever heard from.
    pub(crate) fn dying_agent(mut self) -> Self {
        self.dies = true;
        self
    }

    /// Run ACP registry discovery while the harness starts, on a home of the
    /// test's own ([`Self::home`]). The harness's own home is always
    /// discovered — the daemon discovers its registry at every start, and a
    /// resume is gated on what discovery measured — with the stub probed
    /// until discovery accepts it and the probes' traffic dropped from its
    /// log.
    pub(crate) fn discover_agents(mut self) -> Self {
        self.discover_agents = true;
        self
    }

    /// Wait on agents as long as `timeouts` says, rather than as long as a
    /// daemon does: for a test about one of them running out ([`RUNS_OUT`]).
    pub(crate) fn timeouts(mut self, timeouts: Timeouts) -> Self {
        self.timeouts = timeouts;
        self
    }

    /// Fetch a registry index over `fetch` rather than real HTTPS: a
    /// stand-in that proves the download logic (the fallback on a failure,
    /// the keeping of an accepted document) without a socket of its own.
    pub(crate) fn index_fetch(mut self, fetch: Arc<dyn IndexFetch>) -> Self {
        self.index_fetch = Some(fetch);
        self
    }

    /// Find the package runners of an install on `path`.
    pub(crate) fn runners_on_path(mut self, path: impl Into<std::ffi::OsString>) -> Self {
        self.path = path.into();
        self
    }

    /// Start with `ids` of the index installed at the version of the index,
    /// each one running `stub`.
    pub(crate) fn installed(mut self, stub: &acp::StubAcpAgent, ids: &[&str]) -> Self {
        let home = Path::new(&stub.bin).parent().unwrap();
        self.installed
            .extend(ids.iter().map(|id| (id.to_string(), home.to_path_buf())));
        self
    }

    /// Download the archives of an install from `fetch`.
    pub(crate) fn archives(mut self, fetch: Arc<dyn ArchiveFetch>) -> Self {
        self.archives = fetch;
        self
    }

    pub(crate) fn archive_limits(mut self, limits: ArchiveLimits) -> Self {
        self.archive_limits = limits;
        self
    }

    /// Install for the platform `key` of the index.
    pub(crate) fn platform(mut self, key: &str) -> Self {
        self.platform = key.into();
        self
    }

    /// Read `index` as the registry index, rather than the snapshot Ariadne
    /// ships: for a test about what the mapping makes of an entry.
    pub(crate) fn acp_index(mut self, index: impl Into<String>) -> Self {
        self.index = index.into();
        self
    }

    /// Run `stub` as `gh` rather than whatever the machine running the
    /// tests has (forge-integration).
    pub(crate) fn forge_cli(mut self, stub: &forge::StubForgeCli) -> Self {
        self.gh_bin = Some(stub.gh.clone());
        self
    }

    /// Run `stub` as `ssh` rather than whatever the machine running the
    /// tests has (hosts).
    pub(crate) fn ssh(mut self, stub: &ssh::StubSsh) -> Self {
        self.ssh_bin = Some(stub.ssh.clone());
        self
    }

    /// Sample the machine at each `host_check`, as the daemon does, against
    /// the `[host_limits]` section `limits` (hosts). A harness of its own
    /// [`Self::home`] writes that section itself. Off by default: every
    /// sample publishes `host_updated`, and the machine running the tests
    /// can be over the default limits.
    pub(crate) fn host_load(mut self, limits: &str) -> Self {
        self.host_load = Some(limits.to_string());
        self
    }

    /// Record `build` as how the daemon was built, in place of what Cargo
    /// recorded for the test binary (hosts, "Daemon source of a release
    /// daemon").
    pub(crate) fn daemon_build(mut self, build: ariadne_daemon::build::Build) -> Self {
        self.daemon_build = Some(build);
        self
    }

    /// Buffer `capacity` events for each subscriber of the bus, so that a
    /// slow one lags.
    pub(crate) fn bus_capacity(mut self, capacity: usize) -> Self {
        self.bus_capacity = Some(capacity);
        self
    }

    async fn build(self) -> Harness {
        raise_open_file_limit();
        let dir = tempfile::tempdir().unwrap();
        let template = template_db().await;
        let db_path = dir.path().join("test.db");
        let source = self
            .database
            .unwrap_or_else(|| template.with_extension("harness.db"));
        std::fs::copy(source, &db_path).unwrap();
        let store = Store::open_prepared(&db_path).await.unwrap();
        let agent_dir = dir.path().join("agent");
        std::fs::create_dir_all(&agent_dir).unwrap();
        let mut agent_script = default_script();
        if matches!(self.session_place.as_deref(), Some("tmux" | "herdr")) {
            agent_script["relay_parent"] = serde_json::json!(true);
        }
        let agent = acp::stub_acp_agent(&agent_dir, agent_script);
        let own_home = self.home.is_none();
        let home = match self.home {
            Some(home) => home,
            None => {
                let home = dir.path().join("home");
                std::fs::create_dir_all(&home).unwrap();
                let command = match (self.spawns, self.dies) {
                    (false, _) => dir.path().join("no-such-agent").display().to_string(),
                    (true, true) => shared_script("#!/bin/sh\nexit 0\n").display().to_string(),
                    (true, false) => agent.bin.clone(),
                };
                let second = match &self.second_agent {
                    Some(id) => format!("[[acp_agents]]\nid = \"{id}\"\ncommand = [{command:?}]\n"),
                    None => String::new(),
                };
                let limits = match &self.host_load {
                    Some(limits) => format!("[host_limits]\n{limits}"),
                    None => String::new(),
                };
                std::fs::write(
                    home.join("config.toml"),
                    format!(
                        "[[acp_agents]]\nid = \"{STUB}\"\ncommand = [{command:?}]\n{second}{limits}"
                    ),
                )
                .unwrap();
                home
            }
        };
        // Host fixtures seed the settings database; config.toml never holds hosts.
        if let Ok(raw) = std::fs::read_to_string(home.join("host-fixture.toml")) {
            let fixture: ariadne_client::endpoint::FileConfig = toml::from_str(&raw).unwrap();
            for (name, host) in fixture.hosts.0 {
                store
                    .save_host(
                        &name,
                        Some(&host.endpoint),
                        host.remote.as_deref(),
                        None,
                        None,
                    )
                    .await
                    .unwrap();
            }
        }
        let mut config = Config::load(Some(home)).unwrap();
        config.native_home = dir.path().join("native-home");
        // A host clones with this home (hosts, "Clone of a missing
        // repository"). No clone reaches a real forge: a GitHub URL reads as a
        // bare repository under `forge/` of the harness, which
        // `Harness::forge_origin` makes.
        std::fs::create_dir_all(&config.native_home).unwrap();
        std::fs::write(
            config.native_home.join(".gitconfig"),
            format!(
                "[url \"{}/\"]\n\tinsteadOf = https://github.com/\n\tinsteadOf = git@github.com:\n\tinsteadOf = ssh://git@github.com/\n",
                dir.path().join("forge").display()
            ),
        )
        .unwrap();
        if !config.skills_dir.exists() {
            install_skills_template(&template, &config.skills_dir, &config.native_home);
        } else {
            ariadne_daemon::agents::sync_skills(&store, &config.skills_dir, &config.native_home)
                .await
                .unwrap();
        }
        if let Some(gh_bin) = self.gh_bin {
            config.gh_bin = Some(gh_bin);
        }
        if let Some(ssh_bin) = self.ssh_bin {
            config.ssh_bin = Some(ssh_bin);
        }
        if let Some(build) = self.daemon_build {
            config.build = build;
        }
        for (id, stub) in &self.installed {
            install(&store, &config.root, &self.index, id, stub).await;
        }
        // Installed before anything writes, exactly as the daemon does at
        // startup.
        let bus = ariadne_daemon::bus::start_with_capacity(
            store.clone(),
            self.bus_capacity.unwrap_or(1024),
        );
        let agent_registry = ariadne_daemon::acp_discovery::AgentRegistry::test_registry(
            &config.acp_agents,
            config.root.clone(),
            store.clone(),
            &self.path,
            &self.index,
        )
        .with_timeouts(self.timeouts)
        .with_archives(self.archives, self.archive_limits, &self.platform);
        let agent_registry = match self.index_fetch {
            Some(fetch) => agent_registry.with_index_fetch(fetch),
            None => agent_registry,
        }
        .with_events(bus.clone());
        let settle = own_home && self.spawns && !self.dies;
        if settle && !self.discover_agents {
            agent_registry.seed_default_stub().await;
        } else if self.discover_agents {
            agent_registry.discover().await;
        }
        agent_registry.start_set().await;
        let prices = ariadne_daemon::prices::Prices::load(&store, agent_registry.clone()).await;
        let ai_permissions = ariadne_daemon::ai_permissions::AiPermissions::new(
            store.clone(),
            bus.clone(),
            self.timeouts,
        );
        let exhausted_patterns = config.exhausted_patterns.clone();
        let config = Arc::new(config);
        let failure_diagnosis = ariadne_daemon::failure_diagnosis::FailureDiagnosis::new(
            config.clone(),
            ai_permissions.clone(),
            store.clone(),
            self.timeouts.failure_diagnosis_decision,
        );
        let failure_diagnosis = match self.failure_diagnosis_deadline {
            Some(deadline) => failure_diagnosis.with_manual_deadline(deadline),
            None => failure_diagnosis,
        };
        let mut acp = ariadne_daemon::acp::AcpRuntime::with_transcripts(
            store.clone(),
            self.timeouts,
            transcript_homes(dir.path()),
        )
        .with_places(
            config.root.clone(),
            std::path::PathBuf::from(env!("CARGO_BIN_EXE_ariadned")),
            Some(self.session_place.unwrap_or_else(|| "none".into())),
        );
        if let Some((socket, path)) = self.herdr {
            acp = acp.with_place_path(path).with_herdr_socket(socket);
        }
        let launcher = Arc::new(Launcher {
            forge_poll: Default::default(),
            cfg: config.clone(),
            store: store.clone(),
            git: GitManager,
            acp: acp
                .with_prices(prices.clone())
                .with_exhausted_patterns(exhausted_patterns)
                .with_portable_config(config.clone())
                .with_ai_permissions(ai_permissions.clone())
                .with_failure_diagnosis(failure_diagnosis.clone()),
            registry: agent_registry.clone(),
            branches: BranchWatchers::new(bus.clone()),
            live: ariadne_daemon::forge::live::LivePulls::default(),
            placements: Default::default(),
        });
        // As in the daemon, the machine is sampled before the scheduler starts.
        // Started by a test about the forwards or the sync: a harness runs
        // no `ssh` and pushes to no host.
        let hosts = ariadne_daemon::hosts::Hosts::new(
            launcher.cfg.clone(),
            store.clone(),
            bus.clone(),
            self.timeouts,
        )
        .await;
        if self.host_load.is_some() {
            hosts.start_load().await;
        }
        let sched = self
            .scheduler
            .then(|| scheduler::start(store.clone(), launcher.clone(), false, self.timeouts));
        let telemetry_path = dir.path().join("telemetry.db");
        std::fs::copy(template.with_extension("telemetry.db"), &telemetry_path).unwrap();
        let telemetry_store =
            ariadne_store::telemetry::TelemetryStore::open_prepared(&telemetry_path)
                .await
                .unwrap();
        let (telemetry, log_stream) = telemetry::init(telemetry_store.clone(), "test");
        ariadne_daemon::metrics::start([
            dir.path().join("test.db"),
            dir.path().join("telemetry.db"),
        ]);
        let forge_poll = ariadne_daemon::forge::poll::start(
            store.clone(),
            launcher.cfg.clone(),
            &bus,
            launcher.live.clone(),
            self.timeouts,
        );
        // Started by a test that binds a listener: a harness opens no tunnel.
        let tunnel = ariadne_daemon::forge::tunnel::Tunnel::new(
            store.clone(),
            launcher.cfg.clone(),
            bus.clone(),
            &forge_poll,
            self.timeouts,
        );
        if let Some(sched) = &sched {
            forge_poll.connect_scheduler(sched.clone());
        }
        let _ = launcher.forge_poll.set(forge_poll.clone());
        let state = AppState {
            tunnel,
            hosts,
            forge_poll,
            store: store.clone(),
            started_at: Instant::now(),
            started_at_utc: chrono::Utc::now(),
            launcher: launcher.clone(),
            sched_tx: sched.clone(),
            events: bus.clone(),
            telemetry_store: telemetry_store.clone(),
            log_stream: log_stream.clone(),
            prices,
            agent_registry,
            ai_permissions,
            reply_locks: Default::default(),
            base_fetches: ariadne_daemon::base_fetch::BaseFetches::new(
                self.timeouts.base_fetch_reuse,
            ),
            placement: Default::default(),
            source_posts: Default::default(),
            link: ariadne_daemon::link::Ring::start(store.clone(), &bus),
            closing: Default::default(),
            fleet: Arc::new(ariadne_daemon::fleet::FleetStates::open(&launcher.cfg.root)),
            trajectories: Default::default(),
            model_ranking: Default::default(),
        };
        // The scheduler asks it for the host of each task that names none.
        let placer = sched.is_some().then(|| http::placer::start(&state));
        // Lazy: most tests never write behind the store's back, and a
        // connection opened for every harness in every binary is a hundred
        // file descriptors a full run has no use for.
        let db = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect_lazy(&format!("sqlite://{}", db_path.display()))
            .unwrap();
        let h = Harness {
            router: http::router(state.clone()),
            state,
            store,
            launcher,
            bus,
            telemetry_store,
            telemetry,
            sched,
            agent,
            dir,
            timeouts: self.timeouts,
            db,
            failure_diagnosis,
            _placer: placer,
        };
        // A probe under full-suite load can run out its timeout: probe again
        // until the stub is accepted, so no test reads a timed-out snapshot.
        if settle && self.discover_agents {
            let deadline = Instant::now() + TIMEOUT;
            while !h.launcher.registry.agents().await.iter().any(|agent| {
                agent.id == STUB && agent.status == ariadne_api::agents::AcpAgentStatus::Ready
            }) {
                assert!(
                    Instant::now() < deadline,
                    "timed out waiting for discovery to accept the stub"
                );
                h.launcher.registry.refresh().await;
            }
            h.agent.clear_messages();
        }
        h
    }
}

/// A store at the current migrations, with the built-in skills and workflows
/// already seeded: a path to copy rather than a fresh database for every
/// harness to migrate and seed itself.
///
/// Built once and cached under the machine's temp directory, keyed by the
/// test binary's own path, size and modified time — not the path alone,
/// which a rebuild can leave unchanged (cargo names a test binary after its
/// unit's metadata, not its content, so an edit that does not change that
/// metadata reuses the old path with new bytes). A cache a rebuild cannot
/// invalidate would read stale migrations.
///
/// One process builds it; every other one polls the same exclusive `flock`,
/// non-blocking and on its own async side, until it gets the lock itself or
/// finds `path` already there — a blocking `flock` would park a real OS
/// thread for as long as the holder keeps it, uncancellable and still owed
/// by the runtime at shutdown. A builder that dies mid-build drops the lock
/// when its file descriptor closes, which the kernel guarantees happens
/// however the process ends — so a crash hands the lock on to the next
/// waiter rather than wedging it forever behind a claim nothing will ever
/// finish. The poll is itself bounded by [`TIMEOUT`], so a build that is
/// merely slow still surfaces as a named failure rather than an
/// unexplained hang.
async fn template_db() -> PathBuf {
    use std::hash::{Hash, Hasher};

    let exe = std::env::current_exe().unwrap();
    let exe_meta = std::fs::metadata(&exe).unwrap();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    exe.hash(&mut hasher);
    exe_meta.len().hash(&mut hasher);
    exe_meta.modified().unwrap().hash(&mut hasher);
    let dir = std::env::temp_dir().join("ariadne-test-store-template");
    std::fs::create_dir_all(&dir).unwrap();
    let key = format!("{:016x}", hasher.finish());
    let path = dir.join(format!("{key}.db"));
    if path.exists() {
        return path;
    }
    let lock_path = dir.join(format!("{key}.lock"));
    // Non-blocking and polled from the async side, not a blocking `flock`
    // handed to a blocking-pool thread: that thread would stay parked in
    // the syscall for as long as the holder keeps the lock, which a
    // `tokio::time::timeout` around the `JoinHandle` only stops *waiting*
    // on — it cannot cancel a thread already blocked in the kernel, so the
    // runtime would still hang at shutdown behind it. A failed attempt here
    // returns at once, so this helper's deadline is the only thing that
    // ever waits. `TemplateReady` distinguishes "stop waiting, nothing to
    // build" from "keep polling for the lock" without a second flag.
    let lock_file = match wait_for_template_lock(path.clone(), lock_path).await {
        TemplateLock::Acquired(lock_file) => lock_file,
        TemplateLock::TemplateReady => return path,
    };
    if !path.exists() {
        // Built aside and renamed, even under the lock: a reader that
        // raced the lock itself and lost only ever sees `path` once it is
        // the finished database, never a build the holder died in the
        // middle of — `rename` is the one step that cannot leave a half
        // state for `path.exists()` above to find on the next call.
        let partial = dir.join(format!("{key}.{}.db", std::process::id()));
        {
            let store = Store::open(&partial).await.unwrap();
            store.checkpoint().await.unwrap();
        }
        // Harness store template: the same migrated database plus the balanced
        // ranks every review and babysit test expects, built once instead of
        // written on every harness start.
        let harness_path = path.with_extension("harness.db");
        let harness_partial = dir.join(format!("{key}.{}.harness.db", std::process::id()));
        std::fs::copy(&partial, &harness_partial).unwrap();
        {
            let store = Store::open(&harness_partial).await.unwrap();
            store
                .set_model_ranks(&[
                    (
                        "stub:review-model",
                        Some(ariadne_core::models::ModelRank::Balanced),
                    ),
                    (
                        "stub:babysit-model",
                        Some(ariadne_core::models::ModelRank::Balanced),
                    ),
                ])
                .await
                .unwrap();
            store.checkpoint().await.unwrap();
        }
        std::fs::rename(&harness_partial, &harness_path).unwrap();
        let _ = std::fs::remove_file(harness_partial.with_extension("db-wal"));
        let _ = std::fs::remove_file(harness_partial.with_extension("db-shm"));

        // Telemetry store template: migrated once per test binary instead of
        // running migrations from scratch on every harness.
        let telemetry_path = path.with_extension("telemetry.db");
        let telemetry_partial = dir.join(format!("{key}.{}.telemetry.db", std::process::id()));
        {
            let telemetry = ariadne_store::telemetry::TelemetryStore::open(&telemetry_partial)
                .await
                .unwrap();
            telemetry.checkpoint().await.unwrap();
        }
        std::fs::rename(&telemetry_partial, &telemetry_path).unwrap();
        let _ = std::fs::remove_file(telemetry_partial.with_extension("db-wal"));
        let _ = std::fs::remove_file(telemetry_partial.with_extension("db-shm"));

        let skills_path = path.with_extension("skills");
        if !skills_path.exists() {
            let skills_partial = dir.join(format!("{key}.{}.skills", std::process::id()));
            let native_partial = dir.join(format!("{key}.{}.native", std::process::id()));
            let _ = std::fs::remove_dir_all(&skills_partial);
            let _ = std::fs::remove_dir_all(&native_partial);
            let store = Store::open_prepared(&harness_path).await.unwrap();
            ariadne_daemon::agents::sync_skills(&store, &skills_partial, &native_partial)
                .await
                .unwrap();
            let _ = std::fs::remove_dir_all(&native_partial);
            match std::fs::rename(&skills_partial, &skills_path) {
                Ok(()) => {}
                Err(_) if skills_path.exists() => {
                    let _ = std::fs::remove_dir_all(&skills_partial);
                }
                Err(e) => panic!("publishing the skills test template: {e}"),
            }
        }

        // Publish the git fixture first. A harness only sees the database
        // after this rename, so a process whose build raced this one cannot
        // start copying a repository before the template is complete.
        let git_template = prepare_git_repo_template(&dir, &key);
        prepare_git_remote_template(&dir, &key, &git_template);
        std::fs::rename(&partial, &path).unwrap();
        // The checkpoint above empties these rather than removing them;
        // `rename` only takes the main file, so the sidecars under the
        // partial's own name are cleaned up by hand.
        let _ = std::fs::remove_file(partial.with_extension("db-wal"));
        let _ = std::fs::remove_file(partial.with_extension("db-shm"));
    }
    drop(lock_file);
    path
}

/// The one real repository every [`Harness::git_repo`] starts from.
///
/// A test still gets a private copy — a branch, remote or worktree in one
/// cannot reach another — but the initial main/next history is made once per
/// test binary rather than by every harness. Its availability is coupled to
/// `template_db`'s publication above, which holds the same key and lock.
fn git_repo_template() -> PathBuf {
    use std::hash::{Hash, Hasher};

    let exe = std::env::current_exe().unwrap();
    let exe_meta = std::fs::metadata(&exe).unwrap();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    exe.hash(&mut hasher);
    exe_meta.len().hash(&mut hasher);
    exe_meta.modified().unwrap().hash(&mut hasher);
    let dir = std::env::temp_dir().join("ariadne-test-store-template");
    let key = format!("{:016x}", hasher.finish());
    prepare_git_repo_template(&dir, &key)
}

/// The bare origin copied for a forge fixture. It has the same initial
/// history as [`git_repo_template`], but every test still mutates its own
/// private copy through `push` and `ls-remote`.
fn git_remote_template() -> PathBuf {
    use std::hash::{Hash, Hasher};

    let exe = std::env::current_exe().unwrap();
    let exe_meta = std::fs::metadata(&exe).unwrap();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    exe.hash(&mut hasher);
    exe_meta.len().hash(&mut hasher);
    exe_meta.modified().unwrap().hash(&mut hasher);
    let dir = std::env::temp_dir().join("ariadne-test-store-template");
    let key = format!("{:016x}", hasher.finish());
    let repo = prepare_git_repo_template(&dir, &key);
    prepare_git_remote_template(&dir, &key, &repo)
}

/// Build the git template aside, then make it visible all at once.
fn prepare_git_repo_template(dir: &Path, key: &str) -> PathBuf {
    let path = dir.join(format!("{key}.git"));
    if path.exists() {
        return path;
    }
    std::fs::create_dir_all(dir).unwrap();
    let partial = dir.join(format!("{key}.{}.git", std::process::id()));
    let _ = std::fs::remove_dir_all(&partial);
    std::fs::create_dir_all(&partial).unwrap();
    sh(
        &partial,
        "git init -q -b main && echo v1 > file.txt && git add . && \
         git -c user.email=t@t -c user.name=t commit -qm init && \
         git checkout -q -b next && echo v2 > file.txt && git add . && \
         git -c user.email=t@t -c user.name=t commit -qm ahead && \
         git checkout -q main",
    );
    match std::fs::rename(&partial, &path) {
        Ok(()) => path,
        // A process that did not build the database can still get here after
        // an interrupted old cache build. Its complete template wins; ours
        // is discarded without exposing a partial directory to any reader.
        Err(_) if path.exists() => {
            let _ = std::fs::remove_dir_all(&partial);
            path
        }
        Err(e) => panic!("publishing the git test template: {e}"),
    }
}

/// Build the bare origin template aside, then make it visible all at once.
fn prepare_git_remote_template(dir: &Path, key: &str, repo: &Path) -> PathBuf {
    let path = dir.join(format!("{key}.remote.git"));
    if path.exists() {
        return path;
    }
    std::fs::create_dir_all(dir).unwrap();
    let partial = dir.join(format!("{key}.{}.remote.git", std::process::id()));
    let _ = std::fs::remove_dir_all(&partial);
    sh(
        dir,
        &format!(
            "git clone -q --bare '{}' '{}'",
            repo.display(),
            partial.display()
        ),
    );
    match std::fs::rename(&partial, &path) {
        Ok(()) => path,
        Err(_) if path.exists() => {
            let _ = std::fs::remove_dir_all(&partial);
            path
        }
        Err(e) => panic!("publishing the git remote test template: {e}"),
    }
}

/// Copy the pre-synced built-in skills template into `skills_dir` and link
/// each skill directory into `native_home/.claude/skills` and `.agents/skills`.
fn install_skills_template(template_db_path: &Path, skills_dir: &Path, native_home: &Path) {
    let template_skills = template_db_path.with_extension("skills");
    copy_tree(&template_skills, skills_dir);
    let canonical = std::fs::canonicalize(skills_dir).unwrap();
    let claude = native_home.join(".claude/skills");
    let agents = native_home.join(".agents/skills");
    std::fs::create_dir_all(&claude).unwrap();
    std::fs::create_dir_all(&agents).unwrap();
    for entry in std::fs::read_dir(&canonical).unwrap() {
        let entry = entry.unwrap();
        if !entry.file_type().unwrap().is_dir() {
            continue;
        }
        let name = entry.file_name();
        let target = canonical.join(&name);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&target, claude.join(&name)).unwrap();
            std::os::unix::fs::symlink(&target, agents.join(&name)).unwrap();
        }
    }
}

/// The template key shared by all per-binary test fixtures.
fn template_dir_and_key() -> (PathBuf, String) {
    use std::hash::{Hash, Hasher};

    let exe = std::env::current_exe().unwrap();
    let exe_meta = std::fs::metadata(&exe).unwrap();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    exe.hash(&mut hasher);
    exe_meta.len().hash(&mut hasher);
    exe_meta.modified().unwrap().hash(&mut hasher);
    let dir = std::env::temp_dir().join("ariadne-test-store-template");
    let key = format!("{:016x}", hasher.finish());
    (dir, key)
}

/// Publish the working tree, bare origin and head together so every reader
/// uses the same build, even when several nextest processes start at once.
fn pr_git_template(name: &str, build: impl FnOnce(&Path, &Path)) -> (PathBuf, PathBuf, String) {
    let (dir, key) = template_dir_and_key();
    let template = dir.join(format!("{key}.{name}"));
    if !template.is_dir() {
        std::fs::create_dir_all(&dir).unwrap();
        let partial = tempfile::tempdir_in(&dir).unwrap();
        let repo = partial.path().join("repo");
        let bare = partial.path().join("origin.git");
        copy_tree(&git_repo_template(), &repo);
        build(&repo, &bare);
        let head = sh(&repo, "git rev-parse fix");
        std::fs::write(partial.path().join("head"), head).unwrap();
        match std::fs::rename(partial.path(), &template) {
            Ok(()) => {}
            Err(_) if template.is_dir() => {}
            Err(e) => panic!("publishing the {name} git test template: {e}"),
        }
    }
    let head = std::fs::read_to_string(template.join("head")).unwrap();
    (
        template.join("repo"),
        template.join("origin.git"),
        head.trim().to_string(),
    )
}

/// Pre-built `(working_tree, bare_origin, fix_head)` for `pull_request_reviews`.
pub(crate) fn review_git_template() -> (PathBuf, PathBuf, String) {
    pr_git_template("review", |repo, bare| {
        sh(
            repo,
            &format!(
                "printf 'x\\n' > gone.txt && printf 'r\\n' > old.txt && git add gone.txt old.txt && \
                 git -c user.email=t@t -c user.name=t commit -qm gone && \
                 git checkout -q -b fix && printf 'a\\nb\\n' > a.txt && git rm -q gone.txt && git mv old.txt moved.txt && \
                 printf '\\0\\1' > img.bin && git add a.txt img.bin && \
                 git -c user.email=t@t -c user.name=t commit -qm a && git checkout -q main && \
                 git clone -q --bare . '{}' && \
                 git remote add origin https://github.com/acme/widgets.git",
                bare.display()
            ),
        );
    })
}

/// Pre-built `(working_tree, bare_origin, fix_head)` for `pull_request_babysit`.
pub(crate) fn babysit_git_template() -> (PathBuf, PathBuf, String) {
    pr_git_template("babysit", |repo, bare| {
        sh(
            repo,
            &format!(
                "git branch fix next && git clone -q --bare . '{}'",
                bare.display()
            ),
        );
    })
}

/// Copy the template's whole repository, including its `.git` directory.
pub(crate) fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let destination = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &destination);
        } else {
            std::fs::copy(entry.path(), destination).unwrap();
        }
    }
}

/// Try the process-wide template lock once, without parking a runtime thread.
///
/// The outer poll owns the wait. A completed template has priority over a
/// lock another process still holds, since the caller only needs its path.
fn template_lock_attempt(lock_path: &Path, path: &Path) -> Option<TemplateLock> {
    let lock_file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(lock_path)
        .unwrap();
    match rustix::fs::flock(
        &lock_file,
        rustix::fs::FlockOperation::NonBlockingLockExclusive,
    ) {
        Ok(()) => Some(TemplateLock::Acquired(lock_file)),
        Err(rustix::io::Errno::WOULDBLOCK) => path.exists().then_some(TemplateLock::TemplateReady),
        Err(e) => panic!("locking the template database build: {e}"),
    }
}

/// Poll for the process-wide template lock without parking a runtime thread.
async fn wait_for_template_lock(path: PathBuf, lock_path: PathBuf) -> TemplateLock {
    eventually_some(
        TIMEOUT,
        "another process's template database build",
        move || std::future::ready(template_lock_attempt(&lock_path, &path)),
    )
    .await
}

/// The two outcomes that end the template-lock poll.
enum TemplateLock {
    /// This process owns the lock and must build the database if it is absent.
    Acquired(std::fs::File),
    /// Another process published the complete database before this one locked.
    TemplateReady,
}

/// Where a harness's agents keep their transcripts: under its own
/// directory, so no test reads the transcripts of the machine it runs on.
fn transcript_homes(dir: &Path) -> TranscriptHomes {
    TranscriptHomes {
        codex: dir.join("codex"),
        claude: dir.join("claude"),
        opencode: dir.join("opencode"),
        antigravity: dir.join("antigravity"),
    }
}

impl IntoFuture for HarnessBuilder {
    type Output = Harness;
    type IntoFuture = Pin<Box<dyn Future<Output = Harness> + Send>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(self.build())
    }
}

/// The script the harness's own stub runs: [`acp::script`], with the stored
/// conversations the fixtures resume ([`Harness::make_resumable`]) and the
/// one its own sessions start under, so a resume of either loads.
fn default_script() -> serde_json::Value {
    let mut script = acp::script();
    script["stored_sessions"] = serde_json::json!(["uuid-1234", "stub-session"]);
    script
}

/// The open files this binary needs, asked for once before the first daemon
/// starts.
///
/// Every test here runs a daemon of its own — a store with its pools, stub
/// agents, a scheduler — and libtest runs as many at once as the machine has
/// cores. Sixteen of them want around three hundred descriptors between them,
/// where a shell's default soft limit is two hundred and fifty-six, and what
/// that shortfall looks like is not "too many open files" on the test that
/// happened to ask last: it is a store that cannot be opened, a connection
/// that spends its busy timeout retrying, and a suite that fails somewhere
/// else entirely.
///
/// So the process raises its own soft limit towards its hard one. A machine
/// that will not have it is left exactly as it was — this makes a run
/// reliable, it does not make one possible.
fn raise_open_file_limit() {
    use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};

    // Not the hard limit itself, which is "unlimited" on macOS where the
    // kernel refuses anything over `kern.maxfilesperproc`: a few thousand is
    // under every such cap and many times what a full run holds at once.
    const WANTED: u64 = 4_096;
    static ONCE: std::sync::Once = std::sync::Once::new();

    ONCE.call_once(|| {
        let limit = getrlimit(Resource::Nofile);
        if limit.current.is_some_and(|current| current >= WANTED) {
            return;
        }
        let _ = setrlimit(
            Resource::Nofile,
            Rlimit {
                current: Some(limit.maximum.map_or(WANTED, |max| max.min(WANTED))),
                maximum: limit.maximum,
            },
        );
    });
}

/// An executable holding `script`, written once for every test that asks for
/// the same text.
///
/// macOS checks a new executable before its first launch, one file at a
/// time, and each check takes about a quarter of a second. A script written
/// for each test made every test in a parallel run wait for the check of
/// every other test. One file for each text is checked once, and a symlink to
/// it is not checked again.
pub(crate) fn shared_script(script: &str) -> PathBuf {
    use std::hash::{Hash, Hasher};
    use std::os::unix::fs::PermissionsExt;

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    script.hash(&mut hasher);
    let name = format!("{:016x}", hasher.finish());
    let dir = std::env::temp_dir().join("ariadne-test-scripts");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(&name);
    if !path.exists() {
        // Tests run in processes of their own: write aside and rename, so no
        // test ever launches a file another test is still writing.
        let partial = dir.join(format!("{name}.{}", std::process::id()));
        std::fs::write(&partial, script).unwrap();
        std::fs::set_permissions(&partial, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::rename(&partial, &path).unwrap();
    }
    path
}

// -- the stub agent, from the test's side -------------------------------------

/// The agents of a task on `develop-review-land`, the default workflow of a
/// test repository, each one on `model`.
pub(crate) fn staffed(model: &str) -> serde_json::Value {
    serde_json::json!([{"step": "develop", "model": model}, {"step": "review", "model": model}])
}

impl Harness {
    /// Where this harness's agents keep their transcripts.
    pub(crate) fn transcript_homes(&self) -> TranscriptHomes {
        transcript_homes(self.dir.path())
    }

    pub(crate) fn at(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// Start the harness's stub agent under a session the test seeded, the
    /// way a launch would have: a live agent process the runtime owns, with
    /// no briefing to answer. Returns once the agent's session start has
    /// landed all the way through — not merely recorded as an event row, but
    /// read back with the status `ingest_event` writes last — so what the
    /// test writes to the row afterwards is not written over by the rest of
    /// the handshake still draining behind it.
    pub(crate) async fn agent_runs(&self, session: &AgentSession) {
        let agent_id = agent_of(&session.model).to_string();
        self.agent_runs_as(session, &agent_id).await;
    }

    /// Start the harness's stub as the registry agent named by `agent_id`,
    /// and wait for its `session_start` to land.
    ///
    /// `session_start`'s ingestion (`ingest_event`) makes up to six writes,
    /// in this order:
    ///
    /// 1. `create_event` — publishes `AgentEventCreated`. A different
    ///    variant; a `SessionUpdated` waiter never sees it.
    /// 2. `upsert_session_usage`, only where the payload carries
    ///    `ariadne_usage` — publishes `SessionUpdated`, but the row exactly
    ///    as it stood before this event: neither the clock (5) nor the
    ///    status (6) below have run yet.
    /// 3. `set_session_internal_id`, only the first time this session
    ///    reports an agent-internal id — same: published ahead of (5)
    ///    and (6).
    /// 4. `set_session_attention` / `clear_agent_attention` /
    ///    `clear_attention_after_idle`, only where this event's kind
    ///    raises or clears a reason — same again.
    /// 5. `touch_session` — moves the clock, and publishes with it; the
    ///    status has not written yet, so this still carries whatever the
    ///    row's status already was, live or not.
    /// 6. `set_session_status_if_live` — the status goes last; for
    ///    `session_start` that is always `Running` (`status_for_event`).
    ///    This is the first publish carrying both the clock (5) moved and
    ///    the status (6) decided.
    ///
    /// Waiting on `status == Running && last_activity_at != before` rejects
    /// every publish through (5): (1) is a different event kind outright,
    /// and (2)-(4) all still carry the clock unmoved, since `before` is
    /// read immediately ahead of anything this launch writes — including
    /// `set_session_launch` below, whose own publish is stamped `before`
    /// for the same reason. (5) does carry the moved clock, but only reads
    /// `Running` if the row already said so ahead of this launch, which is
    /// exactly what the assert below forecloses: without it, a session
    /// left `Running` from an earlier call would make (5) indistinguishable
    /// from (6), because (6) would then match no row (already `Running`)
    /// and never publish at all. Every caller already either starts a
    /// session fresh or calls `set_status(.., Idle)` before reusing one;
    /// this only turns that into something enforced rather than assumed.
    pub(crate) async fn agent_runs_as(&self, session: &AgentSession, agent_id: &str) {
        let repository_id = match (&session.task_id, &session.pull_request_id) {
            (Some(task), _) => self.store.get_task(task).await.unwrap().repo_id,
            (None, Some(pull)) => {
                self.store
                    .get_pull_request(pull)
                    .await
                    .unwrap()
                    .repository_id
            }
            (None, None) => panic!("the session names no task and no request"),
        };
        let cwd = session
            .worktree_path
            .as_deref()
            .map(PathBuf::from)
            .filter(|path| path.is_dir())
            .unwrap_or_else(|| self.dir.path().to_path_buf());
        let row = self.store.get_session(&session.id).await.unwrap();
        assert_ne!(
            row.status(),
            SessionStatus::Running,
            "agent_runs_as waits for session_start's own status write; \
             called on a session already Running, touch_session's publish \
             would carry that same status and be indistinguishable from it"
        );
        let before = row.last_activity_at;
        let mut rx = self.bus.subscribe();
        // Stamped on the row before the process starts, the way a real
        // launch stamps it (`Launcher::launch`): a session run a second time
        // this way is a relaunch in every way that matters, launch id
        // included, not just a fresh process under an id the row never
        // heard of.
        let launch_id = ariadne_core::id::new_id();
        self.store
            .set_session_launch(&session.id, &launch_id)
            .await
            .unwrap();
        self.launcher
            .acp
            .launch(AcpLaunch {
                session_id: session.id.clone(),
                launch_id,
                program: self.agent.bin.clone(),
                agent_id: agent_id.to_string(),
                args: Vec::new(),
                env: vec![("ARIADNE_SESSION_ID".into(), session.id.clone())],
                agent_env: Default::default(),
                gateway: None,
                cwd,
                config: LaunchConfig {
                    version: ariadne_core::acp::VERSION,
                    system_prompt: String::new(),
                    initial_prompt: None,
                    model: "test-model".into(),
                    effort: None,
                    resume_session_id: None,
                    mcp_servers: Vec::new(),
                    pin_required: false,
                },
                repository_id,
                repository_path: String::new(),
                permission_mode: PermissionMode::Auto,
                default_mode: false,
            })
            .await
            .unwrap();
        // Waited for on the stream rather than polled off the row: a session
        // that runs its whole scripted turn before this is ever polled is
        // not missed the way it would be by a poll of the row, since every
        // publish in between is queued for this subscription regardless of
        // how fast the next one follows. See the doc comment above for why
        // this predicate specifically, and not a looser one, is what it
        // waits for.
        next_event(&mut rx, |e| {
            matches!(&e.event, DomainEvent::SessionUpdated(s)
                if s.id == session.id
                    && s.status == SessionStatus::Running
                    && s.last_activity_at != before)
        })
        .await;
    }

    /// Whether the runtime still owns an agent process for this session.
    pub(crate) fn agent_is_running(&self, session: &AgentSession) -> bool {
        self.launcher.acp.is_running(&session.id)
    }

    /// Every prompt the harness's stub agent was handed for this session, in
    /// order, as the agent read it.
    pub(crate) fn prompts_to(&self, session: &AgentSession) -> Vec<String> {
        self.agent.prompts_for(&session.id)
    }

    /// Whether this session's agent has been nudged, and has already turned
    /// that nudge's own turn over: the prompt recorded is only what the stub
    /// was handed, and a test that writes over the session right after can
    /// still be caught by that turn's own later reports landing — the same
    /// gap `agent_runs` closes for the first turn a session ever runs.
    pub(crate) async fn nudged(&self, session: &AgentSession) -> bool {
        !self.prompts_to(session).is_empty()
            && self.session_status(session).await == SessionStatus::Idle
    }

    /// Every prompt this session's agent was handed since its launch, as one
    /// text: what a delivery to it is read back from.
    pub(crate) fn prompted(&self, session: &AgentSession) -> String {
        self.prompts_to(session).join("\n\n")
    }

    /// Everything this session's agent was told: the system prompt and the
    /// briefing of its last launch, and every prompt the harness's stub was
    /// sent for it since — whichever way a briefing travelled, a relaunch or
    /// a prompt to an agent already up.
    pub(crate) fn told(&self, session_id: &str) -> String {
        let prompts = self.agent.prompts_for(session_id);
        let mut told = Vec::new();
        if let Some(launch) = self.launch_file(session_id) {
            told.push(launch.system_prompt);
            // The launch file's instruction and the first `session/prompt`
            // are one delivery, not two: the runtime sends the instruction
            // as the turn that opens the session. Counted from both, a
            // briefing reads as having reached the agent twice — and only
            // once the agent has got as far as recording it, which is a race
            // on the agent rather than on what it was told.
            if let Some(initial) = launch.initial_prompt
                && !prompts.iter().any(|prompt| prompt.contains(&initial))
            {
                told.push(initial);
            }
        }
        told.extend(prompts);
        told.join("\n\n")
    }

    /// The launch file the adapter last wrote for this session: what its
    /// agent was told, pinned to and connected to.
    pub(crate) fn launch_file(&self, session_id: &str) -> Option<LaunchConfig> {
        let path = self.launcher.cfg.run_dir.join(session_id).join("acp.json");
        serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
    }
}

// -- seeding ----------------------------------------------------------------

/// One parent with one subtask, the repository behind them, and the agents
/// staffed on the subtask: one per column of its workflow, in column order.
///
/// The orchestrator is not among them: it is the agent of the one step of the
/// parent.
pub(crate) struct Cast {
    pub parent: Task,
    pub task: Task,
    pub repo: Repository,
    /// The agents of the task, one per column, in column order.
    pub agents: Vec<TaskAgent>,
}

impl Cast {
    /// The agent of the first column, which writes the change.
    pub(crate) fn develop(&self) -> &TaskAgent {
        &self.agents[0]
    }

    /// The agent of the second column, which reviews it.
    pub(crate) fn review(&self) -> &TaskAgent {
        &self.agents[1]
    }

    /// The agent of the column `step`: for the last column of the built-in
    /// workflow, which runs in the develop session, the develop agent.
    pub(crate) fn agent(&self, step: &str) -> &TaskAgent {
        self.agents
            .iter()
            .find(|a| a.step == step)
            .or_else(|| {
                (step == "land")
                    .then(|| self.agents.iter().find(|a| a.step == "develop"))
                    .flatten()
            })
            .unwrap_or_else(|| panic!("the task has no agent on column {step}"))
    }
}

/// The agent that works column `step`. The last column of the built-in
/// workflow, `land`, runs in the develop session and has no agent
/// of its own, so it reads as the develop agent.
pub(crate) fn agent_on(agents: Vec<TaskAgent>, step: &str) -> Option<TaskAgent> {
    let fallback = (step == "land")
        .then(|| agents.iter().find(|a| a.step == "develop").cloned())
        .flatten();
    agents.into_iter().find(|a| a.step == step).or(fallback)
}

/// A bare remote for `repo` named `origin`, and a forge row the daemon can
/// call `gh` through — independent of the real git remote, since the CLI is
/// stubbed and only the push and `ls-remote` the daemon runs need to be real.
/// The integration is on: a landing step keeps the request it opens, and the
/// integration is what reads it for the agent (workflows).
pub(crate) async fn with_forge(h: &Harness, repo: &Repository) {
    with_forge_enabled(h, repo, true).await
}

pub(crate) async fn with_forge_enabled(h: &Harness, repo: &Repository, enabled: bool) {
    let remote = h.at("remote.git");
    copy_tree(&git_remote_template(), &remote);
    sh(
        Path::new(&repo.path),
        &format!("git remote add origin '{}'", remote.display()),
    );
    h.store
        .set_forge_integration(SetForgeIntegration {
            repository_id: repo.id.clone(),
            kind: ForgeKind::Github,
            host: "github.com".into(),
            owner: "acme".into(),
            name: "widgets".into(),
            remote: "origin".into(),
            enabled,
            login: enabled.then(|| "me".into()),
            webhook_enabled: true,
            poll_interval_minutes: None,
        })
        .await
        .unwrap();
}

impl Harness {
    /// The bare repository a clone of `https://github.com/<owner_name>.git`
    /// on this harness reads, with the history of [`Self::git_repo`].
    pub(crate) fn forge_origin(&self, owner_name: &str) -> PathBuf {
        let origin = self.at(&format!("forge/{owner_name}.git"));
        std::fs::create_dir_all(origin.parent().unwrap()).unwrap();
        copy_tree(&git_remote_template(), &origin);
        origin
    }

    /// A toy git repo under the harness directory: `main` at one commit, and a
    /// `next` branch one commit ahead of it, checked out on `main`.
    pub(crate) fn git_repo(&self, name: &str) -> PathBuf {
        let repo = self.at(name);
        copy_tree(&git_repo_template(), &repo);
        repo
    }

    /// A registered repository at `path`, on `develop-review-land`: a
    /// directory that exists, since an orchestrator is started in it, but only
    /// the tests that start a column's agent ever have git look at it.
    ///
    /// The default of a new repository is `specification`, which takes four
    /// agents. The tests of one task need the three steps of the small
    /// workflow, so the harness names it. A test of the default registers its repository itself.
    pub(crate) async fn repository(&self, path: &Path) -> Repository {
        std::fs::create_dir_all(path).unwrap();
        self.store
            .create_repository(NewRepository {
                auto_merge: None,
                landing: None,
                specification: None,
                default_workflow: Some("develop-review-land".into()),
                path: path.display().to_string(),
                base_branch: "main".into(),
                description: None,
                permission_mode: None,
            })
            .await
            .unwrap()
    }

    /// Make each task that the repository gets from here on land by a request.
    pub(crate) async fn land_by_request(&self, repo_id: &str) {
        self.store
            .update_repository(
                repo_id,
                RepositoryUpdate {
                    landing: Some(Landing::Pr),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
    }

    /// Let the subtask `id` land by a request, as the upgrade leaves the task of
    /// a goal whose repository lands so: a subtask of this release lands on the
    /// branch of its parent.
    pub(crate) async fn task_lands_by_request(&self, id: &str) {
        sqlx::query("UPDATE tasks SET landing = 'pr' WHERE id = ?")
            .bind(id)
            .execute(&self.db)
            .await
            .unwrap();
    }

    /// Set how a repository's sessions answer their permission requests.
    pub(crate) async fn set_permission_mode(&self, repo: &Repository, mode: PermissionMode) {
        self.store
            .update_repository(
                &repo.id,
                RepositoryUpdate {
                    auto_merge: None,
                    landing: None,
                    specification: None,
                    permission_mode: Some(mode),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
    }

    /// A parent on its one step `plan`, whose agent has still to pass it, on a
    /// repository of its own. Each subtask runs the repository's default
    /// workflow.
    pub(crate) async fn parent(&self) -> (Task, Repository) {
        let repo = self.repository(&self.at("repo")).await;
        let parent = self.parent_on(&repo, test_pin()).await;
        (parent, repo)
    }

    /// The same on `repo`, with its orchestrator on `pin`.
    pub(crate) async fn parent_on(&self, repo: &Repository, pin: AgentPin) -> Task {
        self.parent_running(repo, pin, None).await
    }

    /// The same, where each subtask runs the named workflow: None is the
    /// default of the repository.
    pub(crate) async fn parent_running(
        &self,
        repo: &Repository,
        pin: AgentPin,
        workflow: Option<&str>,
    ) -> Task {
        self.make_parent(NewStandaloneTask {
            repo_id: repo.id.clone(),
            title: "Ship the UI".into(),
            description: "desc".into(),
            workflow: workflow.map(str::to_string),
            agents: vec![NewTaskAgent::new("plan", Vec::<String>::new(), pin)],
            base_branch: None,
            issue_url: None,
        })
        .await
    }

    /// The same on the named base `base`, which each subtask lands on too.
    pub(crate) async fn parent_on_base(
        &self,
        repo: &Repository,
        workflow: Option<&str>,
        base: &str,
    ) -> Task {
        self.make_parent(NewStandaloneTask {
            repo_id: repo.id.clone(),
            title: "Ship the UI".into(),
            description: "desc".into(),
            workflow: workflow.map(str::to_string),
            agents: vec![NewTaskAgent::new("plan", Vec::<String>::new(), test_pin())],
            base_branch: Some(base.into()),
            issue_url: None,
        })
        .await
    }

    /// The parent that `body`, a body of `POST /v1/tasks`, asks for, as the
    /// route of the task answers it. Its one agent is the orchestrator, and
    /// `workflow` names the one that each subtask runs.
    pub(crate) async fn create_parent<T: DeserializeOwned>(&self, body: serde_json::Value) -> T {
        let text = |value: &serde_json::Value| value.as_str().map(str::to_string);
        let pin = AgentPin {
            model: text(&body["agents"][0]["model"]).unwrap(),
            effort: text(&body["agents"][0]["effort"]),
        };
        let parent = self
            .make_parent(NewStandaloneTask {
                repo_id: text(&body["repo_id"]).unwrap(),
                title: text(&body["title"]).unwrap_or_default(),
                description: text(&body["description"]).unwrap_or_default(),
                workflow: text(&body["workflow"]),
                agents: vec![NewTaskAgent::new("plan", Vec::<String>::new(), pin)],
                base_branch: text(&body["base_branch"]),
                issue_url: text(&body["issue_url"]),
            })
            .await;
        if self.sched.is_some() {
            self.notify(&parent.id);
        }
        self.get(&format!("/v1/tasks/{}", parent.id)).await
    }

    /// A parent in the shape that the upgrade gives one
    /// (goal-and-task-lifecycle, "Goal at the upgrade"): one fan-out step,
    /// and no branch of its own, so that a subtask lands on the base branch
    /// of the repository. `new.workflow` names the one that each subtask runs.
    async fn make_parent(&self, mut new: NewStandaloneTask) -> Task {
        let workflow = match new.workflow.take() {
            Some(workflow) => workflow,
            None => {
                let repo = self.store.get_repository(&new.repo_id).await.unwrap();
                repo.default_workflow
            }
        };
        let around = format!("around-{workflow}");
        if self.store.get_workflow(&around).await.is_err() {
            self.store
                .create_workflow(NewWorkflow {
                    name: around.clone(),
                    document: format!(
                        "name: {around}\nsteps:\n  - id: plan\n    title: Plan\n    \
                         skills: [orchestration]\n    subflow:\n      - include: {workflow}\n"
                    ),
                })
                .await
                .unwrap();
        }
        new.workflow = Some(around.clone());
        let task = self.store.create_standalone_task(new).await.unwrap();
        self.store.delete_workflow(&around).await.unwrap();
        // The bus has read the row of the create before the rest of it is
        // written behind the store's back.
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "BEGIN IMMEDIATE;
             UPDATE tasks SET status = 'in_progress', step = 'plan', branch = '' WHERE id = '{id}';
             UPDATE task_workflows SET workflow = 'plan-build' WHERE task_id = '{id}';
             INSERT INTO task_transitions
                 (id, task_id, from_status, to_status, actor, reason, created_at, to_step)
             VALUES ('{entry}', '{id}', 'ready', 'in_progress', 'daemon',
                     'The task starts.', '{at}', 'plan');
             COMMIT;",
            id = task.id,
            entry = ariadne_core::id::new_id(),
            at = task.created_at,
        )))
        .execute(&self.db)
        .await
        .unwrap();
        self.store.get_task(&task.id).await.unwrap()
    }

    /// A task with no workflow as an earlier release created it from the body
    /// of `POST /v1/tasks`, and as the route of the task answers it. No route
    /// creates one any more (workflows, "Task with no workflow").
    pub(crate) async fn create_workflowless_task<T: serde::de::DeserializeOwned>(
        &self,
        body: serde_json::Value,
    ) -> T {
        let text = |value: &serde_json::Value| value.as_str().map(str::to_string);
        let agent = &body["agents"][0];
        let skills: Vec<String> = agent["skills"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(text)
            .collect();
        let pin = AgentPin {
            model: text(&agent["model"]).unwrap(),
            effort: text(&agent["effort"]),
        };
        let task = self
            .store
            .create_standalone_task(ariadne_store::NewStandaloneTask {
                repo_id: text(&body["repo_id"]).unwrap(),
                title: text(&body["title"]).unwrap_or_default(),
                description: text(&body["description"]).unwrap_or_default(),
                workflow: None,
                agents: vec![NewTaskAgent::new("", skills, pin)],
                base_branch: text(&body["base_branch"]),
                issue_url: None,
            })
            .await
            .unwrap();
        if self.sched.is_some() {
            self.notify(&task.id);
        }
        self.get(&format!("/v1/tasks/{}", task.id)).await
    }

    /// Set up a task that kept its own repository through an upgrade.
    /// Call before the task can start or be sent to a host.
    pub(crate) async fn legacy_task_repository(&self, task_id: &str, repo_id: &str) -> Task {
        sqlx::query("UPDATE tasks SET repo_id = ? WHERE id = ?")
            .bind(repo_id)
            .bind(task_id)
            .execute(&self.db)
            .await
            .unwrap();
        self.store.get_task(task_id).await.unwrap()
    }

    /// A subtask of `parent`, staffed with one agent per column of its
    /// workflow, each on the column's own skills and on `pin`.
    pub(crate) async fn task_on(
        &self,
        parent: &Task,
        repo: &Repository,
        title: &str,
        pin: AgentPin,
    ) -> Task {
        self.task_after(parent, repo, title, pin, &[]).await
    }

    /// The same, which starts after each task of `depends_on`.
    pub(crate) async fn task_after(
        &self,
        parent: &Task,
        repo: &Repository,
        title: &str,
        pin: AgentPin,
        depends_on: &[&Task],
    ) -> Task {
        let steps = self.subflow(parent).await;
        let agents = ariadne_store::agent_parts(&steps)
            .filter(|step| step.session.is_none())
            .map(|step| NewTaskAgent::new(&step.id, Vec::<String>::new(), pin.clone()))
            .collect();
        let task = self
            .store
            .create_subtask(NewSubtask {
                parent_id: parent.id.clone(),
                parent_step: None,
                title: title.into(),
                description: "do things".into(),
                agents,
                depends_on: depends_on.iter().map(|task| task.id.clone()).collect(),
                unplaced: false,
            })
            .await
            .unwrap();
        // The upgrade gives a task of a goal the landing of its repository.
        let repo = self.store.get_repository(&repo.id).await.unwrap();
        if repo.landing == Landing::Pr.as_str() {
            self.task_lands_by_request(&task.id).await;
            for agent in self.store.list_task_agents(&task.id).await.unwrap() {
                let step = steps.iter().find(|step| step.id == agent.step).unwrap();
                let skills = ariadne_store::staffed_skills(&steps, step, Landing::Pr, vec![]);
                let skills = skills.unwrap();
                self.store
                    .set_agent_skills(&agent.id, &skills)
                    .await
                    .unwrap();
            }
        }
        if task.repo_id != repo.id {
            return self.legacy_task_repository(&task.id, &repo.id).await;
        }
        self.store.get_task(&task.id).await.unwrap()
    }

    /// The steps that each subtask of `parent` runs.
    pub(crate) async fn subflow(&self, parent: &Task) -> Vec<ariadne_store::TaskStep> {
        let mut steps = self.store.task_steps(parent).await.unwrap();
        steps.remove(0).subflow.expect("the step has a subflow")
    }

    /// A parent with no subtask: nothing but its orchestrator is under
    /// reconciliation.
    pub(crate) async fn planning_parent(&self) -> Task {
        let (parent, _repo) = self.parent().await;
        parent
    }

    /// A parent on its step `plan` with one subtask, and the agents staffed
    /// on that subtask: the shape most tests start from.
    pub(crate) async fn cast(&self) -> Cast {
        self.cast_pinned(&test_pin().model).await
    }

    /// The same on another model: what the agents run on is what they were
    /// pinned to when they were created.
    pub(crate) async fn cast_pinned(&self, model: &str) -> Cast {
        let pin = AgentPin {
            model: model.to_string(),
            effort: None,
        };
        self.cast_of(pin, Landing::Merge).await
    }

    async fn cast_of(&self, pin: AgentPin, landing: Landing) -> Cast {
        let mut repo = self.repository(&self.at("repo")).await;
        if landing == Landing::Pr {
            self.land_by_request(&repo.id).await;
            repo = self.store.get_repository(&repo.id).await.unwrap();
        }
        let parent = self.parent_on(&repo, pin.clone()).await;
        let task = self.task_on(&parent, &repo, "task", pin).await;
        let agents = self.store.list_task_agents(&task.id).await.unwrap();
        Cast {
            parent,
            task,
            repo,
            agents,
        }
    }

    /// Move a staffed agent onto another model, which is what a `PATCH
    /// /v1/tasks/{id}` from the UI amounts to.
    pub(crate) async fn move_agent(&self, agent_id: &str, model: &str) {
        let pin = AgentPin {
            model: model.to_string(),
            effort: None,
        };
        self.store.set_agent_pin(agent_id, &pin).await.unwrap();
    }

    /// The same, where the orchestrator passed its step: a subtask starts only
    /// then.
    ///
    /// Returns only once the bus has published every seeding change — the pump
    /// preserves commit order, so seeing the last one means the earlier ones
    /// are out too — so a stream opened afterwards sees nothing but what the
    /// test itself does.
    pub(crate) async fn active_cast(&self) -> Cast {
        self.active_cast_landing(Landing::Merge).await
    }

    /// The same, on a task that lands as `landing` says.
    pub(crate) async fn active_cast_landing(&self, landing: Landing) -> Cast {
        let mut rx = self.bus.subscribe();
        let mut cast = self.cast_of(test_pin(), landing).await;
        cast.parent = self.activate(&cast.parent).await;
        next_event(&mut rx, |e| {
            matches!(&e.event, DomainEvent::TaskUpdated(updated)
                if updated.task.id == cast.parent.id
                    && updated.task.wait == Some(TaskWait::Subtasks))
        })
        .await;
        cast
    }

    /// The orchestrator passed the step of `parent`, which then waits for its
    /// subtasks. Wakes a harness built with [`HarnessBuilder::scheduler`]
    /// about each subtask. A parent with no subtask gets the wait alone: the
    /// pass of its step would end it. A scheduler ends such a wait too, so
    /// there a failed subtask that nobody answers for keeps the step open.
    pub(crate) async fn activate(&self, parent: &Task) -> Task {
        if self.sched.is_some() && self.store.subtasks(&parent.id).await.unwrap().is_empty() {
            let repo = self.store.get_repository(&parent.repo_id).await.unwrap();
            let open = self
                .task_on(parent, &repo, "Keeps the step open", test_pin())
                .await;
            let failed = TaskStatus::Failed;
            self.store
                .transition_task(&open.id, failed, Actor::Daemon, None, None)
                .await
                .unwrap();
            self.store
                .set_task_orchestrator_given_up(&parent.id, false)
                .await
                .unwrap();
        }
        let subtasks = self.store.subtasks(&parent.id).await.unwrap();
        if subtasks.is_empty() {
            sqlx::query("UPDATE tasks SET wait = 'subtasks' WHERE id = ?")
                .bind(&parent.id)
                .execute(&self.db)
                .await
                .unwrap();
            return self.store.get_task(&parent.id).await.unwrap();
        }
        let parent = self
            .store
            .pass_fan_out_step(&parent.id, "plan", "The work is split.")
            .await
            .unwrap();
        if self.sched.is_some() {
            for task in subtasks {
                self.notify(&task.id);
            }
        }
        parent
    }

    /// The user cancels the task `id`, and each open subtask below it.
    pub(crate) async fn cancel(&self, id: &str) {
        self.store
            .transition_task(id, TaskStatus::Cancelled, Actor::User, None, None)
            .await
            .unwrap();
    }

    /// A session of `seat`, as the launcher would have created it — a row,
    /// with no agent process under it until [`Self::agent_runs`] starts one.
    pub(crate) async fn session(&self, task: &Task, seat: Seat, agent_id: &str) -> AgentSession {
        // A tree of its own per session, really there: what a resume comes
        // back in, and what a test can take away to see what happens when it
        // is not.
        let worktree = self.at(&format!("wt-{}", &agent_id[agent_id.len() - 4..]));
        std::fs::create_dir_all(&worktree).unwrap();
        self.store
            .create_session(NewSession {
                task_id: Some(task.id.clone()),
                seat: Some(seat),
                task_agent_id: Some(agent_id.to_string()),
                model: test_pin().model,
                effort: None,
                worktree_path: Some(worktree.display().to_string()),
                pull_request_id: None,
            })
            .await
            .unwrap()
    }

    /// The session of a column's agent on `task`: a row, with no agent
    /// process under it until [`Self::agent_runs`] starts one.
    pub(crate) async fn agent_session(&self, cast: &Cast, step: &str) -> AgentSession {
        self.session(&cast.task, Seat::Agent, &cast.agent(step).id)
            .await
    }

    /// An orchestrator session on a parent of its own, on a repository named
    /// after `name`: the least a test that only cares about one session
    /// needs, and two names for two of them.
    pub(crate) async fn lone_session(&self, name: &str) -> AgentSession {
        let repo = self.repository(&self.at(&format!("repo-{name}"))).await;
        let parent = self.parent_on(&repo, test_pin()).await;
        self.orchestrator_session(&parent).await
    }

    /// A session of the orchestrator of `parent`: of the agent of its step.
    pub(crate) async fn orchestrator_session(&self, parent: &Task) -> AgentSession {
        let agents = self.store.list_task_agents(&parent.id).await.unwrap();
        self.session(parent, Seat::Orchestrator, &agents[0].id)
            .await
    }

    /// Start the orchestrator of `parent`, the way the scheduler starts the
    /// agent of its step, and give it a first turn.
    pub(crate) async fn start_orchestrator(&self, parent: &Task) -> anyhow::Result<AgentSession> {
        let agents = self.store.list_task_agents(&parent.id).await.unwrap();
        let session = self.launcher.start_step_agent(parent, &agents[0]).await?;
        self.launcher
            .acp
            .send_prompt(&session.id, "Split the work.".into())?;
        Ok(session)
    }

    /// Take the agent of one column off a task, the way a database written
    /// before workflows leaves a column of a migrated task with none (0023).
    /// Straight SQL: the store refuses an edit that leaves a column out,
    /// which is the point — it is the state the daemon has to
    /// cope with, not one it is asked to produce.
    pub(crate) async fn unstaff_column(&self, task: &Task, step: &str) {
        sqlx::query("DELETE FROM task_agents WHERE task_id = ? AND step = ?")
            .bind(&task.id)
            .bind(step)
            .execute(&self.db)
            .await
            .unwrap();
    }

    /// Drop the stored events of a session's tool calls, the way a pruned
    /// history leaves a step that a client still holds with nothing behind
    /// it. Straight SQL: no route removes a stored event.
    pub(crate) async fn forget_tool_calls(&self, session_id: &str) {
        sqlx::query(
            "DELETE FROM agent_events WHERE session_id = ? AND kind IN \
             ('pre_tool_use', 'tool_call_update', 'post_tool_use', 'tool_call_abandoned')",
        )
        .bind(session_id)
        .execute(&self.db)
        .await
        .unwrap();
    }

    /// Stage a skill this release no longer ships, staffed on `agent_id`.
    /// Straight SQL: `set_agent_skills` refuses a name nothing answers to, so
    /// the only way to reach the state an old database carries — a staffing
    /// on a skill the catalog has since dropped — is to write the rows a
    /// database of that era would already hold. Synced afterward, the way a
    /// real daemon syncs the home copy on every start.
    pub(crate) async fn stage_dropped_skill(&self, agent_id: &str, name: &str, ordinal: i64) {
        sqlx::query(
            "INSERT INTO skills (name, document, builtin, created_at, updated_at)
             VALUES (?, NULL, 1, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
        )
        .bind(name)
        .execute(&self.db)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO task_agent_skills (agent_id, skill_name, ordinal) VALUES (?, ?, ?)",
        )
        .bind(agent_id)
        .bind(name)
        .bind(ordinal)
        .execute(&self.db)
        .await
        .unwrap();
        ariadne_daemon::agents::sync_skills(
            &self.store,
            &self.launcher.cfg.skills_dir,
            &self.launcher.cfg.native_home,
        )
        .await
        .unwrap();
    }

    /// Export telemetry now, off this test's runtime thread: a flush
    /// blocks its caller until the exporter has written. This leaves the
    /// runtime thread free to run other tasks while the export completes.
    pub(crate) async fn flush_telemetry(&self) {
        let telemetry = self.telemetry.clone();
        tokio::task::spawn_blocking(move || telemetry.flush())
            .await
            .unwrap();
    }

    /// The value of metric `name` summed over every series whose labels hold
    /// each of `labels`, as the daemon's meter reports it once flushed into
    /// the telemetry store: the newest sample of each series, 0 where none
    /// matches. A histogram is read by its `_count` or `_sum` series.
    pub(crate) async fn metric(&self, name: &str, labels: &[(&str, &str)]) -> f64 {
        self.flush_telemetry().await;
        let mut total = 0.0;
        for series in self.telemetry_store.list_series(&[]).await.unwrap() {
            if series.name != name
                || !labels
                    .iter()
                    .all(|(key, value)| series.labels[*key].as_str() == Some(*value))
            {
                continue;
            }
            let samples = self
                .telemetry_store
                .read_samples(
                    &series.id,
                    ariadne_store::telemetry::TimeRange {
                        since: "2000-01-01T00:00:00Z".into(),
                        until: "2999-01-01T00:00:00Z".into(),
                    },
                )
                .await
                .unwrap();
            total += samples.last().map_or(0.0, |sample| sample.value);
        }
        total
    }

    /// Every label set metric `name` was recorded under, once flushed.
    pub(crate) async fn metric_labels(&self, name: &str) -> Vec<serde_json::Value> {
        self.flush_telemetry().await;
        self.telemetry_store
            .list_series(&[])
            .await
            .unwrap()
            .into_iter()
            .filter(|series| series.name == name)
            .map(|series| series.labels)
            .collect()
    }

    /// A task whose first column's agent has already run once: a worktree on
    /// disk, an agent conversation to resume, and no agent left running.
    /// What the launcher relaunches when the task comes back to the column.
    pub(crate) async fn resumable_agent(&self) -> (Cast, AgentSession) {
        let cast = self.cast().await;
        let session = self.agent_session(&cast, "develop").await;
        self.make_resumable(&cast.task, &session).await;
        self.set_status(&session, SessionStatus::Exited).await;
        (cast, session)
    }

    /// What a relaunch needs to find: an agent conversation to resume and a
    /// tree to resume it in.
    pub(crate) async fn make_resumable(&self, task: &Task, session: &AgentSession) {
        let worktree = session.worktree_path.clone().expect("a session worktree");
        std::fs::create_dir_all(&worktree).unwrap();
        self.store
            .set_task_worktree(&task.id, Some(&worktree))
            .await
            .unwrap();
        self.seed_conversation(&session.id, "uuid-1234").await;
    }

    /// A conversation the session's agent can reopen: the id it named it by,
    /// and a prompt that went out on it. An id with no prompt is a launch
    /// that died before its first turn, which a resume passes over.
    pub(crate) async fn seed_conversation(&self, session_id: &str, internal: &str) {
        self.store
            .set_session_internal_id(session_id, internal)
            .await
            .unwrap();
        let session = self.store.get_session(session_id).await.unwrap();
        self.reports(&session, "user_prompt_submit").await;
    }

    /// Walk a fresh task up to the status a test wants to watch it in, from
    /// wherever it stands: a scheduler woken by a live agent may already
    /// have taken it part of the way, and may take a step of the walk
    /// between this read of the status and this write of it. `in_progress`
    /// puts the task in its first column.
    pub(crate) async fn advance(&self, task: &Task, to: TaskStatus) {
        let steps = [TaskStatus::Ready, TaskStatus::InProgress];
        // How far up the walk a status stands. A status off the walk,
        // `pending` included, stands below every step of it.
        let reached = |status: TaskStatus| {
            steps
                .iter()
                .position(|step| *step == status)
                .map_or(0, |at| at + 1)
        };
        for (at, status) in steps.into_iter().enumerate() {
            if reached(self.status(&task.id).await) <= at {
                let stepped = self
                    .store
                    .transition_task(&task.id, status, Actor::Daemon, None, None)
                    .await;
                if let Err(refused) = stepped {
                    // The scheduler took the step first, which is the step
                    // the test wanted. Anything else is a real failure.
                    let now = self.status(&task.id).await;
                    assert!(
                        reached(now) > at,
                        "the walk to {to:?} stopped at {now:?}: {refused}"
                    );
                }
            }
            if status == to {
                return;
            }
        }
    }

    /// Put a task in the named column: in progress, and moved forward one
    /// column at a time by the daemon until it stands there. What a test
    /// that watches a later column starts from.
    ///
    /// Flushes a harness with a scheduler first: a wake already queued for
    /// this task — the one activation sends now — reconciles its starting
    /// column against the transition this writes directly, and whichever
    /// finishes last wins the next entry's briefing. Draining the queue
    /// before writing keeps the two from landing in the same window.
    pub(crate) async fn advance_to(&self, task: &Task, step: &str) {
        if self.sched.is_some() {
            self.flush_scheduler().await;
        }
        self.advance(task, TaskStatus::InProgress).await;
        let steps = self.store.task_steps(task).await.unwrap();
        let wanted = steps
            .iter()
            .position(|s| s.id == step)
            .unwrap_or_else(|| panic!("the task has no column {step}"));
        loop {
            let current = self.store.get_task(&task.id).await.unwrap().step;
            let at = steps
                .iter()
                .position(|s| Some(&s.id) == current.as_ref())
                .expect("a task in progress is in a column");
            if at >= wanted {
                return;
            }
            self.store
                .move_step(
                    &task.id,
                    &steps[at + 1].id,
                    Actor::Daemon,
                    "the test moved the task on",
                    None,
                )
                .await
                .unwrap();
        }
    }

    /// The step call the current column's agent makes to hand the task on,
    /// as that agent's own session: the task as the daemon answers it.
    pub(crate) async fn complete_step(
        &self,
        task: &Task,
        session: &AgentSession,
        reason: &str,
    ) -> serde_json::Value {
        self.json(
            as_session(
                &format!("/v1/tasks/{}/step/complete", task.id),
                &session.id,
                serde_json::json!({"reason": reason}),
            ),
            StatusCode::OK,
        )
        .await
    }

    /// The step call the current column's agent makes to hand the task back.
    pub(crate) async fn fail_step(
        &self,
        task: &Task,
        session: &AgentSession,
        reason: &str,
    ) -> serde_json::Value {
        self.json(
            as_session(
                &format!("/v1/tasks/{}/step/fail", task.id),
                &session.id,
                serde_json::json!({"reason": reason}),
            ),
            StatusCode::OK,
        )
        .await
    }

    /// Start the agent of column `step` on `task` and hand it the column's
    /// first briefing, the way the scheduler does once the agent is up: the
    /// launch itself carries no prompt. What a test without a scheduler
    /// starts a column's agent with. Where the agent ran before, this resumes
    /// its conversation.
    pub(crate) async fn start_agent(&self, task: &Task, step: &str) -> AgentSession {
        // The task is put in the column first, the way the scheduler finds
        // it: an agent's work is only its own while its column is current.
        self.advance_to(task, step).await;
        let task = self.store.get_task(&task.id).await.unwrap();
        let agent = self
            .store
            .list_task_agents(&task.id)
            .await
            .unwrap()
            .into_iter()
            .find(|a| a.step == step)
            .unwrap_or_else(|| panic!("the task has no agent on column {step}"));
        let session = self.launcher.start_step_agent(&task, &agent).await.unwrap();
        let steps = self.store.task_steps(&task).await.unwrap();
        let column = steps
            .iter()
            .find(|s| s.id == step)
            .unwrap_or_else(|| panic!("the task has no column {step}"));
        let briefing = self
            .launcher
            .step_first_briefing(&task, column, "")
            .await
            .unwrap();
        self.launcher
            .acp
            .send_prompt(&session.id, briefing)
            .unwrap();
        session
    }

    /// Start the agent of column `step` again on its earlier conversation and
    /// hand it `instruction` as a new turn, the way the scheduler resumes a
    /// column's agent that went away. Answers the launcher's own refusal
    /// where the conversation cannot be reopened.
    pub(crate) async fn resume_agent(
        &self,
        task: &Task,
        step: &str,
        instruction: &str,
    ) -> anyhow::Result<AgentSession> {
        let task = self.store.get_task(&task.id).await.unwrap();
        let agent = self
            .store
            .list_task_agents(&task.id)
            .await
            .unwrap()
            .into_iter()
            .find(|a| a.step == step)
            .unwrap_or_else(|| panic!("the task has no agent on column {step}"));
        let session = self.launcher.start_step_agent(&task, &agent).await?;
        self.launcher
            .acp
            .send_prompt(&session.id, instruction.to_string())?;
        Ok(session)
    }

    /// Mark the task's current column entry as briefed, the way the runtime
    /// does once the entry prompt went out: a scheduler pass then sends the
    /// column's agent no briefing, and the next prompt it gets is the one a
    /// test is about.
    pub(crate) async fn briefed(&self, task: &Task) {
        let latest = self
            .store
            .list_task_transitions(&task.id)
            .await
            .unwrap()
            .pop()
            .expect("the task has moved");
        assert!(
            self.store.claim_step_briefing(&latest.id).await.unwrap(),
            "the current column entry was already briefed"
        );
    }

    /// The session of the agent of column `step`, once the scheduler has
    /// started it and handed it its briefing: a harness with a scheduler
    /// starts the current column's agent on its own.
    pub(crate) async fn step_session(&self, task: &Task, step: &str) -> AgentSession {
        let agents = self.store.list_task_agents(&task.id).await.unwrap();
        let agent = agent_on(agents, step)
            .unwrap_or_else(|| panic!("the task has no agent on column {step}"));
        eventually(
            TIMEOUT,
            "the column agent to receive its briefing",
            || async {
                self.sessions_of(&task.id).await.iter().any(|s| {
                    s.task_agent_id.as_ref() == Some(&agent.id) && !self.prompts_to(s).is_empty()
                })
            },
        )
        .await;
        self.sessions_of(&task.id)
            .await
            .into_iter()
            .rev()
            .find(|s| s.task_agent_id.as_ref() == Some(&agent.id))
            .unwrap()
    }

    /// One event recorded for an agent, straight into the store.
    pub(crate) async fn reports(&self, session: &AgentSession, kind: &str) {
        self.store
            .create_event(NewAgentEvent {
                session_id: Some(session.id.clone()),
                task_id: session.task_id.clone(),
                kind: kind.into(),
                payload: serde_json::json!({}),
            })
            .await
            .unwrap();
    }

    /// One event reported by an agent, down the ingestion path the ACP
    /// runtime reports on — the whole of it, rather than the store write at
    /// the end of it — and the scheduler woken, as the runtime wakes it.
    pub(crate) async fn ingest(
        &self,
        session: &AgentSession,
        kind: &str,
        payload: serde_json::Value,
    ) {
        self.ingest_as(session, None, kind, payload).await;
    }

    /// The same event, reported by a named launch of that session: what
    /// every agent the daemon starts reports under, and the only thing that
    /// tells the agent running from the one it replaced.
    pub(crate) async fn ingest_from(
        &self,
        session: &AgentSession,
        launch: &str,
        kind: &str,
        payload: serde_json::Value,
    ) {
        self.ingest_as(session, Some(launch), kind, payload).await;
    }

    async fn ingest_as(
        &self,
        session: &AgentSession,
        launch: Option<&str>,
        kind: &str,
        payload: serde_json::Value,
    ) {
        http::ingest_event(
            &self.store,
            &IngestEventRequest {
                session_id: session.id.clone(),
                launch: launch.map(str::to_string),
                kind: kind.to_string(),
                payload,
            },
        )
        .await
        .unwrap_or_else(|e| panic!("{kind}: {e}"));
        if let Some(sched) = &self.sched {
            let _ = sched.send(SchedEvent::SessionEvent(session.id.clone()));
        }
    }

    /// The launch this session's row is currently answering for.
    pub(crate) async fn launch_id(&self, session: &AgentSession) -> Option<String> {
        self.store.get_session(&session.id).await.unwrap().launch_id
    }

    /// Raise a flag on a session, the way the ingestion or a sweep would.
    pub(crate) async fn raise(&self, session: &AgentSession, reason: AttentionReason) {
        self.store
            .set_session_attention(&session.id, reason)
            .await
            .unwrap();
    }

    /// Move a session's lifecycle status, the way its agent reporting would.
    pub(crate) async fn set_status(&self, session: &AgentSession, status: SessionStatus) {
        self.store
            .set_session_status(&session.id, status)
            .await
            .unwrap();
    }

    pub(crate) async fn session_status(&self, session: &AgentSession) -> SessionStatus {
        self.store.get_session(&session.id).await.unwrap().status()
    }

    pub(crate) async fn attention(&self, session: &AgentSession) -> Option<AttentionReason> {
        self.store
            .get_session(&session.id)
            .await
            .unwrap()
            .attention_reason()
    }

    /// Poke the scheduler about a task, the way an HTTP handler does after a
    /// write. Only for a harness built with [`HarnessBuilder::scheduler`].
    pub(crate) fn notify(&self, task_id: &str) {
        self.wake(SchedEvent::TaskChanged(task_id.to_string()));
    }

    /// The same about a pull request row: what a fetch sends for each row
    /// it read.
    pub(crate) fn notify_pull_request(&self, pull_request_id: &str) {
        self.wake(SchedEvent::PullRequestChanged(pull_request_id.to_string()));
    }

    /// Block until every event sent to the scheduler before this call has
    /// been reconciled to completion. A test that forces one pass to fail —
    /// a closed prompt channel, a branch that does not exist yet — sends
    /// this right after, so it knows the failing pass actually ran before it
    /// heals the failure and looks for the retry: a fixed sleep only bets
    /// that the pass was fast enough, and loses that bet under load.
    pub(crate) async fn flush_scheduler(&self) {
        ariadne_daemon::scheduler::flush_for_test(
            self.sched.as_ref().expect("this harness has no scheduler"),
        )
        .await;
    }

    fn wake(&self, event: SchedEvent) {
        self.sched
            .as_ref()
            .expect("this harness has no scheduler")
            .send(event)
            .unwrap();
    }

    pub(crate) async fn status(&self, task_id: &str) -> TaskStatus {
        self.store.get_task(task_id).await.unwrap().status()
    }

    /// Every session that a parent and its subtasks have ever had, live or not.
    pub(crate) async fn sessions_of_tree(&self, parent_id: &str) -> Vec<AgentSession> {
        self.store
            .list_sessions(SessionFilter {
                tree_id: Some(parent_id.to_string()),
                ..Default::default()
            })
            .await
            .unwrap()
    }

    /// Every session a task has ever had, live or not.
    pub(crate) async fn sessions_of(&self, task_id: &str) -> Vec<AgentSession> {
        self.store
            .list_sessions(SessionFilter {
                task_id: Some(task_id.to_string()),
                ..Default::default()
            })
            .await
            .unwrap()
    }

    /// The session of `seat` that is up on the task, if there is one.
    ///
    /// Launched rather than merely live: a row is created before its agent is
    /// launched, and a test that reads what an agent was started with has to
    /// wait for the launch that wrote it down. Running or idle alike — a stub
    /// agent answers its briefing at once and sits at its prompt.
    pub(crate) async fn running_session(&self, task_id: &str, seat: Seat) -> Option<AgentSession> {
        self.sessions_of(task_id).await.into_iter().find(|s| {
            s.seat() == Some(seat)
                && matches!(s.status(), SessionStatus::Running | SessionStatus::Idle)
                && s.launched_at.is_some()
        })
    }

    /// Whether this session has been heard from, and settled idle, since
    /// `before` — a launch stamp read earlier, or `None` for one never
    /// launched.
    ///
    /// `launched_at` alone is not enough: `Launcher::launch` writes it, and
    /// then writes `running` itself the moment the process spawns, before the
    /// agent has said a word — a read taken on either alone can catch a
    /// relaunch on its way up rather than the agent actually reporting.
    /// Idle is not enough either until `heard_from` too: a resume carries a
    /// briefing, so the agent's own turn on it — `session_start`, the
    /// prompt, whatever it does with it, `stop` — keeps landing writes for a
    /// while after the launch, and a test that moved the clock before that
    /// turn settled would have it landed over. Idle, heard from, is the turn
    /// over and every write it made done: what a test can safely write over.
    pub(crate) async fn relaunched(&self, session: &AgentSession, before: &Option<String>) -> bool {
        let row = self.store.get_session(&session.id).await.unwrap();
        row.launched_at.is_some()
            && &row.launched_at != before
            && heard_from(&row)
            && row.status() == SessionStatus::Idle
    }

    // -- the clock ----------------------------------------------------------

    /// An agent that has been sitting there doing nothing for `secs`.
    pub(crate) async fn idle_for(&self, session: &AgentSession, secs: i64) {
        self.store
            .set_session_status(&session.id, SessionStatus::Idle)
            .await
            .unwrap();
        self.backdate(&["last_activity_at"], session, secs).await;
    }

    /// An agent launched `secs` ago, running ever since and silent all the
    /// while: what a turn that never ends looks like from outside the agent.
    pub(crate) async fn launched_ago(&self, session: &AgentSession, secs: i64) {
        self.store
            .set_session_status(&session.id, SessionStatus::Running)
            .await
            .unwrap();
        self.backdate(&["launched_at", "last_activity_at"], session, secs)
            .await;
    }

    /// A session that has been in `starting` for `secs`: the liveness sweep
    /// leaves a start younger than its grace window alone, so a test about
    /// what it concludes has to date the start. `created_at` is the column
    /// that holds it for a row nothing has launched yet, and the only one of
    /// the three the sweep reads that such a row has at all.
    pub(crate) async fn starting_for(&self, session: &AgentSession, secs: i64) {
        self.backdate(&["created_at"], session, secs).await;
    }

    /// When this session's agent process was last started, which is what a
    /// relaunch moves.
    pub(crate) async fn launched_at(&self, session: &AgentSession) -> Option<String> {
        self.store
            .get_session(&session.id)
            .await
            .unwrap()
            .launched_at
    }

    /// Write the entry of the move from column `from` to `to` without moving
    /// the task row: what a pass sees when a column completes between its
    /// read of the task and its read of the transitions. The newest entry is
    /// `to`'s, and the task still stands on `from`.
    pub(crate) async fn entry_ahead_of_its_task(&self, task: &Task, from: &str, to: &str) {
        sqlx::query(
            "INSERT INTO task_transitions (id, task_id, from_status, to_status, actor, reason, created_at, from_step, to_step) \
             VALUES (?, ?, 'in_progress', 'in_progress', 'agent', 'The column is done.', ?, ?, ?)",
        )
        .bind(ariadne_core::id::new_id())
        .bind(&task.id)
        .bind(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
        .bind(from)
        .bind(to)
        .execute(&self.db)
        .await
        .unwrap();
    }

    /// A mirror of a far subtask of `parent_id`, as the source keeps it (hosts): its
    /// last move to another status was at `moved_at`.
    pub(crate) async fn mirrored_task(
        &self,
        id: &str,
        parent_id: &str,
        repo_id: &str,
        moved_at: &str,
        status: &str,
    ) {
        let cache = serde_json::json!({"id": id, "title": id, "description": "d", "status": status,
            "execution_context": {"revision": 1}});
        sqlx::query(
            "INSERT INTO source_task_references
             (id, parent_id, parent_step, subtask_ordinal, repo_id, host, worker_id, cache, stale,
              progress_at, created_at, updated_at)
             VALUES (?, NULLIF(?, ''), 'plan', 0, ?, 'far', 'w', ?, 0, ?, ?, ?)",
        )
        .bind(id)
        .bind(parent_id)
        .bind(repo_id)
        .bind(cache.to_string())
        .bind(moved_at)
        .bind(moved_at)
        .bind(moved_at)
        .execute(&self.db)
        .await
        .unwrap();
    }

    /// `count` mirrors of far subtasks of `parent_id`, made by one write, each
    /// created after any task a test makes: `bulk-task-001` is the oldest.
    pub(crate) async fn bulk_mirrored_tasks(&self, count: u32, parent_id: &str, repo_id: &str) {
        sqlx::query(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < ?)
             INSERT INTO source_task_references
               (id, parent_id, parent_step, subtask_ordinal, repo_id, host, worker_id, cache, stale,
                created_at, updated_at)
             SELECT printf('bulk-task-%03d', i), ?, 'plan', i, ?, 'far', 'w',
                    json_object('id', printf('bulk-task-%03d', i), 'title', printf('task %03d', i),
                                'description', 'd', 'status', 'in_progress'),
                    0, printf('2099-01-01T%02d:%02d:00.000Z', i / 60, i % 60),
                    printf('2099-01-01T%02d:%02d:00.000Z', i / 60, i % 60) FROM n",
        )
        .bind(count)
        .bind(parent_id)
        .bind(repo_id)
        .execute(&self.db)
        .await
        .unwrap();
    }

    /// `task` waits for `on`, as two subtasks of one parent do.
    pub(crate) async fn mirrored_dependency(&self, task: &str, on: &str) {
        sqlx::query("INSERT INTO task_dependencies (task_id, depends_on_task_id) VALUES (?, ?)")
            .bind(task)
            .bind(on)
            .execute(&self.db)
            .await
            .unwrap();
    }

    /// What `cache_source_task` does to a mirror for an edit of a field the
    /// fleet state does not hold: a new cache and a new `updated_at`.
    pub(crate) async fn mirrored_task_edited(&self, id: &str) {
        sqlx::query(
            "UPDATE source_task_references
             SET cache = json_set(cache, '$.description', 'edited'), updated_at = ? WHERE id = ?",
        )
        .bind(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
        .bind(id)
        .execute(&self.db)
        .await
        .unwrap();
    }

    /// Record `worker` as the daemon that runs the far task `id`, as a host
    /// that now answers as another daemon would leave it (hosts).
    pub(crate) async fn mirrored_task_worker(&self, id: &str, worker: &str) {
        sqlx::query("UPDATE source_task_references SET worker_id = ? WHERE id = ?")
            .bind(worker)
            .bind(id)
            .execute(&self.db)
            .await
            .unwrap();
    }

    /// Keep `request` as the unanswered draft of far task `id`.
    pub(crate) async fn store_request(&self, id: &str, request: &str) {
        sqlx::query("UPDATE source_task_references SET request = ? WHERE id = ?")
            .bind(request)
            .bind(id)
            .execute(&self.db)
            .await
            .unwrap();
    }

    /// The revision of the last fleet state this daemon made, as the store
    /// keeps it (daemon-link).
    pub(crate) async fn stored_fleet_revision(&self) -> i64 {
        sqlx::query_scalar("SELECT fleet_revision FROM daemon_identity WHERE singleton = 1")
            .fetch_one(&self.db)
            .await
            .unwrap()
    }

    /// Name `host` as the host that runs `task`, as a far task does (hosts),
    /// without a push to that host.
    pub(crate) async fn task_runs_on_host(&self, task: &Task, host: &str) {
        sqlx::query("UPDATE tasks SET host = ? WHERE id = ?")
            .bind(host)
            .bind(&task.id)
            .execute(&self.db)
            .await
            .unwrap();
    }

    /// Move the task row onto `step`: the rest of the move
    /// [`Self::entry_ahead_of_its_task`] wrote the entry of.
    pub(crate) async fn task_row_on(&self, task: &Task, step: &str) {
        sqlx::query("UPDATE tasks SET step = ? WHERE id = ?")
            .bind(step)
            .bind(&task.id)
            .execute(&self.db)
            .await
            .unwrap();
    }

    /// Write `document` over that of workflow `name` straight into the
    /// database, as a release with another shipped document leaves it: no
    /// save checks the workflows that include it.
    pub(crate) async fn stored_document(&self, name: &str, document: &str) {
        sqlx::query("UPDATE workflows SET document = ? WHERE name = ?")
            .bind(document)
            .bind(name)
            .execute(&self.db)
            .await
            .unwrap();
    }

    /// Write an attention flag straight into the database, the way a daemon
    /// that did not know better left one behind. It has to go around the
    /// store, which now refuses to raise a prompt on a session that has
    /// ended — which is why there are rows like this to heal at all.
    pub(crate) async fn stale_attention(&self, session: &AgentSession, reason: AttentionReason) {
        sqlx::query(
            "UPDATE agent_sessions SET attention_reason = ?, attention_since = ? WHERE id = ?",
        )
        .bind(reason.as_str())
        .bind(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
        .bind(&session.id)
        .execute(&self.db)
        .await
        .unwrap();
    }

    /// Move the task's automatic retry back until it is due.
    pub(crate) async fn make_retry_due(&self, task: &Task) {
        sqlx::query(
            "UPDATE task_auto_retries SET due_at = '2000-01-01T00:00:00.000Z' WHERE task_id = ?",
        )
        .bind(&task.id)
        .execute(&self.db)
        .await
        .unwrap();
    }

    /// Move the columns the watchdog's clock is read from back, since the
    /// store only ever stamps them "now" and every threshold is minutes away.
    pub(crate) async fn backdate(&self, columns: &[&str], session: &AgentSession, secs: i64) {
        let when = (chrono::Utc::now() - chrono::Duration::seconds(secs))
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let set = columns
            .iter()
            .map(|column| format!("{column} = ?"))
            .collect::<Vec<_>>()
            .join(", ");
        // Safe: only the column names vary, and they are this module's own
        // literals; every value is bound.
        let mut query = sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE agent_sessions SET {set} WHERE id = ?"
        )));
        for _ in columns {
            query = query.bind(when.clone());
        }
        query.bind(&session.id).execute(&self.db).await.unwrap();
    }

    /// Name a specification tool that this build does not know on a
    /// repository, as a later release does for its second one.
    pub(crate) async fn set_specification_tool(&self, repo_id: &str, tool: &str) {
        sqlx::query("UPDATE repositories SET specification = ? WHERE id = ?")
            .bind(tool)
            .bind(repo_id)
            .execute(&self.db)
            .await
            .unwrap();
    }

    /// Make every write of an agent event of `kind` fail, the way a
    /// transient database error would, while the rest of the store goes on
    /// working.
    pub(crate) async fn reject_events_of_kind(&self, kind: &str) {
        assert!(
            kind.chars().all(|c| c.is_ascii_lowercase() || c == '_'),
            "{kind} is used in an identifier"
        );
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "CREATE TRIGGER reject_events_{kind}
             BEFORE INSERT ON agent_events
             WHEN NEW.kind = '{kind}'
             BEGIN SELECT RAISE(ABORT, 'rejected for test'); END;"
        )))
        .execute(&self.db)
        .await
        .unwrap();
    }

    // -- HTTP ---------------------------------------------------------------

    /// The whole response, for the handful of tests that assert on a header.
    pub(crate) async fn response(&self, request: Request<Body>) -> axum::response::Response {
        self.router.clone().oneshot(request).await.unwrap()
    }

    pub(crate) async fn send(&self, request: Request<Body>) -> (StatusCode, Vec<u8>) {
        let response = self.response(request).await;
        let status = response.status();
        let body = response.into_body().collect().await.unwrap().to_bytes();
        (status, body.to_vec())
    }

    /// Send a request expected to answer `expected` and decode its JSON body.
    pub(crate) async fn json<T: DeserializeOwned>(
        &self,
        request: Request<Body>,
        expected: StatusCode,
    ) -> T {
        let (status, body) = self.send(request).await;
        assert_eq!(status, expected, "{}", String::from_utf8_lossy(&body));
        serde_json::from_slice(&body).unwrap()
    }

    /// The same for `200 OK`, which is what most reads answer.
    pub(crate) async fn get<T: DeserializeOwned>(&self, uri: &str) -> T {
        self.json(get(uri), StatusCode::OK).await
    }

    /// The tasks that the first page of `GET /v1/tasks` under `uri` lists,
    /// each read whole, oldest first.
    pub(crate) async fn tasks(&self, uri: &str) -> Vec<ariadne_api::tasks::TaskDto> {
        let page: ariadne_api::tasks::TaskPageDto = self.get(uri).await;
        let mut tasks = Vec::new();
        for row in page.tasks.iter().rev() {
            tasks.push(self.get(&format!("/v1/tasks/{}", row.id)).await);
        }
        tasks
    }

    /// The rows of the first page of `GET /v1/pull-requests` under `uri`.
    pub(crate) async fn pull_requests(&self, uri: &str) -> Vec<serde_json::Value> {
        let page: serde_json::Value = self.get(uri).await;
        serde_json::from_value(page["pull_requests"].clone()).expect("a page of requests")
    }

    /// Send a request expected to fail and decode the error envelope.
    pub(crate) async fn error(&self, request: Request<Body>, expected: StatusCode) -> ErrorBody {
        let (status, body) = self.send(request).await;
        assert_eq!(status, expected, "{}", String::from_utf8_lossy(&body));
        serde_json::from_slice(&body).unwrap()
    }

    /// The body of a streaming response, to be read message by message.
    pub(crate) async fn stream(&self, request: Request<Body>) -> Body {
        let response = self.response(request).await;
        assert_eq!(response.status(), StatusCode::OK);
        response.into_body()
    }
}

/// A private copy of the harness's ready-made repository for a test that
/// drives a daemon outside [`Harness`]. The database template's publication
/// also publishes this repository template, so no concurrent test copies a
/// partial history.
pub(crate) async fn git_repo_copy(dir: &Path, name: &str) -> PathBuf {
    template_db().await;
    let repo = dir.join(name);
    copy_tree(&git_repo_template(), &repo);
    repo
}

/// A private copy of the migrated store for a test that runs `ariadned`
/// outside [`Harness`].
pub(crate) async fn store_copy(path: &Path) {
    std::fs::copy(template_db().await, path).unwrap();
}

// -- requests ---------------------------------------------------------------

pub(crate) fn get(uri: &str) -> Request<Body> {
    Request::builder().uri(uri).body(Body::empty()).unwrap()
}

pub(crate) fn post(uri: &str) -> Request<Body> {
    Request::builder()
        .method(Method::POST)
        .uri(uri)
        .body(Body::empty())
        .unwrap()
}

pub(crate) fn delete(uri: &str) -> Request<Body> {
    Request::builder()
        .method(Method::DELETE)
        .uri(uri)
        .body(Body::empty())
        .unwrap()
}

fn json_request(method: Method, uri: &str, body: serde_json::Value) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

pub(crate) fn post_json(uri: &str, body: serde_json::Value) -> Request<Body> {
    json_request(Method::POST, uri, body)
}

pub(crate) fn put_json(uri: &str, body: serde_json::Value) -> Request<Body> {
    json_request(Method::PUT, uri, body)
}

pub(crate) fn patch_json(uri: &str, body: serde_json::Value) -> Request<Body> {
    json_request(Method::PATCH, uri, body)
}

/// A request an agent makes as itself, carrying the session header the daemon
/// identifies it by.
pub(crate) fn as_session(uri: &str, session_id: &str, body: serde_json::Value) -> Request<Body> {
    Request::builder()
        .method(Method::POST)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .header(SESSION_HEADER, session_id)
        .body(Body::from(body.to_string()))
        .unwrap()
}

/// Whether this session's agent has reported since its own launch: the clock
/// a report stamps (`touch_session`) is later than the one the launch
/// stamped (`mark_session_launched`). The launch's own stamp is written
/// before the agent is up, so it alone says nothing about whether the agent
/// has said anything since.
pub(crate) fn heard_from(session: &AgentSession) -> bool {
    match (&session.last_activity_at, &session.launched_at) {
        (Some(heard), Some(launched)) => heard > launched,
        _ => false,
    }
}

// -- waiting ----------------------------------------------------------------

/// Wait for what the daemon was supposed to do, rather than guessing at how
/// long a pass takes.
///
/// The patience is the caller's: what is waited on here ranges from a store
/// write to a reconciliation tick coming round, and each file says in a
/// constant of its own how long its own kind of waiting is worth.
pub(crate) async fn eventually(
    patience: Duration,
    what: &str,
    mut check: impl AsyncFnMut() -> bool,
) {
    let deadline = Instant::now() + patience;
    let mut delay = Duration::from_millis(1);
    loop {
        if check().await {
            return;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        // The poll interval: starts short so fast transitions return right
        // away, and caps at 10 ms so longer waits stay quiet.
        tokio::time::sleep(delay).await;
        delay = (delay * 2).min(Duration::from_millis(10));
    }
}

/// Check that an assertion holds throughout the absence listen.
pub(crate) async fn assert_quiet(mut check: impl AsyncFnMut()) {
    let _ = tokio::time::timeout(QUIET, async {
        loop {
            check().await;
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    check().await;
}

/// [`eventually`], for a check that also hands back the value it found:
/// the one read that satisfies the wait is the one a caller gets, so
/// nothing later can see a different, newer state than the check itself
/// just read.
pub(crate) async fn eventually_some<T, F, Fut>(patience: Duration, what: &str, mut check: F) -> T
where
    T: Send,
    F: FnMut() -> Fut + Send,
    Fut: Future<Output = Option<T>> + Send,
{
    let deadline = Instant::now() + patience;
    let mut delay = Duration::from_millis(1);
    loop {
        if let Some(value) = check().await {
            return value;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        // The poll interval: starts short so fast transitions return right
        // away, and caps at 10 ms so longer waits stay quiet.
        tokio::time::sleep(delay).await;
        delay = (delay * 2).min(Duration::from_millis(10));
    }
}

/// Wait for the first event matching `pred`, skipping unrelated ones.
pub(crate) async fn next_event(
    rx: &mut Receiver<BusEvent>,
    pred: impl Fn(&BusEvent) -> bool,
) -> BusEvent {
    tokio::time::timeout(TIMEOUT, async {
        loop {
            let event = rx.recv().await.expect("event bus closed");
            if pred(&event) {
                return event;
            }
        }
    })
    .await
    .expect("expected a matching event within the timeout")
}

/// Take every event already published, without waiting for one: what a
/// test does once it knows the work that publishes is over — a forge fetch
/// past its last call, say — so the next wait reads only what comes after.
pub(crate) fn drain_events(rx: &mut Receiver<BusEvent>) {
    while rx.try_recv().is_ok() {}
}

/// What came out of an SSE body next. The three are worth telling apart: a
/// stream that closes is a different thing from one that says nothing, and
/// both are behaviours the session-log tests assert.
#[derive(Debug)]
pub(crate) enum Sse {
    Message(String),
    /// The daemon closed the connection.
    Closed,
    /// Nothing arrived in the time allowed.
    Silent,
}

/// Read from an SSE body until one complete message (`\n\n`-terminated) is in.
pub(crate) async fn next_sse(body: &mut Body, within: Duration) -> Sse {
    let read = tokio::time::timeout(within, async {
        let mut buf = String::new();
        while let Some(frame) = body.frame().await {
            let frame = frame.expect("sse body error");
            if let Some(chunk) = frame.data_ref() {
                buf.push_str(&String::from_utf8_lossy(chunk));
                if buf.contains("\n\n") {
                    return Some(buf);
                }
            }
        }
        None
    })
    .await;
    match read {
        Ok(Some(message)) => Sse::Message(message),
        Ok(None) => Sse::Closed,
        Err(_) => Sse::Silent,
    }
}

pub(crate) async fn next_sse_message(body: &mut Body) -> String {
    match next_sse(body, TIMEOUT).await {
        Sse::Message(message) => message,
        other => panic!("expected an sse message, got {other:?}"),
    }
}

/// The next SSE message, which has to be a `name` one: its decoded payload.
pub(crate) async fn expect_sse(body: &mut Body, name: &str) -> serde_json::Value {
    let (got, payload) = parse_sse(&next_sse_message(body).await);
    assert_eq!(
        got, name,
        "expected an {name} message, got {got}: {payload}"
    );
    payload
}

/// Assert that a stream is over: nothing at all follows, message or frame.
pub(crate) async fn sse_is_closed(body: &mut Body) {
    match next_sse(body, TIMEOUT).await {
        Sse::Closed => {}
        other => panic!("expected the stream to be closed, got {other:?}"),
    }
}

/// `event:` name and decoded `data:` payload of one SSE message.
pub(crate) fn parse_sse(message: &str) -> (String, serde_json::Value) {
    let mut name = None;
    let mut data = None;
    for line in message.trim_end().lines() {
        if let Some(rest) = line.strip_prefix("event: ") {
            name = Some(rest.to_string());
        } else if let Some(rest) = line.strip_prefix("data: ") {
            assert!(
                data.is_none(),
                "payload must fit one data line: {message:?}"
            );
            data = Some(rest.to_string());
        }
    }
    let name = name.expect("every message carries an event name");
    let data = data.expect("every message carries a payload");
    (name, serde_json::from_str(&data).expect("payload is JSON"))
}

// -- the shell --------------------------------------------------------------

/// Run a shell command in `dir` — a repository being set up, or read back —
/// failing the test if it does not succeed. The trimmed stdout comes back for
/// the callers that want it.
pub(crate) fn sh(dir: &Path, cmd: &str) -> String {
    let output = std::process::Command::new("sh")
        .arg("-c")
        .arg(cmd)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "command failed in {}: {cmd}\n{}",
        dir.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

/// `router`, whose protocol answer has no `task-tree-v1` while `before`
/// holds: that of a daemon of the release before.
pub(crate) fn of_the_release_before(
    router: Router,
    before: Arc<std::sync::atomic::AtomicBool>,
) -> Router {
    router.layer(axum::middleware::from_fn(
        move |mut request: axum::extract::Request, next: axum::middleware::Next| {
            let before = before.clone();
            async move {
                if request.uri().path() != "/v1/remote-tasks/protocol"
                    || !before.load(std::sync::atomic::Ordering::SeqCst)
                {
                    return next.run(request).await;
                }
                request.headers_mut().remove(header::ACCEPT_ENCODING);
                let answer = next.run(request).await;
                let body = axum::body::to_bytes(answer.into_body(), usize::MAX)
                    .await
                    .unwrap();
                let mut protocol: serde_json::Value = serde_json::from_slice(&body).unwrap();
                protocol["capabilities"]
                    .as_array_mut()
                    .unwrap()
                    .retain(|capability| capability != "task-tree-v1");
                axum::response::IntoResponse::into_response(axum::Json(protocol))
            }
        },
    ))
}

#[cfg(test)]
mod template_lock_tests {
    use super::{TemplateLock, template_lock_attempt};

    #[test]
    fn a_published_template_ends_a_contended_lock_wait() {
        let dir = tempfile::tempdir().unwrap();
        let lock_path = dir.path().join("template.lock");
        let template_path = dir.path().join("template.db");
        let holder = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&lock_path)
            .unwrap();
        rustix::fs::flock(&holder, rustix::fs::FlockOperation::LockExclusive).unwrap();

        assert!(template_lock_attempt(&lock_path, &template_path).is_none());
        std::fs::write(&template_path, "complete").unwrap();
        assert!(matches!(
            template_lock_attempt(&lock_path, &template_path),
            Some(TemplateLock::TemplateReady)
        ));
    }
}
