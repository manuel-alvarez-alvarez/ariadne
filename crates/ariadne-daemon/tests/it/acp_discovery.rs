//! Integration tests for ACP agent discovery and its cached API catalog.

use crate::common;

use std::sync::Arc;
use std::time::Duration;

use ariadne_daemon::acp_discovery::ManagerHomes;
use ariadne_daemon::timeouts::Timeouts;

use ariadne_store::AgentPin;

use axum::http::StatusCode;
use serde_json::{Value, json};

use common::acp::{install_package, option, script, stub_acp_agent};
use common::{Harness, HarnessBuilder, RUNS_OUT, TIMEOUT, eventually, harness, post, post_json};

fn home_with_agent(id: &str, bin: &str) -> std::path::PathBuf {
    let home = empty_home(std::path::Path::new(bin).parent().unwrap());
    std::fs::write(
        home.join("config.toml"),
        format!("[[acp_agents]]\nid = {id:?}\ncommand = [{bin:?}]\n"),
    )
    .unwrap();
    home
}

/// A home whose config registers no agent of its own: the registry is
/// whatever the `PATH` holds.
fn empty_home(dir: &std::path::Path) -> std::path::PathBuf {
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("config.toml"), "").unwrap();
    home
}

async fn harness_with_agent(id: &str, agent: &common::acp::StubAcpAgent) -> Harness {
    settled(harness().home(home_with_agent(id, &agent.bin)), id).await
}

/// A daemon that ran discovery, probing again until `id` answers for itself
/// — accepted, or rejected for a reason of its own. A probe under full-suite
/// load can run out its timeout, and no test reads a timed-out snapshot.
async fn settled(builder: HarnessBuilder, id: &str) -> Harness {
    let h = builder.discover_agents().await;
    eventually(TIMEOUT, "the probe to answer", || async {
        let settled =
            h.launcher.registry.agents().await.iter().any(|a| {
                a.id == id && a.rejection_reason.as_deref() != Some("discovery timed out")
            });
        if !settled {
            h.launcher.registry.refresh().await;
        }
        settled
    })
    .await;
    h
}

fn choice(value: &str, name: &str) -> Value {
    json!({"value": value, "name": name})
}

/// A registry index a test controls without a socket of its own: the
/// `IndexFetch` a test substitutes for `HttpsFetch` (acp_discovery.rs), so
/// what a test proves is the download logic — the storage, the fallback on
/// a failure or a refused document, the kept index surviving a restart —
/// never a second TLS stack built only to be trusted by the test.
///
/// `URL` is a fixed, unreachable `https` placeholder: `download_index`
/// checks the configured URL's scheme before it ever asks `fetch` for
/// bytes, so the configured value must still read as `https`, even though
/// nothing here ever dials it.
#[derive(Clone)]
struct IndexServer {
    response: std::sync::Arc<std::sync::Mutex<(StatusCode, String)>>,
    requests: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    stalled: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl IndexServer {
    const URL: &'static str = "https://stub-registry.test/index.json";

    fn new(document: String) -> Self {
        Self {
            response: std::sync::Arc::new(std::sync::Mutex::new((StatusCode::OK, document))),
            requests: std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            stalled: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }

    fn configure(&self, home: &std::path::Path) {
        let file = home.join("config.toml");
        let existing = std::fs::read_to_string(&file).unwrap();
        std::fs::write(
            file,
            format!("acp_registry_url = {:?}\n{existing}", Self::URL),
        )
        .unwrap();
    }

    fn requests(&self) -> usize {
        self.requests.load(std::sync::atomic::Ordering::SeqCst)
    }
}

impl ariadne_daemon::acp_discovery::IndexFetch for IndexServer {
    fn fetch<'a>(
        &'a self,
        _url: &'a str,
        timeout: Duration,
    ) -> futures_util::future::BoxFuture<'a, anyhow::Result<String>> {
        Box::pin(async move {
            self.requests
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if self.stalled.load(std::sync::atomic::Ordering::SeqCst) {
                tokio::time::timeout(timeout, std::future::pending::<()>())
                    .await
                    .unwrap_err();
                anyhow::bail!("stub registry request timed out");
            }
            let (status, body) = self.response.lock().unwrap().clone();
            if status.is_success() {
                Ok(body)
            } else {
                anyhow::bail!("stub registry answered {status}")
            }
        })
    }
}

fn downloaded_index() -> String {
    json!({"agents": [
        {"id": "downloaded-agent", "distribution": {"npx": {"package": "downloaded-agent@1"}}}
    ]})
    .to_string()
}

fn index_db(h: &Harness) -> sqlx::SqlitePool {
    sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect_lazy(&format!(
            "sqlite://{}",
            h.dir.path().join("test.db").display()
        ))
        .unwrap()
}

#[tokio::test]
async fn refresh_downloads_the_configured_index_and_registers_its_installed_agent() {
    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    let server = IndexServer::new(downloaded_index());
    let home = empty_home(dir.path());
    server.configure(&home);
    let h = harness()
        .home(home)
        .index_fetch(Arc::new(server.clone()))
        .agents_on_path(agent.path_with(&["downloaded-agent"]))
        .discover_agents()
        .await;
    assert_eq!(server.requests(), 0, "startup must not download");
    let initial: Vec<Value> = h.get("/v1/acp-agents").await;
    assert!(initial.is_empty());

    let agents: Vec<Value> = h.json(post("/v1/acp-agents/refresh"), StatusCode::OK).await;
    assert_eq!(server.requests(), 1);
    assert_eq!(agents.len(), 1, "{agents:#?}");
    assert_eq!(agents[0]["id"], "downloaded-agent");
    assert_eq!(agents[0]["status"], "ready");
    assert_eq!(agents[0]["command"], json!(["downloaded-agent"]));
    assert_eq!(
        h.launcher.registry.command_of("downloaded-agent"),
        Some(vec!["downloaded-agent".into()])
    );
}

#[tokio::test]
async fn a_newer_kept_index_survives_a_restart_without_a_download() {
    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    let path = agent.path_with(&["downloaded-agent", "goose"]);
    let server = IndexServer::new(downloaded_index());
    let home = empty_home(dir.path());
    server.configure(&home);
    let h = harness()
        .home(home.clone())
        .index_fetch(Arc::new(server.clone()))
        .agents_on_path(path.clone())
        .await;
    let _: Vec<Value> = h.json(post("/v1/acp-agents/refresh"), StatusCode::OK).await;
    // Open the database through a new store and construct a new registry.
    h.store.close().await;
    let store = ariadne_store::Store::open(h.dir.path().join("test.db"))
        .await
        .unwrap();
    let registry = ariadne_daemon::acp_discovery::AgentRegistry::new(&[], home, store, &path);
    let agents = registry.discover().await;
    assert_eq!(
        agents.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
        ["downloaded-agent"]
    );
    assert_eq!(server.requests(), 1, "the restart must not download");
}

#[tokio::test]
async fn a_kept_index_no_newer_than_the_snapshot_does_not_replace_it() {
    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    let path = agent.path_with(&["downloaded-agent", "goose"]);
    let server = IndexServer::new(downloaded_index());
    let home = empty_home(dir.path());
    server.configure(&home);
    let h = harness()
        .home(home.clone())
        .index_fetch(Arc::new(server.clone()))
        .agents_on_path(path.clone())
        .await;
    let _: Vec<Value> = h.json(post("/v1/acp-agents/refresh"), StatusCode::OK).await;
    for date in ["2026-12-27T23:59:59Z", "2026-12-28T00:00:00Z"] {
        sqlx::query("UPDATE acp_registry_index SET fetched_at = ?")
            .bind(date)
            .execute(&index_db(&h))
            .await
            .unwrap();
        let store = ariadne_store::Store::open(h.dir.path().join("test.db"))
            .await
            .unwrap();
        let registry =
            ariadne_daemon::acp_discovery::AgentRegistry::new(&[], home.clone(), store, &path);
        let agents = registry.discover().await;
        assert_eq!(
            agents.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
            ["goose"],
            "{date}"
        );
    }
    assert_eq!(server.requests(), 1);
}

#[tokio::test]
async fn a_kept_index_fetched_without_https_provenance_is_not_trusted() {
    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    let path = agent.path_with(&["downloaded-agent", "goose"]);
    let server = IndexServer::new(downloaded_index());
    let home = empty_home(dir.path());
    server.configure(&home);
    let h = harness()
        .home(home.clone())
        .index_fetch(Arc::new(server.clone()))
        .agents_on_path(path.clone())
        .await;
    let _: Vec<Value> = h.json(post("/v1/acp-agents/refresh"), StatusCode::OK).await;
    // A daemon upgraded from a version with no https check may still hold a
    // row an earlier download left over `http`; the kept row is checked
    // again on every read, not only when it is written.
    sqlx::query("UPDATE acp_registry_index SET url = ?")
        .bind("http://stub-registry.test/index.json")
        .execute(&index_db(&h))
        .await
        .unwrap();
    let store = ariadne_store::Store::open(h.dir.path().join("test.db"))
        .await
        .unwrap();
    let registry = ariadne_daemon::acp_discovery::AgentRegistry::new(&[], home, store, &path);
    let agents = registry.discover().await;
    assert_eq!(
        agents.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
        ["goose"],
        "a kept index with no https provenance must not be trusted"
    );
    assert_eq!(server.requests(), 1, "the restart must not download");
}

async fn failed_index_refresh(status: StatusCode, document: &str) {
    use tracing_subscriber::layer::SubscriberExt;

    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    let index = json!({"agents": [
        {"id": "downloaded-agent", "distribution": {"npx": {"package": "downloaded-agent@1"}}},
        {"id": "added-agent", "distribution": {"npx": {"package": "added-agent@1"}}}
    ]})
    .to_string();
    let server = IndexServer::new(index);
    let home = empty_home(dir.path());
    server.configure(&home);
    let path = agent.path_with(&["downloaded-agent"]);
    let h = harness()
        .home(home)
        .index_fetch(Arc::new(server.clone()))
        .agents_on_path(path)
        .await;
    let _: Vec<Value> = h.json(post("/v1/acp-agents/refresh"), StatusCode::OK).await;
    let before = h.store.acp_registry_index().await.unwrap().unwrap();
    *server.response.lock().unwrap() = (status, document.into());
    agent.path_with(&["added-agent"]);
    let mut setup = script();
    setup["config_options"] = json!([option("model-id", "model", "changed-model")]);
    stub_acp_agent(dir.path(), setup);
    let _guard = tracing::subscriber::set_default(
        tracing_subscriber::registry().with(h.telemetry.log_layer()),
    );
    let agents: Vec<Value> = h.json(post("/v1/acp-agents/refresh"), StatusCode::OK).await;
    assert_eq!(
        agents
            .iter()
            .map(|a| a["id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["downloaded-agent", "added-agent"],
        "refresh must rescan PATH"
    );
    let models: Vec<Value> = h.get("/v1/models").await;
    assert!(
        models
            .iter()
            .any(|m| m["id"] == "downloaded-agent:changed-model"),
        "{models:#?}"
    );
    let after = h.store.acp_registry_index().await.unwrap().unwrap();
    assert_eq!(after, before);
    h.telemetry.flush();
    let logs: ariadne_api::logs::LogSnapshotResponse = h.get("/v1/logs").await;
    assert!(
        logs.lines.iter().any(|line| line.level == "WARN"
            && line
                .message
                .contains("downloading the ACP registry index failed")),
        "{:#?}",
        logs.lines
    );
}

#[tokio::test]
async fn a_failed_download_keeps_the_index_and_still_rescans_and_reprobes() {
    failed_index_refresh(StatusCode::SERVICE_UNAVAILABLE, "unavailable").await;
}

#[tokio::test]
async fn a_refused_document_keeps_the_index_and_still_rescans_and_reprobes() {
    failed_index_refresh(StatusCode::OK, r#"{"agents":"invalid"}"#).await;
}

#[tokio::test]
async fn each_good_download_replaces_the_single_kept_index() {
    let dir = tempfile::tempdir().unwrap();
    let server = IndexServer::new(downloaded_index());
    let home = empty_home(dir.path());
    server.configure(&home);
    let h = harness()
        .home(home)
        .index_fetch(Arc::new(server.clone()))
        .await;
    let _: Vec<Value> = h.json(post("/v1/acp-agents/refresh"), StatusCode::OK).await;
    let replacement = r#"{"agents":[]}"#;
    *server.response.lock().unwrap() = (StatusCode::OK, replacement.into());
    let before = chrono::Utc::now();
    let _: Vec<Value> = h.json(post("/v1/acp-agents/refresh"), StatusCode::OK).await;
    let rows: Vec<(String, String, String)> =
        sqlx::query_as("SELECT url, document, fetched_at FROM acp_registry_index")
            .fetch_all(&index_db(&h))
            .await
            .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0, IndexServer::URL);
    assert_eq!(rows[0].1, replacement);
    let fetched = chrono::DateTime::parse_from_rfc3339(&rows[0].2).unwrap();
    assert!(fetched.timestamp_millis() >= before.timestamp_millis());
    assert!(fetched <= chrono::Utc::now());
}

#[tokio::test]
async fn a_stalled_index_body_times_out_and_keeps_the_last_good_copy() {
    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    let server = IndexServer::new(downloaded_index());
    let home = empty_home(dir.path());
    server.configure(&home);
    let h = harness()
        .home(home)
        .index_fetch(Arc::new(server.clone()))
        .agents_on_path(agent.path_with(&["downloaded-agent"]))
        .timeouts(Timeouts {
            registry_download: RUNS_OUT,
            ..Timeouts::default()
        })
        .await;
    let _: Vec<Value> = h.json(post("/v1/acp-agents/refresh"), StatusCode::OK).await;
    let before = h.store.acp_registry_index().await.unwrap().unwrap();
    server
        .stalled
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let agents: Vec<Value> = tokio::time::timeout(
        TIMEOUT,
        h.json(post("/v1/acp-agents/refresh"), StatusCode::OK),
    )
    .await
    .expect("the download must time out");
    assert_eq!(server.requests(), 2);
    assert_eq!(agents[0]["id"], "downloaded-agent");
    assert_eq!(agents[0]["status"], "ready");
    assert_eq!(h.store.acp_registry_index().await.unwrap().unwrap(), before);
}

/// The registry is the agents of the shipped index the daemon's `PATH`
/// holds, and the configured agents after them. A `binary` entry is run by
/// the command the index gives it — `goose` with `acp` behind it — and every
/// entry says where it came from.
#[tokio::test]
async fn the_api_lists_an_installed_index_agent_and_one_user_agent() {
    let dir = tempfile::tempdir().unwrap();
    let mut setup = script();
    setup["capabilities"]["sessionCapabilities"]["list"] = json!({});
    let agent = stub_acp_agent(dir.path(), setup);
    let path = agent.path_with(&["goose"]);
    let h = settled(
        harness()
            .home(home_with_agent("test-agent", &agent.bin))
            .agents_on_path(path),
        "goose",
    )
    .await;

    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    let ids: Vec<&str> = agents.iter().filter_map(|a| a["id"].as_str()).collect();
    assert_eq!(ids, ["goose", "test-agent"], "{agents:#?}");
    let goose = &agents[0];
    assert_eq!(goose["command"], json!(["goose", "acp"]), "{goose}");
    assert_eq!(goose["source"], "registry", "{goose}");
    assert_eq!(goose["status"], "ready", "{goose}");
    assert_eq!(
        goose["icon"], "https://cdn.agentclientprotocol.com/registry/v1/latest/goose.svg",
        "a registry agent carries the icon URL of the index: {goose}"
    );
    let custom = &agents[1];
    assert_eq!(custom["source"], "config", "{custom}");
    assert!(
        custom["icon"].is_null(),
        "a config entry has no icon: {custom}"
    );
    assert_eq!(custom["status"], "ready");
    assert_eq!(custom["capabilities"]["session_load"], true);
    assert_eq!(custom["degraded"], json!([]));

    let doc: Value = h.get("/api-docs/openapi.json").await;
    assert!(doc["paths"]["/v1/acp-agents"]["get"].is_object());
    assert!(doc["paths"]["/v1/acp-agents/refresh"]["post"].is_object());
    assert!(doc["components"]["schemas"]["AcpAgentDto"].is_object());
}

/// Ariadne installs nothing: an agent of the index that no name of it finds
/// on the `PATH` is no agent of this daemon, and a `PATH` holding none of
/// them leaves a daemon with only the agents its config names — here, none.
#[tokio::test]
async fn an_empty_path_registers_no_agent() {
    let dir = tempfile::tempdir().unwrap();
    let h = harness()
        .home(empty_home(dir.path()))
        .discover_agents()
        .await;

    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    assert_eq!(agents, Vec::<Value>::new(), "{agents:#?}");
    let models: Vec<Value> = h.get("/v1/models").await;
    assert_eq!(models, Vec::<Value>::new(), "{models:#?}");
}

/// A relative `PATH` entry names a directory of whoever started the daemon,
/// and an empty entry — the whole of an empty `PATH` — names that directory
/// too. An agent is not taken from there, however plainly the name is there
/// to be found: the probe runs in a directory of its own, and would look for
/// that file somewhere else again.
#[tokio::test]
async fn a_relative_path_entry_registers_no_agent() {
    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    let installed = agent.path_with(&["goose"]);
    let relative = from_this_directory(std::path::Path::new(&installed));
    assert!(
        ariadne_core::probe::is_executable(&std::path::Path::new(&relative).join("goose")),
        "the relative entry names the stub: {relative:?}"
    );

    let h = harness()
        .home(empty_home(dir.path()))
        .agents_on_path(relative)
        .discover_agents()
        .await;

    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    assert_eq!(agents, Vec::<Value>::new(), "{agents:#?}");
}

/// Only the entry is dropped, never the search: an agent named by a relative
/// entry and by an absolute one behind it is taken from the absolute one, as
/// a `PATH` search takes the first directory that holds what it looks for.
#[tokio::test]
async fn an_absolute_entry_behind_a_relative_one_is_still_searched() {
    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    let installed = agent.path_with(&["goose"]);
    // The same `goose`, under a relative entry and an absolute one.
    let relative = from_this_directory(std::path::Path::new(&installed));
    let path = std::env::join_paths([relative, installed]).unwrap();
    let h = settled(
        harness().home(empty_home(dir.path())).agents_on_path(path),
        "goose",
    )
    .await;

    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    let ids: Vec<&str> = agents.iter().filter_map(|a| a["id"].as_str()).collect();
    assert_eq!(ids, ["goose"], "{agents:#?}");
    assert_eq!(agents[0]["command"], json!(["goose", "acp"]));
    assert_eq!(agents[0]["status"], "ready", "{:#?}", agents[0]);
}

/// `dir`, written from the directory this test runs in: the same directory,
/// named relatively.
fn from_this_directory(dir: &std::path::Path) -> std::ffi::OsString {
    let here = std::env::current_dir().unwrap();
    // One step up for every component below the root, then down again.
    let mut path: std::path::PathBuf = here.components().skip(1).map(|_| "..").collect();
    path.push(dir.strip_prefix("/").unwrap());
    path.into_os_string()
}

/// An `npx` entry is installed under the name of its package as often as
/// under its own id, so both are tried. `claude-acp` is the package
/// `@agentclientprotocol/claude-agent-acp`, whose command is
/// `claude-agent-acp`, and the agent takes the registry id all the same.
/// The command found under that name is the package's own file, which is
/// what makes it the agent's rather than another program's.
#[tokio::test]
async fn an_npx_agent_is_found_under_the_name_of_its_package() {
    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    let path =
        agent.path_with_packaged(&[("@agentclientprotocol/claude-agent-acp", "claude-agent-acp")]);
    let h = settled(
        harness().home(empty_home(dir.path())).agents_on_path(path),
        "claude-acp",
    )
    .await;

    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    let ids: Vec<&str> = agents.iter().filter_map(|a| a["id"].as_str()).collect();
    assert_eq!(ids, ["claude-acp"], "{agents:#?}");
    assert_eq!(agents[0]["command"], json!(["claude-agent-acp"]));
    assert_eq!(agents[0]["status"], "ready", "{:#?}", agents[0]);
    assert_eq!(
        h.launcher.registry.command_of("claude-acp"),
        Some(vec!["claude-agent-acp".to_string()])
    );
}

/// A home for a fake Volta install: `tools/user/bins/<bin_name>.json`,
/// naming `package` the way Volta's own record of what it linked would.
fn volta_home(dir: &std::path::Path, bin_name: &str, package: &str) -> std::path::PathBuf {
    let home = dir.join("volta-home");
    let bins = home.join("tools/user/bins");
    std::fs::create_dir_all(&bins).unwrap();
    std::fs::write(
        bins.join(format!("{bin_name}.json")),
        json!({"package": package}).to_string(),
    )
    .unwrap();
    home
}

/// A fake asdf or mise install: `<data_dir>/installs/<plugin>/<version>/bin/<name>`,
/// a symlink reaching `program` by way of `package`'s own directories — the
/// file the real tool's shim never is, but the one the manager itself keeps.
fn plugin_install(
    data_dir: &std::path::Path,
    plugin: &str,
    version: &str,
    name: &str,
    package: &str,
    program: &std::path::Path,
) {
    install_package(data_dir, package, name, program);
    let deep = data_dir
        .join("packages")
        .join(package)
        .join("bin")
        .join(name);
    let bin_dir = data_dir
        .join("installs")
        .join(plugin)
        .join(version)
        .join("bin");
    std::fs::create_dir_all(&bin_dir).unwrap();
    let link = bin_dir.join(name);
    let _ = std::fs::remove_file(&link);
    std::os::unix::fs::symlink(&deep, &link).unwrap();
}

/// Three fake manager homes, none of which exist unless a test fills one in:
/// what a volta/asdf/mise check reads when the test is not about it.
fn no_manager_homes(dir: &std::path::Path) -> ManagerHomes {
    ManagerHomes {
        volta: dir.join("no-volta-home"),
        asdf: dir.join("no-asdf-home"),
        mise: dir.join("no-mise-home"),
    }
}

/// A Volta shim never reaches the package by its symlink chain — Volta
/// links every tool under one shim binary and tells them apart by name
/// alone — so only Volta's own record of what it linked proves it: its
/// `tools/user/bins/claude-agent-acp.json` naming the registry's package.
#[tokio::test]
async fn a_volta_shim_naming_the_right_package_is_registered() {
    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    let path = agent.path_with(&["claude-agent-acp"]);
    let homes = ManagerHomes {
        volta: volta_home(
            dir.path(),
            "claude-agent-acp",
            "@agentclientprotocol/claude-agent-acp",
        ),
        ..no_manager_homes(dir.path())
    };
    let h = settled(
        harness()
            .home(empty_home(dir.path()))
            .agents_on_path(path)
            .manager_homes(homes),
        "claude-acp",
    )
    .await;

    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    let ids: Vec<&str> = agents.iter().filter_map(|a| a["id"].as_str()).collect();
    assert_eq!(ids, ["claude-acp"], "{agents:#?}");
    assert_eq!(agents[0]["status"], "ready", "{:#?}", agents[0]);
    assert_eq!(agents[0]["command"], json!(["claude-agent-acp"]));
    assert_eq!(
        h.launcher.registry.command_of("claude-acp"),
        Some(vec!["claude-agent-acp".to_string()])
    );
}

/// A Volta file naming some other package proves nothing of this one: the
/// entry falls to the ACP probe like any other unproven name. First, with
/// no `agentInfo.name` of its own, the probe proves nothing either, and the
/// entry is dropped outright — which a Volta check that wrongly accepted
/// the wrong package never would, since a proven entry only drops for a
/// refused protocol. Only once the probe itself answers the real package is
/// the same entry kept.
#[tokio::test]
async fn a_volta_shim_naming_a_different_package_goes_to_the_probe() {
    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    let path = agent.path_with(&["claude-agent-acp"]);
    let homes = ManagerHomes {
        volta: volta_home(dir.path(), "claude-agent-acp", "@other-vendor/other-cli"),
        ..no_manager_homes(dir.path())
    };
    let h = harness()
        .home(empty_home(dir.path()))
        .agents_on_path(path)
        .manager_homes(homes)
        .discover_agents()
        .await;
    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    assert!(
        !agents.iter().any(|a| a["id"] == "claude-acp"),
        "a Volta file for another package must not prove this one: {agents:#?}"
    );

    let mut matching = script();
    matching["agent_info"] =
        json!({"name": "@agentclientprotocol/claude-agent-acp", "version": "1.0"});
    agent.reprogram(matching);
    h.launcher.registry.refresh().await;
    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    let claude = agents
        .iter()
        .find(|a| a["id"] == "claude-acp")
        .unwrap_or_else(|| panic!("the probe's own answer must register it: {agents:#?}"));
    assert_eq!(claude["status"], "ready", "{claude}");
}

/// A pnpm global shim is a script, not a symlink, so the chain from it never
/// reaches the package either: its own text names the package in a comment,
/// the way a real shim's resolved path would, and that text is what proves
/// it.
#[tokio::test]
async fn a_pnpm_shim_naming_the_right_package_is_registered() {
    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    let path = agent.path_as_pnpm_shim("claude-agent-acp");
    let h = settled(
        harness().home(empty_home(dir.path())).agents_on_path(path),
        "claude-acp",
    )
    .await;

    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    let ids: Vec<&str> = agents.iter().filter_map(|a| a["id"].as_str()).collect();
    assert_eq!(ids, ["claude-acp"], "{agents:#?}");
    assert_eq!(agents[0]["status"], "ready", "{:#?}", agents[0]);
    assert_eq!(agents[0]["command"], json!(["claude-agent-acp"]));
}

/// A path is a whole component, not a substring: a shim naming
/// `claude-agent-acp-legacy` — a package of its own that merely shares the
/// real one's name as a prefix — must not prove the real package. With no
/// `agentInfo.name` of its own, the entry is dropped outright; a substring
/// check would have wrongly proven it and kept it listed instead.
#[tokio::test]
async fn a_pnpm_shim_naming_a_similarly_prefixed_package_does_not_pass_check_2() {
    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    let path = agent.path_as_pnpm_shim_for_a_similarly_prefixed_package("claude-agent-acp");
    let h = harness()
        .home(empty_home(dir.path()))
        .agents_on_path(path)
        .discover_agents()
        .await;

    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    assert!(
        !agents.iter().any(|a| a["id"] == "claude-acp"),
        "a shim naming a similarly prefixed package must not prove the real one: {agents:#?}"
    );
}

/// asdf and mise both shim by plugin and version rather than by symlink, so
/// the chain from the shim on `PATH` never reaches the package either: only
/// the install each manager keeps under its own data directory does, and
/// that install is what the check reads.
#[tokio::test]
async fn an_asdf_shim_and_a_mise_shim_with_a_matching_install_are_registered() {
    let dir = tempfile::tempdir().unwrap();
    let index = json!({
        "agents": [
            {"id": "asdf-agent", "distribution": {"npx": {"package": "@vendor/asdf-cli@1.0.0"}}},
            {"id": "mise-agent", "distribution": {"npx": {"package": "@vendor/mise-cli@1.0.0"}}}
        ]
    });
    let agent = stub_acp_agent(dir.path(), script());
    let path = agent.path_with(&["asdf-cli", "mise-cli"]);
    let program = std::path::Path::new(&agent.bin);

    let asdf_home = dir.path().join("asdf-home");
    plugin_install(
        &asdf_home,
        "nodejs",
        "20.1.0",
        "asdf-cli",
        "@vendor/asdf-cli",
        program,
    );
    let mise_home = dir.path().join("mise-home");
    plugin_install(
        &mise_home,
        "node",
        "22.0.0",
        "mise-cli",
        "@vendor/mise-cli",
        program,
    );

    let h = settled(
        harness()
            .home(empty_home(dir.path()))
            .agents_on_path(path)
            .acp_index(index.to_string())
            .manager_homes(ManagerHomes {
                asdf: asdf_home,
                mise: mise_home,
                ..no_manager_homes(dir.path())
            }),
        "asdf-agent",
    )
    .await;

    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    let find = |id: &str| {
        agents
            .iter()
            .find(|a| a["id"] == id)
            .unwrap_or_else(|| panic!("no {id:?} in {agents:#?}"))
    };
    assert_eq!(find("asdf-agent")["status"], "ready", "{:#?}", agents);
    assert_eq!(find("mise-agent")["status"], "ready", "{:#?}", agents);
}

/// Neither the symlink chain nor a manager's own file proves this shim, so
/// discovery marks it unproven and lets the ACP probe decide — kept here
/// because the probe's `agentInfo.name` answers exactly the registry
/// package, unpinned.
#[tokio::test]
async fn an_unproven_shim_is_registered_when_the_probe_names_the_package() {
    let dir = tempfile::tempdir().unwrap();
    let mut setup = script();
    setup["agent_info"] =
        json!({"name": "@agentclientprotocol/claude-agent-acp", "version": "1.0"});
    let agent = stub_acp_agent(dir.path(), setup);
    let path = agent.path_with(&["claude-agent-acp"]);
    let h = settled(
        harness().home(empty_home(dir.path())).agents_on_path(path),
        "claude-acp",
    )
    .await;

    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    let ids: Vec<&str> = agents.iter().filter_map(|a| a["id"].as_str()).collect();
    assert_eq!(ids, ["claude-acp"], "{agents:#?}");
    assert_eq!(agents[0]["status"], "ready", "{:#?}", agents[0]);
}

/// An unproven entry's probe has to prove the identity itself, not merely
/// negotiate the protocol: a wrong `agentInfo.name`, no `agentInfo` at all,
/// or running out of time all drop the entry outright — unlike a proven
/// entry, which a timeout leaves listed with what it measured.
#[tokio::test]
async fn an_unproven_shim_is_dropped_unless_the_probe_names_it_exactly() {
    for agent_info in [
        Some(json!({"name": "something-else", "version": "1.0"})),
        None,
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut setup = script();
        if let Some(info) = agent_info {
            setup["agent_info"] = info;
        }
        let agent = stub_acp_agent(dir.path(), setup);
        let path = agent.path_with(&["claude-agent-acp"]);
        let h = harness()
            .home(empty_home(dir.path()))
            .agents_on_path(path)
            .discover_agents()
            .await;

        let agents: Vec<Value> = h.get("/v1/acp-agents").await;
        assert!(
            !agents.iter().any(|a| a["id"] == "claude-acp"),
            "{agents:#?}"
        );
    }

    // A timeout drops an unproven entry outright, the one way its probe
    // differs from a proven entry's: that one stays listed with the little
    // it showed before time ran out.
    let dir = tempfile::tempdir().unwrap();
    let mut setup = script();
    setup["silent_methods"] = json!(["initialize"]);
    let agent = stub_acp_agent(dir.path(), setup);
    let path = agent.path_with(&["claude-agent-acp"]);
    let h = harness()
        .home(empty_home(dir.path()))
        .agents_on_path(path)
        .discover_agents()
        .timeouts(Timeouts {
            probe: RUNS_OUT,
            ..Timeouts::default()
        })
        .await;

    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    assert!(
        !agents.iter().any(|a| a["id"] == "claude-acp"),
        "{agents:#?}"
    );
}

/// `code` is MiniMax Code's command, and also most editors': common enough
/// that the daemon never starts a program of that name on the strength of a
/// guess alone — it is dropped before the probe even gets to say no.
#[tokio::test]
async fn a_skip_listed_program_name_is_never_started() {
    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    let path = agent.path_with(&["code"]);
    let index = json!({
        "agents": [
            {"id": "minimax-code", "distribution": {"npx": {"package": "@minimax-ai/code@0.2.7"}}}
        ]
    });
    let h = harness()
        .home(empty_home(dir.path()))
        .agents_on_path(path)
        .acp_index(index.to_string())
        .discover_agents()
        .await;

    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    assert!(
        !agents.iter().any(|a| a["id"] == "minimax-code"),
        "{agents:#?}"
    );
    assert_eq!(
        agent.pid(),
        None,
        "a skip-listed program must never be started"
    );
}

/// Claude's build and its npm package share the name `claude-agent-acp`, which
/// needs proof. A program that fails it does not hide a `claude-acp` beside it:
/// the registry id is tried first.
#[tokio::test]
async fn an_unproven_build_name_does_not_hide_the_registry_id() {
    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    let h = harness()
        .home(empty_home(dir.path()))
        .agents_on_path(agent.path_with(&["claude-acp", "claude-agent-acp"]))
        .discover_agents()
        .await;
    assert_eq!(
        h.launcher.registry.command_of("claude-acp"),
        Some(vec!["claude-acp".to_string()])
    );
}

/// Kimi Code and Qwen Code install a command that is neither their registry id
/// nor their package name. Such a command needs the same proof as a package
/// name: an unrelated program called `kimi` is not the agent.
#[tokio::test]
async fn an_agent_is_found_under_the_command_its_package_installs() {
    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    let path = agent.path_with_packaged(&[
        ("@moonshot-ai/kimi-code", "kimi"),
        ("@qwen-code/qwen-code", "qwen"),
    ]);
    let h = settled(
        harness().home(empty_home(dir.path())).agents_on_path(path),
        "kimi-code",
    )
    .await;
    assert_eq!(
        h.launcher.registry.command_of("kimi-code"),
        Some(vec!["kimi".to_string(), "acp".to_string()])
    );
    assert_eq!(
        h.launcher.registry.command_of("qwen-code"),
        Some(vec!["qwen".to_string(), "--acp".to_string()])
    );

    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    let h = harness()
        .home(empty_home(dir.path()))
        .agents_on_path(agent.path_with(&["kimi"]))
        .discover_agents()
        .await;
    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    assert!(
        !agents.iter().any(|a| a["id"] == "kimi-code"),
        "{agents:#?}"
    );
}

/// A package's name is nobody's in particular: `@minimax-ai/code` installs
/// `code`, and so does an editor that speaks no ACP at all. A program found
/// under a package's name is the agent only where the package put it there,
/// and one that no package did is passed over — it is never started, and the
/// entry it was found for is registered as nothing.
#[tokio::test]
async fn a_program_that_only_shares_a_package_name_is_not_the_agent() {
    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    // `code` is this stub, and a working ACP agent: only where it comes from
    // keeps it from answering for MiniMax Code.
    agent.path_with(&["code"]);
    let path = agent.path_with_packaged(&[("installed-agent", "installed-agent")]);
    let index = json!({
        "version": "1.0.0",
        "agents": [
            {
                "id": "minimax-code",
                "distribution": {"npx": {"package": "@minimax-ai/code@0.2.7", "args": ["acp"]}}
            },
            {
                "id": "installed-agent",
                "distribution": {"npx": {"package": "installed-agent@1.0.0"}}
            }
        ]
    });
    let h = settled(
        harness()
            .home(empty_home(dir.path()))
            .agents_on_path(path)
            .acp_index(index.to_string()),
        "installed-agent",
    )
    .await;

    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    let ids: Vec<&str> = agents.iter().filter_map(|a| a["id"].as_str()).collect();
    assert_eq!(ids, ["installed-agent"], "{agents:#?}");
    assert_eq!(h.launcher.registry.command_of("minimax-code"), None);
}

/// Where the package did put it, the probe still has the last word: a
/// program installed under the package's name that speaks no ACP is not the
/// agent either, and the entry is registered as nothing rather than listed
/// as an agent that is here and broken.
#[tokio::test]
async fn a_program_under_the_package_name_that_speaks_no_acp_is_registered_as_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    let path = agent.path_with_packaged(&[("installed-agent", "installed-agent")]);
    common::acp::install_package(
        std::path::Path::new(&path),
        "@vendor/quiet-cli",
        "quiet-cli",
        std::path::Path::new("/bin/echo"),
    );
    let index = json!({
        "version": "1.0.0",
        "agents": [
            {
                "id": "quiet",
                "distribution": {"npx": {"package": "@vendor/quiet-cli@1.0.0", "args": ["acp"]}}
            },
            {
                "id": "installed-agent",
                "distribution": {"npx": {"package": "installed-agent@1.0.0"}}
            }
        ]
    });
    let h = settled(
        harness()
            .home(empty_home(dir.path()))
            .agents_on_path(path)
            .acp_index(index.to_string()),
        "installed-agent",
    )
    .await;

    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    let ids: Vec<&str> = agents.iter().filter_map(|a| a["id"].as_str()).collect();
    assert_eq!(ids, ["installed-agent"], "{agents:#?}");
    assert_eq!(h.launcher.registry.command_of("quiet"), None);
}

/// Only an answer takes an agent off the registry. A probe that runs out of
/// time showed nothing either way, and the agent — found under its package
/// name like any npm-installed one — is listed with what it did show, so a
/// loaded machine never loses the agent its goals are pinned to.
#[tokio::test]
async fn a_package_named_agent_whose_probe_times_out_is_still_registered() {
    let dir = tempfile::tempdir().unwrap();
    let mut setup = script();
    setup["silent_methods"] = json!(["initialize"]);
    let agent = stub_acp_agent(dir.path(), setup);
    let path = agent.path_with_packaged(&[("@vendor/mute-cli", "mute-cli")]);
    let index = json!({
        "version": "1.0.0",
        "agents": [
            {
                "id": "mute",
                "distribution": {"npx": {"package": "@vendor/mute-cli@1.0.0", "args": ["acp"]}}
            }
        ]
    });
    let h = harness()
        .home(empty_home(dir.path()))
        .agents_on_path(path)
        .acp_index(index.to_string())
        .discover_agents()
        .timeouts(Timeouts {
            probe: RUNS_OUT,
            ..Timeouts::default()
        })
        .await;

    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    let ids: Vec<&str> = agents.iter().filter_map(|a| a["id"].as_str()).collect();
    assert_eq!(ids, ["mute"], "{agents:#?}");
    assert_eq!(agents[0]["status"], "rejected", "{:#?}", agents[0]);
    assert_eq!(
        agents[0]["rejection_reason"],
        json!("discovery timed out"),
        "{:#?}",
        agents[0]
    );
    assert_eq!(
        h.launcher.registry.command_of("mute"),
        Some(vec!["mute-cli".to_string(), "acp".to_string()])
    );
}

/// The index decides the command: a package entry is looked up under the
/// entry id first and under the package name after it — without its
/// `@scope/` and without the version it is pinned to — and the
/// distribution's arguments follow whichever name answered.
#[tokio::test]
async fn the_index_maps_an_entry_to_the_first_name_the_path_holds() {
    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    agent.path_with(&["under-its-id", "id-cli"]);
    let path = agent.path_with_packaged(&[("packaged-cli", "packaged-cli")]);
    let index = json!({
        "version": "1.0.0",
        "agents": [
            {
                "id": "packaged",
                "distribution": {"uvx": {"package": "packaged-cli==0.1.44", "args": ["acp"]}}
            },
            {
                "id": "under-its-id",
                "distribution": {"npx": {"package": "@scope/id-cli@2.0.0", "args": ["--acp"]}}
            },
            {
                "id": "absent",
                "distribution": {"npx": {"package": "absent-cli@1.0.0", "args": ["--acp"]}}
            }
        ]
    });
    let h = settled(
        harness()
            .home(empty_home(dir.path()))
            .agents_on_path(path)
            .acp_index(index.to_string()),
        "packaged",
    )
    .await;

    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    let ids: Vec<&str> = agents.iter().filter_map(|a| a["id"].as_str()).collect();
    assert_eq!(ids, ["packaged", "under-its-id"], "{agents:#?}");
    assert_eq!(agents[0]["command"], json!(["packaged-cli", "acp"]));
    assert_eq!(agents[1]["command"], json!(["under-its-id", "--acp"]));
}

/// The id rule is the id's, not the config's: an index entry whose id could
/// never be pinned — it carries the catalog delimiter, or it is empty — is
/// refused where it stands, as a configured entry of that id is. It is
/// listed with the reason, it is never started, and it resolves to nothing.
#[tokio::test]
async fn an_index_id_that_cannot_be_pinned_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    let path = agent.path_with_packaged(&[
        ("odd-agent", "odd-agent"),
        ("nameless-agent", "nameless-agent"),
    ]);
    let index = json!({
        "version": "1.0.0",
        "agents": [
            {"id": "my:agent", "distribution": {"npx": {"package": "odd-agent@1.0.0"}}},
            {"id": "", "distribution": {"npx": {"package": "nameless-agent@1.0.0"}}}
        ]
    });
    let h = settled(
        harness()
            .home(empty_home(dir.path()))
            .agents_on_path(path)
            .acp_index(index.to_string()),
        "my:agent",
    )
    .await;

    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    let entry = |id: &str| {
        agents
            .iter()
            .find(|a| a["id"] == id)
            .unwrap_or_else(|| panic!("no {id:?} in {agents:#?}"))
    };
    let delimiter = entry("my:agent");
    assert_eq!(delimiter["status"], "rejected", "{delimiter}");
    assert!(
        delimiter["rejection_reason"]
            .as_str()
            .unwrap()
            .contains("contains `:`"),
        "{delimiter}"
    );
    let nameless = entry("");
    assert_eq!(nameless["status"], "rejected", "{nameless}");
    assert!(
        nameless["rejection_reason"]
            .as_str()
            .unwrap()
            .contains("the id is empty"),
        "{nameless}"
    );

    assert!(h.launcher.registry.command_of("my:agent").is_none());
    assert!(h.launcher.registry.command_of("").is_none());
    assert_eq!(
        agent.methods(),
        Vec::<String>::new(),
        "a refused entry is never started"
    );
}

/// A configured entry takes over the id it names: the agent of that id is
/// the user's command, listed once and sourced from the config, and that is
/// the command a launch of it runs.
#[tokio::test]
async fn a_configured_agent_replaces_the_discovered_agent_of_its_id() {
    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    let path = agent.path_with(&["goose"]);
    let home = std::path::Path::new(&agent.bin)
        .parent()
        .unwrap()
        .join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(
        home.join("config.toml"),
        format!(
            "[[acp_agents]]\nid = \"goose\"\ncommand = [{bin:?}, \"--configured\"]\n",
            bin = agent.bin
        ),
    )
    .unwrap();
    let h = settled(harness().home(home).agents_on_path(path), "goose").await;

    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    let ids: Vec<&str> = agents.iter().filter_map(|a| a["id"].as_str()).collect();
    assert_eq!(ids, ["goose"], "{agents:#?}");
    assert_eq!(agents[0]["source"], "config", "{:#?}", agents[0]);
    assert_eq!(agents[0]["command"], json!([agent.bin, "--configured"]));

    // What a seat pinned to that id is started with is the configured
    // command, arguments and all.
    let repo = h.repository(&h.git_repo("repo")).await;
    let goal = h
        .goal_on(
            &repo,
            AgentPin {
                model: "goose:old-model".into(),
                effort: None,
            },
        )
        .await;
    let session = h.launcher.spawn_orchestrator(&goal.id).await.unwrap();
    eventually(TIMEOUT, "the orchestrator to start", || async {
        !agent.launches_for(&session.id).is_empty()
    })
    .await;
    assert_eq!(
        agent.launches_for(&session.id),
        vec![vec!["--configured".to_string()]]
    );
}

/// Runtime-compatible option-name fallbacks enter models and efforts in the catalog.
#[tokio::test]
async fn model_and_effort_name_fallbacks_enter_the_discovered_catalog() {
    let dir = tempfile::tempdir().unwrap();
    let mut setup = script();
    setup["config_options"] = json!([
        {
            "id": "model", "name": "Model", "category": "mode",
            "type": "select", "currentValue": "small",
            "options": [choice("small", "Small"), choice("large", "Large")]
        },
        {
            "id": "reasoning", "name": "Effort", "category": "mode",
            "type": "select", "currentValue": "high",
            "options": [choice("low", "Low"), choice("high", "High")]
        }
    ]);
    let agent = stub_acp_agent(dir.path(), setup);
    let h = harness_with_agent("test-agent", &agent).await;

    let models: Vec<Value> = h.get("/v1/models").await;
    let found: Vec<&Value> = models
        .iter()
        .filter(|model| model["agent_id"] == "test-agent")
        .collect();
    assert_eq!(
        found
            .iter()
            .map(|m| m["id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["test-agent:small", "test-agent:large"]
    );
    for model in found {
        assert!(model.get("agent_kind").is_none(), "{model}");
        assert_eq!(model["efforts"][0]["id"], "low");
        assert_eq!(model["efforts"][1]["id"], "high");
        assert_eq!(model["efforts"][1]["default"], true);
    }
}

/// A missing model option rejects the agent and explains the rejection through doctor.
#[tokio::test]
async fn an_agent_without_a_model_option_is_rejected_and_doctor_shows_why() {
    let dir = tempfile::tempdir().unwrap();
    let mut setup = script();
    setup["config_options"] = json!([option("effort-id", "thought_level", "low")]);
    let agent = stub_acp_agent(dir.path(), setup);
    let h = harness_with_agent("no-model", &agent).await;

    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    let rejected = agents.iter().find(|a| a["id"] == "no-model").unwrap();
    assert_eq!(rejected["status"], "rejected");
    assert!(
        rejected["rejection_reason"]
            .as_str()
            .unwrap()
            .contains("model")
    );

    let doctor: Value = h.get("/v1/doctor").await;
    let rejected = doctor["acp_agents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == "no-model")
        .unwrap();
    assert!(
        rejected["rejection_reason"]
            .as_str()
            .unwrap()
            .contains("model")
    );
}

/// Every missing optional capability has its own degradation flag.
#[tokio::test]
async fn every_optional_capability_gap_sets_its_degraded_flag() {
    let dir = tempfile::tempdir().unwrap();
    let mut setup = script();
    setup["capabilities"] = json!({"loadSession": {}});
    setup["config_options"] = json!([{
        "id": "model-id", "name": "Model", "category": "model",
        "type": "select", "currentValue": "small",
        "options": [choice("small", "Small")]
    }]);
    let agent = stub_acp_agent(dir.path(), setup);
    let h = harness_with_agent("degraded", &agent).await;

    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    let degraded = agents.iter().find(|a| a["id"] == "degraded").unwrap();
    assert_eq!(degraded["status"], "ready");
    assert_eq!(degraded["capabilities"]["thought_level"], false);
    assert_eq!(degraded["capabilities"]["session_load"], false);
    assert_eq!(
        degraded["degraded"],
        json!(["no_efforts", "no_restart_resume"])
    );
}

/// Version one and session creation are both required.
#[tokio::test]
async fn every_required_acp_capability_is_enforced() {
    let cases = [
        ("wrong-version", json!({"protocol_version": 2}), "version 1"),
        (
            "no-new",
            json!({"unsupported_methods": ["session/new"]}),
            "session/new",
        ),
    ];
    for (id, changes, reason) in cases {
        let dir = tempfile::tempdir().unwrap();
        let mut setup = script();
        for (key, value) in changes.as_object().unwrap() {
            setup[key] = value.clone();
        }
        let agent = stub_acp_agent(dir.path(), setup);
        let h = harness_with_agent(id, &agent).await;
        let agents: Vec<Value> = h.get("/v1/acp-agents").await;
        let rejected = agents.iter().find(|agent| agent["id"] == id).unwrap();
        assert_eq!(rejected["status"], "rejected", "{id}: {rejected}");
        assert!(
            rejected["rejection_reason"]
                .as_str()
                .unwrap()
                .contains(reason),
            "{id}: {rejected}"
        );
    }
}

/// Discovery never prompts — a prompt would be a real model turn, billed on
/// every probe — so an agent that refuses `session/prompt` is still ready.
#[tokio::test]
async fn discovery_sends_no_prompt() {
    let dir = tempfile::tempdir().unwrap();
    let mut setup = script();
    setup["unsupported_methods"] = json!(["session/prompt"]);
    let agent = stub_acp_agent(dir.path(), setup);
    let h = harness_with_agent("unprompted", &agent).await;

    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    let ready = agents.iter().find(|a| a["id"] == "unprompted").unwrap();
    assert_eq!(ready["status"], "ready", "{ready}");
    let methods = agent.methods();
    assert!(methods.contains(&"session/new".to_string()), "{methods:?}");
    assert!(
        !methods.contains(&"session/prompt".to_string()),
        "{methods:?}"
    );
}

/// A probe that runs out its time is rejected with every capability it had
/// already shown, not reported as an agent that showed nothing. The probe's
/// time is shortened from a daemon's 5 s so that it runs out; a probe that
/// does not even get past `initialize` in it is simply retried.
#[tokio::test]
async fn a_timed_out_probe_keeps_what_it_measured() {
    let dir = tempfile::tempdir().unwrap();
    let mut setup = script();
    setup["silent_methods"] = json!(["session/new"]);
    let agent = stub_acp_agent(dir.path(), setup);
    let h = harness()
        .home(home_with_agent("silent", &agent.bin))
        .discover_agents()
        .timeouts(Timeouts {
            probe: RUNS_OUT,
            ..Timeouts::default()
        })
        .await;

    // Under full-suite load even `initialize` can run out the probe's time,
    // so probe again until a snapshot shows the agent got past it.
    eventually(TIMEOUT, "a probe that reaches session/new", || async {
        let agents = h.launcher.registry.agents().await;
        let silent = agents.iter().find(|a| a.id == "silent").unwrap();
        let reached = silent.capabilities.protocol_v1;
        if reached {
            assert_eq!(
                silent.rejection_reason.as_deref(),
                Some("discovery timed out")
            );
            assert!(silent.capabilities.stdio);
            assert!(!silent.capabilities.session_new);
        } else {
            h.launcher.registry.refresh().await;
        }
        reached
    })
    .await;
}

/// A probe that runs out of time says nothing about the models: the catalog
/// the store kept for that very command is still the agent's last word, and
/// it stays on offer. A machine too busy to answer a probe in time keeps the
/// models its goals are staffed from, and the agent is listed as timed out
/// all the same.
#[tokio::test]
async fn a_timed_out_probe_keeps_the_models_the_store_kept() {
    let dir = tempfile::tempdir().unwrap();
    let mut setup = script();
    setup["agent_info"] = json!({"name": "stub", "version": "1.0"});
    let agent = stub_acp_agent(dir.path(), setup.clone());
    // An index server of its own, so the refresh below never reaches the
    // real network registry: this test is about the probe timeout alone.
    let server = IndexServer::new(r#"{"agents":[]}"#.into());
    let home = home_with_agent("busy", &agent.bin);
    server.configure(&home);
    let h = settled(
        harness()
            .home(home)
            .index_fetch(Arc::new(server.clone()))
            .timeouts(Timeouts {
                probe: RUNS_OUT,
                ..Timeouts::default()
            }),
        "busy",
    )
    .await;
    let models: Vec<Value> = h.get("/v1/models").await;
    assert!(
        models.iter().any(|model| model["id"] == "busy:old-model"),
        "{models:#?}"
    );

    // The agent now answers nothing at all, as one does on a machine with no
    // time to spare for it.
    setup["silent_methods"] = json!(["initialize"]);
    agent.reprogram(setup);
    let agents: Vec<Value> = h.json(post("/v1/acp-agents/refresh"), StatusCode::OK).await;
    let busy = agents.iter().find(|a| a["id"] == "busy").unwrap();
    assert_eq!(busy["status"], "rejected", "{busy:#?}");
    assert_eq!(busy["rejection_reason"], json!("discovery timed out"));

    let models: Vec<Value> = h.get("/v1/models").await;
    let model = models
        .iter()
        .find(|model| model["id"] == "busy:old-model")
        .unwrap_or_else(|| panic!("the kept models are gone: {models:#?}"));
    assert_eq!(model["efforts"][0]["id"], "low");
}

/// Refresh replaces the cached models with a new probe result.
#[tokio::test]
async fn discovery_refreshes_on_demand() {
    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    let server = IndexServer::new(r#"{"agents":[]}"#.into());
    let home = home_with_agent("refreshable", &agent.bin);
    server.configure(&home);
    let h = settled(
        harness().home(home).index_fetch(Arc::new(server.clone())),
        "refreshable",
    )
    .await;
    let initial: Vec<Value> = h.get("/v1/models").await;
    assert!(
        initial
            .iter()
            .any(|model| model["id"] == "refreshable:old-model")
    );

    let mut changed = script();
    changed["config_options"] = json!([{
        "id": "model-id", "name": "Model", "category": "model",
        "type": "select", "currentValue": "new-model", "options": []
    }]);
    let _replacement = stub_acp_agent(dir.path(), changed);
    assert!(std::path::Path::new(&_replacement.bin).exists());
    let refreshed_agents: Vec<Value> = h.json(post("/v1/acp-agents/refresh"), StatusCode::OK).await;
    assert_eq!(
        refreshed_agents
            .iter()
            .find(|agent| agent["id"] == "refreshable")
            .unwrap()["status"],
        "ready",
        "{refreshed_agents:#?}"
    );

    let refreshed: Vec<Value> = h.get("/v1/models").await;
    assert!(
        refreshed
            .iter()
            .any(|model| model["id"] == "refreshable:new-model"),
        "{refreshed:#?}"
    );
    assert!(
        !refreshed
            .iter()
            .any(|model| model["id"] == "refreshable:old-model")
    );
}

/// Run discovery as a daemon start does, again until the agent is ready — a
/// probe under full-suite load can run out its time.
async fn start_discovery(h: &Harness, id: &str) {
    eventually(TIMEOUT, "discovery to accept the agent", || async {
        h.launcher.registry.discover().await.iter().any(|agent| {
            agent.id == id && agent.status == ariadne_api::agents::AcpAgentStatus::Ready
        })
    })
    .await;
}

fn has(methods: &[String], method: &str) -> bool {
    methods.iter().any(|m| m == method)
}

/// OpenCode's CLI removes the session that the catalog read created, after
/// the advertised ACP close, using the session id returned by the agent —
/// for `opencode`, the shipped registry id.
#[tokio::test]
async fn an_opencode_probe_closes_and_deletes_its_catalog_session() {
    let dir = tempfile::tempdir().unwrap();
    let mut setup = script();
    setup["session_id"] = json!("catalog-session-123");
    setup["capabilities"]["sessionCapabilities"]["close"] = json!({});
    let agent = stub_acp_agent(dir.path(), setup);
    let h = harness_with_agent("opencode", &agent).await;

    agent.clear_messages();
    let agents = h.launcher.registry.refresh().await;
    assert_eq!(agents[0].status, ariadne_api::agents::AcpAgentStatus::Ready);
    let messages = agent.messages();
    assert_eq!(
        messages
            .iter()
            .filter_map(|message| message["method"].as_str())
            .collect::<Vec<_>>(),
        [
            "initialize",
            "session/new",
            "session/close",
            "cli/session/delete"
        ]
    );
    assert_eq!(messages[2]["params"]["sessionId"], "catalog-session-123");
    assert_eq!(
        messages[3]["args"],
        json!(["session", "delete", "catalog-session-123"])
    );
}

/// The legacy `opencode-acp` id, which a configured agent may still carry
/// from before the rename, gets the same cleanup as the shipped `opencode`
/// id.
#[tokio::test]
async fn a_legacy_opencode_acp_probe_also_deletes_its_catalog_session() {
    let dir = tempfile::tempdir().unwrap();
    let mut setup = script();
    setup["session_id"] = json!("legacy-catalog-session");
    let agent = stub_acp_agent(dir.path(), setup);
    let h = harness_with_agent("opencode-acp", &agent).await;

    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    assert_eq!(agents[0]["status"], "ready", "{agents:#?}");
    let messages = agent.messages();
    let deletes: Vec<&Value> = messages
        .iter()
        .filter(|message| message["method"] == "cli/session/delete")
        .collect();
    assert_eq!(deletes.len(), 1, "{messages:#?}");
    assert_eq!(
        deletes[0]["args"],
        json!(["session", "delete", "legacy-catalog-session"])
    );
}

/// The `opencode-v2` id gets the same close and delete as `opencode`, in
/// that order, on the session id `session/new` returned.
#[tokio::test]
async fn an_opencode_v2_probe_also_closes_and_deletes_its_catalog_session() {
    let dir = tempfile::tempdir().unwrap();
    let mut setup = script();
    setup["session_id"] = json!("v2-catalog-session");
    setup["capabilities"]["sessionCapabilities"]["close"] = json!({});
    let agent = stub_acp_agent(dir.path(), setup);
    let h = harness_with_agent("opencode-v2", &agent).await;

    agent.clear_messages();
    let agents = h.launcher.registry.refresh().await;
    assert_eq!(agents[0].status, ariadne_api::agents::AcpAgentStatus::Ready);
    let messages = agent.messages();
    assert_eq!(
        messages
            .iter()
            .filter_map(|message| message["method"].as_str())
            .collect::<Vec<_>>(),
        [
            "initialize",
            "session/new",
            "session/close",
            "cli/session/delete"
        ]
    );
    assert_eq!(messages[2]["params"]["sessionId"], "v2-catalog-session");
    assert_eq!(
        messages[3]["args"],
        json!(["session", "delete", "v2-catalog-session"])
    );
}

/// A catalog rejected for want of a model option still deletes the session
/// `session/new` returned: the cleanup runs after the probe ends, whether
/// the probe accepted the agent or not.
#[tokio::test]
async fn a_rejected_opencode_catalog_still_deletes_its_session() {
    let dir = tempfile::tempdir().unwrap();
    let mut setup = script();
    setup["session_id"] = json!("catalog-session-rejected");
    setup["config_options"] = json!([]);
    let agent = stub_acp_agent(dir.path(), setup);
    let h = harness_with_agent("opencode", &agent).await;

    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    assert_eq!(agents[0]["status"], "rejected", "{agents:#?}");
    let messages = agent.messages();
    let delete = messages
        .iter()
        .find(|message| message["method"] == "cli/session/delete")
        .unwrap_or_else(|| panic!("no delete call among {messages:#?}"));
    assert_eq!(
        delete["args"],
        json!(["session", "delete", "catalog-session-rejected"])
    );
}

/// A failed CLI delete reports no probe error and leaves the catalog usable.
#[tokio::test]
async fn a_failed_opencode_delete_keeps_the_agent_ready_with_its_catalog() {
    let dir = tempfile::tempdir().unwrap();
    let mut setup = script();
    setup["capabilities"]["sessionCapabilities"]["close"] = json!({});
    setup["delete_exit"] = json!(7);
    let agent = stub_acp_agent(dir.path(), setup);
    let h = harness_with_agent("opencode", &agent).await;

    assert!(has(&agent.methods(), "cli/session/delete"));
    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    assert_eq!(agents[0]["status"], "ready", "{agents:#?}");
    let models: Vec<Value> = h.get("/v1/models").await;
    assert!(
        models
            .iter()
            .any(|model| model["id"] == "opencode:old-model"),
        "{models:#?}"
    );
}

/// A cached catalog, read at an earlier probe of the same agent version,
/// opens no session on a later one — so there is nothing for that later
/// probe to delete.
#[tokio::test]
async fn a_cached_opencode_catalog_probe_creates_no_session_and_runs_no_deletion() {
    let dir = tempfile::tempdir().unwrap();
    let mut setup = script();
    setup["agent_info"] = json!({"name": "stub", "version": "1.0"});
    let agent = stub_acp_agent(dir.path(), setup);
    let h = harness_with_agent("opencode", &agent).await;
    assert!(has(&agent.methods(), "session/new"));

    agent.clear_messages();
    start_discovery(&h, "opencode").await;

    let methods = agent.methods();
    assert!(has(&methods, "initialize"), "{methods:?}");
    assert!(!has(&methods, "session/new"), "{methods:?}");
    assert!(!has(&methods, "cli/session/delete"), "{methods:?}");
}

/// The OpenCode cleanup is selected by registry id, not by the program's
/// ability to accept a `session delete` command.
#[tokio::test]
async fn a_non_opencode_probe_runs_no_session_delete() {
    let dir = tempfile::tempdir().unwrap();
    let mut setup = script();
    setup["capabilities"]["sessionCapabilities"]["close"] = json!({});
    let opencode_dir = dir.path().join("opencode");
    std::fs::create_dir(&opencode_dir).unwrap();
    let opencode = stub_acp_agent(&opencode_dir, setup.clone());
    let opencode_h = harness_with_agent("opencode", &opencode).await;
    let opencode_agents: Vec<Value> = opencode_h.get("/v1/acp-agents").await;
    assert_eq!(
        opencode_agents[0]["status"], "ready",
        "{opencode_agents:#?}"
    );
    assert!(has(&opencode.methods(), "cli/session/delete"));

    let agent = stub_acp_agent(dir.path(), setup);
    let h = harness_with_agent("other-acp", &agent).await;

    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    assert_eq!(agents[0]["status"], "ready", "{agents:#?}");
    assert!(has(&agent.methods(), "session/close"));
    assert!(!has(&agent.methods(), "cli/session/delete"));
}

/// A daemon start reads an agent's catalog once per agent version: the store
/// keeps it, a start at the same version opens no session, a new version is
/// read again, and so is every version on an explicit refresh. The session a
/// read opens is closed where the agent can close one.
#[tokio::test]
async fn a_catalog_is_read_once_per_agent_version() {
    let dir = tempfile::tempdir().unwrap();
    let mut setup = script();
    setup["agent_info"] = json!({"name": "stub", "version": "1.0"});
    setup["capabilities"]["sessionCapabilities"]["close"] = json!({});
    let agent = stub_acp_agent(dir.path(), setup.clone());
    let server = IndexServer::new(r#"{"agents":[]}"#.into());
    let home = home_with_agent("versioned", &agent.bin);
    server.configure(&home);
    let h = settled(
        harness().home(home).index_fetch(Arc::new(server.clone())),
        "versioned",
    )
    .await;
    let methods = agent.methods();
    assert!(has(&methods, "session/new"), "{methods:?}");
    assert!(has(&methods, "session/close"), "{methods:?}");
    let kept = h.store.list_acp_catalogs().await.unwrap();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].agent_id, "versioned");
    assert_eq!(kept[0].version, "1.0");
    assert_eq!(kept[0].command(), vec![agent.bin.clone()]);

    agent.clear_messages();
    start_discovery(&h, "versioned").await;
    let methods = agent.methods();
    assert!(has(&methods, "initialize"), "{methods:?}");
    assert!(!has(&methods, "session/new"), "{methods:?}");
    let models: Vec<Value> = h.get("/v1/models").await;
    let model = models
        .iter()
        .find(|model| model["id"] == "versioned:old-model")
        .unwrap_or_else(|| panic!("{models:#?}"));
    assert_eq!(model["efforts"][0]["id"], "low");
    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    let kept_agent = agents.iter().find(|a| a["id"] == "versioned").unwrap();
    assert_eq!(kept_agent["capabilities"]["session_new"], true);
    assert_eq!(kept_agent["capabilities"]["thought_level"], true);

    setup["agent_info"]["version"] = json!("2.0");
    stub_acp_agent(dir.path(), setup.clone());
    agent.clear_messages();
    start_discovery(&h, "versioned").await;
    assert!(has(&agent.methods(), "session/new"));
    assert_eq!(h.store.list_acp_catalogs().await.unwrap()[0].version, "2.0");

    setup["config_options"] = json!([option("model-id", "model", "new-model")]);
    stub_acp_agent(dir.path(), setup);
    let _: Vec<Value> = h.json(post("/v1/acp-agents/refresh"), StatusCode::OK).await;
    let models: Vec<Value> = h.get("/v1/models").await;
    assert!(
        models
            .iter()
            .any(|model| model["id"] == "versioned:new-model"),
        "{models:#?}"
    );
}

/// An agent that reports no version gives nothing to keep its catalog under,
/// so every start reads it again; one that cannot close a session is not
/// asked to.
#[tokio::test]
async fn an_agent_without_a_version_is_read_on_every_start() {
    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    let h = harness_with_agent("unversioned", &agent).await;
    assert!(h.store.list_acp_catalogs().await.unwrap().is_empty());

    agent.clear_messages();
    start_discovery(&h, "unversioned").await;
    let methods = agent.methods();
    assert!(has(&methods, "session/new"), "{methods:?}");
    assert!(!has(&methods, "session/close"), "{methods:?}");
}

/// A registry id is any word without the catalog's delimiter in it: one
/// that happens to spell the name of an agent's own CLI is an agent like any
/// other, probed, resolved, and pinned by its id.
#[tokio::test]
async fn a_registry_id_that_spells_a_cli_name_is_an_agent_like_any_other() {
    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    let h = harness_with_agent("codex", &agent).await;

    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    let entry = agents.iter().find(|a| a["id"] == "codex").unwrap();
    assert_eq!(entry["status"], "ready", "{entry}");
    assert_eq!(
        h.launcher.registry.command_of("codex"),
        Some(vec![agent.bin.clone()])
    );

    let repo = h.repository(&dir.path().join("plain-repo")).await;
    let goal: Value = h
        .json(
            post_json(
                "/v1/goals",
                json!({
                    "title": "Ship it",
                    "repository_ids": [repo.id],
                    "model": "codex:old-model",
                }),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(goal["model"], "codex:old-model");
}

/// The first holder of a configured id keeps it. Every later entry with the
/// same id is rejected with the reason on it, and nothing resolves its
/// command: `command_of` answers with the first holder's.
#[tokio::test]
async fn a_registry_id_already_taken_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(
        home.join("config.toml"),
        format!(
            "[[acp_agents]]\nid = \"twin\"\ncommand = [{bin:?}]\n\n\
             [[acp_agents]]\nid = \"twin\"\ncommand = [{bin:?}, \"second\"]\n",
            bin = agent.bin
        ),
    )
    .unwrap();
    let h = harness().home(home).discover_agents().await;
    // A probe under full-suite load can run out its timeout: probe again
    // until the first twin is accepted, so no assertion reads a timed-out
    // snapshot.
    eventually(TIMEOUT, "discovery to accept the first twin", || async {
        let agents: Vec<Value> = h.get("/v1/acp-agents").await;
        if agents
            .iter()
            .any(|a| a["id"] == "twin" && a["status"] == "ready")
        {
            return true;
        }
        h.launcher.registry.refresh().await;
        false
    })
    .await;

    // Between two configured entries, the first keeps the id and the
    // second is rejected.
    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    let twins: Vec<&Value> = agents.iter().filter(|a| a["id"] == "twin").collect();
    assert_eq!(twins.len(), 2, "{agents:#?}");
    assert_eq!(twins[0]["status"], "ready", "{:#?}", twins[0]);
    assert_eq!(twins[1]["status"], "rejected", "{:#?}", twins[1]);
    assert!(
        twins[1]["rejection_reason"]
            .as_str()
            .unwrap()
            .contains("already another agent's"),
        "{:#?}",
        twins[1]
    );
    assert_eq!(
        h.launcher.registry.command_of("twin"),
        Some(vec![agent.bin.clone()]),
        "the first configured entry keeps its id"
    );
}

/// An id that carries the catalog delimiter could never be split back out
/// of a catalog id, so it is refused at build like a reserved one: listed,
/// rejected with the reason, and never resolved.
#[tokio::test]
async fn a_registry_id_with_the_catalog_delimiter_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    let h = harness_with_agent("my:agent", &agent).await;

    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    let entry = agents.iter().find(|a| a["id"] == "my:agent").unwrap();
    assert_eq!(entry["status"], "rejected", "{entry}");
    assert!(
        entry["rejection_reason"]
            .as_str()
            .unwrap()
            .contains("contains `:`"),
        "{entry}"
    );
    assert!(h.launcher.registry.command_of("my:agent").is_none());
    assert!(h.launcher.registry.command_of("my").is_none());
}

/// A configured `[[acp_agents]]` entry carries its own `icon` when set,
/// falls back to the ACP registry index's `icon` when its id appears in the
/// index (even if the index binary is not on `PATH`), and returns `null` for
/// a blank icon on an unlisted id.
#[tokio::test]
async fn a_configured_agent_carries_its_own_icon_and_falls_back_to_the_index_icon() {
    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    let path = agent.path_with(&["goose"]);
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let agy_icon = "https://cdn.agentclientprotocol.com/registry/v1/latest/antigravity-acp.svg";
    let custom_goose_icon = "https://cdn.agentclientprotocol.com/registry/v1/latest/gemini.svg";
    std::fs::write(
        home.join("config.toml"),
        format!(
            "[[acp_agents]]\nid = \"custom-icon\"\ncommand = [{bin:?}]\nicon = {agy_icon:?}\n\n\
             [[acp_agents]]\nid = \"antigravity-acp\"\ncommand = [{bin:?}]\n\n\
             [[acp_agents]]\nid = \"goose\"\ncommand = [{bin:?}]\nicon = {custom_goose_icon:?}\n\n\
             [[acp_agents]]\nid = \"blank-icon\"\ncommand = [{bin:?}]\nicon = \"   \"\n",
            bin = agent.bin
        ),
    )
    .unwrap();
    let h = settled(harness().home(home).agents_on_path(path), "antigravity-acp").await;

    let agents: Vec<Value> = h.get("/v1/acp-agents").await;
    let by_id = |id: &str| {
        agents
            .iter()
            .find(|a| a["id"] == id)
            .unwrap_or_else(|| panic!("missing agent {id}: {agents:#?}"))
    };
    assert_eq!(by_id("custom-icon")["source"], "config");
    assert_eq!(by_id("custom-icon")["icon"], agy_icon);
    assert_eq!(by_id("antigravity-acp")["source"], "config");
    assert_eq!(by_id("antigravity-acp")["icon"], agy_icon);
    assert_eq!(by_id("goose")["source"], "config");
    assert_eq!(by_id("goose")["icon"], custom_goose_icon);
    assert_eq!(by_id("blank-icon")["source"], "config");
    assert!(by_id("blank-icon")["icon"].is_null());
}

/// `GET /v1/acp-agents/{id}/icon` proxies only the icon URL recorded for a
/// known agent, isolates the returned image with a sandbox CSP and `nosniff`,
/// follows safe redirects, and rejects non-HTTP(S) schemes, non-image
/// responses, oversized bodies and unknown agents.
#[tokio::test]
async fn the_icon_proxy_serves_configured_images_and_blocks_unsafe_upstreams() {
    use crate::common::get;
    use axum::Router;
    use axum::http::header;
    use axum::response::Redirect;
    use axum::routing::get as axum_get;
    use http_body_util::BodyExt;

    const SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><circle cx="8" cy="8" r="6"/></svg>"#;

    let app = Router::new()
        .route(
            "/good.svg",
            axum_get(|| async {
                (
                    [(header::CONTENT_TYPE, "image/svg+xml; charset=utf-8")],
                    SVG,
                )
            }),
        )
        .route(
            "/redirect.svg",
            axum_get(|| async { Redirect::temporary("/good.svg") }),
        )
        .route(
            "/not-image.html",
            axum_get(|| async { ([(header::CONTENT_TYPE, "text/html")], "<html>no</html>") }),
        )
        .route(
            "/huge.png",
            axum_get(|| async {
                (
                    [(header::CONTENT_TYPE, "image/png")],
                    vec![0u8; 1024 * 1024 + 1],
                )
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let base = format!("http://{addr}");

    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(
        home.join("config.toml"),
        format!(
            "[[acp_agents]]\nid = \"good-icon\"\ncommand = [{bin:?}]\nicon = \"{base}/good.svg\"\n\n\
             [[acp_agents]]\nid = \"redirect-icon\"\ncommand = [{bin:?}]\nicon = \"{base}/redirect.svg\"\n\n\
             [[acp_agents]]\nid = \"html-icon\"\ncommand = [{bin:?}]\nicon = \"{base}/not-image.html\"\n\n\
             [[acp_agents]]\nid = \"huge-icon\"\ncommand = [{bin:?}]\nicon = \"{base}/huge.png\"\n\n\
             [[acp_agents]]\nid = \"file-icon\"\ncommand = [{bin:?}]\nicon = \"file:///etc/passwd\"\n\n\
             [[acp_agents]]\nid = \"no-icon\"\ncommand = [{bin:?}]\n",
            bin = agent.bin
        ),
    )
    .unwrap();
    let h = settled(harness().home(home), "good-icon").await;

    let response = h.response(get("/v1/acp-agents/good-icon/icon")).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "image/svg+xml");
    assert_eq!(
        response.headers()[header::CONTENT_SECURITY_POLICY],
        "sandbox; default-src 'none'"
    );
    assert_eq!(
        response.headers()[header::X_CONTENT_TYPE_OPTIONS],
        "nosniff"
    );
    let body = response.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(body.as_ref(), SVG.as_bytes());

    let (status, body) = h.send(get("/v1/acp-agents/redirect-icon/icon")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, SVG.as_bytes());

    let (status, _) = h.send(get("/v1/acp-agents/html-icon/icon")).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);

    let (status, _) = h.send(get("/v1/acp-agents/huge-icon/icon")).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);

    let (status, _) = h.send(get("/v1/acp-agents/file-icon/icon")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _) = h.send(get("/v1/acp-agents/no-icon/icon")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = h.send(get("/v1/acp-agents/unknown-agent/icon")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    server.abort();
}
