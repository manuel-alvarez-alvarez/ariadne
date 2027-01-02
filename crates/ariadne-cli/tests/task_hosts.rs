//! `task ls` shows the host of each task of a goal (command-line-interface,
//! "Host column of the task list" to "Projected task shown once").
use ariadne_api::tasks::{TaskDto, TaskPageDto, TaskRowDto, TaskUsageDto};
use ariadne_core::TaskStatus;
use axum::http::StatusCode;
use axum::{Json, Router, routing::get, routing::post};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

const NOW: &str = "2026-01-01T00:00:00Z";

/// A task on `host` in progress, whose title is `title` with no space in it.
fn task(id: &str, title: &str, host: &str, host_unreachable: bool) -> Value {
    serde_json::to_value(TaskDto {
        issue_url: None,
        title_source: None,
        title_session_id: None,
        workflow: None,
        steps: Vec::new(),
        execution_context: None,
        parent_id: None,
        parent_step: None,
        subtasks: Vec::new(),
        members: Vec::new(),
        tree_usage: Default::default(),
        step: None,
        operation: None,
        id: id.into(),
        goal_id: Some("01GOAL".into()),
        repo_id: "01REPO".into(),
        title: title.into(),
        description: String::new(),
        status: TaskStatus::InProgress,
        agents: Vec::new(),
        depends_on: Vec::new(),
        stacked_on: Vec::new(),
        branch: format!("branch-{id}"),
        base_branch: "main".into(),
        landing: Default::default(),
        wait: None,
        worktree_path: None,
        stalled: false,
        merge_commit: None,
        pr_url: None,
        reason: None,
        usage: TaskUsageDto::default(),
        created_at: NOW.into(),
        updated_at: NOW.into(),
        host: host.into(),
        host_daemon_id: String::new(),
        host_unreachable,
        host_pending: false,
    })
    .unwrap()
}

/// The one page of `GET /v1/tasks` that lists `tasks`.
fn page(tasks: Value) -> TaskPageDto {
    let tasks: Vec<TaskDto> = serde_json::from_value(tasks).unwrap();
    TaskPageDto {
        total: tasks.len(),
        tasks: tasks
            .into_iter()
            .map(|task| TaskRowDto::of(task, ""))
            .collect(),
        daemon_id: String::new(),
        next_cursor: None,
    }
}

/// Serve `GET /v1/tasks` as `tasks`, and `GET /v1/hosts` as `hosts`, on a
/// free port. Returns the endpoint and the server task.
async fn daemon(tasks: Value, hosts: Value) -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let app = Router::new()
        .route("/v1/tasks", get(move || async move { Json(page(tasks)) }))
        .route("/v1/hosts", get(move || async move { Json(hosts) }));
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (endpoint, server)
}

fn registry(build_endpoint: &str) -> Value {
    let sync =
        json!({"state":"in_sync","error":null,"missing_repositories":[],"skipped_permissions":0});
    json!([
        {"name":"local","kind":"local","status":"ready","endpoint":"","error":null,"remote":null,"sync":sync},
        {"name":"build","kind":"direct","status":"ready","endpoint":build_endpoint,"error":null,"remote":null,"sync":sync},
    ])
}

/// Run `ariadne` against `endpoint` with the given host and extra arguments,
/// and return its exit code, stdout and stderr.
async fn ariadne(endpoint: &str, host: &str, args: &[&str]) -> (Option<i32>, String, String) {
    let output = tokio::process::Command::new(env!("CARGO_BIN_EXE_ariadne"))
        .args(["--endpoint", endpoint, "--host", host])
        .args(args)
        .env("ARIADNE_TELEMETRY", "off")
        .env("NO_COLOR", "1")
        .output()
        .await
        .unwrap();
    (
        output.status.code(),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

/// The header words of a table, uppercase, in the order printed.
fn header(stdout: &str) -> Vec<&str> {
    stdout.lines().next().unwrap().split_whitespace().collect()
}

/// The line of the table that names `title`.
fn row<'a>(stdout: &'a str, title: &str) -> &'a str {
    stdout
        .lines()
        .find(|line| line.contains(title))
        .unwrap_or_else(|| panic!("no row names {title} in:\n{stdout}"))
}

#[tokio::test]
async fn a_list_without_a_far_task_keeps_its_columns() {
    let (endpoint, server) = daemon(
        json!([task("01A", "local-only", "local", false)]),
        registry("http://127.0.0.1:1"),
    )
    .await;
    let (code, stdout, _) = ariadne(&endpoint, "local", &["task", "ls"]).await;
    server.abort();
    assert_eq!(code, Some(0));
    assert_eq!(
        header(&stdout),
        [
            "ID", "TITLE", "STATUS", "STEP", "AGE", "STALLED", "PR", "TOKENS", "BRANCH"
        ],
    );
}

#[tokio::test]
async fn a_far_task_adds_a_host_column_after_the_title() {
    let (endpoint, server) = daemon(
        json!([
            task("01A", "local-task", "local", false),
            task("01B", "far-task", "build", false),
        ]),
        registry("http://127.0.0.1:1"),
    )
    .await;
    let (code, stdout, _) = ariadne(&endpoint, "local", &["task", "ls"]).await;
    server.abort();
    assert_eq!(code, Some(0));
    assert_eq!(
        header(&stdout),
        [
            "ID", "TITLE", "HOST", "STATUS", "STEP", "AGE", "STALLED", "PR", "TOKENS", "BRANCH"
        ],
    );
    assert!(row(&stdout, "far-task").contains("build"));
    assert!(row(&stdout, "local-task").contains("local"));
}

#[tokio::test]
async fn a_task_with_no_host_yet_adds_the_host_column() {
    let mut pending = task("01B", "pending-task", "local", false);
    pending["host_pending"] = json!(true);
    let (endpoint, server) = daemon(
        json!([task("01A", "local-task", "local", false), pending]),
        registry("http://127.0.0.1:1"),
    )
    .await;
    let (code, stdout, _) = ariadne(&endpoint, "local", &["task", "ls"]).await;
    server.abort();
    assert_eq!(code, Some(0));
    assert_eq!(header(&stdout)[..3], ["ID", "TITLE", "HOST"]);
    assert!(row(&stdout, "pending-task").contains("not chosen"));
    assert!(!row(&stdout, "local-task").contains("not chosen"));
}

#[tokio::test]
async fn a_far_task_on_an_unreachable_host_is_marked() {
    let (endpoint, server) = daemon(
        json!([task("01C", "cold-task", "cold", true)]),
        registry("http://127.0.0.1:1"),
    )
    .await;
    let (code, stdout, _) = ariadne(&endpoint, "local", &["task", "ls"]).await;
    server.abort();
    assert_eq!(code, Some(0));
    assert!(row(&stdout, "cold-task").contains("cold (unreachable)"));
}

#[tokio::test]
async fn json_carries_the_host_and_the_unreachable_flag_of_each_task() {
    let (endpoint, server) = daemon(
        json!([
            task("01A", "local-task", "local", false),
            task("01C", "cold-task", "cold", true),
        ]),
        registry("http://127.0.0.1:1"),
    )
    .await;
    let (code, stdout, _) = ariadne(&endpoint, "local", &["--format", "json", "task", "ls"]).await;
    server.abort();
    assert_eq!(code, Some(0));
    let tasks: Value = serde_json::from_str(&stdout).unwrap();
    let by_id = |id: &str| {
        tasks
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == id)
            .unwrap()
            .clone()
    };
    let local = by_id("01A");
    assert_eq!(local["host"], "local");
    assert_eq!(local["host_unreachable"], false);
    let cold = by_id("01C");
    assert_eq!(cold["host"], "cold");
    assert_eq!(cold["host_unreachable"], true);
}

#[tokio::test]
async fn all_hosts_keep_the_daemon_host_first_and_name_each_task_host_second() {
    let (build_endpoint, build_server) = daemon(
        json!([task("01R", "remote-task", "local", false)]),
        json!([]),
    )
    .await;
    let (endpoint, server) = daemon(
        json!([task("01B", "far-task", "build", false)]),
        registry(&build_endpoint),
    )
    .await;
    let (code, stdout, _) = ariadne(&endpoint, "all", &["task", "ls"]).await;
    server.abort();
    build_server.abort();
    assert_eq!(code, Some(0));
    let words = header(&stdout);
    assert_eq!(words[0], "HOST");
    assert_eq!(words[1], "ID");
    assert!(words.windows(2).any(|pair| pair == ["TASK", "HOST"]));
    assert!(row(&stdout, "far-task").contains("build"));
    assert!(row(&stdout, "remote-task").contains("local"));
}

#[tokio::test]
async fn inspect_remote_task_without_a_worker_goal() {
    let mut remote = task("01REMOTE", "remote-task", "build", true);
    remote["execution_context"] = json!({
        "source_goal": {"daemon_id":"source", "goal_id":"01GOAL", "title":"Source", "description":""},
        "execution_owner":"worker", "workflow":{"name":"saved-flow", "steps":[{"id":"build", "title":"Saved build", "description":"", "skills":[], "ranks":[]}]},
        "revision":1, "authorized":true, "authorized_revision":1
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let app = Router::new()
        .route(
            "/v1/tasks",
            get({
                let remote = remote.clone();
                move || async move { Json(page(json!([remote]))) }
            }),
        )
        .route("/v1/tasks/{id}", get(move || async move { Json(remote) }));
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let (code, stdout, stderr) =
        ariadne(&endpoint, "local", &["task", "inspect", "01REMOTE"]).await;
    server.abort();
    assert_eq!(code, Some(0), "{stderr}");
    assert!(stdout.contains("saved-flow"));
    assert!(stdout.contains("Saved build"));
    assert!(stdout.contains("build (unreachable)"));
}

#[tokio::test]
async fn all_hosts_show_a_projected_task_once() {
    let mut remote = task("01REMOTE", "unique-remote", "local", false);
    remote["execution_context"] = json!({"source_goal":{"daemon_id":"source", "goal_id":"01GOAL", "title":"Source", "description":""}, "execution_owner":"worker", "workflow":{"name":"saved", "steps":[]}, "revision":1, "authorized":true, "authorized_revision":1});
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let worker_endpoint = format!("http://{}", listener.local_addr().unwrap());
    let worker_task = remote.clone();
    let app = Router::new()
        .route(
            "/v1/tasks",
            get(move || async move { Json(page(json!([worker_task]))) }),
        )
        .route(
            "/v1/remote-tasks/protocol",
            get(|| async { Json(json!({"protocol":"remote-tasks-v1", "daemon_id":"worker"})) }),
        );
    let worker = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    remote["host"] = json!("build");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let hosts = registry(&worker_endpoint);
    let app = Router::new()
        .route(
            "/v1/tasks",
            get(move || async move { Json(page(json!([remote]))) }),
        )
        .route("/v1/hosts", get(move || async move { Json(hosts) }))
        .route(
            "/v1/remote-tasks/protocol",
            get(|| async { Json(json!({"protocol":"remote-tasks-v1", "daemon_id":"source"})) }),
        );
    let source = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let (code, stdout, stderr) = ariadne(&endpoint, "all", &["task", "ls"]).await;
    let (json_code, json_out, _) =
        ariadne(&endpoint, "all", &["--format", "json", "task", "ls"]).await;
    source.abort();
    worker.abort();
    assert_eq!(json_code, Some(0));
    assert_eq!(json_out.matches("unique-remote").count(), 1);
    assert_eq!(code, Some(0), "{stderr}");
    assert_eq!(stdout.matches("unique-remote").count(), 1, "{stdout}");
    assert!(row(&stdout, "unique-remote").contains("local"));
}

#[tokio::test]
async fn worker_task_list_resolves_a_saved_source_goal_prefix() {
    let mut remote = task("01REMOTE", "worker-task", "local", false);
    remote["execution_context"] = json!({"source_goal":{"daemon_id":"source", "goal_id":"01GOAL", "title":"Source", "description":""}, "execution_owner":"worker", "workflow":{"name":"saved", "steps":[]}, "revision":1, "authorized":true, "authorized_revision":1});
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let app = Router::new()
        .route(
            "/v1/tasks",
            get(move || async move { Json(page(json!([remote]))) }),
        )
        .route("/v1/goals", get(|| async { Json(json!([])) }));
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let (code, stdout, stderr) =
        ariadne(&endpoint, "local", &["task", "ls", "--goal", "01GO"]).await;
    server.abort();
    assert_eq!(code, Some(0), "{stderr}");
    assert!(stdout.contains("worker-task"));
}

/// The id of the task the move tests move: 26 characters, so the CLI names it
/// without asking the daemon for its list.
const MOVED: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";

/// Serve `POST /v1/tasks/{id}/move` as `answer` with `status`, and record the
/// body each move sent. Returns the endpoint, the recorded body and the server.
async fn move_daemon(
    status: StatusCode,
    answer: Value,
) -> (
    String,
    Arc<Mutex<Option<Value>>>,
    tokio::task::JoinHandle<()>,
) {
    let sent = Arc::new(Mutex::new(None));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let seen = sent.clone();
    let app = Router::new().route(
        "/v1/tasks/{id}/move",
        post(move |Json(body): Json<Value>| {
            let seen = seen.clone();
            let answer = answer.clone();
            async move {
                *seen.lock().unwrap() = Some(body);
                (status, Json(answer))
            }
        }),
    );
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (endpoint, sent, server)
}

#[tokio::test]
async fn move_to_a_host_posts_that_host_and_prints_the_task_and_its_host() {
    let (endpoint, sent, server) = move_daemon(
        StatusCode::OK,
        serde_json::to_value(TaskDto {
            issue_url: None,
            host: "build".into(),
            host_daemon_id: String::new(),
            ..serde_json::from_value(task(MOVED, "moved-task", "build", false)).unwrap()
        })
        .unwrap(),
    )
    .await;
    let (code, stdout, stderr) = ariadne(
        &endpoint,
        "local",
        &["task", "move", MOVED, "--to", "build"],
    )
    .await;
    server.abort();
    assert_eq!(code, Some(0), "{stderr}");
    assert_eq!(sent.lock().unwrap().clone(), Some(json!({"host": "build"})));
    assert!(stdout.contains(MOVED), "{stdout}");
    assert!(stdout.contains("build"), "{stdout}");
}

#[tokio::test]
async fn move_without_to_posts_no_host_and_prints_the_host_the_daemon_chose() {
    let (endpoint, sent, server) = move_daemon(
        StatusCode::OK,
        serde_json::to_value(TaskDto {
            issue_url: None,
            host: "build".into(),
            host_daemon_id: String::new(),
            ..serde_json::from_value(task(MOVED, "moved-task", "build", false)).unwrap()
        })
        .unwrap(),
    )
    .await;
    let (code, stdout, stderr) = ariadne(&endpoint, "local", &["task", "move", MOVED]).await;
    server.abort();
    assert_eq!(code, Some(0), "{stderr}");
    assert_eq!(sent.lock().unwrap().clone(), Some(json!({})));
    assert!(stdout.contains(MOVED), "{stdout}");
    assert!(stdout.contains("build"), "{stdout}");
}

#[tokio::test]
async fn a_refused_move_prints_the_reason_and_exits_non_zero() {
    let (endpoint, _, server) = move_daemon(
        StatusCode::BAD_REQUEST,
        json!({"error": {"code": "unknown_host", "message": "no host named ghost"}}),
    )
    .await;
    let (code, _, stderr) = ariadne(
        &endpoint,
        "local",
        &["task", "move", MOVED, "--to", "ghost"],
    )
    .await;
    server.abort();
    assert_ne!(code, Some(0));
    assert!(stderr.contains("no host named ghost"), "{stderr}");
}

#[tokio::test]
async fn a_conflicting_move_prints_the_reason_and_exits_with_the_conflict_code() {
    let (endpoint, _, server) = move_daemon(
        StatusCode::CONFLICT,
        json!({"error": {"code": "conflict", "message": "the task has a running agent"}}),
    )
    .await;
    let (code, _, stderr) = ariadne(
        &endpoint,
        "local",
        &["task", "move", MOVED, "--to", "build"],
    )
    .await;
    server.abort();
    assert_eq!(code, Some(5));
    assert!(stderr.contains("the task has a running agent"), "{stderr}");
    assert!(!stderr.contains("pending"), "{stderr}");
}

#[tokio::test]
async fn a_pending_move_says_it_finishes_by_itself_and_exits_with_the_conflict_code() {
    let (endpoint, _, server) = move_daemon(
        StatusCode::CONFLICT,
        json!({"error": {"code": "move_pending", "message": "the old host has not answered the revoke"}}),
    )
    .await;
    let (code, _, stderr) = ariadne(
        &endpoint,
        "local",
        &["task", "move", MOVED, "--to", "build"],
    )
    .await;
    server.abort();
    assert_eq!(code, Some(5));
    assert!(stderr.contains("the move is pending"), "{stderr}");
    assert!(stderr.contains("finishes by itself"), "{stderr}");
    assert!(
        stderr.contains("the old host has not answered the revoke"),
        "{stderr}"
    );
}

/// `task rm` deletes a task that ended, and names the cancel for one that has
/// not (command-line-interface, "Task rm").
#[tokio::test]
async fn task_rm_deletes_an_ended_task_and_refuses_another() {
    for (status, deleted) in [("failed", 1), ("in_progress", 0)] {
        let mut shown = task(MOVED, "Broken", "local", false);
        shown["status"] = json!(status);
        let calls = Arc::new(Mutex::new(0));
        let seen = calls.clone();
        let app = Router::new().route(
            "/v1/tasks/{id}",
            get(move || async move { Json(shown) }).delete(move || async move {
                *seen.lock().unwrap() += 1;
                StatusCode::NO_CONTENT
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        let (code, stdout, stderr) =
            ariadne(&endpoint, "local", &["task", "rm", MOVED, "--yes"]).await;
        server.abort();
        assert_eq!(*calls.lock().unwrap(), deleted, "{status}: {stderr}");
        if deleted == 1 {
            assert_eq!(code, Some(0), "{stderr}");
            assert!(stdout.contains(&MOVED.to_lowercase()), "{stdout}");
        } else {
            assert_ne!(code, Some(0));
            assert!(stderr.contains("ariadne task cancel"), "{stderr}");
        }
    }
}
