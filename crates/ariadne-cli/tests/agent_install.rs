//! `ariadne agent install`, `upgrade`, `uninstall` and the lists around them,
//! through the executable and a stub daemon (agent-install).
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::Request;
use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Json};
use serde_json::{Value, json};

/// One agent as the daemon lists it, with `more` over the defaults.
fn agent(id: &str, status: &str, more: Value) -> Value {
    let mut agent = json!({
        "id": id, "name": format!("The {id}"), "command": [], "source": "registry",
        "status": status, "degraded": [], "rejection_reason": null, "icon": null,
        "capabilities": {
            "stdio": false, "protocol_v1": false, "session_new": false,
            "model": false, "thought_level": false, "session_load": false
        },
        "description": null, "kind": "binary", "index_version": "2.0.0",
        "install": null, "upgrade_version": null, "pinned": false, "operation": null
    });
    for (key, value) in more.as_object().unwrap() {
        agent[key] = value.clone();
    }
    agent
}

fn installed(version: &str) -> Value {
    json!({"version": version, "kind": "binary", "installed_at": "2026-12-28T00:00:00Z"})
}

fn operation(state: &str, phase: &str, error: Value) -> Value {
    json!({
        "action": "install", "version": "2.0.0", "state": state, "phase": phase,
        "received_bytes": null, "total_bytes": null, "error": error,
        "started_at": "2026-12-28T00:00:00Z", "finished_at": null
    })
}

/// A daemon with the requests it got, and the lists that it answers in turn.
/// The last list stays.
#[derive(Clone, Default)]
struct Daemon {
    seen: Arc<Mutex<Vec<String>>>,
    lists: Arc<Mutex<VecDeque<Value>>>,
}

impl Daemon {
    async fn start(lists: Vec<Value>) -> (String, Self) {
        let daemon = Self {
            seen: Arc::default(),
            lists: Arc::new(Mutex::new(lists.into())),
        };
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let answering = daemon.clone();
        let app = Router::new().fallback(move |method: Method, request: Request| {
            let daemon = answering.clone();
            async move { daemon.answer(method, request.uri().path()) }
        });
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (endpoint, daemon)
    }

    fn answer(&self, method: Method, path: &str) -> axum::response::Response {
        self.seen.lock().unwrap().push(format!("{method} {path}"));
        let running = operation("running", "downloading", Value::Null);
        match (method, path) {
            (Method::GET, "/v1/acp-agents") => {
                let mut lists = self.lists.lock().unwrap();
                let list = match lists.len() {
                    1 => lists[0].clone(),
                    _ => lists.pop_front().unwrap(),
                };
                Json(list).into_response()
            }
            (Method::GET, "/v1/agents") => Json(json!([
                {"agent_id": "goose", "extra_flags": ["--mine"], "default_flags": []},
                {"agent_id": "mine", "extra_flags": [], "default_flags": []}
            ]))
            .into_response(),
            (Method::GET, "/v1/health") => {
                Json(json!({"status": "ok", "uptime_secs": 1})).into_response()
            }
            (Method::GET, "/v1/doctor") => {
                let state = json!({"path": "/tmp", "exists": true, "writable": true});
                Json(json!({
                    "version": "1.0.0", "path": "/usr/bin", "home": "/tmp", "socket_path": "/tmp/s",
                    "acp_agents": self.lists.lock().unwrap()[0], "tools": [],
                    "db": state, "worktree_root": state
                }))
                .into_response()
            }
            (Method::POST, _) => (
                StatusCode::ACCEPTED,
                Json(agent(
                    "goose",
                    "not_installed",
                    json!({"operation": running}),
                )),
            )
                .into_response(),
            (Method::DELETE, _) => Json(agent("goose", "not_installed", json!({}))).into_response(),
            _ => StatusCode::NOT_FOUND.into_response(),
        }
    }

    fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }
}

/// Run `ariadne ARGS`: the exit code, stdout and stderr.
async fn run(endpoint: &str, args: &[&str]) -> (Option<i32>, String, String) {
    let home = tempfile::tempdir().unwrap();
    let output = tokio::process::Command::new(env!("CARGO_BIN_EXE_ariadne"))
        .args(["--endpoint", endpoint])
        .args(args)
        .env("ARIADNE_HOME", home.path())
        .env("ARIADNE_TELEMETRY", "off")
        .output()
        .await
        .unwrap();
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// The cells of the table row that starts with `id`.
fn cells(table: &str, id: &str) -> Vec<String> {
    table
        .lines()
        .map(|line| line.split_whitespace().map(str::to_owned).collect())
        .find(|cells: &Vec<String>| cells.first().is_some_and(|first| first == id))
        .unwrap_or_else(|| panic!("no row {id} in {table}"))
}

#[tokio::test]
async fn install_and_upgrade_follow_the_operation_to_its_end() {
    for action in ["install", "upgrade"] {
        let step = |phase: &str| {
            let running = operation("running", phase, Value::Null);
            json!([agent(
                "goose",
                "not_installed",
                json!({"operation": running})
            )])
        };
        let done = json!([agent(
            "goose",
            "ready",
            json!({"install": installed("2.0.0")})
        )]);
        let lists = vec![step("downloading"), step("probing"), done];
        let (endpoint, daemon) = Daemon::start(lists).await;
        let (code, out, error) = run(&endpoint, &["agent", action, "goose"]).await;
        assert_eq!(code, Some(0), "{error}");
        assert!(out.contains("goose"), "{out}");
        let seen = daemon.seen();
        assert_eq!(seen[0], format!("POST /v1/acp-agents/goose/{action}"));
        assert_eq!(seen[1..], ["GET /v1/acp-agents"; 3]);
    }
}

#[tokio::test]
async fn a_failed_operation_prints_its_cause_and_fails() {
    let failed = operation(
        "failed",
        "downloading",
        json!("Checksum mismatch for goose"),
    );
    let list = json!([agent(
        "goose",
        "not_installed",
        json!({"operation": failed})
    )]);
    let (endpoint, _) = Daemon::start(vec![list]).await;
    let (code, out, error) = run(&endpoint, &["agent", "install", "goose"]).await;
    assert_ne!(code, Some(0), "{out}");
    assert!(error.contains("Checksum mismatch for goose"), "{error}");
}

#[tokio::test]
async fn uninstall_calls_the_route_and_prints_the_id() {
    let (endpoint, daemon) = Daemon::start(vec![json!([])]).await;
    let (code, out, error) = run(&endpoint, &["agent", "uninstall", "goose"]).await;
    assert_eq!(code, Some(0), "{error}");
    assert!(out.contains("goose"), "{out}");
    assert_eq!(daemon.seen(), ["DELETE /v1/acp-agents/goose/install"]);
}

#[tokio::test]
async fn ls_shows_versions_and_available_lists_the_rest() {
    let goose = json!({"install": installed("1.0.0"), "upgrade_version": "2.0.0"});
    let list = json!([
        agent("goose", "ready", goose),
        agent(
            "mine",
            "ready",
            json!({"source": "config", "kind": null, "index_version": null})
        ),
        agent("amp", "not_installed", json!({"name": "Amp"})),
        agent("odd", "not_installed", json!({"name": "Odd", "kind": null}))
    ]);
    let (endpoint, _) = Daemon::start(vec![list]).await;
    let (code, table, error) = run(&endpoint, &["agent", "ls"]).await;
    assert_eq!(code, Some(0), "{error}");
    let header = table.lines().next().unwrap().to_lowercase();
    assert!(
        header.contains("version") && header.contains("upgrade"),
        "{table}"
    );
    assert_eq!(
        cells(&table, "goose"),
        ["goose", "1.0.0", "2.0.0", "--mine", "-"]
    );
    assert_eq!(cells(&table, "mine"), ["mine", "-", "-", "-", "-"]);
    assert!(!table.contains("amp"), "{table}");

    let (code, table, error) = run(&endpoint, &["agent", "ls", "--available"]).await;
    assert_eq!(code, Some(0), "{error}");
    assert_eq!(cells(&table, "amp"), ["amp", "Amp", "binary", "2.0.0"]);
    assert_eq!(cells(&table, "odd"), ["odd", "Odd", "-", "2.0.0"]);
    assert!(!table.contains("goose"), "{table}");
}

#[tokio::test]
async fn the_install_commands_refuse_a_host() {
    let (endpoint, daemon) = Daemon::start(vec![json!([])]).await;
    for host in ["far", "all"] {
        for action in ["install", "upgrade", "uninstall"] {
            let args = ["--host", host, "agent", action, "goose"];
            let (code, out, error) = run(&endpoint, &args).await;
            assert_ne!(code, Some(0), "{out}");
            assert!(error.contains("local syncs them to every host"), "{error}");
        }
    }
    let written = daemon.seen().iter().any(|call| !call.starts_with("GET"));
    assert!(!written, "{:?}", daemon.seen());
}

#[tokio::test]
async fn doctor_names_each_pinned_agent_that_is_not_installed() {
    let list = json!([
        agent("goose", "not_installed", json!({"pinned": true})),
        agent("amp", "not_installed", json!({}))
    ]);
    let (endpoint, _) = Daemon::start(vec![list]).await;
    let (_, out, error) = run(&endpoint, &["doctor", "--format", "json"]).await;
    let text = format!("{out}{error}");
    assert!(text.contains("ariadne agent install goose"), "{text}");
    assert!(!text.contains("ariadne agent install amp"), "{text}");
    // No agent is ready: it says where the agents to install are.
    assert!(text.contains("ariadne agent ls --available"), "{text}");
}
