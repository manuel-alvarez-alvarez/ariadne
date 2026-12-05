//! Watchdog commands use the selected daemon and preserve their request bodies.
use axum::{Json, Router, routing::get};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
struct Server {
    endpoint: String,
    task: tokio::task::JoinHandle<()>,
}
impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
    }
}
async fn server(app: Router) -> Server {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    Server { endpoint, task }
}
async fn run(endpoint: &str, args: &[&str]) -> std::process::Output {
    tokio::process::Command::new(env!("CARGO_BIN_EXE_ariadne"))
        .args(["--endpoint", endpoint, "--no-pager", "--color", "never"])
        .args(args)
        .env("ARIADNE_TELEMETRY", "off")
        .kill_on_drop(true)
        .output()
        .await
        .unwrap()
}
fn setting() -> Value {
    json!({"enabled":false,"model":null,"effort":null,"state":"off","session_id":null,"open_incidents":0})
}
#[tokio::test]
async fn a_named_host_gets_the_setting_write_and_only_its_given_flags() {
    let recorded: Arc<Mutex<Vec<Value>>> = Arc::default();
    let writes = recorded.clone();
    let remote = server(Router::new().route(
        "/v1/watchdog",
        get(async || Json(setting())).put(move |Json(body): Json<Value>| async move {
            writes.lock().unwrap().push(body);
            Json(setting())
        }),
    ))
    .await;
    let endpoint = remote.endpoint.clone();
    let local=server(Router::new().route("/v1/hosts",get(move ||async move{Json(json!([{"name":"build","kind":"direct","status":"ready","endpoint":endpoint,"error":null,"remote":null,"sync":{"state":"in_sync","error":null,"missing_repositories":[],"skipped_permissions":0}}]))}))).await;
    let output = run(
        &local.endpoint,
        &[
            "--host", "build", "watchdog", "set", "--on", "--format", "json",
        ],
    )
    .await;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(*recorded.lock().unwrap(), vec![json!({"enabled":true})]);
    let output = run(
        &local.endpoint,
        &["--host", "all", "watchdog", "set", "--off"],
    )
    .await;
    assert!(!output.status.success());
    assert_eq!(recorded.lock().unwrap().len(), 1);
}
/// `set --held-wait-secs` sends the key alone, and `show` prints it.
#[tokio::test]
async fn the_held_wait_limit_is_set_alone_and_shown() {
    let recorded: Arc<Mutex<Vec<Value>>> = Arc::default();
    let writes = recorded.clone();
    let mut answer = setting();
    answer["held_wait_secs"] = json!(900);
    let shown = answer.clone();
    let daemon = server(Router::new().route(
        "/v1/watchdog",
        get(move || async move { Json(shown) }).put(move |Json(body): Json<Value>| async move {
            writes.lock().unwrap().push(body);
            Json(answer)
        }),
    ))
    .await;
    let output = run(
        &daemon.endpoint,
        &["watchdog", "set", "--held-wait-secs", "900"],
    )
    .await;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        *recorded.lock().unwrap(),
        vec![json!({"held_wait_secs":900})]
    );
    let output = run(&daemon.endpoint, &["watchdog", "show"]).await;
    assert!(output.status.success());
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(
        text.lines().any(|line| line == "held_wait_secs: 900"),
        "{text}"
    );
}

#[tokio::test]
async fn notes_set_reads_the_file() {
    let recorded: Arc<Mutex<Vec<Value>>> = Arc::default();
    let writes = recorded.clone();
    let daemon = server(Router::new().route(
        "/v1/watchdog/notes",
        axum::routing::put(move |Json(body): Json<Value>| async move {
            writes.lock().unwrap().push(body);
            Json(json!({"body":"A note","updated_at":"2000-01-01","updated_by":"user"}))
        }),
    ))
    .await;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("notes");
    std::fs::write(&file, "A note\n").unwrap();
    let output = run(
        &daemon.endpoint,
        &["watchdog", "notes", "set", "--file", file.to_str().unwrap()],
    )
    .await;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(*recorded.lock().unwrap(), vec![json!({"body":"A note\n"})]);
}
#[tokio::test]
async fn attach_names_the_state_when_no_session_runs() {
    let daemon = server(Router::new().route("/v1/watchdog", get(async || Json(setting())))).await;
    let output = run(&daemon.endpoint, &["watchdog", "attach"]).await;
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("off"));
}

#[tokio::test]
async fn incidents_prints_the_columns_and_all_adds_the_closed_rows() {
    let daemon=server(Router::new().route("/v1/watchdog/incidents",get(|axum::extract::Query(query):axum::extract::Query<std::collections::HashMap<String,String>>|async move {
        let closed=query.get("state").is_some_and(|s|s=="all");
        Json(json!({"incidents":[{"id":if closed{"closed-row"}else{"open-row"},"kind":"forge_fetch_failed","subject":{"type":"repository","id":"repo","label":"Repository"},"fold_key":"repo","count":2,"first_seen_at":"2000-01-01T00:00:00Z","last_seen_at":"2000-01-01T00:00:00Z","evidence":{},"state":if closed{"closed"}else{"open"},"disposition":null,"deadline_at":"2000-01-01T00:10:00Z","told_at":null,"with_user_at":null,"closed_at":null,"close_reason":null,"answered_by":null,"summary":null,"required_action":null}]}))
    }))).await;
    for (flags, id) in [
        (vec!["watchdog", "incidents"], "open-row"),
        (vec!["watchdog", "incidents", "--all"], "closed-row"),
    ] {
        let output = run(&daemon.endpoint, &flags).await;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let text = String::from_utf8(output.stdout).unwrap();
        assert_eq!(
            text.lines()
                .next()
                .unwrap()
                .split_whitespace()
                .collect::<Vec<_>>(),
            [
                "ID",
                "KIND",
                "SUBJECT",
                "COUNT",
                "STATE",
                "DISPOSITION",
                "AGE"
            ]
        );
        assert!(text.contains(id));
        assert!(text.contains("forge_fetch_failed"));
        assert!(text.contains("Repository"));
    }
}

#[tokio::test]
async fn attach_reads_the_selected_hosts_watchdog() {
    let remote = server(Router::new().route(
        "/v1/watchdog",
        get(async || {
            Json(
                json!({"enabled":true,"model":"codex-acp:model","effort":null,
            "state":"exhausted","session_id":null,"open_incidents":0}),
            )
        }),
    ))
    .await;
    let endpoint = remote.endpoint.clone();
    let local = server(Router::new().route(
        "/v1/hosts",
        get(move || {
            let endpoint = endpoint.clone();
            async move {
                Json(json!([{"name":"build","kind":"direct","status":"ready",
            "endpoint":endpoint,"error":null,"remote":null,"sync":{"state":"in_sync",
            "error":null,"missing_repositories":[],"skipped_permissions":0}}]))
            }
        }),
    ))
    .await;
    let output = run(&local.endpoint, &["--host", "build", "watchdog", "attach"]).await;
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("exhausted"));
}
