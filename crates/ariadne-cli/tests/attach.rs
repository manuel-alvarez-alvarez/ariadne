//! End-to-end tests for `ariadne attach` closing revived sessions on terminal
//! close signals (SIGHUP, SIGTERM, and a closed pseudo-terminal).

#![cfg(unix)]

use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::sse::{Event, Sse};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::stream::{self, StreamExt};
use rustix::process::{Pid, Signal, kill_process};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::{Notify, mpsc};

const SESSION_ID: &str = "01m00000000000000000000077";

#[derive(Clone, Default)]
struct Stub {
    resumed: Arc<Mutex<Vec<String>>>,
    killed: Arc<Mutex<Vec<String>>>,
    stream_opened: Arc<Notify>,
}

fn session_json(id: &str, status: &str) -> Value {
    json!({
        "id": id,
        "agent_id": "codex-acp",
        "goal_id": "01m00000000000000000000001",
        "task_id": null,
        "seat": "orchestrator",
        "model": "codex-acp:model",
        "effort": null,
        "internal_session_id": id,
        "working_directory": "/work/api",
        "status": status,
        "usage": {"input_tokens": 0, "cached_input_tokens": 0, "output_tokens": 0},
        "context_used": null,
        "context_size": null,
        "created_at": "2026-12-31T00:00:00Z",
        "ended_at": null,
        "host": "local"
    })
}

fn snapshot_json() -> Value {
    json!({
        "rev": 1,
        "session": {
            "status": "running", "attention_reason": null, "running_turn_id": null,
            "title": null, "mode": null, "config_options": [], "queued": [],
            "context": null,
            "usage": {"input_tokens": 0, "cached_input_tokens": 0, "output_tokens": 0},
            "cost": null, "commands": []
        },
        "turns": [], "has_older": false, "subagents": [], "plans": []
    })
}

async fn get_session(Path(id): Path<String>) -> Json<Value> {
    Json(session_json(&id, "exited"))
}

async fn resume(State(stub): State<Stub>, Path(id): Path<String>) -> Json<Value> {
    stub.resumed.lock().unwrap().push(id.clone());
    Json(session_json(&id, "running"))
}

async fn trajectory_stream(
    State(stub): State<Stub>,
) -> Sse<impl futures_util::Stream<Item = Result<Event, Infallible>>> {
    stub.stream_opened.notify_one();
    let opening = Event::default()
        .event("snapshot")
        .data(serde_json::to_string(&snapshot_json()).unwrap());
    Sse::new(stream::once(async move { Ok(opening) }).chain(stream::pending()))
}

async fn trajectory() -> Json<Value> {
    Json(snapshot_json())
}

async fn kill(State(stub): State<Stub>, Path(id): Path<String>) -> Json<Value> {
    stub.killed.lock().unwrap().push(id.clone());
    Json(session_json(&id, "exited"))
}

/// Runs `ariadne attach` on a real pseudo-terminal, waits until the console
/// enters the alternate screen, then applies `action` (`hup`, `term`, or
/// `close_and_hup`) and returns the process exit code.
const PTY_DRIVER: &str = r#"
import fcntl, os, pty, select, signal, struct, subprocess, sys, termios

binary, endpoint, session_id, action = sys.argv[1:5]
master, slave = pty.openpty()
fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))

env = os.environ.copy()
env["TERM"] = "xterm-256color"
env["ARIADNE_TELEMETRY"] = "off"
child = subprocess.Popen(
    [binary, "--endpoint", endpoint, "attach", session_id],
    stdin=slave,
    stdout=slave,
    stderr=slave,
    env=env,
    start_new_session=True,
)
os.close(slave)

buf = b""
replied_da = False
try:
    while b"\x1b[?1049h" not in buf:
        r, _, _ = select.select([master], [], [], 10.0)
        if not r:
            raise TimeoutError("console did not enter alternate screen")
        chunk = os.read(master, 4096)
        if not chunk:
            break
        buf += chunk
        if not replied_da and b"\x1b[c" in buf:
            os.write(master, b"\x1b[?62c")
            replied_da = True

    while not replied_da:
        r, _, _ = select.select([master], [], [], 0.2)
        if not r:
            break
        chunk = os.read(master, 4096)
        if not chunk:
            break
        buf += chunk
        if b"\x1b[c" in buf:
            os.write(master, b"\x1b[?62c")
            replied_da = True

    print("ready", flush=True)
    cmd = sys.stdin.readline().strip()
    if cmd != "go":
        sys.exit(2)

    if action == "hup":
        os.kill(child.pid, signal.SIGHUP)
    elif action == "term":
        os.kill(child.pid, signal.SIGTERM)
    elif action == "close_and_hup":
        os.close(master)
        master = -1
        os.kill(child.pid, signal.SIGHUP)
    else:
        raise ValueError(action)

    # Keep draining the master while open so the child never blocks writing its
    # restore sequences or farewell text.
    while master >= 0:
        if child.poll() is not None:
            break
        r, _, _ = select.select([master], [], [], 0.05)
        if r:
            try:
                if not os.read(master, 4096):
                    break
            except OSError:
                break

    rc = child.wait(timeout=10.0)
    sys.exit(rc)
finally:
    if master >= 0:
        try:
            os.close(master)
        except OSError:
            pass
    if child.poll() is None:
        child.kill()
        child.wait()
"#;

async fn run_pty_case(action: &str) {
    let stub = Stub::default();
    let app = Router::new()
        .route("/v1/sessions/{id}", get(get_session))
        .route("/v1/sessions/{id}/resume", post(resume))
        .route(
            "/v1/sessions/{id}/trajectory/stream",
            get(trajectory_stream),
        )
        .route("/v1/sessions/{id}/trajectory", get(trajectory))
        .route("/v1/sessions/{id}/kill", post(kill))
        .with_state(stub.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let mut child = Command::new("python3")
        .args([
            "-c",
            PTY_DRIVER,
            env!("CARGO_BIN_EXE_ariadne"),
            &format!("http://{address}"),
            SESSION_ID,
            action,
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .expect("spawn python3 PTY driver");

    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());

    let mut ready = String::new();
    tokio::time::timeout(Duration::from_secs(15), async {
        stub.stream_opened.notified().await;
        stdout.read_line(&mut ready).await.unwrap();
    })
    .await
    .expect("console opened on PTY");
    assert_eq!(ready.trim(), "ready", "{action}");

    stdin.write_all(b"go\n").await.unwrap();
    stdin.flush().await.unwrap();
    drop(stdin);

    let output = tokio::time::timeout(Duration::from_secs(15), child.wait_with_output())
        .await
        .expect("attach exited after signal")
        .unwrap();
    server.abort();

    assert!(
        output
            .status
            .code()
            .is_some_and(|code| code == 0 || (action == "close_and_hup" && code == 1)),
        "{action}: status={:?} killed={:?} stderr={}",
        output.status,
        *stub.killed.lock().unwrap(),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(*stub.resumed.lock().unwrap(), [SESSION_ID], "{action}");
    assert_eq!(*stub.killed.lock().unwrap(), [SESSION_ID], "{action}");
}

/// Closing the terminal window (SIGHUP, with or without a closed PTY) or
/// terminating `ariadne attach` with SIGTERM still kills the revived session.
#[tokio::test]
async fn a_revived_console_kills_the_session_on_sighup_and_sigterm() {
    for action in ["hup", "term", "close_and_hup"] {
        run_pty_case(action).await;
    }
}

async fn run_piped_case(signal: Signal) {
    #[derive(Clone)]
    struct PipedStub {
        resumed: Arc<Mutex<Vec<String>>>,
        killed: Arc<Mutex<Vec<String>>>,
        updates: Arc<Mutex<Option<mpsc::UnboundedSender<Event>>>>,
    }

    async fn piped_resume(State(stub): State<PipedStub>, Path(id): Path<String>) -> Json<Value> {
        stub.resumed.lock().unwrap().push(id.clone());
        Json(session_json(&id, "running"))
    }

    async fn piped_stream(
        State(stub): State<PipedStub>,
    ) -> Sse<impl futures_util::Stream<Item = Result<Event, Infallible>>> {
        let (tx, rx) = mpsc::unbounded_channel();
        *stub.updates.lock().unwrap() = Some(tx);
        let opening = Event::default().event("snapshot").data(
            serde_json::to_string(&json!({
                "rev": 1,
                "session": {
                    "status": "running", "attention_reason": null, "running_turn_id": null,
                    "title": null, "mode": null, "config_options": [], "queued": [],
                    "context": null,
                    "usage": {"input_tokens": 0, "cached_input_tokens": 0, "output_tokens": 0},
                    "cost": null, "commands": []
                },
                "turns": [{
                    "id": "t1", "lane": "main",
                    "prompt": {"id": "t1", "source": "console", "prompt_kind": null,
                               "content": [{"type": "text", "text": "opening"}]},
                    "state": "running", "stop_reason": null,
                    "started_at": "2026-12-31T00:00:00Z", "ended_at": null,
                    "activity": {"steps": 0, "tool_calls": 0, "files_changed": 0, "failed": 0,
                                 "cancelled": 0, "thoughts": 0, "subagents": 0},
                    "steps": [], "earlier_steps": 0, "attention": [], "attention_more": 0,
                    "notices": [], "notices_more": 0, "answer": []
                }],
                "has_older": false, "subagents": [], "plans": []
            }))
            .unwrap(),
        );
        let live = stream::unfold(rx, |mut rx| async move {
            rx.recv().await.map(|event| (Ok(event), rx))
        });
        Sse::new(stream::once(async move { Ok(opening) }).chain(live))
    }

    async fn piped_input(State(stub): State<PipedStub>) -> StatusCode {
        if let Some(tx) = stub.updates.lock().unwrap().as_ref() {
            let update = Event::default().event("update").data(
                serde_json::to_string(&json!({
                    "rev": 2,
                    "ops": [{
                        "op": "item_upsert",
                        "step": {
                            "type": "tool_call", "id": "c1", "turn_id": "t1", "lane": "main",
                            "created_at": "2026-12-31T00:00:01Z", "tool_call_id": "c1",
                            "title": "ready", "kind": "execute", "status": "completed",
                            "subject": null, "locations": [], "preview": null, "diff_stat": null,
                            "started_at": "2026-12-31T00:00:01Z", "ended_at": null,
                            "permission": null, "detail_rev": 0
                        }
                    }]
                }))
                .unwrap(),
            );
            let _ = tx.send(update);
        }
        StatusCode::NO_CONTENT
    }

    async fn piped_kill(State(stub): State<PipedStub>, Path(id): Path<String>) -> Json<Value> {
        stub.killed.lock().unwrap().push(id.clone());
        Json(session_json(&id, "exited"))
    }

    let stub = PipedStub {
        resumed: Arc::new(Mutex::new(Vec::new())),
        killed: Arc::new(Mutex::new(Vec::new())),
        updates: Arc::new(Mutex::new(None)),
    };
    let app = Router::new()
        .route("/v1/sessions/{id}", get(get_session))
        .route("/v1/sessions/{id}/resume", post(piped_resume))
        .route("/v1/sessions/{id}/trajectory/stream", get(piped_stream))
        .route("/v1/sessions/{id}/trajectory", get(trajectory))
        .route("/v1/sessions/{id}/console/input", post(piped_input))
        .route("/v1/sessions/{id}/kill", post(piped_kill))
        .with_state(stub.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let mut child = Command::new(env!("CARGO_BIN_EXE_ariadne"))
        .args([
            "--endpoint",
            &format!("http://{address}"),
            "attach",
            SESSION_ID,
        ])
        .env("ARIADNE_TELEMETRY", "off")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .expect("spawn ariadne attach");

    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());

    // Wait for the snapshot output, send one line so the piped console loops
    // back onto a blocking `stdin` read, then wait for the update printed
    // after that loop iteration has started.
    let mut line = String::new();
    tokio::time::timeout(Duration::from_secs(15), stdout.read_line(&mut line))
        .await
        .expect("snapshot line")
        .unwrap();
    assert!(line.contains("opening"), "{line}");

    stdin.write_all(b"ping\n").await.unwrap();
    stdin.flush().await.unwrap();

    line.clear();
    tokio::time::timeout(Duration::from_secs(15), stdout.read_line(&mut line))
        .await
        .expect("update line after input")
        .unwrap();
    assert!(line.contains("ready"), "{line}");

    // Keep `stdin` open across the signal and exit wait so the runtime would
    // hang if it waited on the blocked `tokio::io::stdin()` worker thread.
    let pid = Pid::from_raw(child.id().expect("child pid") as i32).expect("valid pid");
    kill_process(pid, signal).expect("send signal");

    let status = tokio::time::timeout(Duration::from_secs(15), child.wait())
        .await
        .expect("piped attach exited while stdin stayed open")
        .unwrap();
    drop(stdin);
    server.abort();

    assert!(status.success(), "{signal:?}: status={status:?}");
    assert_eq!(*stub.resumed.lock().unwrap(), [SESSION_ID], "{signal:?}");
    assert_eq!(*stub.killed.lock().unwrap(), [SESSION_ID], "{signal:?}");
}

/// With piped stdin kept open, SIGTERM and SIGHUP still kill the revived
/// session and exit without hanging on the blocked stdin reader thread.
#[tokio::test]
async fn a_revived_piped_console_exits_and_kills_on_sighup_and_sigterm() {
    for signal in [Signal::TERM, Signal::HUP] {
        run_piped_case(signal).await;
    }
}

/// On a parallel step, `--step` opens the member it names. With no `--step`,
/// `task attach` and `attach` open the member that asks, else the first one
/// that runs.
#[tokio::test]
async fn a_step_flag_opens_a_member() {
    const TASK: &str = "01m00000000000000000000010";
    const LINT: &str = "01m00000000000000000000020";
    const CODE: &str = "01m00000000000000000000021";
    const SECURITY: &str = "01m00000000000000000000022";

    #[derive(Clone)]
    struct Members {
        /// Whether the member `security` asks the user.
        asks: bool,
        opened: Arc<Mutex<Vec<String>>>,
    }

    async fn task(Path(id): Path<String>) -> Json<Value> {
        let agent = |member: &str, session: &str| {
            json!({"id": format!("agent-{member}"), "step": member, "skills": [],
                   "model": "codex-acp:model", "effort": null, "session_id": session})
        };
        let member = |id: &str, status: &str| json!({"id": id, "title": id, "status": status, "report": null});
        let form =
            |id: &str| json!({"id": id, "title": id, "description": "", "skills": [], "ranks": []});
        Json(json!({
            "id": id, "goal_id": null, "repo_id": "r", "title": "t", "description": "",
            "status": "in_progress", "step": "checks", "workflow": "checked",
            "steps": [{
                "form": "parallel", "id": "checks", "title": "Checks", "description": "",
                "skills": [], "ranks": [], "session": null, "gates": [], "subflow": null,
                "members": [form("lint"), form("code"), form("security")]
            }],
            "members": [
                member("lint", "completed"), member("code", "running"),
                member("security", "running")
            ],
            "agents": [agent("lint", LINT), agent("code", CODE), agent("security", SECURITY)],
            "depends_on": [], "branch": "b", "worktree_path": null, "stalled": false,
            "merge_commit": null, "pr_url": null, "reason": null,
            "usage": serde_json::to_value(ariadne_api::tasks::TaskUsageDto::default()).unwrap(),
            "created_at": "2026-12-31T00:00:00Z", "updated_at": "2026-12-31T00:00:00Z",
            "host": "local", "host_unreachable": false
        }))
    }

    async fn sessions(
        State(stub): State<Members>,
        Query(query): Query<HashMap<String, String>>,
    ) -> Json<Value> {
        // The newest session is first, which is not the order of the members.
        let listed =
            [("security", SECURITY), ("code", CODE), ("lint", LINT)].map(|(member, id)| {
                let mut session = session_json(id, "idle");
                session["seat"] = "agent".into();
                session["task_id"] = TASK.into();
                session["task_agent_id"] = format!("agent-{member}").into();
                session["attention_reason"] = match stub.asks && member == "security" {
                    true => "waiting_input".into(),
                    false => Value::Null,
                };
                session
            });
        let sessions = match query.contains_key("task") {
            true => listed.to_vec(),
            false => Vec::new(),
        };
        Json(
            json!({"sessions": sessions, "next_cursor": null, "total": sessions.len(),
                    "unreachable_hosts": []}),
        )
    }

    async fn session(Path(id): Path<String>) -> Result<Json<Value>, StatusCode> {
        match id == TASK {
            true => Err(StatusCode::NOT_FOUND),
            false => Ok(Json(session_json(&id, "idle"))),
        }
    }

    async fn opened(
        State(stub): State<Members>,
        Path(id): Path<String>,
    ) -> Sse<impl futures_util::Stream<Item = Result<Event, Infallible>>> {
        stub.opened.lock().unwrap().push(id);
        let opening = Event::default()
            .event("snapshot")
            .data(serde_json::to_string(&snapshot_json()).unwrap());
        Sse::new(stream::once(async move { Ok(opening) }).chain(stream::pending()))
    }

    for (asks, args, member) in [
        (
            true,
            ["task", "attach", TASK, "--step", "code"].as_slice(),
            CODE,
        ),
        (false, &["task", "attach", TASK, "--step", "lint"], LINT),
        (true, &["task", "attach", TASK], SECURITY),
        (false, &["task", "attach", TASK], CODE),
        (true, &["attach", TASK], SECURITY),
    ] {
        let stub = Members {
            asks,
            opened: Arc::default(),
        };
        let app = Router::new()
            .route("/v1/tasks/{id}", get(task))
            .route("/v1/sessions", get(sessions))
            .route("/v1/sessions/{id}", get(session))
            .route("/v1/sessions/{id}/trajectory/stream", get(opened))
            .route("/v1/sessions/{id}/trajectory", get(trajectory))
            .with_state(stub.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        // With no more input, the piped console leaves by itself.
        let output = Command::new(env!("CARGO_BIN_EXE_ariadne"))
            .args(["--endpoint", &format!("http://{address}")])
            .args(args)
            .env("ARIADNE_TELEMETRY", "off")
            .stdin(std::process::Stdio::null())
            .kill_on_drop(true)
            .output()
            .await
            .unwrap();
        server.abort();
        assert_eq!(
            *stub.opened.lock().unwrap(),
            [member],
            "{args:?}, asks: {asks}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

/// `task attach` opens the agent of the current step of the task: the one that
/// asks, and the one that waits for its subtasks, revived where it is gone.
#[tokio::test]
async fn a_task_opens_the_agent_that_asks() {
    const TASK: &str = "01m00000000000000000000010";
    const ASKING: &str = "01m00000000000000000000030";
    const OTHER: &str = "01m00000000000000000000031";

    #[derive(Clone)]
    struct Waits {
        step: &'static str,
        seat: &'static str,
        status: &'static str,
        resumed: Arc<Mutex<Vec<String>>>,
        opened: Arc<Mutex<Vec<String>>>,
    }

    async fn task(State(stub): State<Waits>, Path(id): Path<String>) -> Json<Value> {
        let column =
            |id: &str| json!({"id": id, "title": id, "description": "", "skills": [], "ranks": []});
        let agent = |step: &str, session: &str| {
            json!({"id": format!("agent-{step}"), "step": step, "skills": [],
                   "model": "codex-acp:model", "effort": null, "session_id": session})
        };
        Json(json!({
            "id": id, "goal_id": null, "repo_id": "r", "title": "t", "description": "",
            "status": "in_progress", "step": stub.step, "workflow": "checked",
            "steps": [column(stub.step), column("build")],
            "agents": [agent(stub.step, ASKING), agent("build", OTHER)],
            "depends_on": [], "branch": "b", "worktree_path": null, "stalled": false,
            "merge_commit": null, "pr_url": null, "reason": null,
            "usage": serde_json::to_value(ariadne_api::tasks::TaskUsageDto::default()).unwrap(),
            "created_at": "2026-12-31T00:00:00Z", "updated_at": "2026-12-31T00:00:00Z",
            "host": "local", "host_unreachable": false
        }))
    }

    async fn sessions(State(stub): State<Waits>) -> Json<Value> {
        let session = |id: &str, step: &str, seat: &str, status: &str| {
            let mut session = session_json(id, status);
            session["task_id"] = TASK.into();
            session["task_agent_id"] = format!("agent-{step}").into();
            session["seat"] = seat.into();
            session
        };
        // The session of the other step is listed first.
        let listed = [
            session(OTHER, "build", "agent", "idle"),
            session(ASKING, stub.step, stub.seat, stub.status),
        ];
        Json(json!({"sessions": listed, "next_cursor": null, "total": 2,
                    "unreachable_hosts": []}))
    }

    async fn session(
        State(stub): State<Waits>,
        Path(id): Path<String>,
    ) -> Result<Json<Value>, StatusCode> {
        match id == TASK {
            true => Err(StatusCode::NOT_FOUND),
            false => Ok(Json(session_json(&id, stub.status))),
        }
    }

    async fn resume(State(stub): State<Waits>, Path(id): Path<String>) -> Json<Value> {
        stub.resumed.lock().unwrap().push(id.clone());
        Json(session_json(&id, "running"))
    }

    async fn kill(Path(id): Path<String>) -> Json<Value> {
        Json(session_json(&id, "exited"))
    }

    async fn opened(
        State(stub): State<Waits>,
        Path(id): Path<String>,
    ) -> Sse<impl futures_util::Stream<Item = Result<Event, Infallible>>> {
        stub.opened.lock().unwrap().push(id);
        let opening = Event::default()
            .event("snapshot")
            .data(serde_json::to_string(&snapshot_json()).unwrap());
        Sse::new(stream::once(async move { Ok(opening) }).chain(stream::pending()))
    }

    for (step, seat, status) in [
        // A question of the step that writes the specification.
        ("specify", "agent", "idle"),
        // A wait for the subtasks: the agent of the step plans them.
        ("plan", "orchestrator", "idle"),
        ("plan", "orchestrator", "exited"),
    ] {
        let stub = Waits {
            step,
            seat,
            status,
            resumed: Arc::default(),
            opened: Arc::default(),
        };
        let app = Router::new()
            .route("/v1/tasks/{id}", get(task))
            .route("/v1/sessions", get(sessions))
            .route("/v1/sessions/{id}", get(session))
            .route("/v1/sessions/{id}/resume", post(resume))
            .route("/v1/sessions/{id}/kill", post(kill))
            .route("/v1/sessions/{id}/trajectory/stream", get(opened))
            .route("/v1/sessions/{id}/trajectory", get(trajectory))
            .with_state(stub.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        let output = Command::new(env!("CARGO_BIN_EXE_ariadne"))
            .args(["--endpoint", &format!("http://{address}")])
            .args(["task", "attach", TASK])
            .env("ARIADNE_TELEMETRY", "off")
            .stdin(std::process::Stdio::null())
            .kill_on_drop(true)
            .output()
            .await
            .unwrap();
        server.abort();
        assert_eq!(
            *stub.opened.lock().unwrap(),
            [ASKING],
            "{step}, {status}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let revived: &[&str] = match status {
            "exited" => &[ASKING],
            _ => &[],
        };
        assert_eq!(*stub.resumed.lock().unwrap(), revived, "{step}, {status}");
    }
}
