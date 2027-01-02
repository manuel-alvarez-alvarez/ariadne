//! Claude's agent runs in its `default` mode, so its permission requests
//! reach the daemon and the repository's permission mode decides them
//! (acp-runtime, "Default mode of Claude").
//!
//! The agent is the harness's stub under the id `claude-acp`, reprogrammed
//! per test to offer a mode, and every message the daemon sent it is read back
//! from its log.

use crate::common;

use serde_json::{Value, json};

use ariadne_api::events::AgentEventDto;
use ariadne_core::{PermissionMode, SessionStatus};
use ariadne_store::AgentSession;

use common::acp::{
    StubAcpAgent, discovery_accepted, option, registry_home_as, script, stub_acp_agent,
};
use common::{Cast, Harness, TIMEOUT, eventually, harness};

/// The modes claude-agent-acp offers, in its order.
const CLAUDE_MODES: [&str; 4] = ["default", "acceptEdits", "plan", "auto"];

/// A configuration option of category `mode`, set to `current`, that offers
/// each of `offered`, as claude-agent-acp offers its permission modes.
fn mode_option(current: &str, offered: &[&str]) -> Value {
    let mut mode = option("mode", "mode", current);
    mode["options"] = offered
        .iter()
        .map(|value| json!({"value": value, "name": value}))
        .collect();
    mode
}

/// The stub's script with `extra` added to its configuration options.
fn script_with_options(extra: Vec<Value>) -> Value {
    let mut scripted = script();
    scripted["stored_sessions"] = json!(["stub-session"]);
    scripted["config_options"]
        .as_array_mut()
        .unwrap()
        .extend(extra);
    scripted
}

/// The stub, offering Claude's modes as a configuration option, in `auto`.
fn claude_like() -> Value {
    script_with_options(vec![mode_option("auto", &CLAUDE_MODES)])
}

async fn idle(h: &Harness, session: &AgentSession) {
    eventually(TIMEOUT, "the first turn to end", || async {
        h.session_status(session).await == SessionStatus::Idle
    })
    .await;
}

async fn events(h: &Harness, session: &AgentSession) -> Vec<AgentEventDto> {
    h.get(&format!("/v1/events?session={}", session.id)).await
}

/// A harness whose agent `claude-acp` is a stub playing `scripted`, and a
/// task pinned to it.
async fn claude(dir: &std::path::Path, scripted: Value) -> (Harness, StubAcpAgent, Cast) {
    let stub = stub_acp_agent(dir, scripted);
    let h = harness()
        .home(registry_home_as(&stub, "claude-acp"))
        .discover_agents()
        .await;
    discovery_accepted(&h, &stub, "claude-acp").await;
    h.git_repo("repo");
    let cast = h.cast_pinned("claude-acp:test-model").await;
    (h, stub, cast)
}

/// Every mode `stub` was put in through its mode option.
fn modes_of(stub: &StubAcpAgent) -> Vec<String> {
    stub.calls_of("session/set_config_option")
        .into_iter()
        .filter(|call| call["configId"] == "mode")
        .map(|call| call["value"].as_str().unwrap().to_string())
        .collect()
}

/// Claude's agent starts in `auto`, where it approves calls itself. A launch
/// and a resume put it in `default`, so its requests reach the daemon
/// (acp-runtime, "Default mode of Claude").
#[tokio::test]
async fn claude_is_put_in_default_mode_on_a_launch_and_a_resume() {
    let dir = tempfile::tempdir().unwrap();
    let (h, stub, cast) = claude(dir.path(), claude_like()).await;

    let session = h.start_agent(&cast.task, "develop").await;
    idle(&h, &session).await;

    assert_eq!(modes_of(&stub), ["default"]);
    let methods = stub.methods();
    let set = methods
        .iter()
        .rposition(|m| m == "session/set_config_option");
    let prompt = methods.iter().position(|m| m == "session/prompt");
    assert!(set.is_some() && set < prompt, "{methods:?}");

    h.launcher.kill_session(&session.id).await.unwrap();
    h.launcher
        .revive_session(&session.id, Some("carry on"))
        .await
        .unwrap();
    eventually(TIMEOUT, "the resumed session in default mode", || async {
        modes_of(&stub) == ["default", "default"]
    })
    .await;
}

/// An agent that offers its modes as ACP session modes is put in `default`
/// with `session/set_mode`, and the session's display state says so.
#[tokio::test]
async fn claude_with_session_modes_is_put_in_default_mode() {
    let dir = tempfile::tempdir().unwrap();
    let mut scripted = script_with_options(Vec::new());
    scripted["modes"] = json!({
        "currentModeId": "auto",
        "availableModes": [
            {"id": "default", "name": "Default"},
            {"id": "auto", "name": "Auto"},
        ],
    });
    let (h, stub, cast) = claude(dir.path(), scripted).await;

    let session = h.start_agent(&cast.task, "develop").await;
    idle(&h, &session).await;

    let set = stub.calls_of("session/set_mode");
    assert_eq!(set.len(), 1, "{:?}", stub.methods());
    assert_eq!(set[0]["modeId"], "default");
    let state = h.store.session_display_state(&session.id).await.unwrap();
    assert_eq!(state.mode.unwrap().current_id.as_deref(), Some("default"));
}

/// Claude already in `default` gets no mode call.
#[tokio::test]
async fn claude_already_in_default_mode_gets_no_mode_change() {
    let dir = tempfile::tempdir().unwrap();
    let scripted = script_with_options(vec![mode_option("default", &CLAUDE_MODES)]);
    let (h, stub, cast) = claude(dir.path(), scripted).await;

    let session = h.start_agent(&cast.task, "develop").await;
    idle(&h, &session).await;

    assert!(modes_of(&stub).is_empty(), "{:?}", stub.methods());
}

/// In a repository set to `auto`, a refused `default` does not stop the
/// launch, and an event names the mode the session runs in instead.
#[tokio::test]
async fn a_refused_default_mode_is_recorded_and_the_session_runs() {
    let dir = tempfile::tempdir().unwrap();
    let mut scripted = claude_like();
    scripted["reject_config_value"] = json!("default");
    let (h, stub, cast) = claude(dir.path(), scripted).await;

    let session = h.start_agent(&cast.task, "develop").await;
    idle(&h, &session).await;

    assert_eq!(stub.calls_of("session/prompt").len(), 1);
    let fallback = events(&h, &session)
        .await
        .into_iter()
        .find(|event| event.kind == "session.pin_fallback")
        .expect("the refused mode was recorded")
        .payload;
    assert_eq!(fallback["option"], "mode");
    assert_eq!(fallback["asked"], "default");
    assert_eq!(fallback["running"], "auto");
}

/// Where the repository decides permissions, a Claude that stays in `auto`
/// gets no prompt: the launch ends with an error. That holds where it refuses `default`
/// and where it does not offer it.
///
/// The stub holds `session/new` until the briefing is handed over: the launch
/// ends on its own, and an ended launch takes no prompt.
#[tokio::test]
async fn claude_left_in_auto_gets_no_prompt_where_the_repository_decides() {
    let mut refusing = claude_like();
    refusing["reject_config_value"] = json!("default");
    let without_default = script_with_options(vec![mode_option("auto", &["auto", "plan"])]);
    for scripted in [refusing, without_default] {
        for mode in [
            PermissionMode::Ask,
            PermissionMode::Learn,
            PermissionMode::Ai,
        ] {
            let dir = tempfile::tempdir().unwrap();
            let (h, stub, cast) = claude(dir.path(), scripted.clone()).await;
            h.set_permission_mode(&cast.repo, mode).await;
            // Held after discovery, which opens a session of its own.
            let socket = dir.path().join("gate");
            let gate = tokio::net::UnixListener::bind(&socket).unwrap();
            let mut held = scripted.clone();
            held["new_wait_for"] = json!(socket);
            stub.reprogram(held);

            let session = h.start_agent(&cast.task, "develop").await;
            let (connection, _) = tokio::time::timeout(TIMEOUT, gate.accept())
                .await
                .expect("the launch opens a session")
                .unwrap();
            drop(connection);
            eventually(TIMEOUT, "the launch to end", || async {
                h.session_status(&session).await == SessionStatus::Exited
            })
            .await;

            let error = events(&h, &session)
                .await
                .into_iter()
                .find(|event| event.kind == "session.error")
                .expect("the stopped launch says why")
                .payload;
            let message = error["error"]["data"]["message"].as_str().unwrap();
            assert!(
                message.contains("`auto`") && message.contains(&format!("`{}`", mode.as_str())),
                "{message}"
            );
            assert!(stub.calls_of("session/prompt").is_empty(), "{mode:?}");
        }
    }
}
