//! The watchdog tool boundary, through the real ACP transport (042).
use super::common::{Harness, TIMEOUT, eventually, harness};
use serde_json::{Value, json};

fn permission(call: Value) -> Value {
    json!({"permission": {"toolCall": call, "options": [
        {"optionId":"allow", "name":"Allow", "kind":"allow_once"},
        {"optionId":"deny", "name":"Deny", "kind":"reject_once"}
    ]}})
}

async fn launched(h: &Harness) -> ariadne_store::AgentSession {
    h.launcher
        .spawn_watchdog_session(ariadne_store::AgentPin {
            model: "stub:test-model".into(),
            effort: None,
        })
        .await
        .unwrap()
}

async fn answered(h: &Harness, session: &ariadne_store::AgentSession, number: usize) -> Value {
    eventually(TIMEOUT, "the watchdog policy request", || async {
        h.store
            .count_session_events(&session.id, "permission_request")
            .await
            .unwrap()
            >= number as u64
    })
    .await;
    let requests = h.store.list_session_events(&session.id).await.unwrap();
    let request = requests
        .iter()
        .filter(|event| event.kind == "permission_request")
        .nth(number - 1)
        .unwrap();
    let payload: Value = serde_json::from_str(&request.payload).unwrap();
    assert_eq!(payload["decided_by"], "watchdog_policy");
    assert_eq!(payload["waiting"], false);
    eventually(TIMEOUT, "the watchdog policy answer", || async {
        h.agent.messages().iter().any(|message| {
            message["id"] == format!("permission-{number}") && message.get("result").is_some()
        })
    })
    .await;
    h.agent
        .messages()
        .into_iter()
        .find(|message| {
            message["id"] == format!("permission-{number}") && message.get("result").is_some()
        })
        .unwrap()["result"]["outcome"]
        .clone()
}

#[tokio::test]
async fn the_watchdog_may_read_and_call_ariadne_and_nothing_else() {
    let h = harness().await;
    let calls = [
        (
            json!({"toolCallId":"read", "kind":"read", "title":"Read"}),
            "allow",
        ),
        (
            json!({"toolCallId":"mcp", "kind":"other", "title":"mcp__ariadne__get_task"}),
            "allow",
        ),
        (
            json!({"toolCallId":"write", "kind":"edit", "title":"Write"}),
            "deny",
        ),
        (
            json!({"toolCallId":"shell", "kind":"execute", "title":"Bash"}),
            "deny",
        ),
        (
            json!({"toolCallId":"other", "kind":"other", "title":"mcp__other__get_task"}),
            "deny",
        ),
    ];
    let mut script = super::common::acp::script();
    script["prompts"] = Value::Array(
        calls
            .iter()
            .map(|(call, _)| permission(call.clone()))
            .collect(),
    );
    h.agent.reprogram(script);
    let session = launched(&h).await;
    for (index, (_, expected)) in calls.iter().enumerate() {
        h.launcher
            .acp
            .send_prompt(&session.id, "Check the tool.".into())
            .unwrap();
        assert_eq!(
            answered(&h, &session, index + 1).await,
            json!({"outcome":"selected", "optionId":expected})
        );
    }
    let row = h.store.get_session(&session.id).await.unwrap();
    assert!(row.attention_reason.is_none());
}

#[tokio::test]
async fn a_read_outside_the_home_and_the_repositories_is_rejected() {
    let h = harness().await;
    let outside = tempfile::tempdir().unwrap();
    let home = h.launcher.cfg.root.join("watchdog");
    std::fs::create_dir_all(&home).unwrap();
    std::os::unix::fs::symlink(outside.path(), home.join("escape")).unwrap();
    let calls = [
        json!({"toolCallId":"outside", "kind":"read", "title":"Read", "rawInput":{"file_path":outside.path()}}),
        json!({"toolCallId":"search", "kind":"search", "title":"Search", "rawInput":{"path":"escape"}}),
        json!({"toolCallId":"parent", "kind":"read", "title":"Read", "rawInput":{"path":"../.."}}),
        json!({"toolCallId":"locations", "kind":"read", "title":"Read", "locations":[{"path":home},{"path":outside.path()}]}),
    ];
    let mut script = super::common::acp::script();
    script["prompts"] = Value::Array(calls.into_iter().map(permission).collect());
    h.agent.reprogram(script);
    let session = launched(&h).await;
    for number in 1..=4 {
        h.launcher
            .acp
            .send_prompt(&session.id, "Check the path.".into())
            .unwrap();
        assert_eq!(
            answered(&h, &session, number).await,
            json!({"outcome":"selected", "optionId":"deny"})
        );
    }
}

#[tokio::test]
async fn a_client_that_runs_a_command_without_asking_ends_the_watchdog() {
    let h = harness().await;
    let mut script = super::common::acp::script();
    script["prompts"] = json!([{"updates":[{"sessionUpdate":"tool_call", "toolCallId":"run", "title":"Bash", "kind":"execute", "status":"in_progress"}]}]);
    h.agent.reprogram(script);
    let session = launched(&h).await;
    h.launcher
        .acp
        .send_prompt(&session.id, "Check the agent.".into())
        .unwrap();
    eventually(TIMEOUT, "the forbidden client to stop", || async {
        !h.launcher.acp.is_running(&session.id)
    })
    .await;
    h.launcher.acp.kill_and_wait(&session.id).await;
    assert!(
        !h.agent.process_is_alive(),
        "the forbidden client was reaped"
    );
    let event = h
        .store
        .list_session_events(&session.id)
        .await
        .unwrap()
        .into_iter()
        .find(|event| event.kind == "watchdog_policy_violation")
        .unwrap();
    let payload: Value = serde_json::from_str(&event.payload).unwrap();
    assert_eq!(payload["agent"], "stub");
    assert_eq!(payload["tool"], "Bash");
    assert!(
        payload["launch_id"]
            .as_str()
            .is_some_and(|id| !id.is_empty())
    );
}

#[tokio::test]
async fn a_codex_command_in_the_read_only_sandbox_does_not_end_the_watchdog() {
    let h = harness().second_agent_as("codex-acp").await;
    let mut script = super::common::acp::script();
    script["prompts"] = json!([{"updates":[
        {"sessionUpdate":"tool_call", "toolCallId":"run", "title":"shell", "kind":"execute", "status":"in_progress"},
        {"sessionUpdate":"tool_call_update", "toolCallId":"run", "status":"completed"}
    ]}]);
    h.agent.reprogram(script);
    let session = h
        .launcher
        .spawn_watchdog_session(ariadne_store::AgentPin {
            model: "codex-acp:test-model".into(),
            effort: None,
        })
        .await
        .unwrap();
    h.launcher
        .acp
        .send_prompt(&session.id, "Read the files.".into())
        .unwrap();
    eventually(TIMEOUT, "the sandbox command turn to end", || async {
        h.store
            .count_session_events(&session.id, "post_tool_use")
            .await
            .unwrap()
            == 1
            && h.session_status(&session).await == ariadne_core::SessionStatus::Idle
    })
    .await;
    assert!(h.launcher.acp.is_running(&session.id));
    assert_eq!(
        h.agent.codex_modes_for(&session.id),
        [Some("read-only".into())]
    );
    assert_eq!(
        h.store
            .count_session_events(&session.id, "watchdog_policy_violation")
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn a_read_of_a_registered_repository_or_worktree_is_allowed() {
    let h = harness().await;
    let cast = h.cast().await;
    let worktree = tempfile::tempdir().unwrap();
    h.store
        .create_session(ariadne_store::NewSession {
            goal_id: Some(cast.goal.id.clone()),
            task_id: Some(cast.task.id.clone()),
            seat: Some(ariadne_core::Seat::Agent),
            task_agent_id: None,
            model: "stub:test-model".into(),
            effort: None,
            worktree_path: Some(worktree.path().display().to_string()),
            pull_request_id: None,
        })
        .await
        .unwrap();
    let mut script = super::common::acp::script();
    script["prompts"] = json!([
        permission(
            json!({"toolCallId":"repo", "kind":"read", "title":"Read", "rawInput":{"file_path":cast.repo.path}})
        ),
        permission(
            json!({"toolCallId":"worktree", "kind":"search", "title":"Search", "rawInput":{"path":worktree.path()}})
        ),
    ]);
    h.agent.reprogram(script);
    let session = launched(&h).await;
    for number in 1..=2 {
        h.launcher
            .acp
            .send_prompt(&session.id, "Read the checkout.".into())
            .unwrap();
        assert_eq!(
            answered(&h, &session, number).await,
            json!({"outcome":"selected", "optionId":"allow"})
        );
    }
}

#[tokio::test]
async fn a_read_without_a_permission_request_does_not_end_the_watchdog() {
    let h = harness().await;
    let outside = tempfile::tempdir().unwrap();
    let mut script = super::common::acp::script();
    script["prompts"] = json!([{"updates":[
        {"sessionUpdate":"tool_call", "toolCallId":"read", "title":"Read", "kind":"read", "status":"in_progress", "rawInput":{"path":outside.path()}},
        {"sessionUpdate":"tool_call_update", "toolCallId":"read", "status":"completed"}
    ]}]);
    h.agent.reprogram(script);
    let session = launched(&h).await;
    h.launcher
        .acp
        .send_prompt(&session.id, "Read the files.".into())
        .unwrap();
    eventually(TIMEOUT, "the unasked read turn to end", || async {
        h.store
            .count_session_events(&session.id, "post_tool_use")
            .await
            .unwrap()
            == 1
            && h.session_status(&session).await == ariadne_core::SessionStatus::Idle
    })
    .await;
    assert!(h.launcher.acp.is_running(&session.id));
    assert_eq!(
        h.store
            .count_session_events(&session.id, "watchdog_policy_violation")
            .await
            .unwrap(),
        0
    );
}
