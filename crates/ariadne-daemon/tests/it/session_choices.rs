//! A user changes the mode and the config options of a live session
//! (acp-runtime, "Change of a live session setting"). The agent is the
//! scriptable stub (`common::acp`).

use crate::common;

use axum::http::StatusCode;
use serde_json::{Value, json};

use ariadne_core::SessionStatus;
use ariadne_store::AgentSession;

use common::acp::{StubAcpAgent, registry_home, script, stub_acp_agent};
use common::{Harness, TIMEOUT, as_session, eventually, harness, post_json};

fn select(id: &str, category: &str, current: &str, values: &[&str]) -> Value {
    json!({
        "id": id, "name": id, "category": category, "type": "select",
        "currentValue": current,
        "options": values.iter().map(|v| json!({"value": v, "name": v})).collect::<Vec<_>>(),
    })
}

fn modes() -> Value {
    json!({
        "currentModeId": "code",
        "availableModes": [{"id": "code", "name": "Code"}, {"id": "ask", "name": "Ask"}],
    })
}

/// The stub's options: a model, an effort, and whatever `extra` adds to the
/// script.
fn scripted(extra: Value) -> Value {
    let mut scripted = script();
    scripted["config_options"] = json!([
        select(
            "model-id",
            "model",
            "old-model",
            &["old-model", "test-model", "big-model"]
        ),
        select("effort-id", "thought_level", "low", &["low", "high"]),
    ]);
    scripted["prompts"] = json!([{"updates": [], "stop_reason": "end_turn"}]);
    for (key, value) in extra.as_object().unwrap() {
        scripted[key] = value.clone();
    }
    scripted
}

async fn started(extra: Value) -> (tempfile::TempDir, StubAcpAgent, Harness, AgentSession) {
    let held = extra.to_string().contains("wait_for");
    let dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(dir.path(), scripted(extra));
    let h = harness().home(registry_home(&stub)).await;
    h.git_repo("repo");
    let cast = h.cast_pinned("stub:test-model").await;
    let session = h.start_agent(&cast.task, "develop").await;
    if !held {
        eventually(TIMEOUT, "the first turn to end", || async {
            h.session_status(&session).await == SessionStatus::Idle
        })
        .await;
    }
    (dir, stub, h, session)
}

/// The session state a client reads.
async fn state(h: &Harness, session: &AgentSession) -> Value {
    let snapshot: Value = h
        .get(&format!("/v1/sessions/{}/trajectory", session.id))
        .await;
    snapshot["session"].clone()
}

fn value_of(state: &Value, option: &str) -> Value {
    state["config_options"]
        .as_array()
        .unwrap()
        .iter()
        .find(|held| held["id"] == option)
        .map_or(Value::Null, |held| held["current_value"].clone())
}

async fn choose(h: &Harness, session: &AgentSession, option: Value, value: &str) {
    let (status, body) = h
        .send(post_json(
            &format!("/v1/sessions/{}/config", session.id),
            json!({"option_id": option, "value": value}),
        ))
        .await;
    assert_eq!(
        status,
        StatusCode::ACCEPTED,
        "{}",
        String::from_utf8_lossy(&body)
    );
}

/// What the daemon sent the agent to set `method`, as `(id, value)`.
fn sent(stub: &StubAcpAgent, method: &str) -> Vec<(Value, Value)> {
    stub.calls_of(method)
        .iter()
        .map(|call| match method {
            "session/set_mode" => (Value::Null, call["modeId"].clone()),
            _ => (call["configId"].clone(), call["value"].clone()),
        })
        .collect()
}

#[tokio::test]
async fn a_chosen_option_goes_to_the_agent_and_shows_once_confirmed() {
    let (_dir, stub, h, session) = started(json!({})).await;
    let before = h.store.get_session(&session.id).await.unwrap();
    let task = before.task_id.clone().unwrap();
    let agents = format!("{:?}", h.store.list_task_agents(&task).await.unwrap());

    choose(&h, &session, json!("model-id"), "big-model").await;
    eventually(TIMEOUT, "the confirmed value", || async {
        let state = state(&h, &session).await;
        value_of(&state, "model-id") == "big-model" && state["choices"] == json!([])
    })
    .await;

    assert_eq!(
        sent(&stub, "session/set_config_option").last(),
        Some(&(json!("model-id"), json!("big-model")))
    );
    let after = h.store.get_session(&session.id).await.unwrap();
    assert_eq!(
        (after.model, after.effort),
        (before.model, before.effort),
        "the pin"
    );
    assert_eq!(
        format!("{:?}", h.store.list_task_agents(&task).await.unwrap()),
        agents,
        "the staffing"
    );
}

#[tokio::test]
async fn an_agent_with_modes_only_takes_a_mode_as_set_mode() {
    let (_dir, stub, h, session) = started(json!({"modes": modes()})).await;

    choose(&h, &session, Value::Null, "ask").await;
    eventually(TIMEOUT, "the confirmed mode", || async {
        let state = state(&h, &session).await;
        state["mode"]["current_id"] == "ask" && state["choices"] == json!([])
    })
    .await;

    assert_eq!(
        sent(&stub, "session/set_mode"),
        [(Value::Null, json!("ask"))]
    );
}

#[tokio::test]
async fn an_agent_with_a_mode_option_takes_a_mode_as_set_config_option() {
    let (_dir, stub, h, session) = started(json!({
        "modes": modes(),
        "config_options": [select("mode-id", "mode", "code", &["code", "ask"])],
    }))
    .await;

    choose(&h, &session, Value::Null, "ask").await;
    eventually(TIMEOUT, "the confirmed mode", || async {
        let state = state(&h, &session).await;
        state["mode"]["current_id"] == "ask"
            && value_of(&state, "mode-id") == "ask"
            && state["choices"] == json!([])
    })
    .await;

    assert_eq!(
        sent(&stub, "session/set_config_option").last(),
        Some(&(json!("mode-id"), json!("ask")))
    );
    assert!(sent(&stub, "session/set_mode").is_empty());
}

#[tokio::test]
async fn a_choice_during_a_turn_is_pending_until_the_turn_ends() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("go");
    let (_dir, stub, h, session) = started(json!({
        "prompts": [{"updates": [], "wait_for": marker, "stop_reason": "end_turn"}],
    }))
    .await;
    eventually(TIMEOUT, "the turn to start", || async {
        marker.with_extension("reached").exists()
    })
    .await;
    let before = sent(&stub, "session/set_config_option").len();

    choose(&h, &session, json!("effort-id"), "high").await;

    let held = state(&h, &session).await;
    assert_eq!(held["choices"][0]["option_id"], "effort-id");
    assert_eq!(held["choices"][0]["value"], "high");
    assert_eq!(held["choices"][0]["error"], Value::Null);
    assert_eq!(value_of(&held, "effort-id"), "low");
    assert_eq!(sent(&stub, "session/set_config_option").len(), before);

    std::fs::write(&marker, "").unwrap();
    eventually(TIMEOUT, "the choice to apply", || async {
        let state = state(&h, &session).await;
        value_of(&state, "effort-id") == "high" && state["choices"] == json!([])
    })
    .await;
}

#[tokio::test]
async fn a_refused_choice_keeps_the_old_value_and_says_why() {
    let (_dir, _stub, h, session) = started(json!({"reject_config_value": "high"})).await;

    choose(&h, &session, json!("effort-id"), "high").await;
    eventually(TIMEOUT, "the refusal", || async {
        state(&h, &session).await["choices"][0]["error"].is_string()
    })
    .await;

    let state = state(&h, &session).await;
    let reason = state["choices"][0]["error"].as_str().unwrap();
    assert!(reason.contains("the agent refused the option"), "{reason}");
    assert_eq!(value_of(&state, "effort-id"), "low");
}

#[tokio::test]
async fn only_the_user_chooses_and_only_what_the_agent_offers() {
    let (_dir, _stub, h, session) = started(json!({})).await;
    let uri = format!("/v1/sessions/{}/config", session.id);

    h.error(
        as_session(
            &uri,
            &session.id,
            json!({"option_id": "effort-id", "value": "high"}),
        ),
        StatusCode::FORBIDDEN,
    )
    .await;
    h.error(
        post_json(&uri, json!({"option_id": "no-such", "value": "high"})),
        StatusCode::CONFLICT,
    )
    .await;
    h.error(
        post_json(&uri, json!({"option_id": null, "value": "ask"})),
        StatusCode::CONFLICT,
    )
    .await;
}

#[tokio::test]
async fn a_choice_of_an_option_the_agent_dropped_is_refused_and_sets_no_mode() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("go");
    let drop = dir.path().join("drop");
    let (_dir, stub, h, session) = started(json!({
        "modes": modes(),
        "prompts": [{"updates": [], "wait_for": marker, "stop_reason": "end_turn",
                     "updates_when": {"file": drop, "updates": [{
                         "sessionUpdate": "config_option_update",
                         "configOptions": [select("model-id", "model", "test-model", &["test-model"])],
                     }]}}],
    }))
    .await;
    eventually(TIMEOUT, "the turn to start", || async {
        marker.with_extension("reached").exists()
    })
    .await;
    choose(&h, &session, json!("effort-id"), "high").await;
    let before = sent(&stub, "session/set_config_option").len();

    std::fs::write(&drop, "").unwrap();
    eventually(TIMEOUT, "the option to go", || async {
        value_of(&state(&h, &session).await, "effort-id") == Value::Null
    })
    .await;
    std::fs::write(&marker, "").unwrap();
    eventually(TIMEOUT, "the refusal", || async {
        state(&h, &session).await["choices"][0]["error"].is_string()
    })
    .await;

    let state = state(&h, &session).await;
    assert_eq!(
        state["choices"][0]["error"],
        "the agent no longer offers this option"
    );
    assert_eq!(state["mode"]["current_id"], "code");
    assert!(sent(&stub, "session/set_mode").is_empty());
    assert_eq!(sent(&stub, "session/set_config_option").len(), before);
}

#[tokio::test]
async fn a_mode_option_the_agent_reports_moves_the_shown_mode() {
    let (_dir, _stub, h, session) = started(json!({
        "modes": modes(),
        "config_options": [select("mode-id", "mode", "code", &["code", "ask"])],
        "prompts": [{"updates": [{
            "sessionUpdate": "config_option_update",
            "configOptions": [select("mode-id", "mode", "ask", &["code", "ask"])],
        }], "stop_reason": "end_turn"}],
    }))
    .await;

    assert_eq!(state(&h, &session).await["mode"]["current_id"], "ask");
}

#[tokio::test]
async fn a_boolean_option_is_listed_and_takes_a_boolean_value() {
    let (_dir, stub, h, session) = started(json!({
        "config_options": [
            {"id": "fast-id", "name": "Fast", "type": "boolean", "currentValue": false},
        ],
    }))
    .await;
    let held = state(&h, &session).await["config_options"][0].clone();
    assert_eq!(
        held["values"],
        json!([
            {"value": "true", "name": "On", "description": null},
            {"value": "false", "name": "Off", "description": null},
        ])
    );

    choose(&h, &session, json!("fast-id"), "true").await;
    eventually(TIMEOUT, "the confirmed value", || async {
        let state = state(&h, &session).await;
        value_of(&state, "fast-id") == "true" && state["choices"] == json!([])
    })
    .await;

    let call = stub.calls_of("session/set_config_option").pop().unwrap();
    assert_eq!(
        (&call["type"], &call["value"]),
        (&json!("boolean"), &json!(true))
    );
}

#[tokio::test]
async fn a_queued_value_the_option_no_longer_offers_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("go");
    let change = dir.path().join("change");
    let (_dir, stub, h, session) = started(json!({
        "prompts": [{"updates": [], "wait_for": marker, "stop_reason": "end_turn",
                     "updates_when": {"file": change, "updates": [{
                         "sessionUpdate": "config_option_update",
                         "configOptions": [{"id": "effort-id", "name": "effort-id",
                                            "type": "boolean", "currentValue": true}],
                     }]}}],
    }))
    .await;
    eventually(TIMEOUT, "the turn to start", || async {
        marker.with_extension("reached").exists()
    })
    .await;
    choose(&h, &session, json!("effort-id"), "high").await;
    let before = sent(&stub, "session/set_config_option").len();

    std::fs::write(&change, "").unwrap();
    eventually(TIMEOUT, "the option to change", || async {
        value_of(&state(&h, &session).await, "effort-id") == "true"
    })
    .await;
    std::fs::write(&marker, "").unwrap();
    eventually(TIMEOUT, "the refusal", || async {
        state(&h, &session).await["choices"][0]["error"].is_string()
    })
    .await;

    assert_eq!(
        state(&h, &session).await["choices"][0]["error"],
        "the agent no longer offers this value"
    );
    assert_eq!(sent(&stub, "session/set_config_option").len(), before);
}

#[tokio::test]
async fn a_queued_choice_is_refused_where_the_agent_dropped_every_option() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("go");
    let drop = dir.path().join("drop");
    let (_dir, stub, h, session) = started(json!({
        "prompts": [{"updates": [], "wait_for": marker, "stop_reason": "end_turn",
                     "updates_when": {"file": drop, "updates": [{
                         "sessionUpdate": "config_option_update", "configOptions": [],
                     }]}}],
    }))
    .await;
    eventually(TIMEOUT, "the turn to start", || async {
        marker.with_extension("reached").exists()
    })
    .await;
    choose(&h, &session, json!("effort-id"), "high").await;
    let before = sent(&stub, "session/set_config_option").len();

    std::fs::write(&drop, "").unwrap();
    eventually(TIMEOUT, "the options to go", || async {
        state(&h, &session).await["config_options"] == json!([])
    })
    .await;
    std::fs::write(&marker, "").unwrap();
    eventually(TIMEOUT, "the refusal", || async {
        state(&h, &session).await["choices"][0]["error"].is_string()
    })
    .await;

    assert_eq!(
        state(&h, &session).await["choices"][0]["error"],
        "the agent no longer offers this option"
    );
    assert_eq!(sent(&stub, "session/set_config_option").len(), before);
}
