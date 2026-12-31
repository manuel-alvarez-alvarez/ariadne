//! ariadned — the Ariadne daemon.
//!
//! Serves the REST API on a unix socket (docker-style) and optionally on a
//! TCP listener for web/desktop frontends.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use tokio::net::{TcpListener, UnixListener, UnixStream};
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

use ariadne_daemon::config::Config;
use ariadne_daemon::http::{self, AppState};

mod relay;

/// Everything that configures the daemon outside its command-line flags, one line
/// each: `--help` is where an operator looks for it, and a key that is not
/// written down here is one nobody knows to set.
const ENVIRONMENT: &str = "\
Environment:
  ARIADNE_HOME  home directory: socket, database, worktrees, run dir and log
                (default: ~/.ariadne; --home wins over it)
  RUST_LOG      tracing filter for this run; wins over the log_filter below
                (e.g. info,ariadne_daemon=debug)
  ARIADNE_PRICE_FETCH
                `off` stops the daily fetch of the model prices

Configuration — <home>/config.toml, every key optional, read strictly (an
unknown key stops the daemon rather than being ignored):
  socket_path              unix socket to listen on (default: <home>/ariadne.sock)
  db_path                  SQLite database (default: <home>/ariadne.db)
  telemetry_db_path        telemetry database: logs and metrics (default: <home>/telemetry.db)
  telemetry_samples_days   days a raw metric sample is kept before retention
                           deletes it (default: 30)
  telemetry_logs_days      days a log record is kept before retention deletes it
                           (default: 14)
  telemetry_rollups_days   days an hourly metric rollup is kept before retention
                           deletes it (default: 365)
  worktree_root            where task worktrees are created (default: <home>/worktrees)
  run_dir                  per-session run files: ACP launch files, skills
                           (default: <home>/run)
  skills_dir               shared copy of every skill document
                           (default: <home>/skills)
  tcp_listen               extra TCP listener for web/desktop UIs, e.g.
                           \"127.0.0.1:7676\" (default: unix socket only)
  tcp_allowed_origins      browser origins allowed to use tcp_listen (default: [])
  webhook_listen           signed webhook listener (default: 127.0.0.1:0)
  webhook_public_url       public URL forwarded to the webhook listener; set, it
                           opens no tunnel
  tunnel_host              the smee.io server the webhook tunnel listens on
                           (default: https://smee.io)
  tunnel_channel           the channel the tunnel listens on (default: the
                           stored one, else a random one kept on first use)
  log_filter               tracing filter when RUST_LOG says nothing (default: info)
  cli_bin                  the `ariadne` every session's MCP server is launched
                           with (default: the one beside this binary)
  delete_merged_branches   delete a task branch once it has landed (default: true)
  delete_merged_worktrees  delete a task worktree once it has landed, or once
                           its goal is cancelled or completed (default: true)
  prevent_sleep            hold off system sleep while a session is live (default: true)
  auto_switch              switch exhausted sessions to another ranked model (default: true)
  exhausted_patterns       message fragments that identify exhausted models
  acp_registry_url         index URL fetched on refresh (default:
                           https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json)
  gh_bin                   the `gh` the GitHub integration runs (default: gh on
                           this daemon's PATH)
  ssh_bin                  the `ssh` each ssh:// host's forward runs (default: ssh
                           on this daemon's PATH)
  [[acp_agents]]           add an ACP command with a stable `id`, `command` array, and optional `icon` URL


  ariadned --check-config reads that file and exits.\
";

#[derive(Parser)]
#[command(
    name = "ariadned",
    version,
    about = "Ariadne coding-agent orchestrator daemon",
    after_help = ENVIRONMENT
)]
struct Args {
    /// Ariadne home directory (default: $ARIADNE_HOME or ~/.ariadne)
    #[arg(long, global = true)]
    home: Option<PathBuf>,
    /// Read <home>/config.toml, say what it resolves to, and exit
    ///
    /// Nothing is started, opened or created: it is the config the next start
    /// would run on, checked while the daemon that is running keeps running.
    #[arg(long)]
    check_config: bool,
    /// Print the supported worker maintenance protocol and exit
    #[arg(long, hide = true)]
    maintenance_protocol: bool,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Hold one ACP agent and replay its output over a Unix socket
    Relay(relay::Args),
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    if let Some(Command::Relay(relay)) = args.command {
        return relay::run(relay, args.home).await;
    }
    if args.maintenance_protocol {
        println!("1");
        return Ok(());
    }
    if args.check_config {
        println!("{}", Config::check(args.home)?);
        return Ok(());
    }
    let config = Config::load(args.home)?;
    // Before either database is opened: a daemon that already serves this
    // home keeps running on them, so this one must not migrate them under
    // it (install-service-and-release).
    refuse_a_running_daemon(&config.socket_path).await?;

    // Opened, and its OpenTelemetry pipeline built, before the subscriber:
    // the bridge layer below has to exist before `.init()` installs it.
    let telemetry_store = ariadne_store::telemetry::TelemetryStore::open(&config.telemetry_db_path)
        .await
        .with_context(|| {
            format!(
                "opening telemetry database {}",
                config.telemetry_db_path.display()
            )
        })?;
    let (telemetry, log_stream) =
        ariadne_daemon::telemetry::init(telemetry_store.clone(), env!("CARGO_PKG_VERSION"));

    // RUST_LOG wins over config so ad-hoc debugging stays easy.
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new(config.log_filter.clone()));
    // Everything that passes the filter goes to stdout as before, and
    // through the OpenTelemetry bridge into the telemetry database behind
    // `/v1/logs`.
    let (filter, filter_reload) = tracing_subscriber::reload::Layer::new(filter);
    tracing_subscriber::registry()
        .with(filter)
        .with(tracing_subscriber::fmt::layer())
        .with(telemetry.log_layer())
        .init();

    config.portable.set_log_reload(move |value| {
        if std::env::var_os("RUST_LOG").is_none() {
            filter_reload.reload(EnvFilter::try_new(value)?)?;
        }
        Ok(())
    });
    info!(root = %config.root.display(), "starting ariadned {}", env!("CARGO_PKG_VERSION"));
    ariadne_daemon::resource::raise_open_file_limit();

    let store = ariadne_store::Store::open(&config.db_path)
        .await
        .with_context(|| format!("opening database {}", config.db_path.display()))?;
    ariadne_daemon::agents::sync_skills(&store, &config.skills_dir, &config.native_home).await?;

    // Installed before anything writes, so no state change goes unannounced.
    let events = ariadne_daemon::bus::start(store.clone());
    // The daemon's own `PATH`, which is where an install finds npm and uv: a
    // service carries the `PATH` its service file was written with, not the
    // user's.
    let path = std::env::var_os("PATH").unwrap_or_default();
    let agent_registry = ariadne_daemon::acp_discovery::AgentRegistry::new(
        &config.acp_agents,
        config.root.clone(),
        store.clone(),
        &path,
    )
    .with_events(events.clone());
    // Fed from the first event on, so a link stream resumes across them
    // (daemon-link).
    let link = ariadne_daemon::link::Ring::start(store.clone(), &events);

    let prices = ariadne_daemon::prices::Prices::load(&store, agent_registry.clone()).await;

    let unix_listener = bind_unix_socket(&config).await?;
    let socket_file = file_identity(&config.socket_path);
    std::fs::write(&config.pid_file, std::process::id().to_string())
        .with_context(|| format!("writing {}", config.pid_file.display()))?;

    let config = std::sync::Arc::new(config);
    agent_registry.discover().await;
    agent_registry.start_set().await;
    // Once the agents have said what their aliases run, and before a session
    // that is still live writes usage of its own.
    prices.backfill(&store).await;
    let ai_permissions = ariadne_daemon::ai_permissions::AiPermissions::new(
        store.clone(),
        events.clone(),
        ariadne_daemon::timeouts::Timeouts::default(),
    );
    let failure_diagnosis = ariadne_daemon::failure_diagnosis::FailureDiagnosis::new(
        config.clone(),
        ai_permissions.clone(),
        store.clone(),
        ariadne_daemon::timeouts::Timeouts::default().failure_diagnosis_decision,
    );
    let launcher = std::sync::Arc::new(ariadne_daemon::launcher::Launcher {
        forge_poll: Default::default(),
        cfg: config.clone(),
        store: store.clone(),
        git: ariadne_daemon::gitwt::GitManager,
        acp: ariadne_daemon::acp::AcpRuntime::new(store.clone())
            .with_events(events.clone())
            .with_places(
                config.root.clone(),
                std::env::current_exe()?,
                config.session_place.map(|place| place.as_str().to_string()),
            )
            .with_prices(prices.clone())
            .with_exhausted_patterns(config.exhausted_patterns.clone())
            .with_portable_config(config.clone())
            .with_ai_permissions(ai_permissions.clone())
            .with_failure_diagnosis(failure_diagnosis.clone()),
        registry: agent_registry.clone(),
        branches: ariadne_daemon::branch::BranchWatchers::new(events.clone()),
        live: ariadne_daemon::forge::live::LivePulls::default(),
        placements: Default::default(),
    });
    launcher
        .acp
        .reconnect_relays()
        .await
        .context("reconnecting agent relays")?;
    // The watches are the process's own: whatever was in flight when the last
    // daemon stopped is picked up again here.
    if let Err(e) = launcher.watch_task_branches().await {
        warn!(error = %e, "cannot follow the branches of the tasks already in flight");
    }
    // A remote that changed while no daemon ran is read once, off the request
    // path: a forge CLI asked about an unknown host may take its time
    // (forge-integration).
    tokio::spawn({
        let (store, config) = (store.clone(), config.clone());
        async move { ariadne_daemon::forge::detect_all(&store, &config).await }
    });
    // An earlier daemon kept the processed relay output of ended sessions
    // (sessions-terminals-and-logs). Deleted once, off the start: a large
    // backlog takes a while.
    tokio::spawn({
        let store = store.clone();
        async move {
            if let Err(e) = store.delete_ended_relay_outputs().await {
                warn!(error = %e, "cannot delete the processed relay output of ended sessions");
            }
        }
    });

    // A test that starts a daemon turns it off (model-prices, "Price fetch off
    // in tests").
    if std::env::var_os("ARIADNE_PRICE_FETCH").is_none_or(|value| value != "off") {
        ariadne_daemon::prices::start(
            prices.clone(),
            store.clone(),
            std::sync::Arc::new(ariadne_daemon::acp_discovery::HttpsFetch),
            ariadne_daemon::timeouts::Timeouts::default(),
        );
    }
    ariadne_daemon::checkpoint::start(
        store.clone(),
        ariadne_daemon::timeouts::Timeouts::default().checkpoint,
    );
    ariadne_daemon::metrics::start([config.db_path.clone(), config.telemetry_db_path.clone()]);
    ariadne_daemon::telemetry::retention::start_live(
        telemetry_store.clone(),
        ariadne_daemon::timeouts::Timeouts::default().telemetry_retention,
        config.clone(),
    );
    let forge_poll = ariadne_daemon::forge::poll::start(
        store.clone(),
        config.clone(),
        &events,
        launcher.live.clone(),
        ariadne_daemon::timeouts::Timeouts::default(),
    );
    let _ = launcher.forge_poll.set(forge_poll.clone());
    let webhook_listen =
        ariadne_daemon::webhooks::WebhookListen::bind(&config, store.clone(), forge_poll.clone())
            .await
            .context("binding webhook listener")?;
    info!(address = %webhook_listen.address(), "webhook ingress ready");
    let tunnel = ariadne_daemon::forge::tunnel::Tunnel::new(
        store.clone(),
        config.clone(),
        events.clone(),
        &forge_poll,
        ariadne_daemon::timeouts::Timeouts::default(),
    );
    tunnel.start(&webhook_listen);
    let hosts = ariadne_daemon::hosts::Hosts::new(
        config.clone(),
        store.clone(),
        events.clone(),
        ariadne_daemon::timeouts::Timeouts::default(),
    )
    .await;
    hosts.start();
    hosts.start_load().await;
    let sched_tx = ariadne_daemon::scheduler::start(
        store.clone(),
        launcher.clone(),
        config.prevent_sleep,
        ariadne_daemon::timeouts::Timeouts::default(),
    );
    ariadne_daemon::portable::start_restart(
        launcher.clone(),
        telemetry.clone(),
        ariadne_daemon::timeouts::Timeouts::default(),
    );
    // A changed pull request is what starts, tells and ends its session.
    forge_poll.connect_scheduler(sched_tx.clone());
    let state = AppState {
        forge_poll,
        store,
        started_at: Instant::now(),
        started_at_utc: chrono::Utc::now(),
        launcher,
        sched_tx: Some(sched_tx),
        events,
        telemetry_store: telemetry_store.clone(),
        log_stream,
        agent_registry,
        prices,
        ai_permissions,
        tunnel: tunnel.clone(),
        hosts: hosts.clone(),
        reply_locks: Default::default(),
        plan_locks: Default::default(),
        base_fetches: Default::default(),
        placement: Default::default(),
        source_posts: Default::default(),
        link,
        closing: Default::default(),
        fleet: std::sync::Arc::new(ariadne_daemon::fleet::FleetStates::open(&config.root)),
        trajectories: Default::default(),
        model_ranking: Default::default(),
    };
    // A task move that the last stop ended never finishes: its mark goes,
    // and the draft it sent is cancelled (hosts).
    state.store.end_unfinished_moves().await?;
    // What an explanation cut before the last stop, and no longer reads
    // (explanations).
    state.launcher.remove_stale_explanation_cuts().await?;
    // Far tasks follow the hosts' status from the event bus (hosts).
    let far = ariadne_daemon::far::start(&state, ariadne_daemon::timeouts::Timeouts::default());
    let placer = http::placer::start(&state);
    let acp_shutdown = state.launcher.acp.clone();
    let agents_shutdown = state.agent_registry.clone();
    let agents = state.agent_registry.clone();
    let closing = state.closing.clone();
    let drain = ariadne_daemon::timeouts::Timeouts::default().shutdown_drain;
    let unix_app = http::socket_router(state.clone(), &config.tcp_allowed_origins);

    // The public ingress stops when shutdown starts: an open event stream
    // can hold the HTTP drain below for as long as its client stays.
    tokio::spawn(async move {
        shutdown_signal().await;
        // Open event streams end, so the HTTP drain is not held by them.
        closing.cancel();
        tunnel.shutdown().await;
        agents.shutdown().await;
        placer.shutdown().await;
        hosts.shutdown().await;
        far.shutdown().await;
        drop(webhook_listen);
        info!("webhook ingress stopped");
    });
    let result = match config.tcp_listen {
        Some(addr) => {
            let tcp_listener = TcpListener::bind(addr)
                .await
                .with_context(|| format!("binding tcp {addr}"))?;
            info!(%addr, "tcp listener enabled");
            let tcp_app = http::tcp_router(state, &config.tcp_allowed_origins);
            let unix_srv = http::serve(unix_listener, unix_app, shutdown_signal(), drain);
            let tcp_srv = http::serve(tcp_listener, tcp_app, shutdown_signal(), drain);
            tokio::try_join!(unix_srv, tcp_srv).map(|_| ())
        }
        None => http::serve(unix_listener, unix_app, shutdown_signal(), drain).await,
    };

    // Best-effort cleanup of runtime files.
    acp_shutdown.detach_relays().await;
    agents_shutdown.shutdown().await;
    failure_diagnosis.shutdown().await;
    // Flushes the last batch of logs and metrics; blocking (each provider
    // joins its own background thread), so off the async worker thread.
    tokio::task::spawn_blocking(move || telemetry.shutdown())
        .await
        .ok();
    telemetry_store.close().await;
    // Only while they are still this daemon's: one started after these
    // listeners closed owns the paths now (install-service-and-release).
    if socket_file.is_some() && file_identity(&config.socket_path) == socket_file {
        let _ = std::fs::remove_file(&config.socket_path);
    }
    if std::fs::read_to_string(&config.pid_file)
        .is_ok_and(|pid| pid.trim() == std::process::id().to_string())
    {
        let _ = std::fs::remove_file(&config.pid_file);
    }
    info!("ariadned stopped");

    result.context("http server error")
}

/// Refuse to start while another daemon answers on `path`.
async fn refuse_a_running_daemon(path: &std::path::Path) -> Result<()> {
    if !path.exists() {
        return Ok(());
    }
    let alive = tokio::time::timeout(Duration::from_secs(1), UnixStream::connect(path))
        .await
        .map(|r| r.is_ok())
        .unwrap_or(false);
    if alive {
        bail!(
            "another ariadned is already listening on {} — stop it first",
            path.display()
        );
    }
    Ok(())
}

/// The device and inode of the file at `path`, to tell it from a file
/// another process put at the same path later.
fn file_identity(path: &std::path::Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(path)
        .ok()
        .map(|meta| (meta.dev(), meta.ino()))
}

/// Bind the unix socket, refusing to start if another daemon already answers
/// on it, and cleaning up a stale socket file left by a crash.
async fn bind_unix_socket(config: &Config) -> Result<UnixListener> {
    let path = &config.socket_path;
    if path.exists() {
        refuse_a_running_daemon(path).await?;
        warn!(socket = %path.display(), "removing stale socket file");
        std::fs::remove_file(path)
            .with_context(|| format!("removing stale socket {}", path.display()))?;
    }

    let listener = ariadne_daemon::socket::bind_owner_only(path)
        .with_context(|| format!("binding unix socket {}", path.display()))?;
    info!(socket = %path.display(), "listening");
    Ok(listener)
}

/// Resolve on SIGINT (ctrl-c) or SIGTERM.
async fn shutdown_signal() {
    use tokio::signal::unix::{SignalKind, signal};
    let mut sigterm = signal(SignalKind::terminate()).expect("install SIGTERM handler");
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {},
        _ = sigterm.recv() => {},
    }
    info!("shutdown signal received");
}
