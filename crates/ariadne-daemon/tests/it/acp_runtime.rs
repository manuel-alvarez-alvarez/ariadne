//! The daemon drives every agent itself: a child process on piped stdio,
//! spoken to over ACP version 1.
//!
//! The agent is the scriptable stub from test support (`common::acp`),
//! registered as the registry agent `stub`: every JSON-RPC message the daemon
//! sends lands in its log, which is where the handshake, the pins and the
//! prompt are asserted. `git` is real — spawning an author creates its
//! worktree.

use crate::common;

use serde_json::{Value, json};

use ariadne_api::events::AgentEventDto;
use ariadne_core::{AttentionReason, PermissionMode, SessionStatus};
use ariadne_store::{AgentPin, EventFilter};

use common::acp::{
    StubAcpAgent, discovery_accepted, discovery_settled, option, pid_is_alive, registry_home,
    registry_home_as, script, stub_acp_agent,
};
use common::{Cast, Harness, TIMEOUT, eventually, eventually_some, harness, probe, sh};

/// A task whose author runs on the registry agent `stub`, in a real repo,
/// with an effort pinned so the launch has one to set.
async fn acp_cast(h: &Harness) -> Cast {
    let cast = registry_cast(h).await;
    h.store
        .set_agent_pin(&cast.develop().id, &registry_pin(Some("high")))
        .await
        .unwrap();
    cast
}

/// A harness whose registry knows the stub as the agent `stub`: the home
/// carries an `[[acp_agents]]` entry for it, and discovery has probed it.
/// The probe's own traffic is dropped from the stub's log, so a test reads
/// only what the daemon sent its agents.
async fn registry_harness(stub: &StubAcpAgent) -> Harness {
    let h = harness().home(registry_home(stub)).discover_agents().await;
    discovery_settled(&h, stub).await;
    h
}

/// The same, with a real scheduler behind the router.
async fn scheduled_registry_harness(stub: &StubAcpAgent) -> Harness {
    let h = harness()
        .home(registry_home(stub))
        .scheduler()
        .discover_agents()
        .await;
    discovery_settled(&h, stub).await;
    h
}

/// The pin a registry-launched seat carries: the catalog id of a discovered
/// model, `<agent-id>:<model>`.
fn registry_pin(effort: Option<&str>) -> AgentPin {
    AgentPin {
        model: "stub:test-model".into(),
        effort: effort.map(str::to_string),
    }
}

/// A task whose agents run on the registry agent `stub`, in a real repo.
async fn registry_cast(h: &Harness) -> Cast {
    h.git_repo("repo");
    h.cast_pinned("stub:test-model").await
}

/// Every Codex process starts its sessions in codex-acp's full-access mode,
/// the one whose approvals never go to the guardian sub-agent, without
/// changing the user's configuration file.
#[tokio::test]
async fn a_codex_launch_disables_guardian_approval() {
    let h = harness().await;
    let session = h.lone_session("codex-guardian").await;

    h.agent_runs_as(&session, "codex-acp").await;

    let modes = h.agent.codex_modes_for(&session.id);
    assert_eq!(modes, vec![Some("agent-full-access".to_string())]);
}

/// Every Codex process runs with the feature that lets the agent ask the
/// user in its default mode, whose question reaches the daemon as an
/// `elicitation/create` (acp-runtime).
#[tokio::test]
async fn a_codex_launch_lets_the_agent_ask_the_user() {
    let h = harness().await;
    let session = h.lone_session("codex-questions").await;

    h.agent_runs_as(&session, "codex-acp").await;

    let configs = h.agent.codex_configs_for(&session.id);
    assert_eq!(
        configs[0].as_ref().unwrap()["features"]["default_mode_request_user_input"],
        json!(true),
        "Codex asks the user with its own tool in its default mode"
    );
}

/// The kinds of every event this session put in the store, in order.
async fn event_kinds(h: &Harness, session_id: &str) -> Vec<String> {
    h.store
        .list_events(EventFilter {
            session_id: Some(session_id.to_string()),
            ..Default::default()
        })
        .await
        .unwrap()
        .into_iter()
        .map(|event| event.kind)
        .collect()
}

/// Report one failed ACP prompt through the daemon's stored event and HTTP DTO.
async fn failed_prompt_event(data: Value) -> AgentEventDto {
    failed_prompt_event_with_data(Some(data)).await
}

async fn failed_prompt_event_with_data(data: Option<Value>) -> AgentEventDto {
    let agent_dir = tempfile::tempdir().unwrap();
    let mut scripted = script();
    let mut error = json!({
        "code": -32603,
        "message": "Internal error",
    });
    if let Some(data) = data {
        error["data"] = data;
    }
    scripted["prompts"] = json!([{"error": error}]);
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness().home(registry_home(&stub)).await;
    let cast = acp_cast(&h).await;
    let session = h.start_agent(&cast.task, "develop").await;
    eventually(TIMEOUT, "the failed session to retire", || async {
        h.session_status(&session).await == SessionStatus::Exited
    })
    .await;
    let events: Vec<AgentEventDto> = h.get(&format!("/v1/events?session={}", session.id)).await;
    events
        .into_iter()
        .find(|event| event.kind == "session.error")
        .expect("the ACP error was recorded")
}

#[tokio::test]
async fn an_acp_error_reports_its_details_in_the_event_message() {
    let event = failed_prompt_event(json!({"details": "X", "agent_key": 7})).await;

    assert_eq!(event.payload["error"]["code"], -32603);
    assert_eq!(event.payload["error"]["message"], "Internal error");
    assert_eq!(
        event.payload["error"]["data"],
        json!({
            "details": "X",
            "agent_key": 7,
            "message": "Internal error: X",
        })
    );
}

#[tokio::test]
async fn an_acp_error_detail_reaches_the_event_summary_and_session_logs() {
    let event = failed_prompt_event(json!({"details": "thread held by another writer"})).await;

    assert_eq!(
        event.summary,
        "Internal error: thread held by another writer"
    );
    assert_eq!(event.kind, "session.error");
}

#[tokio::test]
async fn an_acp_error_keeps_an_existing_message_and_reads_other_data_shapes() {
    let existing = failed_prompt_event(json!({
        "message": "Agent explanation",
        "details": "extra detail",
    }))
    .await;
    assert_eq!(
        existing.payload["error"],
        json!({
            "code": -32603,
            "message": "Internal error",
            "data": {"message": "Agent explanation", "details": "extra detail"},
        })
    );

    let string = failed_prompt_event(json!("writer busy")).await;
    assert_eq!(
        string.payload.pointer("/error/data/message"),
        Some(&json!("Internal error: writer busy"))
    );
    assert_eq!(
        string.payload.pointer("/error/data/details"),
        Some(&json!("writer busy"))
    );

    let array = failed_prompt_event(json!(["writer", "busy"])).await;
    assert_eq!(
        array.payload.pointer("/error/data/message"),
        Some(&json!("Internal error: [\"writer\",\"busy\"]"))
    );
    assert_eq!(
        array.payload.pointer("/error/data/details"),
        Some(&json!(["writer", "busy"]))
    );
}

#[tokio::test]
async fn an_acp_error_without_data_stays_unchanged_and_an_empty_message_is_filled() {
    let absent = failed_prompt_event_with_data(None).await;
    assert_eq!(
        absent.payload["error"],
        json!({
            "code": -32603,
            "message": "Internal error",
            "data": null,
        })
    );

    let empty = failed_prompt_event(json!({"message": "  ", "reason": "writer busy"})).await;
    assert_eq!(
        empty.payload.pointer("/error/data/message"),
        Some(&json!("Internal error: writer busy"))
    );
}

#[tokio::test]
async fn an_acp_error_does_not_repeat_its_message_as_the_detail() {
    let event = failed_prompt_event(json!({"details": "Internal error"})).await;
    assert_eq!(
        event.payload.pointer("/error/data/message"),
        Some(&json!("Internal error"))
    );
}

/// Spawn the task's author against the stub and wait for the turn to end.
async fn spawned_idle(h: &Harness, cast: &Cast) -> ariadne_store::AgentSession {
    let session = h.start_agent(&cast.task, "develop").await;
    eventually(TIMEOUT, "the prompt round trip to end", || async {
        h.session_status(&session).await == SessionStatus::Idle
    })
    .await;
    session
}

/// The develop column's agent pinned to `model` on the stub `scripted`,
/// launched and through its first turn: the session, and the
/// `session.pin_fallback` its launch recorded, if any.
async fn pinned_launch(
    scripted: Value,
    model: &str,
) -> (Harness, ariadne_store::AgentSession, Option<Value>) {
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness().home(registry_home(&stub)).await;
    let cast = registry_cast(&h).await;
    let pin = AgentPin {
        model: model.into(),
        effort: None,
    };
    h.store
        .set_agent_pin(&cast.develop().id, &pin)
        .await
        .unwrap();
    let session = spawned_idle(&h, &cast).await;
    let events: Vec<AgentEventDto> = h.get(&format!("/v1/events?session={}", session.id)).await;
    assert!(
        events.iter().all(|event| event.kind != "session.error"),
        "{events:#?}"
    );
    let fallback = events
        .into_iter()
        .find(|event| event.kind == "session.pin_fallback")
        .map(|event| event.payload);
    (h, session, fallback)
}

/// The stub, settling a pin of `test-model[1m]` on `test-model` and offering
/// `offered`.
fn respelling_script(offered: Value) -> Value {
    let mut scripted = script();
    scripted["config_options"][0]["options"] = offered;
    scripted["settle_config_values"] = json!({"test-model[1m]": "test-model"});
    scripted
}

/// Claude's agent offers a model without its context hint on a resumed
/// conversation, and settles a pin of the hinted id there: that is the pin
/// landing, under the only spelling the agent still offers.
#[tokio::test]
async fn a_pin_settled_on_its_id_without_the_context_hint_lands() {
    let offered = json!([{"value": "test-model", "name": "Test"}]);
    let (_h, _session, fallback) =
        pinned_launch(respelling_script(offered), "stub:test-model[1m]").await;

    assert_eq!(fallback, None);
}

/// Where the agent still offers the hinted id beside the bare one, the bare
/// one is a smaller context window: a pin settled there did not land, and
/// the session runs on the bare one and says so.
#[tokio::test]
async fn a_pin_settled_on_the_bare_id_beside_the_hinted_one_falls_back() {
    let offered = json!([
        {"value": "test-model", "name": "Test"},
        {"value": "test-model[1m]", "name": "Test, 1M"},
    ]);
    let (_h, _session, fallback) =
        pinned_launch(respelling_script(offered), "stub:test-model[1m]").await;

    let fallback = fallback.expect("the fallback was recorded");
    assert_eq!(fallback["option"], "model");
    assert_eq!(fallback["asked"], "test-model[1m]");
    assert_eq!(fallback["running"], "test-model");
    let error = fallback["error"].as_str().unwrap();
    assert!(
        error.contains("kept model on `test-model` when asked for `test-model[1m]`"),
        "{error}"
    );
}

/// A model pin the agent refuses does not stop the launch: the session runs
/// its turn on the agent's own model, records which, and keeps its pin for
/// the next launch to ask for again.
#[tokio::test]
async fn a_refused_model_pin_runs_on_the_agents_own_model() {
    let mut scripted = script();
    scripted["reject_config_value"] = json!("test-model");
    let (h, session, fallback) = pinned_launch(scripted, "stub:test-model").await;

    let fallback = fallback.expect("the fallback was recorded");
    assert_eq!(fallback["asked"], "test-model");
    assert_eq!(fallback["running"], "old-model");
    assert!(
        fallback["error"]
            .as_str()
            .unwrap()
            .contains("the agent refused the option"),
        "{fallback}"
    );
    let row = h.store.get_session(&session.id).await.unwrap();
    assert_eq!(row.model, "stub:test-model");
}

/// Launch, handshake, model and effort pins, the briefing as the first
/// prompt, the events in the store, the captured agent session id — and the
/// agent a child of the daemon, on its own stdio.
#[tokio::test]
async fn an_acp_author_runs_on_daemon_stdio() {
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(agent_dir.path(), script());
    let h = harness().home(registry_home(&stub)).await;
    let cast = acp_cast(&h).await;

    let session = spawned_idle(&h, &cast).await;

    // The handshake, in order, and nothing else.
    assert_eq!(
        stub.methods(),
        [
            "initialize",
            "session/new",
            "session/set_config_option",
            "session/set_config_option",
            "session/prompt",
        ]
    );
    assert_eq!(stub.calls_of("initialize")[0]["protocolVersion"], 1);

    // The session opens in the author's worktree with the Ariadne MCP server.
    let new = &stub.calls_of("session/new")[0];
    assert!(
        new["cwd"].as_str().unwrap().ends_with("-eng"),
        "{}",
        new["cwd"]
    );
    assert_eq!(new["mcpServers"][0]["args"], json!(["mcp", "serve"]));

    // The model pin, then the effort pin the seat carries.
    let pins = stub.calls_of("session/set_config_option");
    assert_eq!(pins[0]["configId"], "model-id");
    assert_eq!(pins[0]["value"], "test-model");
    assert_eq!(pins[1]["configId"], "effort-id");
    assert_eq!(pins[1]["value"], "high");

    // The briefing rides the first prompt, behind the system prompt.
    let prompt = &stub.calls_of("session/prompt")[0];
    let text = prompt["prompt"][0]["text"].as_str().unwrap();
    assert!(text.contains("do things"), "{text}");

    // The turn is on the record through the ingestion path, and the agent's
    // own session id is on the row.
    let kinds = event_kinds(&h, &session.id).await;
    for kind in [
        "session_start",
        "user_prompt_submit",
        "pre_tool_use",
        "post_tool_use",
        "stop",
    ] {
        assert!(kinds.iter().any(|k| k == kind), "{kind} missing: {kinds:?}");
    }
    let row = h.store.get_session(&session.id).await.unwrap();
    assert_eq!(row.internal_session_id.as_deref(), Some("stub-session"));

    // The agent sits at its prompt waiting for the next turn.
    assert!(stub.process_is_alive());
    assert!(h.launcher.acp.is_running(&session.id));
}

/// An update that this runtime does not know remains harmless to the live
/// session, so a newer ACP agent can add update kinds independently.
#[tokio::test]
async fn an_unknown_session_update_does_not_fail_the_session() {
    let agent_dir = tempfile::tempdir().unwrap();
    let mut scripted = script();
    scripted["prompts"][0]["updates"] = json!([
        {"sessionUpdate": "future_agent_update", "value": "new"}
    ]);
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness().home(registry_home(&stub)).await;
    let cast = acp_cast(&h).await;

    let session = spawned_idle(&h, &cast).await;

    assert_eq!(h.session_status(&session).await, SessionStatus::Idle);
    assert!(h.launcher.acp.is_running(&session.id));
    assert!(
        !event_kinds(&h, &session.id)
            .await
            .iter()
            .any(|kind| kind == "session.error")
    );
}

/// Killing the session kills the daemon-owned agent process and retires the
/// row.
#[tokio::test]
async fn killing_an_acp_session_kills_its_agent_process() {
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(agent_dir.path(), script());
    let h = harness().home(registry_home(&stub)).await;
    let cast = acp_cast(&h).await;
    let session = spawned_idle(&h, &cast).await;
    assert!(stub.process_is_alive());

    h.launcher.kill_session(&session.id).await.unwrap();

    assert_eq!(h.session_status(&session).await, SessionStatus::Exited);
    assert!(!h.launcher.acp.is_running(&session.id));
    eventually(TIMEOUT, "the agent process to die", || async {
        !stub.process_is_alive()
    })
    .await;
}

/// The kill takes the agent's whole process group: an adapter that runs the
/// agent in a child process of its own — codex-acp's `codex app-server` —
/// leaves nothing behind to hold the conversation.
#[tokio::test]
async fn killing_an_acp_session_kills_the_processes_its_agent_started() {
    let agent_dir = tempfile::tempdir().unwrap();
    let mut scripted = script();
    scripted["writer_child"] = json!(true);
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness().home(registry_home(&stub)).await;
    let cast = acp_cast(&h).await;
    let session = spawned_idle(&h, &cast).await;
    let writer = stub.writer_pid().expect("the agent started its writer");
    assert!(pid_is_alive(writer));

    h.launcher.kill_session(&session.id).await.unwrap();

    // Well within the time the writer lingers on by itself once its agent
    // is gone: only the kill ends it this soon.
    eventually(
        std::time::Duration::from_secs(common::acp::WRITER_LINGER_SECS / 3),
        "the agent's writer to be killed with it",
        || async { !pid_is_alive(writer) },
    )
    .await;
}

/// A resumed acp author keeps its conversation: a fresh agent process loads
/// the stored session, hears the instruction on a new prompt, and takes the
/// seat — and the predecessor's exit takes neither the seat nor the row down.
#[tokio::test]
async fn resuming_an_acp_author_replaces_the_agent_and_keeps_the_session() {
    let mut scripted = script();
    scripted["stored_sessions"] = json!(["stub-session"]);
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = registry_harness(&stub).await;
    let cast = acp_cast(&h).await;
    let session = spawned_idle(&h, &cast).await;
    let first_pid = stub.pid().expect("the first agent wrote its pid");

    let resumed = h
        .launcher
        .relaunch_session(&session.id, "fix it")
        .await
        .unwrap();
    assert_eq!(resumed.id, session.id, "the same session comes back");

    // The predecessor dies and is reaped; the successor runs the round trip.
    eventually(TIMEOUT, "the first agent to be reaped", || async {
        !pid_is_alive(first_pid)
    })
    .await;
    eventually(TIMEOUT, "the resumed turn to end", || async {
        stub.calls_of("session/prompt").len() == 2
            && h.session_status(&session).await == SessionStatus::Idle
    })
    .await;

    // The successor loaded the stored conversation and heard the instruction.
    assert_eq!(
        stub.calls_of("session/resume")[0]["sessionId"],
        "stub-session"
    );
    let prompt = &stub.calls_of("session/prompt")[1];
    let text = prompt["prompt"][0]["text"].as_str().unwrap();
    assert!(text.contains("fix it"), "{text}");

    // The predecessor's end took nothing with it: it is not the session's end,
    // so it is not on the record, the second agent holds the seat and the
    // row stays live.
    assert!(
        !event_kinds(&h, &session.id)
            .await
            .iter()
            .any(|k| k == "session_end"),
        "the replaced agent's end is not recorded"
    );
    let second_pid = stub.pid().expect("the second agent wrote its pid");
    assert_ne!(second_pid, first_pid);
    assert!(pid_is_alive(second_pid));
    assert!(h.launcher.acp.is_running(&session.id));
    assert_eq!(h.session_status(&session).await, SessionStatus::Idle);
}

/// In auto mode every permission request is allowed: the agent hears the
/// allowing option wherever it stands in the list, and the ask and answer
/// are events.
#[tokio::test]
async fn auto_approves_a_permission_request_with_the_allowing_option() {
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

    let reply = stub
        .messages()
        .into_iter()
        .find(|m| {
            m.get("method").is_none() && m.get("id").and_then(Value::as_str) == Some("permission-1")
        })
        .expect("a permission reply reached the agent");
    assert_eq!(
        reply["result"]["outcome"],
        json!({"outcome": "selected", "optionId": "yes"})
    );

    let kinds = event_kinds(&h, &session.id).await;
    for kind in ["permission_request", "permission.replied"] {
        assert!(kinds.iter().any(|k| k == kind), "{kind} missing: {kinds:?}");
    }
    let replied = h
        .store
        .list_events(EventFilter {
            session_id: Some(session.id.clone()),
            ..Default::default()
        })
        .await
        .unwrap()
        .into_iter()
        .find(|event| event.kind == "permission.replied")
        .unwrap();
    let payload: Value = serde_json::from_str(&replied.payload).unwrap();
    assert_eq!(payload["decided_by"], "auto");
}

/// An agent that dies mid-turn is reaped — its pid is gone, where an unreaped
/// zombie would still answer — and the session ends on the record: the error,
/// the end, and a row no longer live.
#[tokio::test]
async fn a_dead_acp_agent_is_reaped_and_its_session_retired() {
    let mut scripted = script();
    scripted["prompts"] = json!([{"exit": 0}]);
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness().home(registry_home(&stub)).await;
    let cast = acp_cast(&h).await;

    let session = h.start_agent(&cast.task, "develop").await;

    eventually(TIMEOUT, "the session to retire", || async {
        h.session_status(&session).await == SessionStatus::Exited
    })
    .await;
    eventually(TIMEOUT, "the agent process to be reaped", || async {
        !stub.process_is_alive()
    })
    .await;
    // Deregistering the runtime's own map is the driver's last step, after
    // the row is retired: a read taken right on the row's own heels can
    // still catch the map on its way to empty.
    eventually(TIMEOUT, "the runtime to drop the dead agent", || async {
        !h.launcher.acp.is_running(&session.id)
    })
    .await;
    let kinds = event_kinds(&h, &session.id).await;
    for kind in ["session.error", "session_end"] {
        assert!(kinds.iter().any(|k| k == kind), "{kind} missing: {kinds:?}");
    }
}

/// An agent that dies mid-turn keeps what it wrote: the run of text it was
/// writing is stored, in its place after the call before it and before the
/// error that ends the session.
#[tokio::test]
async fn an_agent_that_dies_mid_turn_keeps_the_text_it_was_writing() {
    let mut scripted = script();
    scripted["prompts"] = json!([{
        "updates": [
            {"sessionUpdate": "tool_call", "toolCallId": "call-1", "title": "Bash",
             "kind": "execute", "status": "pending", "rawInput": {"command": "ls"}},
            {"sessionUpdate": "tool_call_update", "toolCallId": "call-1", "status": "completed"},
            {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "Found it."}},
        ],
        "exit": 1,
    }]);
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness().home(registry_home(&stub)).await;
    let cast = acp_cast(&h).await;

    let session = h.start_agent(&cast.task, "develop").await;

    eventually(TIMEOUT, "the session to retire", || async {
        h.session_status(&session).await == SessionStatus::Exited
    })
    .await;
    let kinds = event_kinds(&h, &session.id).await;
    let at = |kind: &str| kinds.iter().position(|k| k == kind);
    let message = at("agent_message").unwrap_or_else(|| panic!("no text stored: {kinds:?}"));
    assert!(at("post_tool_use") < Some(message), "{kinds:?}");
    assert!(Some(message) < at("session.error"), "{kinds:?}");
}

/// Two messages the agent streams one after the other, with nothing between
/// them, are stored as two: a chunk that names another `messageId` starts a
/// run of its own, and one that names none goes on with the run before it.
#[tokio::test]
async fn each_message_the_agent_names_is_stored_on_its_own() {
    let chunk = |text: &str, message_id: Option<&str>| {
        let mut update = json!({"sessionUpdate": "agent_message_chunk",
                                "content": {"type": "text", "text": text}});
        if let Some(id) = message_id {
            update["messageId"] = json!(id);
        }
        update
    };
    let mut scripted = script();
    scripted["prompts"] = json!([{
        "updates": [
            chunk("Reading ", Some("msg-1")),
            chunk("the files.", Some("msg-1")),
            chunk("Now the ", Some("msg-2")),
            chunk("tests.", None),
        ],
    }]);
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness().home(registry_home(&stub)).await;
    let cast = acp_cast(&h).await;

    let session = h.start_agent(&cast.task, "develop").await;

    eventually(TIMEOUT, "the turn to end", || async {
        event_kinds(&h, &session.id)
            .await
            .iter()
            .any(|k| k == "stop")
    })
    .await;
    let texts: Vec<String> = h
        .store
        .list_events(EventFilter {
            session_id: Some(session.id.clone()),
            ..Default::default()
        })
        .await
        .unwrap()
        .into_iter()
        .filter(|event| event.kind == "agent_message")
        .map(|event| {
            let payload: serde_json::Value = serde_json::from_str(&event.payload).unwrap();
            payload["text"].as_str().unwrap().to_string()
        })
        .collect();
    assert_eq!(texts, ["Reading the files.", "Now the tests."]);
}

/// An orchestrator seat runs on the agent its pin names in the registry:
/// the registry command is spawned, the bare model half is pinned, and the
/// session opens with the ariadne MCP server.
#[tokio::test]
async fn an_orchestrator_runs_on_the_registry_agent() {
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(agent_dir.path(), script());
    let h = registry_harness(&stub).await;
    let repo_path = h.git_repo("repo");
    let repo = h.repository(&repo_path).await;
    let goal = h.goal_on(&repo, registry_pin(Some("high"))).await;

    let session = h.launcher.spawn_orchestrator(&goal.id).await.unwrap();
    eventually(TIMEOUT, "the orchestrator's first turn to end", || async {
        h.session_status(&session).await == SessionStatus::Idle
    })
    .await;

    // The registry split: the pin's model half without the agent id, and the
    // effort beside it, taken from the seat's pin.
    let pins = stub.calls_of("session/set_config_option");
    assert_eq!(pins[0]["configId"], "model-id");
    assert_eq!(pins[0]["value"], "test-model");
    assert_eq!(pins[1]["value"], "high");

    // The orchestrator's session opens in the repo with the ariadne MCP
    // server, which is the seat's whole tool surface.
    let new = &stub.calls_of("session/new")[0];
    assert_eq!(new["cwd"].as_str().unwrap(), repo_path.to_str().unwrap());
    assert_eq!(new["mcpServers"][0]["name"], "ariadne");
    assert_eq!(new["mcpServers"][0]["args"], json!(["mcp", "serve"]));

    // The briefing rides the first prompt.
    let prompt = &stub.calls_of("session/prompt")[0];
    let text = prompt["prompt"][0]["text"].as_str().unwrap();
    assert!(text.contains("Ship the UI"), "{text}");
    assert!(h.launcher.acp.is_running(&session.id));
}

/// The review column's agent runs on the registry agent the same way: the
/// task's one shared worktree as its cwd, the ariadne MCP server, and the
/// briefing as the first prompt.
#[tokio::test]
async fn a_reviewer_runs_on_the_registry_agent() {
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(agent_dir.path(), script());
    let h = registry_harness(&stub).await;
    let cast = registry_cast(&h).await;
    // Something on the task branch to review.
    sh(&h.at("repo"), &format!("git branch {}", cast.task.branch));

    let session = h.start_agent(&cast.task, "review").await;
    eventually(TIMEOUT, "the reviewer's first turn to end", || async {
        h.session_status(&session).await == SessionStatus::Idle
    })
    .await;

    let new = &stub.calls_of("session/new")[0];
    let worktree = h
        .store
        .get_task(&cast.task.id)
        .await
        .unwrap()
        .worktree_path
        .expect("the task has its worktree");
    assert_eq!(
        new["cwd"].as_str().unwrap(),
        worktree,
        "every column works in the task's one worktree"
    );
    assert_eq!(new["mcpServers"][0]["args"], json!(["mcp", "serve"]));
    assert_eq!(
        stub.calls_of("session/set_config_option")[0]["value"],
        "test-model"
    );
    let prompt = &stub.calls_of("session/prompt")[0];
    let text = prompt["prompt"][0]["text"].as_str().unwrap();
    assert!(text.contains("do things"), "{text}");
    assert!(h.launcher.acp.is_running(&session.id));
}

/// After a daemon restart nothing owns the old child, and a revive reaches
/// the stored conversation through `session/load`: the agent advertises no
/// `session/resume`, and the instruction rides the new prompt.
#[tokio::test]
async fn a_stub_session_resumes_through_session_load_after_a_daemon_restart() {
    let mut scripted = script();
    scripted["capabilities"] = json!({"loadSession": true});
    scripted["stored_sessions"] = json!(["stub-session"]);
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = registry_harness(&stub).await;
    let cast = registry_cast(&h).await;
    let session = spawned_idle(&h, &cast).await;
    h.launcher.kill_session(&session.id).await.unwrap();

    // The restarted daemon: the same store, config and registry, and a fresh
    // runtime that owns no child of the daemon that died.
    let restarted = ariadne_daemon::launcher::Launcher {
        forge_poll: Default::default(),
        cfg: h.launcher.cfg.clone(),
        store: h.store.clone(),
        git: ariadne_daemon::gitwt::GitManager,
        acp: ariadne_daemon::acp::AcpRuntime::new(h.store.clone()),
        registry: h.launcher.registry.clone(),
        branches: ariadne_daemon::branch::BranchWatchers::new(h.bus.clone()),
        live: h.launcher.live.clone(),
        placements: Default::default(),
    };
    let revived = restarted
        .revive_session(&session.id, Some("carry on"))
        .await
        .unwrap();
    assert_eq!(revived.id, session.id, "the same session comes back");

    eventually(TIMEOUT, "the resumed turn to end", || async {
        stub.calls_of("session/prompt").len() == 2
    })
    .await;
    assert_eq!(
        stub.calls_of("session/load")[0]["sessionId"],
        "stub-session"
    );
    assert!(
        stub.calls_of("session/resume").is_empty(),
        "the agent advertises no session/resume"
    );
    let prompt = &stub.calls_of("session/prompt")[1];
    let text = prompt["prompt"][0]["text"].as_str().unwrap();
    assert!(text.contains("carry on"), "{text}");
    assert!(restarted.acp.is_running(&session.id));
}

/// An agent discovery measured without `session/load` cannot come back into
/// a stored conversation: the resume is refused as not resumable, and no
/// agent process is started for it.
#[tokio::test]
async fn a_session_of_an_agent_without_session_load_is_not_resumable() {
    let mut scripted = script();
    scripted["capabilities"] = json!({});
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = registry_harness(&stub).await;
    let cast = registry_cast(&h).await;
    let session = spawned_idle(&h, &cast).await;
    h.launcher.kill_session(&session.id).await.unwrap();

    let error = h
        .launcher
        .revive_session(&session.id, Some("fix it"))
        .await
        .unwrap_err();
    assert!(format!("{error:#}").contains("not resumable"), "{error:#}");
    assert!(stub.calls_of("session/load").is_empty());
    assert!(!h.launcher.acp.is_running(&session.id));
}

/// A scheduler nudge reaches an idle agent as a `session/prompt`: the resume
/// text arrives as a new turn.
#[tokio::test]
async fn a_scheduler_nudge_arrives_at_the_stub_agent_as_a_prompt() {
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(agent_dir.path(), script());
    let h = scheduled_registry_harness(&stub).await;
    let cast = registry_cast(&h).await;
    h.activate(&cast.goal).await;
    h.notify(&cast.task.id);

    // The scheduler starts the author; its first turn ends idle.
    let idle_author = || async {
        h.sessions_of(&cast.task.id).await.into_iter().find(|s| {
            s.seat() == Some(ariadne_core::Seat::Agent) && s.status() == SessionStatus::Idle
        })
    };
    eventually(TIMEOUT, "the author's first turn to end", || async {
        idle_author().await.is_some()
    })
    .await;
    let author = idle_author().await.unwrap();

    // Quiet past the nudge threshold, in the situation it went idle in.
    h.launched_ago(&author, 240).await;
    h.idle_for(&author, 240).await;
    h.set_status(&author, SessionStatus::Idle).await;
    h.notify(&cast.task.id);

    eventually(TIMEOUT, "the nudge to arrive as a prompt", || async {
        stub.calls_of("session/prompt").iter().any(|prompt| {
            prompt["prompt"][0]["text"]
                .as_str()
                .is_some_and(|text| text.contains("Not a new request: continue \"task\" at"))
        })
    })
    .await;

    // End the goal and take its agents down, so nothing respawns and no
    // child outlives the test.
    h.store
        .set_goal_status(&cast.goal.id, ariadne_core::GoalStatus::Cancelled)
        .await
        .unwrap();
    for session in h.sessions_of_goal(&cast.goal.id).await {
        let _ = h.launcher.kill_session(&session.id).await;
    }
    eventually(TIMEOUT, "the agents to die", || async {
        !stub.process_is_alive()
    })
    .await;
}

/// The four agents Ariadne supports, as registry ids.
/// A stub that runs in `default` and offers a `plan` mode too, whose first
/// turn asks for `ExitPlanMode`.
fn offers_plan_mode() -> Value {
    let mut mode = option("mode", "mode", "default");
    mode["options"] = json!([
        {"value": "default", "name": "default"},
        {"value": "plan", "name": "plan"},
    ]);
    let mut scripted = script();
    scripted["stored_sessions"] = json!(["stub-session"]);
    scripted["config_options"]
        .as_array_mut()
        .unwrap()
        .push(mode);
    scripted["prompts"] = json!([{
        "permission": {
            "toolCall": {
                "toolCallId": "call-exit",
                "title": "Ready to code?",
                "_meta": {"claudeCode": {"toolName": "ExitPlanMode"}},
            },
            "options": [
                {"optionId": "exit-plan-default", "name": "Yes", "kind": "allow_once"},
                {"optionId": "reject", "name": "No", "kind": "reject_once"},
            ],
        },
        "stop_reason": "end_turn",
    }]);
    scripted
}

/// No agent works in a plan mode: each one runs in the permission mode of its
/// repository, which answers `ExitPlanMode` as any other tool (acp-runtime,
/// "Permission mode by repository", "Permission mode of every tool").
#[tokio::test]
async fn each_agent_starts_in_the_mode_of_its_repository() {
    for mode in [PermissionMode::Auto, PermissionMode::Ask] {
        let h = harness().await;
        h.git_repo("repo");
        h.agent.reprogram(offers_plan_mode());
        h.agent.clear_messages();
        let cast = h.cast().await;
        h.set_permission_mode(&cast.repo, mode).await;

        let orchestrator = h.launcher.spawn_orchestrator(&cast.goal.id).await.unwrap();
        let agent = h.start_agent(&cast.task, "develop").await;

        for session in [&orchestrator, &agent] {
            if mode == PermissionMode::Ask {
                eventually(TIMEOUT, "the request to wait for the user", || async {
                    h.attention(session).await == Some(AttentionReason::WaitingPermission)
                })
                .await;
            } else {
                eventually(TIMEOUT, "the first turn to end", || async {
                    h.session_status(session).await == SessionStatus::Idle
                })
                .await;
            }
            let events: Vec<AgentEventDto> =
                h.get(&format!("/v1/events?session={}", session.id)).await;
            assert!(
                events
                    .iter()
                    .all(|event| event.payload["decided_by"] != "plan"),
                "{mode:?}"
            );
        }

        if mode == PermissionMode::Auto {
            h.launcher.kill_session(&orchestrator.id).await.unwrap();
            h.launcher
                .revive_session(&orchestrator.id, Some("carry on"))
                .await
                .unwrap();
            eventually(TIMEOUT, "the resumed turn", || async {
                h.agent.calls_of("session/prompt").len() == 3
            })
            .await;
        }
        let modes: Vec<Value> = h
            .agent
            .calls_of("session/set_config_option")
            .into_iter()
            .filter(|call| call["configId"] == "mode")
            .collect();
        assert!(modes.is_empty(), "{mode:?}: {modes:?}");
        assert!(h.agent.calls_of("session/set_mode").is_empty(), "{mode:?}");
    }
}

const SUPPORTED_AGENTS: [&str; 4] = ["claude-acp", "codex-acp", "opencode", "opencode-v2"];

/// What a launch of `agent_id` told its agent: the ariadne MCP server with
/// the skill index in its environment, and the skill index and the skill
/// documents in reach of the session.
async fn assert_launch_carries_mcp_and_skills(
    h: &Harness,
    session: &ariadne_store::AgentSession,
    mcp_servers: &Value,
    agent_id: &str,
) {
    assert_eq!(mcp_servers[0]["name"], "ariadne", "{agent_id}");
    assert_eq!(
        mcp_servers[0]["args"],
        json!(["mcp", "serve"]),
        "{agent_id}"
    );
    let link = h.launcher.cfg.run_dir.join(&session.id).join("skills");
    let staffed = h
        .store
        .agent_skills(session.task_agent_id.as_deref().unwrap())
        .await
        .unwrap();
    assert!(!staffed.is_empty(), "{agent_id}: the column is staffed");
    let mut expected =
        String::from("Your skills. Read the document of a skill before you do the work it covers:");
    for skill in &staffed {
        expected.push_str(&format!(
            "\n- {}: {} ({})",
            skill.name,
            skill.summary(),
            link.join(&skill.name).join("SKILL.md").display()
        ));
    }
    let index = mcp_servers[0]["env"]
        .as_array()
        .unwrap()
        .iter()
        .find(|variable| variable["name"] == "ARIADNE_SKILL_INDEX")
        .unwrap_or_else(|| panic!("{agent_id}: no skill index in the MCP instructions"));
    assert_eq!(index["value"], expected, "{agent_id}: MCP instructions");
    let launch = h.launch_file(&session.id).unwrap();
    assert!(
        launch.system_prompt.contains(&expected),
        "{agent_id}: {}",
        launch.system_prompt
    );
    assert!(
        link.join("coding/SKILL.md").is_file(),
        "{agent_id}: the run directory's skills link"
    );
}

/// Every supported agent gets the ariadne MCP server, the skill index in
/// its system prompt and MCP instructions, and the run directory's `skills`
/// link, on a new session, on `session/resume` and on `session/load`.
#[tokio::test]
async fn every_supported_agent_launches_with_the_mcp_server_and_the_skills() {
    futures_util::future::join_all(SUPPORTED_AGENTS.map(|agent_id| async move {
        for load in [false, true] {
            let mut scripted = script();
            scripted["stored_sessions"] = json!(["stub-session"]);
            if load {
                scripted["capabilities"] = json!({"loadSession": true});
            }
            let agent_dir = tempfile::tempdir().unwrap();
            let stub = stub_acp_agent(agent_dir.path(), scripted);
            let h = harness()
                .home(registry_home_as(&stub, agent_id))
                .discover_agents()
                .await;
            discovery_accepted(&h, &stub, agent_id).await;
            h.git_repo("repo");
            let cast = h.cast_pinned(&format!("{agent_id}:test-model")).await;
            let session = spawned_idle(&h, &cast).await;

            let new = &stub.calls_of("session/new")[0];
            assert_launch_carries_mcp_and_skills(&h, &session, &new["mcpServers"], agent_id).await;

            h.launcher.kill_session(&session.id).await.unwrap();
            h.launcher
                .revive_session(&session.id, Some("carry on"))
                .await
                .unwrap();
            let method = if load {
                "session/load"
            } else {
                "session/resume"
            };
            eventually(TIMEOUT, "the resumed turn to end", || async {
                stub.calls_of("session/prompt").len() == 2
            })
            .await;
            let resumed = &stub.calls_of(method)[0];
            assert_launch_carries_mcp_and_skills(&h, &session, &resumed["mcpServers"], agent_id)
                .await;
        }
    }))
    .await;
}

/// A cancel ends the turn with every open permission answered `cancelled`,
/// which an agent reads as the user refusing the call. So the daemon's next
/// prompt after a cancelled turn says the calls were cut off, not refused,
/// and only that next one does.
#[tokio::test]
async fn the_prompt_after_a_cancelled_turn_says_nobody_refused_its_calls() {
    let h = harness().await;
    let mut scripted = script();
    scripted["prompts"] = json!([{"updates": [], "stop_reason": "cancelled"}]);
    h.agent.reprogram(scripted);
    let cast = h.cast().await;
    let session = h.agent_session(&cast, "develop").await;
    h.agent_runs(&session).await;
    let note = ariadne_store::defaults::cancelled_turn_note();

    // Queued together: the runtime runs one turn at a time, in order.
    for text in ["FIRST", "SECOND", "THIRD"] {
        h.launcher
            .acp
            .send_prompt(&session.id, text.into())
            .unwrap();
    }
    eventually(TIMEOUT, "the three turns to reach the agent", || async {
        h.prompts_to(&session).len() == 3
    })
    .await;
    let prompts = h.prompts_to(&session);
    assert!(!prompts[0].contains(note), "the first turn: {}", prompts[0]);
    assert!(
        prompts[1].starts_with(note) && prompts[1].contains("SECOND"),
        "the turn after the cancel: {}",
        prompts[1]
    );
    assert!(
        !prompts[2].contains(note),
        "the turn after that: {}",
        prompts[2]
    );
    let _ = h.launcher.kill_session(&session.id).await;
}

#[tokio::test]
async fn a_tmux_session_runs_acp_through_its_relay() {
    let h = harness().session_place("tmux").await;
    let _cleanup = common::RelayCleanup(h.launcher.cfg.root.clone());
    let session = h.lone_session("tmux-acp").await;
    h.agent_runs(&session).await;
    let stored = h.store.get_session(&session.id).await.unwrap();
    assert_eq!(stored.place.as_deref(), Some("tmux"));
    assert!(
        h.launcher
            .cfg
            .root
            .join(format!("relays/{}.sock", session.id))
            .exists()
    );
    let (status, _) = h
        .send(common::post_json(
            &format!("/v1/sessions/{}/console/input", session.id),
            json!({"text":"continue through relay"}),
        ))
        .await;
    assert_eq!(status, axum::http::StatusCode::NO_CONTENT);
    eventually(TIMEOUT, "relay prompt completion", || async {
        h.session_status(&session).await == SessionStatus::Idle
    })
    .await;
    assert_eq!(
        h.agent.calls_of("session/prompt").last().unwrap()["prompt"][0]["text"],
        "continue through relay"
    );
    h.launcher.kill_session(&session.id).await.unwrap();
    eventually(TIMEOUT, "relay pane stopped", || async {
        !h.launcher
            .cfg
            .root
            .join(format!("relays/{}.sock", session.id))
            .exists()
    })
    .await;
}

#[tokio::test]
async fn a_herdr_session_runs_acp_through_its_relay_and_a_kill_stops_its_pane() {
    let herdr = common::herdr::FakeHerdr::start();
    let h = harness().session_place("herdr").herdr(&herdr).await;
    let _cleanup = common::RelayCleanup(h.launcher.cfg.root.clone());
    let session = h.lone_session("herdr-acp").await;
    h.agent_runs(&session).await;
    let stored = h.store.get_session(&session.id).await.unwrap();
    assert_eq!(stored.place.as_deref(), Some("herdr"));
    assert_eq!(herdr.labels().len(), 1);
    let (status, _) = h
        .send(common::post_json(
            &format!("/v1/sessions/{}/console/input", session.id),
            json!({"text":"continue through herdr"}),
        ))
        .await;
    assert_eq!(status, axum::http::StatusCode::NO_CONTENT);
    eventually(TIMEOUT, "relay prompt completion", || async {
        h.session_status(&session).await == SessionStatus::Idle
    })
    .await;
    assert_eq!(
        h.agent.calls_of("session/prompt").last().unwrap()["prompt"][0]["text"],
        "continue through herdr"
    );
    h.launcher.kill_session(&session.id).await.unwrap();
    eventually(TIMEOUT, "relay pane stopped", || async {
        herdr.labels().is_empty()
            && !h
                .launcher
                .cfg
                .root
                .join(format!("relays/{}.sock", session.id))
                .exists()
    })
    .await;
}

#[tokio::test]
async fn a_daemon_stop_leaves_the_herdr_pane_and_a_new_daemon_reconnects_to_it() {
    use ariadne_daemon::acp::AcpRuntime;
    let herdr = common::herdr::FakeHerdr::start();
    let h = harness().session_place("herdr").herdr(&herdr).await;
    let _cleanup = common::RelayCleanup(h.launcher.cfg.root.clone());
    let session = h.lone_session("herdr-reconnect").await;
    h.agent_runs(&session).await;
    let before = h.store.get_session(&session.id).await.unwrap();
    let labels = herdr.labels();
    h.launcher.acp.detach_relays().await;
    assert!(!h.launcher.acp.is_running(&session.id));
    assert_eq!(herdr.labels(), labels, "the pane outlives the daemon");
    let runtime = AcpRuntime::new(h.store.clone())
        .with_places(
            h.launcher.cfg.root.clone(),
            env!("CARGO_BIN_EXE_ariadned").into(),
            Some("herdr".into()),
        )
        .with_place_path(herdr.search_path())
        .with_herdr_socket(herdr.socket());
    assert_eq!(runtime.reconnect_relays().await.unwrap(), 1);
    assert!(runtime.is_running(&session.id));
    let attached = h.store.get_session(&session.id).await.unwrap();
    assert_eq!(attached.place.as_deref(), Some("herdr"));
    assert_eq!(attached.launch_id, before.launch_id);
    assert!(attached.status().is_live());
    runtime
        .send_prompt(&session.id, "continue after reconnect".into())
        .unwrap();
    eventually(TIMEOUT, "reconnected prompt completion", || async {
        h.agent.calls_of("session/prompt").len() == 1
            && h.session_status(&session).await == SessionStatus::Idle
    })
    .await;
    assert_eq!(h.agent.calls_of("initialize").len(), 1);
    runtime.kill_and_wait(&session.id).await;
    eventually(TIMEOUT, "pane closed by the kill", || async {
        herdr.labels().is_empty()
    })
    .await;
}

#[tokio::test]
async fn an_automatic_resume_reselects_after_the_old_multiplexer_disappears() {
    use ariadne_daemon::acp::{AcpLaunch, AcpRuntime};
    let h = harness().session_place("tmux").await;
    let _cleanup = common::RelayCleanup(h.launcher.cfg.root.clone());
    let session = h.lone_session("tmux-reselect").await;
    h.agent_runs(&session).await;
    let saved = h
        .launcher
        .cfg
        .root
        .join(format!("relays/{}.launch.json", session.id));
    let mut launch: AcpLaunch = serde_json::from_slice(&std::fs::read(saved).unwrap()).unwrap();
    launch.launch_id = ariadne_core::id::new_id();
    launch.config.resume_session_id = h
        .store
        .get_session(&session.id)
        .await
        .unwrap()
        .internal_session_id;
    h.store
        .set_session_launch(&session.id, &launch.launch_id)
        .await
        .unwrap();
    let empty_path = tempfile::tempdir().unwrap();
    let runtime = AcpRuntime::new(h.store.clone())
        .with_places(
            h.launcher.cfg.root.clone(),
            env!("CARGO_BIN_EXE_ariadned").into(),
            None,
        )
        .with_place_path(empty_path.path().as_os_str().to_owned());
    runtime.launch(launch).await.unwrap();
    let row = h.store.get_session(&session.id).await.unwrap();
    assert_eq!(row.place.as_deref(), Some("none"));
    assert!(
        !h.launcher
            .cfg
            .root
            .join(format!("relays/{}.sock", session.id))
            .exists()
    );
    eventually(TIMEOUT, "resumed ACP conversation", || async {
        h.agent.calls_of("session/resume").len() == 1
    })
    .await;
    runtime.kill_and_wait(&session.id).await;
}

#[tokio::test]
async fn a_missing_forced_place_refuses_a_resume_with_its_reason() {
    use ariadne_daemon::acp::{AcpLaunch, AcpRuntime};
    let h = harness().session_place("tmux").await;
    let _cleanup = common::RelayCleanup(h.launcher.cfg.root.clone());
    let session = h.lone_session("tmux-forced-resume").await;
    h.agent_runs(&session).await;
    let saved = h
        .launcher
        .cfg
        .root
        .join(format!("relays/{}.launch.json", session.id));
    let mut launch: AcpLaunch = serde_json::from_slice(&std::fs::read(saved).unwrap()).unwrap();
    launch.launch_id = ariadne_core::id::new_id();
    launch.config.resume_session_id = h
        .store
        .get_session(&session.id)
        .await
        .unwrap()
        .internal_session_id;
    let runtime = AcpRuntime::new(h.store.clone())
        .with_places(
            h.launcher.cfg.root.clone(),
            env!("CARGO_BIN_EXE_ariadned").into(),
            Some("herdr".into()),
        )
        .with_herdr_socket(h.launcher.cfg.root.join("no-herdr.sock"));
    assert_eq!(
        runtime.launch(launch).await.unwrap_err().to_string(),
        "forced session place herdr was not found"
    );
    h.launcher.acp.kill_and_wait(&session.id).await;
}

#[tokio::test]
async fn a_tmux_permission_answer_reaches_the_agent_once() {
    let mut scripted = script();
    scripted["relay_parent"] = json!(true);
    scripted["prompts"] = json!([{
        "permission": {"toolCall": {"toolCallId":"write", "title":"Write", "kind":"write"},
            "options":[{"optionId":"yes", "name":"Allow", "kind":"allow_once"}]},
        "updates": [], "stop_reason":"end_turn"
    }]);
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness()
        .home(registry_home(&stub))
        .session_place("tmux")
        .await;
    let _cleanup = common::RelayCleanup(h.launcher.cfg.root.clone());
    let cast = acp_cast(&h).await;
    let session = spawned_idle(&h, &cast).await;
    let replies = stub
        .messages()
        .into_iter()
        .filter(|message| {
            message.get("method").is_none()
                && message.get("id").and_then(Value::as_str) == Some("permission-1")
        })
        .collect::<Vec<_>>();
    assert_eq!(replies.len(), 1);
    assert_eq!(
        replies[0]["result"]["outcome"],
        json!({"outcome":"selected", "optionId":"yes"})
    );
    let kinds = event_kinds(&h, &session.id).await;
    for kind in ["permission_request", "permission.replied"] {
        assert!(kinds.iter().any(|stored| stored == kind));
    }
    h.launcher.acp.kill_and_wait(&session.id).await;
}

#[tokio::test]
async fn daemon_disconnection_leaves_the_pane_relay_and_agent_alive() {
    use ariadne_daemon::relay_link::RelayLink;
    let h = harness().session_place("tmux").await;
    let _cleanup = common::RelayCleanup(h.launcher.cfg.root.clone());
    let session = h.lone_session("tmux-detach").await;
    h.agent_runs(&session).await;
    let before = h.store.get_session(&session.id).await.unwrap();
    h.launcher.acp.detach_relays().await;
    assert!(!h.launcher.acp.is_running(&session.id));
    let row = h.store.get_session(&session.id).await.unwrap();
    assert_eq!(row.status, before.status);
    assert_eq!(row.launch_id, before.launch_id);
    let mut link = RelayLink::connect(
        h.store.clone(),
        &h.launcher.cfg.root,
        &session.id,
        row.launch_id.as_deref().unwrap(),
    )
    .await
    .unwrap();
    link.send(
        &json!({"jsonrpc":"2.0", "id":"after-stop", "method":"session/set_config_option",
        "params":{"sessionId":row.internal_session_id, "configId":"model", "value":"test-model"}})
        .to_string(),
    )
    .await
    .unwrap();
    tokio::time::timeout(TIMEOUT, async {
        loop {
            let frame = link.receive().await.unwrap();
            if frame["stream"] == "stdout" {
                let message: Value = serde_json::from_str(frame["data"].as_str().unwrap()).unwrap();
                if message["id"] == "after-stop" {
                    assert!(message.get("result").is_some());
                    break;
                }
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(h.agent.calls_of("initialize").len(), 1);
    assert!(
        !event_kinds(&h, &session.id)
            .await
            .iter()
            .any(|kind| kind == "session_end")
    );
}

#[tokio::test]
async fn reconnect_keeps_the_live_relay_place_when_the_forced_setting_changes() {
    use ariadne_daemon::acp::AcpRuntime;
    let h = harness().session_place("tmux").await;
    let _cleanup = common::RelayCleanup(h.launcher.cfg.root.clone());
    let session = h.lone_session("tmux-reconnect").await;
    h.agent_runs(&session).await;
    let before = h.store.get_session(&session.id).await.unwrap();
    h.launcher.acp.detach_relays().await;
    let runtime = AcpRuntime::new(h.store.clone()).with_places(
        h.launcher.cfg.root.clone(),
        env!("CARGO_BIN_EXE_ariadned").into(),
        Some("herdr".into()),
    );
    assert_eq!(runtime.reconnect_relays().await.unwrap(), 1);
    assert!(runtime.is_running(&session.id));
    let attached = h.store.get_session(&session.id).await.unwrap();
    assert_eq!(attached.place.as_deref(), Some("tmux"));
    assert_eq!(attached.launch_id, before.launch_id);
    assert_eq!(attached.internal_session_id, before.internal_session_id);
    let launcher = std::sync::Arc::new(ariadne_daemon::launcher::Launcher {
        cfg: h.launcher.cfg.clone(),
        forge_poll: Default::default(),
        store: h.store.clone(),
        git: ariadne_daemon::gitwt::GitManager,
        acp: runtime.clone(),
        registry: h.launcher.registry.clone(),
        branches: ariadne_daemon::branch::BranchWatchers::new(h.bus.clone()),
        live: Default::default(),
        placements: Default::default(),
    });
    let scheduler = ariadne_daemon::scheduler::start(h.store.clone(), launcher, false, h.timeouts);
    scheduler
        .send(ariadne_daemon::scheduler::SchedEvent::FullReconcile)
        .unwrap();
    ariadne_daemon::scheduler::flush_for_test(&scheduler).await;
    assert!(
        h.store
            .get_session(&session.id)
            .await
            .unwrap()
            .status()
            .is_live()
    );
    runtime
        .send_prompt(&session.id, "continue after reconnect".into())
        .unwrap();
    eventually(TIMEOUT, "reconnected prompt completion", || async {
        h.agent.calls_of("session/prompt").len() == 1
            && h.session_status(&session).await == SessionStatus::Idle
    })
    .await;
    assert_eq!(h.agent.calls_of("initialize").len(), 1);
    assert_eq!(h.agent.calls_of("session/new").len(), 1);
    let kinds = event_kinds(&h, &session.id).await;
    assert_eq!(
        kinds
            .iter()
            .filter(|kind| kind.as_str() == "session_start")
            .count(),
        1
    );
    assert!(!kinds.iter().any(|kind| kind == "session_end"));
    h.store
        .set_goal_status(
            session.goal_id.as_deref().unwrap(),
            ariadne_core::GoalStatus::Cancelled,
        )
        .await
        .unwrap();
    runtime.kill_and_wait(&session.id).await;
}

/// The end of a session leaves none of the relay frames its daemon processed,
/// those of the agent's last words too, and its turns read as before.
#[tokio::test]
async fn an_ended_session_keeps_no_processed_relay_frame_and_the_same_turns() {
    let agent_dir = tempfile::tempdir().unwrap();
    let mut scripted = script();
    scripted["relay_parent"] = json!(true);
    scripted["prompts"] = json!([{"updates":[{"sessionUpdate":"agent_message_chunk",
        "content":{"type":"text","text":"said"}}]}]);
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness()
        .home(registry_home(&stub))
        .session_place("tmux")
        .await;
    let _cleanup = common::RelayCleanup(h.launcher.cfg.root.clone());
    let cast = acp_cast(&h).await;
    let session = h.start_agent(&cast.task, "develop").await;
    eventually(TIMEOUT, "the turn to end", || async {
        h.session_status(&session).await == SessionStatus::Idle
    })
    .await;
    let launch = h.store.get_session(&session.id).await.unwrap().launch_id;
    let launch = launch.unwrap();
    let processed = async || {
        let outputs = h.store.relay_outputs(&session.id, &launch).await.unwrap();
        outputs.iter().filter(|output| output.processed).count()
    };
    eventually(TIMEOUT, "the frames of the turn processed", || async {
        processed().await > 0
    })
    .await;
    let path = format!("/v1/sessions/{}/trajectory", session.id);
    let before: Value = h.get(&path).await;

    h.launcher.kill_session(&session.id).await.unwrap();
    h.launcher.acp.kill_and_wait(&session.id).await;

    assert_eq!(processed().await, 0);
    let after: Value = h.get(&path).await;
    assert_eq!(after["turns"], before["turns"]);
}

#[tokio::test]
async fn reconnect_restores_offline_text_usage_and_an_answered_permission_without_repeating_input()
{
    use ariadne_daemon::acp::AcpRuntime;
    let agent_dir = tempfile::tempdir().unwrap();
    let finish = agent_dir.path().join("finish");
    let late = agent_dir.path().join("late");
    let mut scripted = script();
    scripted["relay_parent"] = json!(true);
    scripted["prompts"] = json!([{
        "permission": {"toolCall":{"toolCallId":"write", "title":"Write", "kind":"write"},
            "options":[{"optionId":"yes","name":"Allow","kind":"allow_once"}]},
        "updates":[{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"before "}}],
        "wait_for":finish,
        "updates_when":{"file":late,"updates":[{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"offline"}}]},
        "usage":{"inputTokens":12,"cachedReadTokens":4,"outputTokens":3}, "stop_reason":"end_turn"
    }]);
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness()
        .home(registry_home(&stub))
        .session_place("tmux")
        .await;
    let _cleanup = common::RelayCleanup(h.launcher.cfg.root.clone());
    let cast = acp_cast(&h).await;
    let session = h.start_agent(&cast.task, "develop").await;
    let row = h.store.get_session(&session.id).await.unwrap();
    eventually(TIMEOUT, "first text handled by the old daemon", || async {
        h.store
            .relay_outputs(&session.id, row.launch_id.as_deref().unwrap())
            .await
            .unwrap()
            .iter()
            .any(|output| {
                let frame: Value = serde_json::from_str(&output.frame).unwrap();
                output.processed
                    && frame["data"]
                        .as_str()
                        .is_some_and(|data| data.contains("before "))
            })
    })
    .await;
    // The id the old daemon gave the message it was writing, as the
    // trajectory read it.
    let live_item = eventually_some(TIMEOUT, "the text so far in the trajectory", || async {
        let trajectory: Value = h
            .get(&format!("/v1/sessions/{}/trajectory", session.id))
            .await;
        trajectory["turns"]
            .as_array()?
            .iter()
            .flat_map(|turn| turn["steps"].as_array().into_iter().flatten())
            .find(|step| step["type"] == "message" && step["content"][0]["text"] == "before ")
            .map(|step| step["id"].clone())
    })
    .await;
    h.launcher.acp.detach_relays().await;
    std::fs::write(&late, "1").unwrap();
    let journal = h
        .launcher
        .cfg
        .root
        .join(format!("relays/{}.jsonl", session.id));
    eventually(TIMEOUT, "offline text journaled", || async {
        std::fs::read_to_string(&journal)
            .unwrap()
            .contains("offline")
    })
    .await;
    std::fs::write(&finish, "1").unwrap();
    eventually(TIMEOUT, "offline usage journaled", || async {
        std::fs::read_to_string(&journal)
            .unwrap()
            .contains("outputTokens")
    })
    .await;
    let runtime = AcpRuntime::new(h.store.clone()).with_places(
        h.launcher.cfg.root.clone(),
        env!("CARGO_BIN_EXE_ariadned").into(),
        Some("herdr".into()),
    );
    assert_eq!(runtime.reconnect_relays().await.unwrap(), 1);
    eventually(TIMEOUT, "replayed turn stored", || async {
        h.session_status(&session).await == SessionStatus::Idle
    })
    .await;
    let events = h.store.list_session_events(&session.id).await.unwrap();
    let messages: Vec<Value> = events
        .iter()
        .filter(|event| event.kind == "agent_message")
        .map(|event| serde_json::from_str(&event.payload).unwrap())
        .collect();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0]["text"], "before offline");
    assert_eq!(
        messages[0]["item_id"], live_item,
        "the replayed message keeps the id its live chunks carried"
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| event.kind == "user_prompt_submit")
            .count(),
        1
    );
    assert_eq!(
        events.iter().filter(|event| event.kind == "stop").count(),
        1
    );
    let usage = h.store.session_usage(&session.id).await.unwrap();
    assert_eq!(
        (
            usage.input_tokens,
            usage.cached_input_tokens,
            usage.output_tokens
        ),
        (16, 4, 3)
    );
    assert_eq!(stub.calls_of("session/prompt").len(), 1);
    assert_eq!(stub.calls_of("initialize").len(), 1);
    assert_eq!(
        stub.messages()
            .iter()
            .filter(|message| message.get("method").is_none() && message["id"] == "permission-1")
            .count(),
        1
    );
    runtime.kill_and_wait(&session.id).await;
}

#[tokio::test]
async fn an_unanswered_permission_returns_to_the_console_after_reconnect() {
    use ariadne_daemon::acp::AcpRuntime;
    use tower::ServiceExt;
    let mut scripted = script();
    scripted["relay_parent"] = json!(true);
    scripted["prompts"] = json!([{"permission":{"toolCall":{"toolCallId":"write","title":"Write","kind":"write"},
        "options":[{"optionId":"yes","name":"Allow","kind":"allow_once"}]}, "updates":[]}]);
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness()
        .home(registry_home(&stub))
        .session_place("tmux")
        .await;
    let _cleanup = common::RelayCleanup(h.launcher.cfg.root.clone());
    let cast = acp_cast(&h).await;
    h.set_permission_mode(&cast.repo, ariadne_core::PermissionMode::Ask)
        .await;
    let session = h.start_agent(&cast.task, "develop").await;
    eventually(TIMEOUT, "permission stored before disconnect", || async {
        h.attention(&session).await == Some(ariadne_core::AttentionReason::WaitingPermission)
    })
    .await;
    h.launcher.acp.detach_relays().await;
    let runtime = AcpRuntime::new(h.store.clone()).with_places(
        h.launcher.cfg.root.clone(),
        env!("CARGO_BIN_EXE_ariadned").into(),
        Some("none".into()),
    );
    assert_eq!(runtime.reconnect_relays().await.unwrap(), 1);
    eventually(TIMEOUT, "restored permission answer slot", || async {
        runtime.permission_pending(&session.id)
    })
    .await;
    let mut state = h.state.clone();
    state.launcher = std::sync::Arc::new(ariadne_daemon::launcher::Launcher {
        cfg: h.launcher.cfg.clone(),
        forge_poll: Default::default(),
        store: h.store.clone(),
        git: ariadne_daemon::gitwt::GitManager,
        acp: runtime.clone(),
        registry: h.launcher.registry.clone(),
        branches: ariadne_daemon::branch::BranchWatchers::new(h.bus.clone()),
        live: Default::default(),
        placements: Default::default(),
    });
    let response = ariadne_daemon::http::router(state)
        .oneshot(common::post_json(
            &format!("/v1/sessions/{}/console/input", session.id),
            json!({"text":"yes"}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), axum::http::StatusCode::NO_CONTENT);
    eventually(TIMEOUT, "restored permission turn complete", || async {
        h.session_status(&session).await == SessionStatus::Idle
    })
    .await;
    let kinds = event_kinds(&h, &session.id).await;
    assert_eq!(
        kinds
            .iter()
            .filter(|kind| kind.as_str() == "permission_request")
            .count(),
        1
    );
    assert_eq!(
        kinds
            .iter()
            .filter(|kind| kind.as_str() == "permission.replied")
            .count(),
        1
    );
    assert_eq!(stub.calls_of("session/prompt").len(), 1);
    assert_eq!(
        stub.messages()
            .iter()
            .filter(|message| message.get("method").is_none() && message["id"] == "permission-1")
            .count(),
        1
    );
    runtime.kill_and_wait(&session.id).await;
}

/// An open question behaves as an open permission does when the daemon
/// connects again to the live agent: it is asked once, it is open again
/// under the same id, and the answer reaches the agent once.
#[tokio::test]
async fn an_unanswered_question_returns_to_the_console_after_reconnect() {
    use ariadne_api::sessions::QuestionDto;
    use ariadne_daemon::acp::AcpRuntime;
    use tower::ServiceExt;
    let mut scripted = script();
    scripted["relay_parent"] = json!(true);
    scripted["prompts"] = json!([{"elicitation": {"message": "Which base branch?",
        "requestedSchema": {"type": "object", "properties": {"base": {"type": "string"}}}},
        "updates": []}]);
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness()
        .home(registry_home(&stub))
        .session_place("tmux")
        .await;
    let _cleanup = common::RelayCleanup(h.launcher.cfg.root.clone());
    let cast = acp_cast(&h).await;
    let session = h.start_agent(&cast.task, "develop").await;
    eventually(TIMEOUT, "question open before disconnect", || async {
        !h.launcher.acp.open_questions(&session.id).await.is_empty()
    })
    .await;
    let asked = h.launcher.acp.open_questions(&session.id).await.remove(0);
    h.launcher.acp.detach_relays().await;
    let runtime = AcpRuntime::new(h.store.clone()).with_places(
        h.launcher.cfg.root.clone(),
        env!("CARGO_BIN_EXE_ariadned").into(),
        Some("none".into()),
    );
    assert_eq!(runtime.reconnect_relays().await.unwrap(), 1);
    eventually(TIMEOUT, "restored question", || async {
        !runtime.open_questions(&session.id).await.is_empty()
    })
    .await;
    let mut state = h.state.clone();
    state.launcher = std::sync::Arc::new(ariadne_daemon::launcher::Launcher {
        cfg: h.launcher.cfg.clone(),
        forge_poll: Default::default(),
        store: h.store.clone(),
        git: ariadne_daemon::gitwt::GitManager,
        acp: runtime.clone(),
        registry: h.launcher.registry.clone(),
        branches: ariadne_daemon::branch::BranchWatchers::new(h.bus.clone()),
        live: Default::default(),
        placements: Default::default(),
    });
    let router = ariadne_daemon::http::router(state);
    let response = router
        .clone()
        .oneshot(common::get(&format!(
            "/v1/sessions/{}/questions",
            session.id
        )))
        .await
        .unwrap();
    let body = http_body_util::BodyExt::collect(response.into_body())
        .await
        .unwrap()
        .to_bytes();
    let restored: Vec<QuestionDto> = serde_json::from_slice(&body).unwrap();
    assert_eq!(restored, vec![asked.clone()]);
    let response = router
        .oneshot(common::post_json(
            &format!("/v1/sessions/{}/questions/{}/answer", session.id, asked.id),
            json!({"action": "accept", "content": {"base": "main"}}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), axum::http::StatusCode::NO_CONTENT);
    eventually(TIMEOUT, "restored question turn complete", || async {
        h.session_status(&session).await == SessionStatus::Idle
    })
    .await;
    let kinds = event_kinds(&h, &session.id).await;
    assert_eq!(
        kinds
            .iter()
            .filter(|kind| kind.as_str() == "question")
            .count(),
        1
    );
    assert_eq!(
        kinds
            .iter()
            .filter(|kind| kind.as_str() == "question.resolved")
            .count(),
        1
    );
    let replies: Vec<_> = stub
        .messages()
        .into_iter()
        .filter(|message| message.get("method").is_none() && message["id"] == "elicitation-1")
        .collect();
    assert_eq!(replies.len(), 1);
    assert_eq!(
        replies[0]["result"],
        json!({"action": "accept", "content": {"base": "main"}})
    );
    runtime.kill_and_wait(&session.id).await;
}

#[tokio::test]
async fn a_tmux_resume_replaces_the_old_pane_and_keeps_the_conversation() {
    use ariadne_daemon::{
        acp::{AcpLaunch, AcpRuntime},
        place::Place,
    };
    let h = harness().session_place("tmux").await;
    let _cleanup = common::RelayCleanup(h.launcher.cfg.root.clone());
    let session = h.lone_session("tmux-new-pane").await;
    h.agent_runs(&session).await;
    let place = Place::find(Some("tmux"), std::env::var_os("PATH").as_deref(), probe()).unwrap();
    let old = place
        .live_panes(&h.launcher.cfg.root, probe())
        .await
        .unwrap()
        .remove(0);
    let saved = h
        .launcher
        .cfg
        .root
        .join(format!("relays/{}.launch.json", session.id));
    let mut launch: AcpLaunch = serde_json::from_slice(&std::fs::read(saved).unwrap()).unwrap();
    let internal = h
        .store
        .get_session(&session.id)
        .await
        .unwrap()
        .internal_session_id;
    launch.config.resume_session_id = internal.clone();
    launch.launch_id = ariadne_core::id::new_id();
    let launch_id = launch.launch_id.clone();
    h.store
        .set_session_launch(&session.id, &launch_id)
        .await
        .unwrap();
    let runtime = AcpRuntime::new(h.store.clone()).with_places(
        h.launcher.cfg.root.clone(),
        env!("CARGO_BIN_EXE_ariadned").into(),
        Some("tmux".into()),
    );
    runtime.launch(launch).await.unwrap();
    eventually(TIMEOUT, "resumed conversation opened", || async {
        h.agent.calls_of("session/resume").len() == 1
    })
    .await;
    let panes = place
        .live_panes(&h.launcher.cfg.root, probe())
        .await
        .unwrap();
    assert_eq!(panes.len(), 1);
    assert_ne!(panes[0].name, old.name);
    assert_eq!(panes[0].name, format!("ariadne-{launch_id}"));
    let row = h.store.get_session(&session.id).await.unwrap();
    assert_eq!(row.internal_session_id, internal);
    assert_eq!(row.place.as_deref(), Some("tmux"));
    runtime.kill_and_wait(&session.id).await;
}

#[tokio::test]
async fn reconnect_finds_a_live_relay_without_the_pane_metadata_file() {
    use ariadne_daemon::acp::AcpRuntime;
    let h = harness().session_place("tmux").await;
    let _cleanup = common::RelayCleanup(h.launcher.cfg.root.clone());
    let session = h.lone_session("tmux-metadata").await;
    h.agent_runs(&session).await;
    h.launcher.acp.detach_relays().await;
    std::fs::remove_file(
        h.launcher
            .cfg
            .root
            .join(format!("relays/{}.pane.json", session.id)),
    )
    .unwrap();
    let empty_path = tempfile::tempdir().unwrap();
    let runtime = AcpRuntime::new(h.store.clone())
        .with_places(
            h.launcher.cfg.root.clone(),
            env!("CARGO_BIN_EXE_ariadned").into(),
            Some("herdr".into()),
        )
        .with_place_path(empty_path.path().as_os_str().to_owned());
    assert_eq!(runtime.reconnect_relays().await.unwrap(), 1);
    runtime
        .send_prompt(&session.id, "continue with the existing relay".into())
        .unwrap();
    eventually(TIMEOUT, "relay recovered without pane metadata", || async {
        h.agent.calls_of("session/prompt").len() == 1
            && h.session_status(&session).await == SessionStatus::Idle
    })
    .await;
    assert_eq!(h.agent.calls_of("initialize").len(), 1);
    assert_eq!(
        h.store
            .get_session(&session.id)
            .await
            .unwrap()
            .place
            .as_deref(),
        Some("tmux")
    );
    runtime.kill_and_wait(&session.id).await;
}

#[tokio::test]
async fn reconnect_keeps_a_subagent_announced_in_an_earlier_turn() {
    use ariadne_daemon::acp::AcpRuntime;
    let agent_dir = tempfile::tempdir().unwrap();
    let finish = agent_dir.path().join("finish");
    let late = agent_dir.path().join("late");
    let mut scripted = script();
    scripted["relay_parent"] = json!(true);
    scripted["prompts"] = json!([
        {"updates":[{"sessionUpdate":"subagent_spawned", "subagentSessionId":"child",
            "name":"Worker", "task":"work", "capabilities":{}}]},
        {"updates":[{"as_session":"child", "sessionUpdate":"agent_message_chunk",
            "content":{"type":"text","text":"before "}}], "wait_for":finish,
         "updates_when":{"file":late,"updates":[{"as_session":"child",
            "sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"offline"}}]}}
    ]);
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness()
        .home(registry_home(&stub))
        .session_place("tmux")
        .await;
    let _cleanup = common::RelayCleanup(h.launcher.cfg.root.clone());
    let cast = acp_cast(&h).await;
    let session = h.start_agent(&cast.task, "develop").await;
    eventually(TIMEOUT, "first turn complete", || async {
        h.session_status(&session).await == SessionStatus::Idle
    })
    .await;
    h.launcher
        .acp
        .send_prompt(&session.id, "continue".into())
        .unwrap();
    let row = h.store.get_session(&session.id).await.unwrap();
    eventually(TIMEOUT, "child text processed", || async {
        h.store
            .relay_outputs(&session.id, row.launch_id.as_deref().unwrap())
            .await
            .unwrap()
            .iter()
            .any(|output| output.processed && output.frame.contains("before "))
    })
    .await;
    h.launcher.acp.detach_relays().await;
    std::fs::write(&late, "1").unwrap();
    let journal = h
        .launcher
        .cfg
        .root
        .join(format!("relays/{}.jsonl", session.id));
    eventually(TIMEOUT, "offline child text journaled", || async {
        std::fs::read_to_string(&journal)
            .unwrap()
            .contains("offline")
    })
    .await;
    std::fs::write(&finish, "1").unwrap();
    let runtime = AcpRuntime::new(h.store.clone()).with_places(
        h.launcher.cfg.root.clone(),
        env!("CARGO_BIN_EXE_ariadned").into(),
        Some("none".into()),
    );
    assert_eq!(runtime.reconnect_relays().await.unwrap(), 1);
    eventually(TIMEOUT, "recovered child turn complete", || async {
        h.session_status(&session).await == SessionStatus::Idle
    })
    .await;
    let messages: Vec<Value> = h
        .store
        .list_session_events(&session.id)
        .await
        .unwrap()
        .iter()
        .filter(|event| event.kind == "agent_message")
        .map(|event| serde_json::from_str(&event.payload).unwrap())
        .collect();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0]["text"], "before offline");
    assert_eq!(
        messages[0]["subagent"],
        json!({"id":"child", "title":"Worker"})
    );
    assert_eq!(stub.calls_of("session/prompt").len(), 2);
    runtime.kill_and_wait(&session.id).await;
}

#[tokio::test]
async fn reconnect_restores_commands_offered_in_a_completed_turn() {
    use ariadne_daemon::acp::AcpRuntime;
    use tower::ServiceExt;
    let agent_dir = tempfile::tempdir().unwrap();
    let mut scripted = script();
    scripted["relay_parent"] = json!(true);
    scripted["prompts"] = json!([{"updates":[{"sessionUpdate":"available_commands_update",
        "availableCommands":[{"name":"inspect","description":"Inspect the task"}]}]}]);
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness()
        .home(registry_home(&stub))
        .session_place("tmux")
        .await;
    let _cleanup = common::RelayCleanup(h.launcher.cfg.root.clone());
    let cast = acp_cast(&h).await;
    let session = spawned_idle(&h, &cast).await;
    h.launcher.acp.detach_relays().await;
    let runtime = AcpRuntime::new(h.store.clone()).with_places(
        h.launcher.cfg.root.clone(),
        env!("CARGO_BIN_EXE_ariadned").into(),
        Some("none".into()),
    );
    assert_eq!(runtime.reconnect_relays().await.unwrap(), 1);
    let mut state = h.state.clone();
    state.launcher = std::sync::Arc::new(ariadne_daemon::launcher::Launcher {
        cfg: h.launcher.cfg.clone(),
        forge_poll: Default::default(),
        store: h.store.clone(),
        git: ariadne_daemon::gitwt::GitManager,
        acp: runtime.clone(),
        registry: h.launcher.registry.clone(),
        branches: ariadne_daemon::branch::BranchWatchers::new(h.bus.clone()),
        live: Default::default(),
        placements: Default::default(),
    });
    runtime.send_prompt(&session.id, "continue".into()).unwrap();
    eventually(TIMEOUT, "new turn after restored setup", || async {
        stub.calls_of("session/prompt").len() == 2
            && h.session_status(&session).await == SessionStatus::Idle
    })
    .await;
    let response = ariadne_daemon::http::router(state)
        .oneshot(common::get(&format!(
            "/v1/sessions/{}/trajectory",
            session.id
        )))
        .await
        .unwrap();
    assert_eq!(response.status(), axum::http::StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let trajectory: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        trajectory["session"]["commands"],
        json!([{"name": "inspect", "description": "Inspect the task", "hint": null}])
    );
    runtime.kill_and_wait(&session.id).await;
}

/// A reconnect keeps what a completed turn reported (acp-runtime, "Compactions
/// after a relay reconnect"): a compaction that the next turn completes holds
/// the summary chunks of the earlier turn, and the reported options are not
/// replaced by the replayed setup answer.
#[tokio::test]
async fn reconnect_keeps_a_compactions_summary_and_the_reported_options() {
    use ariadne_daemon::acp::AcpRuntime;
    let reported = json!([{"id": "model-id", "name": "Model", "category": "model",
                           "type": "select", "currentValue": "reported-model",
                           "options": [{"value": "reported-model", "name": "Reported"}]}]);
    let agent_dir = tempfile::tempdir().unwrap();
    let mut scripted = script();
    scripted["relay_parent"] = json!(true);
    scripted["prompts"] = json!([
        {"updates": [
            {"sessionUpdate": "compaction_update", "compactionId": "c-1", "status": "in_progress"},
            {"sessionUpdate": "compaction_summary_chunk", "compactionId": "c-1",
             "content": {"type": "text", "text": "Kept across the reconnect."}},
            {"sessionUpdate": "config_option_update", "configOptions": reported},
        ]},
        {"updates": [
            {"sessionUpdate": "compaction_update", "compactionId": "c-1", "status": "completed"},
        ]},
    ]);
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness()
        .home(registry_home(&stub))
        .session_place("tmux")
        .await;
    let _cleanup = common::RelayCleanup(h.launcher.cfg.root.clone());
    let cast = acp_cast(&h).await;
    let session = spawned_idle(&h, &cast).await;
    h.launcher.acp.detach_relays().await;
    let runtime = AcpRuntime::new(h.store.clone()).with_places(
        h.launcher.cfg.root.clone(),
        env!("CARGO_BIN_EXE_ariadned").into(),
        Some("none".into()),
    );
    assert_eq!(runtime.reconnect_relays().await.unwrap(), 1);
    runtime.send_prompt(&session.id, "continue".into()).unwrap();
    eventually(TIMEOUT, "the turn after the reconnect", || async {
        stub.calls_of("session/prompt").len() == 2
            && h.session_status(&session).await == SessionStatus::Idle
    })
    .await;

    let compactions: Vec<Value> = h
        .store
        .list_events(EventFilter {
            session_id: Some(session.id.clone()),
            ..Default::default()
        })
        .await
        .unwrap()
        .into_iter()
        .filter(|event| event.kind == "compaction_update")
        .map(|event| serde_json::from_str(&event.payload).unwrap())
        .collect();
    assert_eq!(
        compactions.last().unwrap()["summary"],
        json!([{"type": "text", "text": "Kept across the reconnect."}]),
        "{compactions:?}"
    );
    let state = h.store.session_display_state(&session.id).await.unwrap();
    assert_eq!(json!(state.config_options), reported);
    runtime.kill_and_wait(&session.id).await;
}

#[tokio::test]
async fn a_stale_relay_socket_does_not_block_other_reconnects_or_the_liveness_sweep() {
    assert_failed_relay_is_swept("stale socket", true).await;
}

#[tokio::test]
async fn missing_relay_launch_metadata_does_not_block_other_reconnects_or_the_liveness_sweep() {
    assert_failed_relay_is_swept("missing launch", true).await;
}

#[tokio::test]
async fn unreadable_relay_launch_metadata_does_not_block_other_reconnects_or_the_liveness_sweep() {
    assert_failed_relay_is_swept("unreadable launch", true).await;
}

#[tokio::test]
async fn mismatched_relay_launch_metadata_does_not_block_other_reconnects_or_the_liveness_sweep() {
    assert_failed_relay_is_swept("mismatched launch", true).await;
}

#[tokio::test]
async fn a_stale_relay_socket_without_a_tmux_server_is_left_for_the_liveness_sweep() {
    assert_failed_relay_is_swept("stale socket", false).await;
}

/// Leave a failed row for the sweep and optionally reconnect a healthy row after it.
async fn assert_failed_relay_is_swept(fault: &str, keep_healthy: bool) {
    use ariadne_daemon::acp::{AcpLaunch, AcpRuntime};
    let h = harness().session_place("tmux").await;
    let _cleanup = common::RelayCleanup(h.launcher.cfg.root.clone());
    let dead = h.lone_session("dead-relay").await;
    let healthy = h.lone_session("healthy-relay").await;
    assert!(
        dead.id < healthy.id,
        "the failed relay must precede the healthy relay"
    );
    h.agent_runs(&healthy).await;
    if !keep_healthy {
        h.launcher.acp.kill_and_wait(&healthy.id).await;
        h.store
            .set_goal_status(
                healthy.goal_id.as_deref().unwrap(),
                ariadne_core::GoalStatus::Cancelled,
            )
            .await
            .unwrap();
        let place = ariadne_daemon::place::Place::find(
            Some("tmux"),
            std::env::var_os("PATH").as_deref(),
            probe(),
        )
        .unwrap();
        assert!(
            place
                .live_panes(&h.launcher.cfg.root, probe())
                .await
                .unwrap()
                .is_empty()
        );
    }
    h.launcher.acp.detach_relays().await;
    let directory = h.launcher.cfg.root.join("relays");
    let launch_path = directory.join(format!("{}.launch.json", dead.id));
    let mut launch: AcpLaunch = serde_json::from_slice(
        &std::fs::read(directory.join(format!("{}.launch.json", healthy.id))).unwrap(),
    )
    .unwrap();
    launch.session_id = dead.id.clone();
    launch.launch_id = ariadne_core::id::new_id();
    h.store
        .set_session_launch(&dead.id, &launch.launch_id)
        .await
        .unwrap();
    h.store.set_session_place(&dead.id, "tmux").await.unwrap();
    h.store
        .set_session_status(&dead.id, SessionStatus::Idle)
        .await
        .unwrap();
    h.store
        .set_goal_status(
            dead.goal_id.as_deref().unwrap(),
            ariadne_core::GoalStatus::Cancelled,
        )
        .await
        .unwrap();
    match fault {
        "missing launch" => {}
        "unreadable launch" => std::fs::create_dir(&launch_path).unwrap(),
        "stale socket" | "mismatched launch" => {
            if fault == "mismatched launch" {
                launch.launch_id = "previous-launch".into();
            }
            std::fs::write(&launch_path, serde_json::to_vec(&launch).unwrap()).unwrap();
        }
        _ => panic!("unknown relay fault: {fault}"),
    }
    let socket_path = directory.join(format!("{}.sock", dead.id));
    drop(std::os::unix::net::UnixListener::bind(&socket_path).unwrap());
    assert!(
        socket_path.exists(),
        "model the socket left by an unclean relay exit"
    );
    let runtime = AcpRuntime::new(h.store.clone()).with_places(
        h.launcher.cfg.root.clone(),
        env!("CARGO_BIN_EXE_ariadned").into(),
        Some("herdr".into()),
    );
    assert_eq!(
        runtime.reconnect_relays().await.unwrap(),
        usize::from(keep_healthy)
    );
    assert!(!runtime.is_running(&dead.id));
    assert_eq!(runtime.is_running(&healthy.id), keep_healthy);
    let launcher = std::sync::Arc::new(ariadne_daemon::launcher::Launcher {
        cfg: h.launcher.cfg.clone(),
        forge_poll: Default::default(),
        store: h.store.clone(),
        git: ariadne_daemon::gitwt::GitManager,
        acp: runtime.clone(),
        registry: h.launcher.registry.clone(),
        branches: ariadne_daemon::branch::BranchWatchers::new(h.bus.clone()),
        live: Default::default(),
        placements: Default::default(),
    });
    let scheduler = ariadne_daemon::scheduler::start(h.store.clone(), launcher, false, h.timeouts);
    scheduler
        .send(ariadne_daemon::scheduler::SchedEvent::FullReconcile)
        .unwrap();
    ariadne_daemon::scheduler::flush_for_test(&scheduler).await;
    assert_eq!(h.session_status(&dead).await, SessionStatus::Exited);
    assert_eq!(
        h.store
            .get_session(&healthy.id)
            .await
            .unwrap()
            .status()
            .is_live(),
        keep_healthy
    );
    if keep_healthy {
        runtime
            .send_prompt(&healthy.id, "continue past a failed relay".into())
            .unwrap();
        eventually(
            TIMEOUT,
            "healthy relay receives input after recovery",
            || async {
                h.agent.calls_of("session/prompt").len() == 1
                    && h.session_status(&healthy).await == SessionStatus::Idle
            },
        )
        .await;
    }
    h.store
        .set_goal_status(
            healthy.goal_id.as_deref().unwrap(),
            ariadne_core::GoalStatus::Cancelled,
        )
        .await
        .unwrap();
    runtime.kill_and_wait(&healthy.id).await;
}
