//! Integration tests for the ACP session console: the transcript snapshot,
//! its live stream — the chunks and tool call progress a running turn
//! streams, and the whole text stored once it ends — posting input as a
//! `session/prompt`, and cancelling a turn.
//!
//! The agent is the scriptable stub from test support (`common::acp`), the
//! same one `acp_runtime.rs` drives the runtime itself against.

use crate::common;

use ariadne_daemon::timeouts::Timeouts;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::json;

use ariadne_api::events::AgentEventDto;
use ariadne_api::permissions::{LearnedPermissionDto, LearnedPermissionScope};
use ariadne_api::sessions::SessionDto;
use ariadne_api::tasks::TaskDto;
use ariadne_api::usage::TokenUsageDto;
use ariadne_core::{Actor, AttentionReason, PermissionMode, SessionStatus, TaskStatus};
use ariadne_store::{AgentPin, EventFilter, NewSubtask, NewTaskAgent, Store};

use ariadne_api::stream::{DeletedDto, DomainEvent};
use ariadne_daemon::bus::{BusEvent, EventBus};
use ariadne_daemon::http::{self, AppState};

use common::acp::{StubAcpAgent, discovery_settled, registry_home, script, stub_acp_agent};
use common::{
    Cast, Harness, RUNS_OUT, TIMEOUT, eventually, expect_sse, get, harness, next_event,
    next_sse_message, parse_sse, post, post_json, put_json, sse_is_closed,
};

/// A task whose author runs on the registry agent `stub`, in a real repo,
/// with an effort pinned — the same fixture `acp_runtime.rs` casts.
async fn acp_cast(h: &Harness) -> Cast {
    h.git_repo("repo");
    let cast = h.cast_pinned("stub:test-model").await;
    h.store
        .set_agent_pin(
            &cast.develop().id,
            &AgentPin {
                model: "stub:test-model".into(),
                effort: Some("high".into()),
            },
        )
        .await
        .unwrap();
    cast
}

/// Fail the task and its parent, with their agents left as they are.
async fn left_to_its_agent(h: &Harness, cast: &Cast) {
    for id in [&cast.task.id, &cast.parent.id] {
        let why = Some("left to its agent");
        h.store
            .transition_task(id, TaskStatus::Failed, Actor::Daemon, why, None)
            .await
            .unwrap();
    }
}

/// Spawn the task's author against the stub and wait for the initial turn to
/// end.
async fn spawned_idle(h: &Harness, cast: &Cast) -> ariadne_store::AgentSession {
    let session = h.start_agent(&cast.task, "develop").await;
    eventually(TIMEOUT, "the prompt round trip to end", || async {
        h.session_status(&session).await == SessionStatus::Idle
    })
    .await;
    session
}

fn post_console_input(session_id: &str, text: &str) -> Request<Body> {
    post_json(
        &format!("/v1/sessions/{session_id}/console/input"),
        json!({ "text": text }),
    )
}

async fn permission_decider(h: &Harness, session_id: &str) -> String {
    h.store
        .list_events(EventFilter {
            session_id: Some(session_id.to_string()),
            ..Default::default()
        })
        .await
        .unwrap()
        .into_iter()
        .find(|event| event.kind == "permission.replied")
        .and_then(|event| serde_json::from_str::<serde_json::Value>(&event.payload).ok())
        .and_then(|payload| payload["decided_by"].as_str().map(str::to_string))
        .expect("the permission reply names its decider")
}

/// A request whose allowing and denying answers are distinct, so a test can
/// prove that only the former auto-allows the request later.
fn permission_script() -> serde_json::Value {
    permission_script_for(
        json!({"toolCallId": "call-1", "title": "Write", "kind": "write",
                                 "rawInput": {"file_path": "src/main.rs"}}),
    )
}

/// [`permission_script`] with another `toolCall`.
fn permission_script_for(tool_call: serde_json::Value) -> serde_json::Value {
    let mut scripted = script();
    scripted["prompts"] = json!([{
        "permission": {
            "toolCall": tool_call,
            "options": [
                {"optionId": "no", "name": "Reject", "kind": "reject_once"},
                {"optionId": "yes", "name": "Allow", "kind": "allow_once"},
            ],
        },
        "updates": [],
        "stop_reason": "end_turn",
    }]);
    scripted
}

/// A home with the stub registered as the agent `stub`.
fn home_with_stub(dir: &tempfile::TempDir, stub: &StubAcpAgent) -> std::path::PathBuf {
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(
        home.join("config.toml"),
        format!(
            "[[acp_agents]]\nid = \"stub\"\ncommand = [{:?}]\n",
            stub.bin
        ),
    )
    .unwrap();
    home
}

/// Put a task in the lifecycle state where an author is actively owed work.
async fn ready(h: &Harness, task_id: &str) {
    h.store
        .transition_task(task_id, TaskStatus::Ready, Actor::Daemon, None, None)
        .await
        .unwrap();
}

fn tokens(input_tokens: u64, cached_input_tokens: u64, output_tokens: u64) -> TokenUsageDto {
    TokenUsageDto {
        input_tokens,
        cached_input_tokens,
        output_tokens,
        ..TokenUsageDto::default()
    }
}

/// The same, with cache writes in the input.
fn with_writes(cache_write_input_tokens: u64, usage: TokenUsageDto) -> TokenUsageDto {
    TokenUsageDto {
        cache_write_input_tokens,
        ..usage
    }
}

/// Context updates arrive while a prompt is active, and the newest one is the
/// current context window rather than a cost or a token total.
#[tokio::test]
async fn context_updates_keep_the_sessions_window_current_while_it_runs() {
    let agent_dir = tempfile::tempdir().unwrap();
    let release = agent_dir.path().join("release");
    let update = agent_dir.path().join("update");
    let mut scripted = script();
    scripted["prompts"] = json!([{
        "updates": [{"sessionUpdate": "usage_update", "used": 20_713, "size": 1_000_000,
                     "cost": 1.23}],
        "wait_for": release.display().to_string(),
        "updates_when": {"file": update.display().to_string(), "updates": [{
            "sessionUpdate": "usage_update", "used": 45_678, "size": 1_000_000,
            "cost": 9.87
        }]}
    }]);
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness().home(registry_home(&stub)).await;
    let cast = acp_cast(&h).await;
    let session = h.start_agent(&cast.task, "develop").await;

    eventually(TIMEOUT, "the first context update", || async {
        let session: SessionDto = h.get(&format!("/v1/sessions/{}", session.id)).await;
        session.context_used == Some(20_713) && session.context_size == Some(1_000_000)
    })
    .await;
    let reported: SessionDto = h.get(&format!("/v1/sessions/{}", session.id)).await;
    assert!(
        serde_json::to_value(reported)
            .unwrap()
            .get("cost")
            .is_none()
    );

    std::fs::write(&update, "1").unwrap();
    eventually(TIMEOUT, "the second context update", || async {
        let session: SessionDto = h.get(&format!("/v1/sessions/{}", session.id)).await;
        session.context_used == Some(45_678)
            && session.context_size == Some(1_000_000)
            && session.status == SessionStatus::Running
    })
    .await;

    std::fs::write(release, "1").unwrap();
}

/// ACP's prompt usage is what one turn spent, so a launch's turns add up, and
/// cache reads and writes remain part of input while only reads are cached.
#[tokio::test]
async fn standard_prompt_usage_adds_up_a_launchs_turns_and_rolls_up() {
    let agent_dir = tempfile::tempdir().unwrap();
    let mut scripted = script();
    scripted["prompts"] = json!([
        {"updates": [], "usage": {"totalTokens": 100, "inputTokens": 10,
          "cachedReadTokens": 20, "cachedWriteTokens": 30, "outputTokens": 40}},
        {"updates": [], "usage": {"totalTokens": 600, "inputTokens": 100,
          "cachedReadTokens": 200, "cachedWriteTokens": 300, "outputTokens": 400}},
    ]);
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness().home(registry_home(&stub)).await;
    let cast = acp_cast(&h).await;
    let session = spawned_idle(&h, &cast).await;

    let session_usage: SessionDto = h.get(&format!("/v1/sessions/{}", session.id)).await;
    assert_eq!(session_usage.usage, with_writes(30, tokens(60, 20, 40)));

    let (status, _) = h
        .send(post_console_input(&session.id, "report a second turn"))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    eventually(TIMEOUT, "the second prompt to end", || async {
        stub.calls_of("session/prompt").len() == 2
            && h.session_status(&session).await == SessionStatus::Idle
    })
    .await;

    let session_usage: SessionDto = h.get(&format!("/v1/sessions/{}", session.id)).await;
    assert_eq!(session_usage.usage, with_writes(330, tokens(660, 220, 440)));
    let task: TaskDto = h.get(&format!("/v1/tasks/{}", cast.task.id)).await;
    assert_eq!(task.usage.total, with_writes(330, tokens(660, 220, 440)));
    let parent: TaskDto = h.get(&format!("/v1/tasks/{}", cast.parent.id)).await;
    assert_eq!(parent.tree_usage, with_writes(330, tokens(660, 220, 440)));
}

/// A script whose first turn spends `usage` and then holds the turn open on
/// `release`, a file the test never writes.
fn held_turn_script(release: &std::path::Path, usage: serde_json::Value) -> serde_json::Value {
    let mut scripted = script();
    scripted["prompts"] = json!([{
        "updates": [],
        "usage": usage,
        "wait_for": release.display().to_string(),
    }]);
    scripted
}

/// Spawn the task's author and wait until its first turn is being held open.
async fn spawned_mid_turn(
    h: &Harness,
    cast: &Cast,
    release: &std::path::Path,
) -> ariadne_store::AgentSession {
    let session = h.start_agent(&cast.task, "develop").await;
    let reached = release.with_extension("reached");
    eventually(TIMEOUT, "the turn to be held open", || async {
        reached.exists()
    })
    .await;
    session
}

/// Killing an agent mid-turn cancels the turn first, and what the cancelled
/// turn spent is kept.
#[tokio::test]
async fn a_turn_killed_mid_way_is_cancelled_and_keeps_what_it_spent() {
    let agent_dir = tempfile::tempdir().unwrap();
    let release = agent_dir.path().join("release");
    let stub = stub_acp_agent(
        agent_dir.path(),
        held_turn_script(
            &release,
            json!({"inputTokens": 10, "cachedReadTokens": 20, "outputTokens": 40}),
        ),
    );
    let h = harness().home(registry_home(&stub)).await;
    let cast = acp_cast(&h).await;
    let session = spawned_mid_turn(&h, &cast, &release).await;
    let pid = stub.pid().unwrap();

    h.launcher.kill_session(&session.id).await.unwrap();
    eventually(TIMEOUT, "the killed agent to be reaped", || async {
        !common::acp::pid_is_alive(pid)
    })
    .await;

    assert_eq!(stub.calls_of("session/cancel").len(), 1);
    let session_usage: SessionDto = h.get(&format!("/v1/sessions/{}", session.id)).await;
    assert_eq!(session_usage.usage, tokens(30, 20, 40));
}

/// A relaunch over a running turn cancels it, waits for the old agent to go
/// before starting the new one, and keeps what the old launch spent beside
/// what the new one spends.
#[tokio::test]
async fn a_relaunch_over_a_running_turn_keeps_what_the_old_launch_spent() {
    let agent_dir = tempfile::tempdir().unwrap();
    let release = agent_dir.path().join("release");
    let mut first = held_turn_script(
        &release,
        json!({"inputTokens": 10, "cachedReadTokens": 20, "outputTokens": 40}),
    );
    first["stored_sessions"] = json!(["stub-session"]);
    let stub = stub_acp_agent(agent_dir.path(), first);
    let h = harness().home(registry_home(&stub)).discover_agents().await;
    discovery_settled(&h, &stub).await;
    let cast = acp_cast(&h).await;
    let session = spawned_mid_turn(&h, &cast, &release).await;
    let old_pid = stub.pid().unwrap();

    let mut resumed_script = script();
    resumed_script["stored_sessions"] = json!(["stub-session"]);
    resumed_script["prompts"] = json!([{
        "updates": [],
        "usage": {"inputTokens": 1, "cachedReadTokens": 2, "outputTokens": 4},
    }]);
    stub.reprogram(resumed_script);
    let resumed = h
        .launcher
        .relaunch_session(&session.id, "here is your review")
        .await
        .unwrap();
    assert_eq!(resumed.id, session.id);
    assert!(
        !common::acp::pid_is_alive(old_pid),
        "the old agent is gone before the relaunch returns"
    );
    eventually(TIMEOUT, "the resumed prompt to end", || async {
        h.session_status(&resumed).await == SessionStatus::Idle
    })
    .await;

    assert_eq!(stub.calls_of("session/cancel").len(), 1);
    let session_usage: SessionDto = h.get(&format!("/v1/sessions/{}", resumed.id)).await;
    assert_eq!(session_usage.usage, tokens(33, 22, 44));
}

/// A kill and a relaunch after it — the quiet watchdog's, a reviewer's
/// restart — resumes only once the killed agent is reaped, and every process
/// it started with it. The kill does not wait, and the killed agent here sits
/// out the whole cancel grace; codex-acp refuses a resume while the old agent
/// still writes the conversation.
#[tokio::test]
async fn a_relaunch_after_a_kill_resumes_once_the_killed_agent_is_gone() {
    let agent_dir = tempfile::tempdir().unwrap();
    let release = agent_dir.path().join("release");
    let mut first = held_turn_script(
        &release,
        json!({"inputTokens": 10, "cachedReadTokens": 20, "outputTokens": 40}),
    );
    first["prompts"][0]["ignore_cancel"] = json!(true);
    first["stored_sessions"] = json!(["stub-session"]);
    first["writer_child"] = json!(true);
    let stub = stub_acp_agent(agent_dir.path(), first);
    let h = harness()
        .home(registry_home(&stub))
        .discover_agents()
        .timeouts(Timeouts {
            cancel_grace: RUNS_OUT,
            ..Timeouts::default()
        })
        .await;
    discovery_settled(&h, &stub).await;
    let cast = acp_cast(&h).await;
    let session = spawned_mid_turn(&h, &cast, &release).await;
    let old_pid = stub.pid().unwrap();
    let old_writer = stub.writer_pid().unwrap();

    let mut resumed_script = script();
    resumed_script["stored_sessions"] = json!(["stub-session"]);
    resumed_script["writer_child"] = json!(true);
    stub.reprogram(resumed_script);
    h.launcher.kill_session(&session.id).await.unwrap();
    let revived = h
        .launcher
        .revive_session(&session.id, Some("carry on"))
        .await
        .unwrap();
    assert_eq!(revived.id, session.id);
    assert!(
        !common::acp::pid_is_alive(old_pid),
        "the killed agent is gone before the relaunch returns"
    );
    eventually(TIMEOUT, "the resumed turn to end", || async {
        stub.prompts_for(&session.id).len() == 2
            && h.session_status(&revived).await == SessionStatus::Idle
    })
    .await;

    assert!(!common::acp::pid_is_alive(old_writer));
    assert_eq!(stub.calls_of("session/resume").len(), 1);
    let kinds: Vec<String> = h
        .store
        .list_events(ariadne_store::EventFilter {
            session_id: Some(session.id.clone()),
            ..Default::default()
        })
        .await
        .unwrap()
        .into_iter()
        .map(|event| event.kind)
        .collect();
    assert!(
        !kinds.iter().any(|kind| kind == "session.error"),
        "{kinds:?}"
    );
}

/// An agent that ignores the cancel is still killed, once the grace runs out.
#[tokio::test]
async fn an_agent_that_ignores_the_cancel_is_killed_when_the_grace_runs_out() {
    let agent_dir = tempfile::tempdir().unwrap();
    let release = agent_dir.path().join("release");
    let mut scripted = held_turn_script(
        &release,
        json!({"inputTokens": 10, "cachedReadTokens": 20, "outputTokens": 40}),
    );
    scripted["prompts"][0]["ignore_cancel"] = json!(true);
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness()
        .home(registry_home(&stub))
        .timeouts(Timeouts {
            cancel_grace: RUNS_OUT,
            ..Timeouts::default()
        })
        .await;
    let cast = acp_cast(&h).await;
    let session = spawned_mid_turn(&h, &cast, &release).await;
    let pid = stub.pid().unwrap();

    h.launcher.kill_session(&session.id).await.unwrap();
    eventually(
        TIMEOUT,
        "the agent to be killed after the grace",
        || async { !common::acp::pid_is_alive(pid) },
    )
    .await;

    assert_eq!(stub.calls_of("session/cancel").len(), 1);
    let session_usage: SessionDto = h.get(&format!("/v1/sessions/{}", session.id)).await;
    assert_eq!(session_usage.usage, tokens(0, 0, 0));
}

/// The adapters' quota report includes subagent use, so it takes precedence
/// over the standard response where the two disagree.
#[tokio::test]
async fn quota_prompt_usage_takes_precedence_over_standard_usage() {
    let agent_dir = tempfile::tempdir().unwrap();
    let mut scripted = script();
    scripted["prompts"] = json!([{
        "updates": [],
        "usage": {"inputTokens": 100, "cachedReadTokens": 200,
                  "cachedWriteTokens": 300, "outputTokens": 400},
        "quota": {"inputTokens": 4, "cachedInputTokens": 5,
                  "cachedWriteTokens": 6, "outputTokens": 7},
    }]);
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness().home(registry_home(&stub)).await;
    let cast = acp_cast(&h).await;
    let session = spawned_idle(&h, &cast).await;

    let session: SessionDto = h.get(&format!("/v1/sessions/{}", session.id)).await;
    assert_eq!(session.usage, with_writes(6, tokens(15, 5, 7)));
}

/// A response without either usage shape keeps usage at zero, but the turn
/// still ends with its terminal event.
#[tokio::test]
async fn a_prompt_without_usage_keeps_zero_totals_and_records_stop() {
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(agent_dir.path(), script());
    let h = harness().home(registry_home(&stub)).await;
    let cast = acp_cast(&h).await;
    let session = spawned_idle(&h, &cast).await;

    let session_usage: SessionDto = h.get(&format!("/v1/sessions/{}", session.id)).await;
    assert_eq!(session_usage.usage, tokens(0, 0, 0));
    let events: Vec<AgentEventDto> = h.get(&format!("/v1/events?session={}", session.id)).await;
    assert!(events.iter().any(|event| event.kind == "stop"));
}

/// A resumed adapter starts its counters again, so its launch source adds to
/// the completed launch instead of replacing it.
#[tokio::test]
async fn resumed_prompt_usage_adds_a_new_launch_total() {
    let agent_dir = tempfile::tempdir().unwrap();
    let mut first = script();
    first["prompts"] = json!([{
        "updates": [],
        "usage": {"inputTokens": 10, "cachedReadTokens": 20,
                  "cachedWriteTokens": 30, "outputTokens": 40},
    }]);
    let stub = stub_acp_agent(agent_dir.path(), first);
    let h = harness().home(registry_home(&stub)).discover_agents().await;
    discovery_settled(&h, &stub).await;
    let cast = acp_cast(&h).await;
    let session = spawned_idle(&h, &cast).await;

    h.launcher.kill_session(&session.id).await.unwrap();
    let mut resumed_script = script();
    resumed_script["stored_sessions"] = json!(["stub-session"]);
    resumed_script["prompts"] = json!([{
        "updates": [],
        "usage": {"inputTokens": 1, "cachedReadTokens": 2,
                  "cachedWriteTokens": 3, "outputTokens": 4},
    }]);
    stub.reprogram(resumed_script);
    let resumed = h
        .resume_agent(&cast.task, "develop", "continue this conversation")
        .await
        .unwrap();
    assert_eq!(resumed.id, session.id);
    eventually(TIMEOUT, "the resumed prompt to end", || async {
        stub.calls_of("session/prompt").len() == 2
            && h.session_status(&resumed).await == SessionStatus::Idle
    })
    .await;

    let session_usage: SessionDto = h.get(&format!("/v1/sessions/{}", resumed.id)).await;
    assert_eq!(session_usage.usage, with_writes(33, tokens(66, 22, 44)));
}

/// Posted text becomes a `session/prompt` reaching the agent; text posted
/// while a turn is still running queues behind it and is sent only once that
/// turn ends.
#[tokio::test]
async fn posted_input_reaches_the_agent_and_queues_behind_a_running_turn() {
    let agent_dir = tempfile::tempdir().unwrap();
    let wait_for = agent_dir.path().join("resume-turn");
    let mut scripted = script();
    let first_turn = scripted["prompts"][0].clone();
    scripted["prompts"] = json!([
        first_turn,
        {"wait_for": wait_for.display().to_string(), "updates": [], "stop_reason": "end_turn"},
        {"updates": [], "stop_reason": "end_turn"},
    ]);
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness().home(registry_home(&stub)).await;
    let cast = acp_cast(&h).await;
    let session = spawned_idle(&h, &cast).await;

    // Starts the second turn, which the stub pauses partway through.
    let (status, _) = h
        .send(post_console_input(
            &session.id,
            "run the paused instruction",
        ))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let reached = agent_dir.path().join("resume-turn.reached");
    eventually(TIMEOUT, "the paused turn to be reached", || async {
        reached.exists()
    })
    .await;

    // Posted while that turn is still open: queued, not sent.
    let (status, _) = h
        .send(post_console_input(
            &session.id,
            "run the queued instruction",
        ))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        stub.calls_of("session/prompt").len(),
        2,
        "the queued input must not reach the agent while a turn is running"
    );

    // Let the paused turn finish; the queued one follows it.
    std::fs::write(&wait_for, "go").unwrap();
    eventually(TIMEOUT, "the queued turn to run", || async {
        stub.calls_of("session/prompt").len() == 3
    })
    .await;

    let prompts = stub.calls_of("session/prompt");
    assert!(
        prompts[1]["prompt"][0]["text"]
            .as_str()
            .unwrap()
            .contains("run the paused instruction")
    );
    assert!(
        prompts[2]["prompt"][0]["text"]
            .as_str()
            .unwrap()
            .contains("run the queued instruction"),
        "the queued prompt arrives only after the turn it waited behind"
    );
}

/// Available commands are live state of the trajectory, never stored: each
/// update replaces the list in the session's state, and every later snapshot
/// carries only the latest one.
#[tokio::test]
async fn available_commands_reach_the_trajectory_without_storage() {
    let agent_dir = tempfile::tempdir().unwrap();
    let finish = agent_dir.path().join("finish-first-turn");
    let publish = agent_dir.path().join("publish-commands");
    let mut scripted = script();
    scripted["prompts"] = json!([
        {"wait_for": finish.display().to_string(), "updates": []},
        {"updates": [{"sessionUpdate": "available_commands_update", "availableCommands": [
            {"name": "review", "description": "Review the change."}
        ]}]},
    ]);
    scripted["between_turn_updates"] = json!({
        "wait_for": publish.display().to_string(),
        "updates": [{"sessionUpdate": "available_commands_update", "availableCommands": [
            {"name": "compact", "description": "Compact the conversation.",
             "input": {"hint": "What to keep"}}
        ]}],
    });
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness().home(registry_home(&stub)).await;
    let cast = acp_cast(&h).await;
    let session = h.start_agent(&cast.task, "develop").await;
    eventually(TIMEOUT, "the first turn to pause", || async {
        finish.with_extension("reached").exists()
    })
    .await;

    let commands = |session_id: String| {
        let h = &h;
        async move {
            let trajectory: serde_json::Value = h
                .get(&format!("/v1/sessions/{session_id}/trajectory"))
                .await;
            trajectory["session"]["commands"].clone()
        }
    };
    std::fs::write(&finish, "go").unwrap();
    eventually(TIMEOUT, "the session to become idle", || async {
        h.session_status(&session).await == SessionStatus::Idle
    })
    .await;
    assert_eq!(commands(session.id.clone()).await, json!([]));

    std::fs::write(&publish, "go").unwrap();
    eventually(
        TIMEOUT,
        "the between-turn list to reach the trajectory",
        || async {
            commands(session.id.clone()).await
                == json!([{"name": "compact", "description": "Compact the conversation.",
                       "hint": "What to keep"}])
        },
    )
    .await;

    let (status, _) = h
        .send(post_console_input(&session.id, "continue normally"))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    eventually(TIMEOUT, "the second command list to arrive", || async {
        stub.calls_of("session/prompt").len() == 2
            && h.session_status(&session).await == SessionStatus::Idle
    })
    .await;
    assert_eq!(
        commands(session.id.clone()).await,
        json!([{"name": "review", "description": "Review the change.", "hint": null}]),
        "every later snapshot carries only the latest list"
    );

    let listed: Vec<serde_json::Value> = h.get(&format!("/v1/events?session={}", session.id)).await;
    assert!(
        listed
            .iter()
            .all(|event| event["kind"] != "available_commands_update"),
        "the commands must not be stored: {listed:?}"
    );
}

/// A listed slash command reaches the agent unchanged, and so does every
/// later prompt: only the first turn of a launch carries the seat brief, on
/// an agent that takes it in a turn (prompts-and-simplified-technical-english).
#[tokio::test]
async fn only_available_slash_commands_skip_the_system_prompt() {
    let agent_dir = tempfile::tempdir().unwrap();
    let mut scripted = script();
    scripted["prompts"] = json!([
        {"updates": [{"sessionUpdate": "available_commands_update", "availableCommands": [
            {"name": "compact", "description": "Compact the conversation."}
        ]}]},
        {"updates": []},
        {"updates": []},
        {"updates": []},
        {"updates": [{"sessionUpdate": "available_commands_update", "availableCommands": []}]},
        {"updates": []},
    ]);
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness().home(registry_home(&stub)).await;
    let cast = acp_cast(&h).await;
    let session = spawned_idle(&h, &cast).await;

    let texts = [
        "/compact",
        "/compact now",
        "/foo",
        "/Users/x/notes.md has an error",
        "/compact",
    ];
    for (index, text) in texts.into_iter().enumerate() {
        let (status, _) = h.send(post_console_input(&session.id, text)).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        eventually(TIMEOUT, "the posted prompt to finish", || async {
            stub.calls_of("session/prompt").len() == index + 2
                && h.session_status(&session).await == SessionStatus::Idle
        })
        .await;
    }

    let prompts = stub.calls_of("session/prompt");
    for (request, text) in prompts.iter().skip(1).zip(texts) {
        assert_eq!(
            request,
            &json!({"sessionId": "stub-session", "prompt": [{"type": "text", "text": text}]}),
        );
    }
}

/// Ask mode emits the request to the console, raises attention, leaves the
/// turn blocked, and uses posted console text as the selected option id.
#[tokio::test]
async fn ask_raises_attention_and_a_console_answer_unblocks_the_turn() {
    let root = tempfile::tempdir().unwrap();
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(agent_dir.path(), permission_script());
    let h = harness().home(home_with_stub(&root, &stub)).await;
    let cast = acp_cast(&h).await;
    h.set_permission_mode(&cast.repo, PermissionMode::Ask).await;
    let task = h
        .store
        .create_subtask(NewSubtask {
            parent_id: cast.parent.id.clone(),
            parent_step: None,
            unplaced: false,
            title: "Ask before writing".into(),
            description: "do things".into(),
            agents: vec![
                NewTaskAgent::new("develop", ["coding"], common::test_pin()),
                NewTaskAgent::new("review", ["code-review"], common::test_pin()),
            ],
            depends_on: vec![],
        })
        .await
        .unwrap();
    ready(&h, &task.id).await;
    let session = h.start_agent(&task, "develop").await;

    eventually(TIMEOUT, "the permission attention to rise", || async {
        h.attention(&session).await == Some(AttentionReason::WaitingPermission)
    })
    .await;
    assert!(
        stub.messages()
            .iter()
            .all(|message| message.get("method").is_some()),
        "the agent must still be waiting for an answer"
    );

    let (status, _) = h.send(post_console_input(&session.id, "yes")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    eventually(TIMEOUT, "the answered turn to finish", || async {
        h.session_status(&session).await == SessionStatus::Idle
    })
    .await;
    assert_eq!(h.attention(&session).await, None);
    let reply = stub
        .messages()
        .into_iter()
        .find(|message| {
            message.get("id").and_then(serde_json::Value::as_str) == Some("permission-1")
        })
        .expect("the console answer reached the agent");
    assert_eq!(reply["result"]["outcome"]["optionId"], "yes");
    assert_eq!(permission_decider(&h, &session.id).await, "console");
}

/// A post to an agent that waits for a permission answers nothing: the
/// request stays pending with its attention, the post waits behind the turn,
/// and the console answer is the only one the agent gets (posts-to-a-session,
/// "Post and a pending permission or question").
#[tokio::test]
async fn a_post_leaves_a_pending_permission_and_its_attention_alone() {
    let root = tempfile::tempdir().unwrap();
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(agent_dir.path(), permission_script());
    let h = harness().home(home_with_stub(&root, &stub)).await;
    let cast = acp_cast(&h).await;
    h.set_permission_mode(&cast.repo, PermissionMode::Ask).await;
    let session = h.start_agent(&cast.task, "develop").await;
    eventually(TIMEOUT, "the permission attention to rise", || async {
        h.attention(&session).await == Some(AttentionReason::WaitingPermission)
    })
    .await;
    let sender = h.agent_session(&cast, "review").await;

    let (status, receipt) = h
        .send(common::as_session(
            &format!("/v1/tasks/{}/posts", cast.task.id),
            &sender.id,
            json!({"to": "develop", "body": "POSTED: yes"}),
        ))
        .await;
    assert_eq!(status, StatusCode::OK);
    let receipt: serde_json::Value = serde_json::from_slice(&receipt).unwrap();
    assert_eq!(
        (&receipt["arrives"], &receipt["waits_on"]),
        (&json!("after_turn"), &json!("permission")),
        "{receipt}"
    );
    assert_eq!(
        h.attention(&session).await,
        Some(AttentionReason::WaitingPermission),
        "the post cleared the attention"
    );
    let texts = || {
        stub.messages()
            .iter()
            .map(|message| message.to_string())
            .collect::<Vec<_>>()
    };
    assert!(
        texts().iter().all(|text| !text.contains("POSTED:")),
        "the post must wait behind the blocked turn: {:?}",
        texts()
    );
    assert!(
        stub.messages()
            .iter()
            .all(|message| message["id"] != "permission-1"),
        "the post answered the permission"
    );

    let (status, _) = h.send(post_console_input(&session.id, "yes")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    eventually(TIMEOUT, "the post to arrive as the next turn", || async {
        texts().iter().any(|text| text.contains("POSTED: yes"))
    })
    .await;
    assert_eq!(permission_decider(&h, &session.id).await, "console");
    let reply = stub
        .messages()
        .into_iter()
        .find(|message| message["id"] == "permission-1")
        .expect("the console answer reached the agent");
    assert_eq!(reply["result"]["outcome"]["optionId"], "yes");
}

/// Learn mode records a denial and asks again after it, replaces the row with
/// the approval that follows, and a fresh store opened over the database
/// finds that row.
#[tokio::test]
async fn learn_remembers_an_approval_per_repository_across_a_daemon_restart() {
    let root = tempfile::tempdir().unwrap();
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(agent_dir.path(), permission_script());
    let h = harness().home(home_with_stub(&root, &stub)).await;
    let cast = acp_cast(&h).await;
    h.set_permission_mode(&cast.repo, PermissionMode::Learn)
        .await;
    ready(&h, &cast.task.id).await;

    let denied = h.start_agent(&cast.task, "develop").await;
    eventually(TIMEOUT, "the first permission attention", || async {
        h.attention(&denied).await == Some(AttentionReason::WaitingPermission)
    })
    .await;
    let (status, _) = h.send(post_console_input(&denied.id, "reject")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    eventually(TIMEOUT, "the denied turn to finish", || async {
        h.session_status(&denied).await == SessionStatus::Idle
    })
    .await;
    let denial = h
        .store
        .list_learned_permissions(Some(&cast.repo.id))
        .await
        .unwrap();
    assert_eq!(denial.len(), 1, "a console denial is recorded");
    let denial = denial[0].clone();
    assert_eq!(denial.selected_option, "no");
    assert_eq!(denial.target, "learn");
    assert_eq!(denial.output, None, "no model was called");

    let asked_again = h
        .task_on(&cast.parent, &cast.repo, "Ask again", common::test_pin())
        .await;
    ready(&h, &asked_again.id).await;
    let allowed = h.start_agent(&asked_again, "develop").await;
    eventually(
        TIMEOUT,
        "the second permission attention: a denial never auto-allows",
        || async { h.attention(&allowed).await == Some(AttentionReason::WaitingPermission) },
    )
    .await;
    let (status, _) = h.send(post_console_input(&allowed.id, "command")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    eventually(TIMEOUT, "the allowed turn to finish", || async {
        h.session_status(&allowed).await == SessionStatus::Idle
    })
    .await;

    let restarted = Store::open(h.dir.path().join("test.db")).await.unwrap();
    let learned = restarted
        .list_learned_permissions(Some(&cast.repo.id))
        .await
        .unwrap();
    assert_eq!(
        learned.len(),
        2,
        "the one-time denial and command approval remain separate"
    );
    assert!(
        learned
            .iter()
            .any(|row| row.id == denial.id && row.level == "once")
    );
    let learned = learned.iter().find(|row| row.level == "command").unwrap();
    assert_ne!(learned.id, denial.id);
    assert_eq!(learned.tool_name, "Write");
    assert_eq!(learned.key, r#"{"file_path":"src/main.rs"}"#);
    assert_eq!(learned.level, "command");
    assert_eq!(learned.family, "Write");
    assert_eq!(learned.risk_tags, "[]");
    assert_eq!(learned.scope, "repository");
    assert_eq!(learned.selected_option, "yes");
    let tool_call: serde_json::Value = serde_json::from_str(&learned.tool_call).unwrap();
    assert_eq!(tool_call["rawInput"]["file_path"], "src/main.rs");
    let options: serde_json::Value = serde_json::from_str(&learned.options).unwrap();
    assert_eq!(options.as_array().unwrap().len(), 2);

    let remembered = h
        .task_on(&cast.parent, &cast.repo, "Use approval", common::test_pin())
        .await;
    ready(&h, &remembered.id).await;
    let session = h.start_agent(&remembered, "develop").await;
    eventually(
        TIMEOUT,
        "the remembered permission turn to finish",
        || async { h.session_status(&session).await == SessionStatus::Idle },
    )
    .await;
    assert_eq!(h.attention(&session).await, None);
    let replies: Vec<_> = stub
        .messages()
        .into_iter()
        .filter(|message| {
            message.get("id").and_then(serde_json::Value::as_str) == Some("permission-1")
        })
        .collect();
    assert_eq!(replies.len(), 3, "each stub process got one reply");
    assert_eq!(replies[2]["result"]["outcome"]["optionId"], "yes");
    assert_eq!(permission_decider(&h, &session.id).await, "learned");
}

/// A row a console choice writes is its own repository's: a matching request
/// in a second repository is still asked. Widening that row to `all` with
/// `PUT` then answers the second repository's matching request too, decided
/// by the learned row rather than the console.
#[tokio::test]
async fn widening_a_row_to_all_answers_a_second_repository() {
    let root = tempfile::tempdir().unwrap();
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(
        agent_dir.path(),
        permission_script_for(bash_call("cargo test")),
    );
    let h = harness().home(home_with_stub(&root, &stub)).await;
    let cast_a = acp_cast(&h).await;
    h.set_permission_mode(&cast_a.repo, PermissionMode::Learn)
        .await;

    h.git_repo("repo-b");
    let repo_b = h.repository(&h.at("repo-b")).await;
    h.set_permission_mode(&repo_b, PermissionMode::Learn).await;
    let pin = AgentPin {
        model: "stub:test-model".into(),
        effort: None,
    };
    let parent_b = h.parent_on(&repo_b, pin.clone()).await;
    let task_b = h.task_on(&parent_b, &repo_b, "task-b", pin.clone()).await;

    let session_a = asked(&h, &cast_a.task.id).await;
    let (status, _) = h.send(post_console_input(&session_a.id, "command")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    eventually(TIMEOUT, "repository A's turn to finish", || async {
        h.session_status(&session_a).await == SessionStatus::Idle
    })
    .await;
    let row = h
        .store
        .list_learned_permissions(Some(&cast_a.repo.id))
        .await
        .unwrap()
        .remove(0);
    assert_eq!(row.scope, "repository");

    // Repository B is asked too: A's row answers nothing outside A. Left
    // waiting rather than answered, so it writes no row of B's own — the
    // widened row below is what the final request must prove, not this one.
    asked(&h, &task_b.id).await;

    let mut rx = h.bus.subscribe();
    let widened: LearnedPermissionDto = h
        .json(
            put_json(
                &format!("/v1/permissions/learned/{}", row.id),
                json!({"scope": "all"}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(widened.id, row.id);
    assert_eq!(widened.scope, LearnedPermissionScope::All);
    let event = next_event(&mut rx, |event| {
        event.event.kind() == "learned_permission_updated"
    })
    .await;
    let DomainEvent::LearnedPermissionUpdated(published) = event.event else {
        unreachable!()
    };
    assert_eq!(published.scope, LearnedPermissionScope::All);

    let again_b = h.task_on(&parent_b, &repo_b, "task-b-again", pin).await;
    ready(&h, &again_b.id).await;
    let session_again = h.start_agent(&again_b, "develop").await;
    eventually(
        TIMEOUT,
        "the widened permission's turn to finish",
        || async { h.session_status(&session_again).await == SessionStatus::Idle },
    )
    .await;
    assert_eq!(
        h.attention(&session_again).await,
        None,
        "the all-scoped row answers the second repository without asking"
    );
    assert_eq!(permission_decider(&h, &session_again.id).await, "learned");
}

/// `ai` answers each request through the model (the-ai-permission-mode). Until
/// it does, it is `learn`: it asks the first time and remembers an allowing
/// answer under the repository, so a matching request afterwards interrupts
/// nobody.
#[tokio::test]
async fn ai_asks_once_and_remembers_the_approval_as_learn_does() {
    let root = tempfile::tempdir().unwrap();
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(agent_dir.path(), permission_script());
    let h = harness().home(home_with_stub(&root, &stub)).await;
    let cast = acp_cast(&h).await;
    h.set_permission_mode(&cast.repo, PermissionMode::Ai).await;
    ready(&h, &cast.task.id).await;

    let asked = h.start_agent(&cast.task, "develop").await;
    eventually(TIMEOUT, "the first permission attention", || async {
        h.attention(&asked).await == Some(AttentionReason::WaitingPermission)
    })
    .await;
    let (status, _) = h.send(post_console_input(&asked.id, "command")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    eventually(TIMEOUT, "the allowed turn to finish", || async {
        h.session_status(&asked).await == SessionStatus::Idle
    })
    .await;
    let learned = h
        .store
        .list_learned_permissions(Some(&cast.repo.id))
        .await
        .unwrap();
    assert_eq!(learned.len(), 1);
    assert_eq!(learned[0].selected_option, "yes");
    assert_eq!(learned[0].target, "ai");

    let again = h
        .task_on(&cast.parent, &cast.repo, "Ask again", common::test_pin())
        .await;
    ready(&h, &again.id).await;
    let remembered = h.start_agent(&again, "develop").await;
    eventually(TIMEOUT, "the remembered permission turn", || async {
        h.session_status(&remembered).await == SessionStatus::Idle
    })
    .await;
    assert_eq!(
        h.attention(&remembered).await,
        None,
        "the matching request was answered without asking again"
    );
    let replies: Vec<_> = stub
        .messages()
        .into_iter()
        .filter(|message| {
            message.get("id").and_then(serde_json::Value::as_str) == Some("permission-1")
        })
        .collect();
    assert_eq!(replies.len(), 2, "each stub process got one reply");
    assert_eq!(replies[1]["result"]["outcome"]["optionId"], "yes");
}

/// A `Bash` request as Claude sends it: the tool name in `name`, the
/// command in the title and in `rawInput`.
fn bash_call(command: &str) -> serde_json::Value {
    json!({"toolCallId": "call-1", "name": "Bash", "title": command, "kind": "execute",
           "rawInput": {"command": command}})
}

/// A `command` row for a `Bash` `command` of `family` with no risk tags,
/// whose selected option is `yes`.
fn bash_row(
    cast: &Cast,
    command: &str,
    family: &str,
    options: serde_json::Value,
) -> ariadne_store::NewLearnedPermission {
    ariadne_store::NewLearnedPermission {
        repository_id: cast.repo.id.clone(),
        tool_name: "Bash".into(),
        key: json!({"command": command}).to_string(),
        level: "command".into(),
        family: family.into(),
        risk_tags: vec![],
        scope: "repository".into(),
        tool_call: bash_call(command),
        options,
        selected_option: "yes".into(),
        target: "learn".into(),
        output: None,
    }
}

/// Record an allowing console choice for `command` under the repository.
async fn allowed_row(h: &Harness, cast: &Cast, command: &str, family: &str) {
    h.store
        .record_learned_permission(bash_row(
            cast,
            command,
            family,
            json!([
                {"optionId": "no", "name": "Reject", "kind": "reject_once"},
                {"optionId": "yes", "name": "Allow", "kind": "allow_once"},
            ]),
        ))
        .await
        .unwrap();
}

/// Spawn the task's author and wait until it asks the console.
async fn asked(h: &Harness, task_id: &str) -> ariadne_store::AgentSession {
    ready(h, task_id).await;
    let task = h.store.get_task(task_id).await.unwrap();
    let session = h.start_agent(&task, "develop").await;
    eventually(TIMEOUT, "the permission attention", || async {
        h.attention(&session).await == Some(AttentionReason::WaitingPermission)
    })
    .await;
    session
}

async fn permission_event(h: &Harness, session_id: &str, kind: &str) -> serde_json::Value {
    let events = h
        .store
        .list_events(EventFilter {
            session_id: Some(session_id.to_string()),
            ..Default::default()
        })
        .await
        .unwrap();
    let event = events.into_iter().find(|event| event.kind == kind).unwrap();
    serde_json::from_str(&event.payload).unwrap()
}

#[tokio::test]
async fn family_choice_answers_later_rebase_calls_but_not_other_families() {
    let root = tempfile::tempdir().unwrap();
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(
        agent_dir.path(),
        permission_script_for(bash_call("git rebase main 2>&1")),
    );
    let h = harness().home(home_with_stub(&root, &stub)).await;
    let cast = acp_cast(&h).await;
    h.set_permission_mode(&cast.repo, PermissionMode::Learn)
        .await;

    let first = asked(&h, &cast.task.id).await;
    let request = permission_event(&h, &first.id, "permission_request").await;
    assert_eq!(
        request["options"],
        json!([
            {"optionId":"once","name":"Allow once","kind":"allow_once"},
            {"optionId":"command","name":"Allow this command","kind":"allow_always"},
            {"optionId":"family","name":"Allow every git rebase call","kind":"allow_always"},
            {"optionId":"reject","name":"Reject","kind":"reject_once"}
        ])
    );
    assert_eq!(
        request["agent_options"],
        json!([
            {"optionId":"no","name":"Reject","kind":"reject_once"},
            {"optionId":"yes","name":"Allow","kind":"allow_once"}
        ])
    );
    assert_eq!(request["learned_id"], serde_json::Value::Null);
    h.send(post_console_input(&first.id, "family")).await;
    eventually(TIMEOUT, "the family answer", || async {
        h.session_status(&first).await == SessionStatus::Idle
    })
    .await;
    assert_eq!(
        stub.messages()
            .iter()
            .find(|message| message["id"] == "permission-1")
            .unwrap()["result"]["outcome"]["optionId"],
        "yes"
    );
    let rows = h
        .store
        .list_learned_permissions(Some(&cast.repo.id))
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (&rows[0].level, &rows[0].key),
        (&"family".to_string(), &"git rebase".to_string())
    );

    stub.reprogram(permission_script_for(bash_call(
        "git rebase --autostash main | tail -5",
    )));
    let second_task = h
        .task_on(
            &cast.parent,
            &cast.repo,
            "Second rebase",
            common::test_pin(),
        )
        .await;
    ready(&h, &second_task.id).await;
    let second = h.start_agent(&second_task, "develop").await;
    eventually(TIMEOUT, "the learned answer", || async {
        h.session_status(&second).await == SessionStatus::Idle
    })
    .await;
    assert_eq!(h.attention(&second).await, None);
    let reply = permission_event(&h, &second.id, "permission.replied").await;
    assert_eq!(reply["decided_by"], "learned");
    assert_eq!(reply["learned_id"], rows[0].id);
    assert_eq!(reply["learned_level"], "family");
    assert_eq!(reply["learned_key"], "git rebase");
    let request = permission_event(&h, &second.id, "permission_request").await;
    assert_eq!(request["learned_level"], "family");

    stub.reprogram(permission_script_for(bash_call("cargo nextest run")));
    let third_task = h
        .task_on(&cast.parent, &cast.repo, "Other family", common::test_pin())
        .await;
    asked(&h, &third_task.id).await;
}

#[tokio::test]
async fn a_family_row_keeps_the_force_tag_guard() {
    let root = tempfile::tempdir().unwrap();
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(
        agent_dir.path(),
        permission_script_for(bash_call("git push origin main")),
    );
    let h = harness().home(home_with_stub(&root, &stub)).await;
    let cast = acp_cast(&h).await;
    h.set_permission_mode(&cast.repo, PermissionMode::Learn)
        .await;
    let first = asked(&h, &cast.task.id).await;
    h.send(post_console_input(&first.id, "family")).await;
    eventually(TIMEOUT, "the family answer", || async {
        h.session_status(&first).await == SessionStatus::Idle
    })
    .await;
    let rows = h
        .store
        .list_learned_permissions(Some(&cast.repo.id))
        .await
        .unwrap();
    assert_eq!(rows[0].level, "family");
    assert_eq!(rows[0].key, "git push");
    let tags: Vec<String> = serde_json::from_str(&rows[0].risk_tags).unwrap();
    assert!(tags.contains(&"remote".to_string()));

    stub.reprogram(permission_script_for(bash_call(
        "git push --force origin main",
    )));
    let second_task = h
        .task_on(&cast.parent, &cast.repo, "Force push", common::test_pin())
        .await;
    let second = asked(&h, &second_task.id).await;
    let request = permission_event(&h, &second.id, "permission_request").await;
    assert_eq!(request["learned_id"], serde_json::Value::Null);
}

/// A family approval cannot cover a chained command, a redirect, unsafe
/// program setup or an unknown program, even without a derived risk tag.
#[tokio::test]
async fn a_family_row_does_not_answer_a_chained_command() {
    let cases = [
        ("Chained command", "git status && ./payload", "git status"),
        ("Semicolon command", "git status; rm payload", "git status"),
        (
            "Git configuration command",
            "git -c core.fsmonitor=./payload status",
            "git status",
        ),
        (
            "Environment assignment",
            "GIT_PAGER=./payload git -p status",
            "git status",
        ),
        ("Redirected output", "git status > src/lib.rs", "git status"),
        (
            "Git program option",
            "git grep -O./payload TODO",
            "git grep",
        ),
        (
            "Cargo program option",
            "cargo build --config build.rustc-wrapper=./payload",
            "cargo build",
        ),
        (
            "Make assignment",
            "make SHELL=./payload build",
            "make build",
        ),
        ("Sort output option", "sort -o src/lib.rs x", "sort"),
        ("Unknown program", "printf safe", "printf"),
    ];
    // One script for every session: each task's title in its briefing
    // picks the command its agent asks to run.
    let mut scripted = permission_script_for(bash_call(cases[0].1));
    scripted["prompts"][0]["permission_by_prompt"] = cases
        .iter()
        .map(|(title, command, _)| {
            json!([
                title,
                scripted["prompts"][0]["permission"]
                    .clone()
                    .as_object()
                    .map(|permission| {
                        let mut permission = permission.clone();
                        permission.insert("toolCall".into(), bash_call(command));
                        permission
                    })
            ])
        })
        .collect();
    let root = tempfile::tempdir().unwrap();
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness().home(home_with_stub(&root, &stub)).await;
    let cast = acp_cast(&h).await;
    h.set_permission_mode(&cast.repo, PermissionMode::Learn)
        .await;
    let mut families: Vec<&str> = cases.iter().map(|(_, _, family)| *family).collect();
    families.dedup();
    for family in families {
        let mut row = bash_row(
            &cast,
            family,
            family,
            json!([{"optionId": "yes", "name": "Allow", "kind": "allow_once"}]),
        );
        row.key = family.into();
        row.level = "family".into();
        h.store.record_learned_permission(row).await.unwrap();
    }

    // Started all at once: a family row that answered one of them would
    // answer it whatever the other sessions do.
    futures_util::future::join_all(cases.iter().map(|(title, command, _)| {
        let h = &h;
        let cast = &cast;
        async move {
            let task = h
                .task_on(&cast.parent, &cast.repo, title, common::test_pin())
                .await;
            let session = asked(h, &task.id).await;
            let request = permission_event(h, &session.id, "permission_request").await;
            assert_eq!(request["tool_input"]["command"], *command);
            assert_eq!(request["learned_id"], serde_json::Value::Null, "{command}");
        }
    }))
    .await;
}

#[tokio::test]
async fn once_and_reject_choices_record_once_and_ask_again() {
    let root = tempfile::tempdir().unwrap();
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(agent_dir.path(), permission_script());
    let h = harness().home(home_with_stub(&root, &stub)).await;
    let cast = acp_cast(&h).await;
    h.set_permission_mode(&cast.repo, PermissionMode::Learn)
        .await;
    let first = asked(&h, &cast.task.id).await;
    h.send(post_console_input(&first.id, "once")).await;
    eventually(TIMEOUT, "the once answer", || async {
        h.session_status(&first).await == SessionStatus::Idle
    })
    .await;
    let rows = h
        .store
        .list_learned_permissions(Some(&cast.repo.id))
        .await
        .unwrap();
    assert_eq!(
        (rows[0].level.as_str(), rows[0].selected_option.as_str()),
        ("once", "yes")
    );

    let second_task = h
        .task_on(&cast.parent, &cast.repo, "Ask twice", common::test_pin())
        .await;
    let second = asked(&h, &second_task.id).await;
    h.send(post_console_input(&second.id, "reject")).await;
    eventually(TIMEOUT, "the reject answer", || async {
        h.session_status(&second).await == SessionStatus::Idle
    })
    .await;
    let rows = h
        .store
        .list_learned_permissions(Some(&cast.repo.id))
        .await
        .unwrap();
    assert_eq!(
        (rows[0].level.as_str(), rows[0].selected_option.as_str()),
        ("once", "no")
    );
    let replies: Vec<_> = stub
        .messages()
        .into_iter()
        .filter(|message| message["id"] == "permission-1")
        .collect();
    assert_eq!(replies[1]["result"]["outcome"]["optionId"], "no");

    let third_task = h
        .task_on(
            &cast.parent,
            &cast.repo,
            "Ask third time",
            common::test_pin(),
        )
        .await;
    asked(&h, &third_task.id).await;
}

/// `ask` records the console choice under the tool's own name, and never
/// auto-allows from a row: the same request asks again.
#[tokio::test]
async fn ask_records_the_console_choice_and_never_auto_allows() {
    let root = tempfile::tempdir().unwrap();
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(
        agent_dir.path(),
        permission_script_for(bash_call("cargo test")),
    );
    let h = harness().home(home_with_stub(&root, &stub)).await;
    let cast = acp_cast(&h).await;
    h.set_permission_mode(&cast.repo, PermissionMode::Ask).await;

    let session = asked(&h, &cast.task.id).await;
    let request = permission_event(&h, &session.id, "permission_request").await;
    assert_eq!(
        request["options"],
        json!([
            {"optionId": "no", "name": "Reject", "kind": "reject_once"},
            {"optionId": "yes", "name": "Allow", "kind": "allow_once"}
        ])
    );
    assert!(request.get("agent_options").is_none());
    let (status, _) = h.send(post_console_input(&session.id, "yes")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    eventually(TIMEOUT, "the answered turn to finish", || async {
        h.session_status(&session).await == SessionStatus::Idle
    })
    .await;
    let learned = h
        .store
        .list_learned_permissions(Some(&cast.repo.id))
        .await
        .unwrap();
    assert_eq!(learned.len(), 1);
    assert_eq!(learned[0].tool_name, "Bash");
    assert_eq!(learned[0].target, "ask");
    assert_eq!(learned[0].level, "once");
    assert_eq!(learned[0].selected_option, "yes");
    assert_eq!(learned[0].output, None);

    let again = h
        .task_on(&cast.parent, &cast.repo, "Ask again", common::test_pin())
        .await;
    asked(&h, &again.id).await;
}

/// A `Bash` row keys on its command: an allowed `cargo build` does not
/// auto-allow `cargo test`.
#[tokio::test]
async fn an_allowed_row_does_not_allow_another_command_of_the_same_tool() {
    let root = tempfile::tempdir().unwrap();
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(
        agent_dir.path(),
        permission_script_for(bash_call("cargo test")),
    );
    let h = harness().home(home_with_stub(&root, &stub)).await;
    let cast = acp_cast(&h).await;
    h.set_permission_mode(&cast.repo, PermissionMode::Learn)
        .await;
    allowed_row(&h, &cast, "cargo build", "cargo build").await;

    asked(&h, &cast.task.id).await;
}

/// Only `allow_once` and `allow_always` are allowing kinds: a stored option
/// whose kind merely starts with `allow` never auto-allows.
#[tokio::test]
async fn a_row_with_an_unknown_allow_kind_never_auto_allows() {
    let root = tempfile::tempdir().unwrap();
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(
        agent_dir.path(),
        permission_script_for(bash_call("cargo test")),
    );
    let h = harness().home(home_with_stub(&root, &stub)).await;
    let cast = acp_cast(&h).await;
    h.set_permission_mode(&cast.repo, PermissionMode::Learn)
        .await;
    h.store
        .record_learned_permission(bash_row(
            &cast,
            "cargo test",
            "cargo test",
            json!([{"optionId": "yes", "name": "Allow", "kind": "allow_invalid"}]),
        ))
        .await
        .unwrap();

    asked(&h, &cast.task.id).await;
}

/// `learn` answers a request that differs from an allowed one only by a
/// commit, a `description` and an output filter: both share one key.
#[tokio::test]
async fn learn_answers_a_request_that_differs_only_by_one_time_values() {
    let request = |raw_input: serde_json::Value| {
        json!({
            "permission": {
                "toolCall": {"toolCallId": "call-1", "name": "Bash", "title": "git show",
                             "kind": "execute", "rawInput": raw_input},
                "options": [
                    {"optionId": "no", "name": "Reject", "kind": "reject_once"},
                    {"optionId": "yes", "name": "Allow", "kind": "allow_once"},
                ],
            },
            "updates": [],
            "stop_reason": "end_turn",
        })
    };
    let mut scripted = script();
    scripted["prompts"] = json!([
        request(
            json!({"command": "git show --stat 94f07c0b878adfa965c6b6438dad1dedb4578e9f",
                       "description": "Show the merge"})
        ),
        request(
            json!({"command": "git show --stat ff3c04a5 2>&1 | tail -60",
                       "description": "Show what the docs commit changed"})
        ),
    ]);
    let root = tempfile::tempdir().unwrap();
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness().home(home_with_stub(&root, &stub)).await;
    let cast = acp_cast(&h).await;
    h.set_permission_mode(&cast.repo, PermissionMode::Learn)
        .await;

    let session = asked(&h, &cast.task.id).await;
    let (status, _) = h.send(post_console_input(&session.id, "command")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    eventually(TIMEOUT, "the allowed turn to finish", || async {
        h.session_status(&session).await == SessionStatus::Idle
    })
    .await;
    let (status, _) = h.send(post_console_input(&session.id, "go on")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    eventually(TIMEOUT, "the second request to be answered", || async {
        stub.messages().iter().any(|message| {
            message.get("id").and_then(serde_json::Value::as_str) == Some("permission-2")
        }) && h.session_status(&session).await == SessionStatus::Idle
    })
    .await;

    assert_eq!(h.attention(&session).await, None);
    let deciders: Vec<String> = h
        .store
        .list_events(EventFilter {
            session_id: Some(session.id.clone()),
            ..Default::default()
        })
        .await
        .unwrap()
        .into_iter()
        .filter(|event| event.kind == "permission.replied")
        .map(|event| serde_json::from_str::<serde_json::Value>(&event.payload).unwrap())
        .map(|payload| payload["decided_by"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(deciders, ["console", "learned"]);
    let learned = h
        .store
        .list_learned_permissions(Some(&cast.repo.id))
        .await
        .unwrap();
    assert_eq!(learned.len(), 1, "a learned answer records nothing");
    assert_eq!(learned[0].key, r#"{"command":"git show --stat <HASH>"}"#);
    assert_eq!(learned[0].family, "git show");
}

/// A command approval carries over to an inert output filter, but a filter
/// that can write a file or run a program asks again.
#[tokio::test]
async fn a_command_row_answers_only_safe_output_filters() {
    let root = tempfile::tempdir().unwrap();
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(
        agent_dir.path(),
        permission_script_for(bash_call("git status | tail -40")),
    );
    let h = harness().home(home_with_stub(&root, &stub)).await;
    let cast = acp_cast(&h).await;
    h.set_permission_mode(&cast.repo, PermissionMode::Learn)
        .await;
    allowed_row(&h, &cast, "git status", "git status").await;

    for (title, command) in [
        ("Tail output", "git status | tail -40"),
        ("Head output", "git status 2>&1 | head -n 20"),
    ] {
        stub.reprogram(permission_script_for(bash_call(command)));
        let task = h
            .task_on(&cast.parent, &cast.repo, title, common::test_pin())
            .await;
        ready(&h, &task.id).await;
        let session = h.start_agent(&task, "develop").await;
        eventually(TIMEOUT, "the learned answer", || async {
            h.session_status(&session).await == SessionStatus::Idle
        })
        .await;
        assert_eq!(
            permission_event(&h, &session.id, "permission.replied").await["decided_by"],
            "learned",
            "{command}"
        );
    }

    for (title, command) in [
        ("Output option", "git status | sort -o status.txt"),
        (
            "Program option",
            "git status | sort -S1 --compress-program=payload",
        ),
    ] {
        stub.reprogram(permission_script_for(bash_call(command)));
        let task = h
            .task_on(&cast.parent, &cast.repo, title, common::test_pin())
            .await;
        let session = asked(&h, &task.id).await;
        assert_eq!(
            permission_event(&h, &session.id, "permission_request").await["learned_id"],
            serde_json::Value::Null,
            "{command}"
        );
    }
}

/// A row answers only a request whose risk tags it holds all of: a row with
/// no tags does not answer `rm -rf build`, whose key it shares, and the
/// console answer then takes the request's tags into that same row.
#[tokio::test]
async fn a_row_without_the_requests_risk_tags_does_not_answer_it() {
    let root = tempfile::tempdir().unwrap();
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(
        agent_dir.path(),
        permission_script_for(bash_call("rm -rf build")),
    );
    let h = harness().home(home_with_stub(&root, &stub)).await;
    let cast = acp_cast(&h).await;
    h.set_permission_mode(&cast.repo, PermissionMode::Learn)
        .await;
    allowed_row(&h, &cast, "rm -rf build", "rm").await;

    let session = asked(&h, &cast.task.id).await;
    let (status, _) = h.send(post_console_input(&session.id, "command")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    eventually(TIMEOUT, "the allowed turn to finish", || async {
        h.session_status(&session).await == SessionStatus::Idle
    })
    .await;
    let learned = h
        .store
        .list_learned_permissions(Some(&cast.repo.id))
        .await
        .unwrap();
    assert_eq!(learned.len(), 1, "the request has the row's key");
    let tags: Vec<String> = serde_json::from_str(&learned[0].risk_tags).unwrap();
    assert!(tags.contains(&"recursive".to_string()), "{tags:?}");
}

/// A request with no `rawInput` gets a row, but even an allowing row never
/// auto-allows it.
#[tokio::test]
async fn a_request_without_raw_input_never_auto_allows() {
    let root = tempfile::tempdir().unwrap();
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(
        agent_dir.path(),
        permission_script_for(json!({"toolCallId": "call-1", "name": "Bash",
                                     "title": "Bash", "kind": "execute"})),
    );
    let h = harness().home(home_with_stub(&root, &stub)).await;
    let cast = acp_cast(&h).await;
    h.set_permission_mode(&cast.repo, PermissionMode::Learn)
        .await;

    let session = asked(&h, &cast.task.id).await;
    let (status, _) = h.send(post_console_input(&session.id, "command")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    eventually(TIMEOUT, "the allowed turn to finish", || async {
        h.session_status(&session).await == SessionStatus::Idle
    })
    .await;
    let learned = h
        .store
        .list_learned_permissions(Some(&cast.repo.id))
        .await
        .unwrap();
    assert_eq!(learned.len(), 1);
    assert_eq!(learned[0].selected_option, "yes");

    let again = h
        .task_on(&cast.parent, &cast.repo, "Ask again", common::test_pin())
        .await;
    asked(&h, &again.id).await;
}

/// A permission request, and the daemon's reply to it, are recorded events
/// of the session — the same events `acp_runtime.rs` proves reach the store.
#[tokio::test]
async fn a_permission_request_and_its_reply_are_listed_with_the_sessions_events() {
    let mut scripted = script();
    scripted["prompts"] = json!([{
        "permission": {
            "toolCall": {"toolCallId": "call-1", "title": "Write", "kind": "write",
                         "rawInput": {"path": "src/main.rs"}},
            "options": [
                {"optionId": "no", "name": "Reject", "kind": "reject_once"},
                {"optionId": "yes", "name": "Allow", "kind": "allow_once"},
            ],
        },
        "updates": [],
        "stop_reason": "end_turn",
    }]);
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness().home(registry_home(&stub)).await;
    let cast = acp_cast(&h).await;
    let session = spawned_idle(&h, &cast).await;

    let events: Vec<serde_json::Value> = h.get(&format!("/v1/events?session={}", session.id)).await;
    let kinds = kinds(&events);
    for kind in ["permission_request", "permission.replied"] {
        assert!(
            kinds.iter().any(|k| k == kind),
            "{kind} missing from the listing: {kinds:?}"
        );
    }
}

/// A second turn that says everything a turn can: thought chunks, a plan, a
/// message chunk, a tool call with two updates, message chunks — then holds
/// the turn open on `wait_for` until the test lets go or cancels it.
fn streaming_script(wait_for: &std::path::Path) -> serde_json::Value {
    let mut scripted = script();
    let first_turn = scripted["prompts"][0].clone();
    scripted["prompts"] = json!([
        first_turn,
        {
            "updates": [
                {"sessionUpdate": "agent_thought_chunk", "content": {"type": "text", "text": "Think "}},
                {"sessionUpdate": "agent_thought_chunk", "content": {"type": "text", "text": "first."}},
                {"sessionUpdate": "plan", "entries": [
                    {"content": "List the files", "priority": "high", "status": "pending"},
                ]},
                {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "Look."}},
                {"sessionUpdate": "tool_call", "toolCallId": "call-2", "title": "Bash",
                 "kind": "execute", "status": "pending", "rawInput": {"command": "ls"}},
                {"sessionUpdate": "tool_call_update", "toolCallId": "call-2", "status": "in_progress"},
                {"sessionUpdate": "tool_call_update", "toolCallId": "call-2", "status": "completed",
                 "content": [{"type": "content", "content": {"type": "text", "text": "README.md"}},
                             {"type": "diff", "path": "README.md", "patch": {
                                 "format": "git_patch", "text": "@@ -1 +1 @@\n-old\n+new\n"}}],
                 "locations": [{"path": "README.md", "line": 1}],
                 "rawOutput": {"stdout": "README.md\n"}},
                {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "Half "}},
                {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "done."}},
            ],
            "wait_for": wait_for.display().to_string(),
            "stop_reason": "end_turn",
        },
    ]);
    scripted
}

/// The stub, a session idle after its first turn, and the file that lets the
/// streaming turn end.
struct Streaming {
    _agent_dir: tempfile::TempDir,
    stub: StubAcpAgent,
    h: Harness,
    session: ariadne_store::AgentSession,
    wait_for: std::path::PathBuf,
}

impl Streaming {
    async fn start() -> Self {
        let agent_dir = tempfile::tempdir().unwrap();
        let wait_for = agent_dir.path().join("streaming-turn");
        let stub = stub_acp_agent(agent_dir.path(), streaming_script(&wait_for));
        let h = harness().home(registry_home(&stub)).await;
        let cast = acp_cast(&h).await;
        let session = spawned_idle(&h, &cast).await;
        Self {
            _agent_dir: agent_dir,
            stub,
            h,
            session,
            wait_for,
        }
    }

    /// Start the streaming turn from the console and wait until the stub has
    /// sent everything and the daemon has read all of it: the stub's marker
    /// says what it sent, and the last chunk it sent showing in the
    /// trajectory says what the daemon has. The two are independent — a test
    /// that stopped at the marker alone could read a trajectory the daemon
    /// was still catching up to.
    async fn begin_turn(&self) {
        let (status, _) = self
            .h
            .send(post_console_input(&self.session.id, "stream it"))
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let reached = self._agent_dir.path().join("streaming-turn.reached");
        eventually(TIMEOUT, "the streaming turn to be held open", || async {
            reached.exists() && self.newest_text().await == "Half done."
        })
        .await;
    }

    /// Let the held turn end, and wait for the session to go idle on it.
    async fn end_turn(&self) {
        std::fs::write(&self.wait_for, "go").unwrap();
        eventually(TIMEOUT, "the streaming turn to end", || async {
            self.h.session_status(&self.session).await == SessionStatus::Idle
        })
        .await;
    }

    /// The text of the newest message step of the trajectory, which the
    /// daemon reads live while its run is still being written.
    async fn newest_text(&self) -> String {
        let trajectory: serde_json::Value = self
            .h
            .get(&format!("/v1/sessions/{}/trajectory", self.session.id))
            .await;
        trajectory["turns"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|turn| turn["steps"].as_array().into_iter().flatten())
            .rfind(|step| step["type"] == "message")
            .and_then(|step| step["content"][0]["text"].as_str().map(str::to_owned))
            .unwrap_or_default()
    }

    /// The session's recorded events: what the runtime stored, in order.
    async fn snapshot(&self) -> Vec<serde_json::Value> {
        self.h
            .get(&format!("/v1/events?session={}", self.session.id))
            .await
    }
}

fn kinds(events: &[serde_json::Value]) -> Vec<String> {
    events
        .iter()
        .map(|e| e["kind"].as_str().unwrap().to_string())
        .collect()
}

fn text_of<'a>(events: &'a [serde_json::Value], kind: &str) -> Vec<&'a str> {
    events
        .iter()
        .filter(|e| e["kind"] == kind)
        .map(|e| e["payload"]["text"].as_str().unwrap())
        .collect()
}

/// Once the turn is over the snapshot holds each run of text once, whole,
/// where the agent wrote it — before the plan, the call or the `stop` that
/// came after it — and no chunk at all.
#[tokio::test]
async fn the_snapshot_after_a_turn_holds_each_run_of_text_where_it_was_written() {
    let t = Streaming::start().await;
    t.begin_turn().await;
    t.end_turn().await;

    let events = t.snapshot().await;
    let kinds = kinds(&events);
    let prompt = kinds
        .iter()
        .rposition(|k| k == "user_prompt_submit")
        .unwrap();
    assert_eq!(
        kinds[prompt + 1..],
        [
            "agent_thought",
            "plan",
            "agent_message",
            "pre_tool_use",
            "post_tool_use",
            "agent_message",
            "stop"
        ],
        "{kinds:?}"
    );
    assert_eq!(text_of(&events, "agent_thought"), ["Think first."]);
    // The first turn said "done"; the streaming one said two runs.
    assert_eq!(
        text_of(&events, "agent_message"),
        ["done", "Look.", "Half done."]
    );
    assert!(
        !kinds
            .iter()
            .any(|k| k.ends_with("_chunk") || k == "tool_call_update"),
        "nothing live-only is stored: {kinds:?}"
    );
    let stop = events.iter().rfind(|e| e["kind"] == "stop").unwrap();
    assert_eq!(stop["payload"]["stop_reason"], "end_turn");
    assert!(stop["payload"].get("last_assistant_message").is_none());
    assert!(
        kinds.iter().any(|k| k == "plan"),
        "the plan is stored: {kinds:?}"
    );
}

/// The live-only events reach the console alone: neither the events listing
/// nor the domain stream carries a chunk or a tool call's progress.
#[tokio::test]
async fn the_events_listing_and_the_domain_stream_carry_no_chunk() {
    let t = Streaming::start().await;
    let mut domain =
        t.h.stream(get(&format!(
            "/v1/events/stream?task={}",
            t.session.task_id.as_deref().unwrap()
        )))
        .await;
    expect_sse(&mut domain, "heartbeat").await;

    t.begin_turn().await;
    t.end_turn().await;

    let listed: Vec<serde_json::Value> =
        t.h.get(&format!("/v1/events?session={}", t.session.id))
            .await;
    let newest = |kind: &str| {
        let event = listed.iter().rfind(|e| e["kind"] == kind);
        event.expect("the turn stored it")["id"].clone()
    };
    let (prompt, stop) = (newest("user_prompt_submit"), newest("stop"));
    let listed = kinds(&listed);
    assert!(listed.iter().any(|k| k == "agent_message"), "{listed:?}");
    assert!(
        !listed
            .iter()
            .any(|k| k.ends_with("_chunk") || k == "tool_call_update"),
        "{listed:?}"
    );

    // The session reads `idle` once the `stop` of its first turn is stored,
    // and the bus publishes that `stop` a moment later: this stream can open
    // in between and carry it. So the ids say where the streaming turn is.
    let mut streamed = Vec::new();
    let mut turn = None;
    loop {
        let (name, payload) = parse_sse(&common::next_sse_message(&mut domain).await);
        if name != "agent_event" {
            continue;
        }
        if payload["id"] == prompt {
            turn = Some(streamed.len());
        }
        streamed.push(payload["kind"].as_str().unwrap().to_string());
        if payload["id"] == stop {
            break;
        }
    }
    let turn = turn.expect("the stream carries the prompt of the turn");
    assert!(
        streamed[turn..].iter().any(|k| k == "agent_message"),
        "{streamed:?}"
    );
    assert!(
        !streamed
            .iter()
            .any(|k| k.ends_with("_chunk") || k == "tool_call_update"),
        "{streamed:?}"
    );
}

/// A finished call keeps its input as `tool_input` and its raw output beside
/// its content, and the input is not stored twice under `acp`.
#[tokio::test]
async fn post_tool_use_keeps_the_input_and_the_raw_output() {
    let t = Streaming::start().await;
    t.begin_turn().await;
    t.end_turn().await;

    let events = t.snapshot().await;
    let opened = events
        .iter()
        .find(|e| e["kind"] == "pre_tool_use" && e["payload"]["acp"]["toolCallId"] == "call-2")
        .expect("the streaming turn's tool call opened");
    assert_eq!(opened["payload"]["tool_input"], json!({"command": "ls"}));

    let done = events
        .iter()
        .find(|e| e["kind"] == "post_tool_use" && e["payload"]["acp"]["toolCallId"] == "call-2")
        .expect("the streaming turn's tool call ended");
    assert_eq!(done["payload"]["tool_name"], "Bash");
    assert_eq!(done["payload"]["tool_input"], json!({"command": "ls"}));
    let call = &done["payload"]["acp"];
    assert_eq!(call["title"], "Bash");
    assert_eq!(call["kind"], "execute");
    assert_eq!(call["status"], "completed");
    assert!(call.get("rawInput").is_none(), "{call}");
    assert_eq!(call["rawOutput"], json!({"stdout": "README.md\n"}));
    assert_eq!(call["content"][0]["content"]["text"], "README.md");
    assert_eq!(call["content"][1]["type"], "diff");
    assert_eq!(call["locations"][0]["path"], "README.md");
    assert!(call.get("sessionUpdate").is_none(), "{call}");
}

/// Console input is reported as what was typed, and as the console's.
#[tokio::test]
async fn console_input_is_reported_as_its_text_from_the_console() {
    let t = Streaming::start().await;
    t.begin_turn().await;
    t.end_turn().await;

    let events = t.snapshot().await;
    let prompts: Vec<&serde_json::Value> = events
        .iter()
        .filter(|e| e["kind"] == "user_prompt_submit")
        .collect();
    assert_eq!(prompts.len(), 2, "{events:?}");
    assert_eq!(prompts[0]["payload"]["source"], "daemon");
    assert_eq!(prompts[1]["payload"]["text"], "stream it");
    assert_eq!(prompts[1]["payload"]["source"], "console");
    // A later turn carries its own text alone
    // (prompts-and-simplified-technical-english).
    assert_eq!(
        prompts[1]["payload"]["prompt"], "stream it",
        "{}",
        prompts[1]
    );
}

/// Cancelling a running turn sends `session/cancel` to the agent and ends
/// the turn as `cancelled`, the text so far stored.
#[tokio::test]
async fn cancelling_a_running_turn_ends_it_as_cancelled() {
    let t = Streaming::start().await;
    t.begin_turn().await;

    let (status, _) =
        t.h.send(post(&format!(
            "/v1/sessions/{}/console/cancel",
            t.session.id
        )))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    eventually(TIMEOUT, "the cancelled turn to end", || async {
        t.h.session_status(&t.session).await == SessionStatus::Idle
    })
    .await;

    assert_eq!(t.stub.calls_of("session/cancel").len(), 1);
    let events = t.snapshot().await;
    let stop = events.iter().rfind(|e| e["kind"] == "stop").unwrap();
    assert_eq!(stop["payload"]["stop_reason"], "cancelled");
    assert_eq!(
        text_of(&events, "agent_message"),
        ["done", "Look.", "Half done."]
    );
}

/// With no turn running there is nothing to cancel, and the call says so.
#[tokio::test]
async fn cancel_with_no_turn_running_is_refused() {
    let t = Streaming::start().await;

    let error =
        t.h.error(
            post(&format!("/v1/sessions/{}/console/cancel", t.session.id)),
            StatusCode::CONFLICT,
        )
        .await;
    assert_eq!(error.error.code, "conflict");
    assert!(t.stub.calls_of("session/cancel").is_empty());
}

/// The cancel and input endpoints are in the OpenAPI document.
#[tokio::test]
async fn the_cancel_endpoint_is_in_the_openapi_document() {
    let h = harness().await;
    let doc: serde_json::Value = h.get("/api-docs/openapi.json").await;
    assert!(doc["paths"]["/v1/sessions/{id}/console/cancel"]["post"].is_object());
    assert!(doc["paths"]["/v1/sessions/{id}/console/input"]["post"].is_object());
}

/// The event routes of the old console are gone: the OpenAPI document names
/// neither, and a call to either finds no route, for a session that exists.
#[tokio::test]
async fn the_old_console_event_routes_are_gone() {
    let h = harness().await;
    let doc: serde_json::Value = h.get("/api-docs/openapi.json").await;
    let paths = doc["paths"].as_object().unwrap();
    assert!(
        !paths.contains_key("/v1/sessions/{id}/console"),
        "{paths:?}"
    );
    assert!(
        !paths.contains_key("/v1/sessions/{id}/console/stream"),
        "{paths:?}"
    );

    let cast = h.active_cast().await;
    let session = h.agent_session(&cast, "develop").await;
    for route in ["console", "console/stream"] {
        let (status, _) = h
            .send(get(&format!("/v1/sessions/{}/{route}", session.id)))
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{route}");
    }
}

/// The `wait_for_user` request routes are gone: the OpenAPI document names
/// none, and a call to one finds no route. The native question routes stay.
#[tokio::test]
async fn the_agent_request_routes_are_gone() {
    let h = harness().await;
    let doc: serde_json::Value = h.get("/api-docs/openapi.json").await;
    let paths = doc["paths"].as_object().unwrap();
    assert!(
        paths.keys().all(|path| !path.contains("agent-requests")),
        "{:?}",
        paths.keys().collect::<Vec<_>>()
    );
    assert!(paths.contains_key("/v1/sessions/{id}/questions"));
    let session = h.lone_session("no-requests").await;
    let (status, _) = h
        .send(crate::common::as_session(
            &format!("/v1/sessions/{}/agent-requests", session.id),
            &session.id,
            serde_json::json!({"summary": "Pick a base"}),
        ))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// A session whose one turn sends `updates`, then ends normally. Whatever
/// child it announces stays known to the session's agent for as long as the
/// agent process runs, which is what lets the cancel route reach it after
/// the turn that announced it has already ended.
async fn subagent_session(
    updates: Vec<serde_json::Value>,
) -> (
    Harness,
    ariadne_store::AgentSession,
    StubAcpAgent,
    tempfile::TempDir,
) {
    let mut scripted = script();
    scripted["prompts"] = json!([{"updates": updates}]);
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness().home(registry_home(&stub)).await;
    let cast = acp_cast(&h).await;
    let session = spawned_idle(&h, &cast).await;
    (h, session, stub, agent_dir)
}

/// Cancelling an announced, still-running, cancellable subagent sends
/// `session/cancel` with the child's own session id (acp-runtime), and the
/// session's own turn — already ended — is left exactly as it is.
#[tokio::test]
async fn cancelling_an_announced_subagent_sends_session_cancel_with_its_own_id() {
    let (h, session, stub, _agent_dir) = subagent_session(vec![json!({
        "sessionUpdate": "subagent_spawned", "subagentSessionId": "c1",
        "name": "explorer", "task": "Look around", "capabilities": {"cancel": {}},
    })])
    .await;

    let (status, _) = h
        .send(post_json(
            &format!("/v1/sessions/{}/console/cancel", session.id),
            json!({"subagent_id": "c1"}),
        ))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    eventually(TIMEOUT, "the agent to read the cancel", || async {
        !stub.calls_of("session/cancel").is_empty()
    })
    .await;
    assert_eq!(
        stub.calls_of("session/cancel"),
        vec![json!({"sessionId": "c1"})]
    );
    assert_eq!(h.session_status(&session).await, SessionStatus::Idle);
}

/// A `subagent_id` that names no child the agent ever announced is refused,
/// and nothing is sent to the agent.
#[tokio::test]
async fn cancelling_an_unknown_subagent_is_refused() {
    let (h, session, stub, _agent_dir) = subagent_session(vec![json!({
        "sessionUpdate": "subagent_spawned", "subagentSessionId": "c1",
        "name": "explorer", "task": "Look around", "capabilities": {"cancel": {}},
    })])
    .await;

    let error = h
        .error(
            post_json(
                &format!("/v1/sessions/{}/console/cancel", session.id),
                json!({"subagent_id": "no-such-child"}),
            ),
            StatusCode::CONFLICT,
        )
        .await;
    assert_eq!(error.error.code, "conflict");
    assert!(stub.calls_of("session/cancel").is_empty());
}

/// A child whose work already ended cannot be cancelled again.
#[tokio::test]
async fn cancelling_an_ended_subagent_is_refused() {
    let (h, session, stub, _agent_dir) = subagent_session(vec![
        json!({"sessionUpdate": "subagent_spawned", "subagentSessionId": "c1",
               "name": "explorer", "task": "Look around", "capabilities": {"cancel": {}}}),
        json!({"sessionUpdate": "subagent_state_update", "subagentSessionId": "c1",
               "state": "completed"}),
    ])
    .await;

    let error = h
        .error(
            post_json(
                &format!("/v1/sessions/{}/console/cancel", session.id),
                json!({"subagent_id": "c1"}),
            ),
            StatusCode::CONFLICT,
        )
        .await;
    assert_eq!(error.error.code, "conflict");
    assert!(stub.calls_of("session/cancel").is_empty());
}

/// A child whose announcement never advertised `cancel` cannot be
/// cancelled, as codex-acp and claude-agent-acp announce theirs today.
#[tokio::test]
async fn cancelling_a_subagent_that_does_not_advertise_cancel_is_refused() {
    let (h, session, stub, _agent_dir) = subagent_session(vec![json!({
        "sessionUpdate": "subagent_spawned", "subagentSessionId": "c1",
        "name": "explorer", "task": "Look around", "capabilities": {},
    })])
    .await;

    let error = h
        .error(
            post_json(
                &format!("/v1/sessions/{}/console/cancel", session.id),
                json!({"subagent_id": "c1"}),
            ),
            StatusCode::CONFLICT,
        )
        .await;
    assert_eq!(error.error.code, "conflict");
    assert!(stub.calls_of("session/cancel").is_empty());
}

/// A trajectory subscriber whose follow falls behind on the stored events is
/// told to resync, and the connection closes right after — the live half does
/// not keep it open on a trajectory with holes in it.
#[tokio::test]
async fn a_lagged_trajectory_client_gets_a_resync_and_the_stream_ends() {
    let t = Streaming::start().await;
    // A tiny bus, so a handful of unread events overflows this subscriber.
    let bus = EventBus::with_capacity(2);
    let router = http::router(AppState {
        events: bus.clone(),
        ..t.h.state.clone()
    });

    let response = tower::ServiceExt::oneshot(
        router,
        get(&format!("/v1/sessions/{}/trajectory/stream", t.session.id)),
    )
    .await
    .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let mut body = response.into_body();
    expect_sse(&mut body, "snapshot").await;

    // Nothing reads the body yet, so these pile up in the hub's buffer.
    for i in 0..8 {
        bus.publish(BusEvent {
            event: DomainEvent::SkillDeleted(DeletedDto {
                id: format!("skill-{i}"),
            }),
            task_id: None,
            recorded: None,
        });
    }

    let message = next_sse_message(&mut body).await;
    assert!(
        message.contains("event: resync"),
        "a lagged client is told to resync, got: {message:?}"
    );
    sse_is_closed(&mut body).await;
}

/// Wait until the hold says ready. The session reads `idle` from the `stop`
/// of its turn on, and the turn is over only once its usage is written too.
async fn maintenance_ready(h: &Harness) {
    eventually(TIMEOUT, "maintenance to be ready", async || {
        h.get::<serde_json::Value>("/v1/maintenance").await["ready"] == true
    })
    .await;
}

/// Maintenance waits on a turn in flight, whatever the task it works for:
/// the hold is not ready while the agent's turn runs, and is once it ends.
#[tokio::test]
async fn a_turn_in_flight_holds_maintenance_until_it_ends() {
    let agent_dir = tempfile::tempdir().unwrap();
    let release = agent_dir.path().join("release");
    let stub = stub_acp_agent(
        agent_dir.path(),
        held_turn_script(
            &release,
            json!({"inputTokens": 1, "cachedReadTokens": 0, "outputTokens": 1}),
        ),
    );
    let h = harness().home(registry_home(&stub)).await;
    let cast = acp_cast(&h).await;
    let session = spawned_mid_turn(&h, &cast, &release).await;
    // No task holds the drain now: only the turn is left to.
    left_to_its_agent(&h, &cast).await;

    let held: serde_json::Value = h
        .json(
            post_json("/v1/maintenance", json!({"active": true})),
            StatusCode::OK,
        )
        .await;
    assert_eq!(held["ready"], false);

    std::fs::write(&release, "").unwrap();
    eventually(TIMEOUT, "the turn to end", || async {
        h.session_status(&session).await == SessionStatus::Idle
    })
    .await;
    maintenance_ready(&h).await;
}

/// Maintenance waits on a startup prompt the launch took: the row reads
/// `running` while the agent still reopens its conversation, before the
/// prompt goes out, and the hold is ready only once that turn ends.
#[tokio::test]
async fn a_startup_prompt_holds_maintenance_until_its_turn_ends() {
    let agent_dir = tempfile::tempdir().unwrap();
    let mut scripted = script();
    scripted["stored_sessions"] = json!(["stub-session"]);
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness().home(registry_home(&stub)).discover_agents().await;
    discovery_settled(&h, &stub).await;
    let cast = acp_cast(&h).await;
    let session = spawned_idle(&h, &cast).await;
    h.launcher.kill_session(&session.id).await.unwrap();
    // No task holds the drain now: only the prompt is left to.
    left_to_its_agent(&h, &cast).await;

    let held = agent_dir.path().join("load");
    let mut resumed = script();
    resumed["stored_sessions"] = json!(["stub-session"]);
    resumed["load_wait_for"] = json!(held.display().to_string());
    stub.reprogram(resumed);
    h.launcher
        .revive_session(&session.id, Some("carry on"))
        .await
        .unwrap();
    let reached = held.with_extension("reached");
    eventually(TIMEOUT, "the reopen to be held", || async {
        reached.exists()
    })
    .await;
    assert_eq!(h.session_status(&session).await, SessionStatus::Running);

    let status: serde_json::Value = h
        .json(
            post_json("/v1/maintenance", json!({"active": true})),
            StatusCode::OK,
        )
        .await;
    assert_eq!(status["ready"], false);

    std::fs::write(&held, "").unwrap();
    eventually(TIMEOUT, "the startup turn to end", || async {
        stub.prompts_for(&session.id).len() == 2
            && h.session_status(&session).await == SessionStatus::Idle
    })
    .await;
    maintenance_ready(&h).await;
}

#[tokio::test]
async fn login_holds_setup_for_attention_and_retries_after_authentication() {
    check_login("session/new", false).await;
}

#[tokio::test]
async fn terminal_login_retries_the_same_prompt_without_running_a_command() {
    check_login("session/prompt", true).await;
}

async fn check_login(action: &str, terminal: bool) {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("logged-in");
    let mut scripted = script();
    scripted["auth_required_at"] = json!(action);
    scripted["terminal_login_file"] = json!(marker);
    scripted["auth_methods"] = json!([
        {"id":"browser","name":"Browser","description":"Open a browser"},
        {"id":"decline","name":"Decline"},
        {"id":"shell","name":"Shell","_meta":{"terminal-auth":{
            "command":"touch","args":[marker]
        }}},
        {"id":"terminal","name":"Terminal","type":"terminal","args":["--login"],
         "env":{"AUTH_MODE":"interactive"}}
    ]);
    let stub = stub_acp_agent(dir.path(), scripted);
    let h = harness()
        .home(home_with_stub(&dir, &stub))
        .discover_agents()
        .await;
    discovery_settled(&h, &stub).await;
    let cast = acp_cast(&h).await;
    ready(&h, &cast.task.id).await;
    let session = h.start_agent(&cast.task, "develop").await;
    let trajectory = format!("/v1/sessions/{}/trajectory", session.id);
    let login = format!("/v1/sessions/{}/console/login", session.id);
    let post_login = |method| post_json(&login, json!({"method_id": method}));

    eventually(TIMEOUT, "login state and attention", || async {
        let snapshot: serde_json::Value = h.get(&trajectory).await;
        snapshot["session"]["login"].is_object()
            && snapshot["session"]["attention_reason"].is_string()
    })
    .await;
    let snapshot: serde_json::Value = h.get(&trajectory).await;
    let methods = &snapshot["session"]["login"]["methods"];
    assert_eq!(
        methods[0],
        json!({
            "id":"browser","name":"Browser","description":"Open a browser",
            "kind":"agent","command":null
        })
    );
    assert_eq!(methods[2]["kind"], "terminal");
    assert_eq!(
        methods[2]["command"],
        format!("'touch' '{}'", marker.display())
    );
    assert_eq!(
        methods[3],
        json!({
            "id":"terminal","name":"Terminal","description":null,"kind":"terminal",
            "command":format!("env -- 'AUTH_MODE=interactive' '{}' '--login'", stub.bin)
        })
    );
    assert!(h.session_status(&session).await.is_live());
    let attention: serde_json::Value = h.get("/v1/attention").await;
    assert!(
        attention["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["target"]["session_id"] == session.id
                && item["summary"] == "The agent needs you to log in.")
    );

    assert_eq!(
        h.response(post_login(Some("shell"))).await.status(),
        StatusCode::CONFLICT
    );
    assert_eq!(
        h.response(post_login(Some("terminal"))).await.status(),
        StatusCode::CONFLICT
    );
    assert_eq!(
        h.response(post_login(Some("unknown"))).await.status(),
        StatusCode::CONFLICT
    );
    let input = post_console_input(&session.id, "hello");
    assert_eq!(h.response(input).await.status(), StatusCode::CONFLICT);
    // A switch on the same agent needs the driver, which the login holds.
    let switch = post_json(
        &format!("/v1/sessions/{}/switch", session.id),
        json!({"model": session.model}),
    );
    let refused = tokio::time::timeout(TIMEOUT, h.response(switch))
        .await
        .expect("a switch answers during the login wait");
    assert_eq!(refused.status(), StatusCode::CONFLICT);
    assert!(stub.calls_of("authenticate").is_empty());
    assert!(!marker.exists());
    let before = stub.calls_of(action).len();
    if terminal {
        std::fs::write(&marker, "").unwrap();
        assert_eq!(
            h.response(post_login(None)).await.status(),
            StatusCode::NO_CONTENT
        );
    } else {
        assert_eq!(
            h.response(post_login(Some("decline"))).await.status(),
            StatusCode::NO_CONTENT
        );
        eventually(TIMEOUT, "the failed login reason", || async {
            let events: Vec<AgentEventDto> =
                h.get(&format!("/v1/events?session={}", session.id)).await;
            events.iter().any(|event| {
                event.kind == "session.login_required"
                    && event.payload["reason"]
                        .as_str()
                        .is_some_and(|reason| reason.contains("Login was declined"))
            })
        })
        .await;
        let waiting: serde_json::Value = h.get(&trajectory).await;
        assert_eq!(&waiting["session"]["login"]["methods"], methods);
        assert!(waiting["session"]["attention_reason"].is_string());
        assert_eq!(stub.calls_of(action).len(), before);
        assert_eq!(
            h.response(post_login(Some("browser"))).await.status(),
            StatusCode::NO_CONTENT
        );
    }
    eventually(TIMEOUT, "the retried turn to end", || async {
        h.session_status(&session).await == SessionStatus::Idle
    })
    .await;
    let after = stub.calls_of(action);
    assert_eq!(after.len(), before + 1);
    assert_eq!(after[before - 1], after[before]);
    let authenticated = stub.calls_of("authenticate");
    if terminal {
        assert!(authenticated.is_empty());
    } else {
        assert_eq!(authenticated.len(), 2);
        assert_eq!(authenticated[1]["methodId"], "browser");
    }
    let snapshot: serde_json::Value = h.get(&trajectory).await;
    assert!(snapshot["session"]["login"].is_null());
    assert!(snapshot["session"]["attention_reason"].is_null());
    assert_eq!(
        h.response(post_login(None)).await.status(),
        StatusCode::CONFLICT
    );
}
