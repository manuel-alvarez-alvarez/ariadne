//! The watchdog itself keeps the fixed recovery rules (042).
use super::common::{Harness, TIMEOUT, acp, eventually, harness};
use ariadne_core::models::ModelRank;
use ariadne_core::{AttentionReason, SessionStatus};
use ariadne_daemon::scheduler::{self, QUIET_RELAUNCH_SECS, SchedEvent};
use ariadne_store::AgentPin;
use serde_json::{Value, json};

async fn pass(tx: &tokio::sync::mpsc::UnboundedSender<SchedEvent>) {
    tx.send(SchedEvent::FullReconcile).unwrap();
    scheduler::flush_for_test(tx).await;
}

#[tokio::test]
async fn a_wedged_watchdog_is_relaunched_three_times_then_one_item() {
    let h = harness().await;
    let mut script = acp::script();
    script["stored_sessions"] = json!(["stub-session"]);
    script["prompts"] = json!([{"wait_for":h.at("release").display().to_string(),
        "updates":[],"stop_reason":"end_turn"}]);
    h.agent.reprogram(script);
    h.store
        .update_watchdog_setting(Some(true), Some("stub:test-model"), None)
        .await
        .unwrap();
    let session = h
        .launcher
        .spawn_watchdog_session(AgentPin {
            model: "stub:test-model".into(),
            effort: None,
        })
        .await
        .unwrap();
    h.launcher
        .acp
        .send_prompt(&session.id, "Hold this turn.".into())
        .unwrap();
    eventually(TIMEOUT, "the watchdog to enter its turn", async || {
        h.at("release.reached").exists()
    })
    .await;
    let tx = scheduler::start(h.store.clone(), h.launcher.clone(), false, h.timeouts);
    for _ in 0..3 {
        std::fs::remove_file(h.at("release.reached")).unwrap();
        h.launched_ago(&session, QUIET_RELAUNCH_SECS + 60).await;
        let before = h.launched_at(&session).await;
        pass(&tx).await;
        eventually(
            TIMEOUT,
            "the watchdog to resume its conversation",
            async || {
                let row = h.store.get_session(&session.id).await.unwrap();
                row.launched_at.is_some()
                    && row.launched_at != before
                    && h.agent_is_running(&row)
                    && h.at("release.reached").exists()
            },
        )
        .await;
        let row: Value = h.get("/v1/watchdog").await;
        assert_ne!(row["state"], "given_up");
    }
    h.launched_ago(&session, QUIET_RELAUNCH_SECS + 60).await;
    pass(&tx).await;
    let row: Value = h.get("/v1/watchdog").await;
    assert_eq!(row["state"], "given_up");
    assert!(!h.launcher.acp.is_running(&session.id));
    for _ in 0..2 {
        pass(&tx).await;
        let list: Value = h.get("/v1/attention").await;
        let items: Vec<_> = list["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|item| item["producer"] == "watchdog")
            .collect();
        assert_eq!(items.len(), 1, "{list}");
        assert!(
            items[0]["summary"]
                .as_str()
                .unwrap()
                .contains("three relaunches")
        );
    }
}

async fn exhaust(h: &Harness, session: &ariadne_store::AgentSession) {
    h.launcher.kill_session(&session.id).await.unwrap();
    h.store
        .set_session_status(&session.id, SessionStatus::Exited)
        .await
        .unwrap();
    h.store
        .set_session_attention(&session.id, AttentionReason::Exhausted)
        .await
        .unwrap();
}

#[tokio::test]
async fn an_exhausted_watchdog_moves_by_the_ladder_and_names_both_models() {
    let root = tempfile::tempdir().unwrap();
    let agent_dir = root.path().join("agent");
    let home = root.path().join("home");
    std::fs::create_dir_all(&agent_dir).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    let mut script = acp::script();
    script["prompts"] = json!([{"updates":[],"stop_reason":"end_turn"}]);
    let agent = acp::stub_acp_agent(&agent_dir, script);
    std::fs::write(home.join("config.toml"),format!(
        "auto_switch = true\n[[acp_agents]]\nid = \"codex-acp\"\ncommand = [{:?}]\n[[acp_agents]]\nid = \"claude-acp\"\ncommand = [{:?}]\n",agent.bin,agent.bin)).unwrap();
    let h = harness().home(home).discover_agents().await;
    acp::discovery_accepted(&h, &agent, "codex-acp").await;
    acp::discovery_accepted(&h, &agent, "claude-acp").await;
    h.store
        .set_model_ranks(&[
            ("codex-acp:old-model", Some(ModelRank::Balanced)),
            ("claude-acp:old-model", Some(ModelRank::Balanced)),
        ])
        .await
        .unwrap();
    h.store
        .update_watchdog_setting(Some(true), Some("codex-acp:old-model"), None)
        .await
        .unwrap();
    let session = h
        .launcher
        .spawn_watchdog_session(AgentPin {
            model: "codex-acp:old-model".into(),
            effort: None,
        })
        .await
        .unwrap();
    exhaust(&h, &session).await;
    let tx = scheduler::start(h.store.clone(), h.launcher.clone(), false, h.timeouts);
    pass(&tx).await;
    eventually(TIMEOUT, "the watchdog to switch models", async || {
        let row: Value = h.get("/v1/watchdog").await;
        row["state"] == "running"
    })
    .await;
    let row: Value = h.get("/v1/watchdog").await;
    assert_eq!(row["model"], "codex-acp:old-model");
    let current = h
        .store
        .get_session(row["session_id"].as_str().unwrap())
        .await
        .unwrap();
    assert_eq!(current.model, "claude-acp:old-model");
    let list: Value = h.get("/v1/attention").await;
    let items: Vec<_> = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["producer"] == "watchdog")
        .collect();
    assert_eq!(items.len(), 1, "{list}");
    let text = items[0]["summary"].as_str().unwrap();
    assert!(
        text.contains("codex-acp:old-model") && text.contains("claude-acp:old-model"),
        "{text}"
    );
}

async fn pending_pin_keeps_quiet_recovery(model: &str, effort: Option<&str>) {
    let h = harness().await;
    let mut script = acp::script();
    script["stored_sessions"] = json!(["stub-session"]);
    script["prompts"] = json!([{"wait_for":h.at("release").display().to_string(),
        "updates":[],"stop_reason":"end_turn"}]);
    h.agent.reprogram(script);
    h.store
        .update_watchdog_setting(Some(true), Some("stub:test-model"), None)
        .await
        .unwrap();
    let session = h
        .launcher
        .spawn_watchdog_session(AgentPin {
            model: "stub:test-model".into(),
            effort: None,
        })
        .await
        .unwrap();
    h.launcher
        .acp
        .send_prompt(&session.id, "Hold this turn.".into())
        .unwrap();
    eventually(TIMEOUT, "the watchdog to hold its turn", async || {
        h.at("release.reached").exists()
    })
    .await;
    h.store
        .update_watchdog_setting(None, Some(model), Some(effort))
        .await
        .unwrap();
    h.launched_ago(&session, QUIET_RELAUNCH_SECS + 60).await;
    let before = h.launched_at(&session).await;
    let tx = scheduler::start(h.store.clone(), h.launcher.clone(), false, h.timeouts);
    pass(&tx).await;
    let resumed = h.store.get_session(&session.id).await.unwrap();
    assert_ne!(
        resumed.launched_at, before,
        "a pending pin must not suppress a quiet relaunch"
    );
    assert_eq!(resumed.model, "stub:test-model");
    assert_eq!(resumed.effort, None);
}

#[tokio::test]
async fn a_pending_model_change_does_not_suspend_quiet_recovery() {
    pending_pin_keeps_quiet_recovery("stub:next-model", None).await;
}

#[tokio::test]
async fn a_pending_effort_change_does_not_suspend_quiet_recovery() {
    pending_pin_keeps_quiet_recovery("stub:test-model", Some("high")).await;
}

#[tokio::test]
async fn a_failed_watchdog_session_does_not_create_a_generic_incident() {
    use tracing_subscriber::layer::SubscriberExt;
    let h = harness().await;
    h.telemetry.capture_watchdog_logs(h.store.clone());
    tracing::subscriber::set_global_default(
        tracing_subscriber::registry().with(h.telemetry.log_layer()),
    )
    .unwrap();
    let mut script = acp::script();
    script["protocol_version"] = json!(2);
    h.agent.reprogram(script);
    h.store
        .update_watchdog_setting(Some(true), Some("stub:test-model"), None)
        .await
        .unwrap();
    let session = h
        .launcher
        .spawn_watchdog_session(AgentPin {
            model: "stub:test-model".into(),
            effort: None,
        })
        .await
        .unwrap();
    eventually(TIMEOUT, "watchdog failure", async || {
        !h.launcher.acp.is_running(&session.id)
    })
    .await;
    h.flush_telemetry().await;
    let logs: ariadne_api::logs::LogSnapshotResponse = h.get("/v1/logs?tail=1000").await;
    assert!(
        logs.lines
            .iter()
            .any(|line| line.message.contains("ACP agent failed")
                && line.target == "ariadne_daemon::watchdog")
    );
    assert!(
        h.store
            .watchdog_incidents(None, Some("log"), 100)
            .await
            .unwrap()
            .is_empty()
    );
}

/// An exhausted watchdog on `codex-acp`, with the agents in `others` beside it.
async fn exhausted_with_candidates(others: &[&str]) -> (Harness, String) {
    use super::common::next_event;
    use ariadne_api::stream::DomainEvent;
    let root = tempfile::tempdir().unwrap();
    let agent_dir = root.path().join("agent");
    let home = root.path().join("home");
    std::fs::create_dir_all(&agent_dir).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    let mut script = acp::script();
    script["prompts"] = json!([{"updates":[],"stop_reason":"end_turn"}]);
    let agent = acp::stub_acp_agent(&agent_dir, script);
    let mut config = String::from("auto_switch = true\n");
    let mut ids = vec!["codex-acp"];
    ids.extend(others);
    for id in &ids {
        config += &format!(
            "[[acp_agents]]\nid = \"{id}\"\ncommand = [{:?}]\n",
            agent.bin
        );
    }
    std::fs::write(home.join("config.toml"), config).unwrap();
    let h = harness().home(home).discover_agents().await;
    let mut ranks = vec![];
    for id in &ids {
        acp::discovery_accepted(&h, &agent, id).await;
        ranks.push((format!("{id}:old-model"), Some(ModelRank::Balanced)));
    }
    let ranks: Vec<(&str, Option<ModelRank>)> =
        ranks.iter().map(|(m, r)| (m.as_str(), *r)).collect();
    h.store.set_model_ranks(&ranks).await.unwrap();
    h.store
        .update_watchdog_setting(Some(true), Some("codex-acp:old-model"), None)
        .await
        .unwrap();
    let session = h
        .launcher
        .spawn_watchdog_session(AgentPin {
            model: "codex-acp:old-model".into(),
            effort: None,
        })
        .await
        .unwrap();
    let mut events = h.bus.subscribe();
    exhaust(&h, &session).await;
    let tx = scheduler::start(h.store.clone(), h.launcher.clone(), false, h.timeouts);
    pass(&tx).await;
    next_event(
        &mut events,
        |e| matches!(&e.event, DomainEvent::WatchdogUpdated(dto) if dto.state == "exhausted"),
    )
    .await;
    let row: Value = h.get("/v1/watchdog").await;
    assert_eq!(row["state"], "exhausted", "{row}");
    (h, session.id)
}

#[tokio::test]
async fn an_exhausted_watchdog_with_only_unsupported_candidates_gives_one_item() {
    let (h, id) = exhausted_with_candidates(&["unsupported-acp"]).await;
    let session = h.store.get_session(&id).await.unwrap();
    assert_eq!(session.model, "codex-acp:old-model");
    let list: Value = h.get("/v1/attention").await;
    let items: Vec<_> = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["id"] == "watchdog:session")
        .collect();
    assert_eq!(items.len(), 1, "{list}");
    assert!(
        items[0]["summary"]
            .as_str()
            .unwrap()
            .contains("codex-acp:old-model"),
        "{list}"
    );
}

#[tokio::test]
async fn an_exhausted_watchdog_with_no_candidate_gives_one_item() {
    let (h, _) = exhausted_with_candidates(&[]).await;
    let list: Value = h.get("/v1/attention").await;
    let count = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["id"] == "watchdog:session")
        .count();
    assert_eq!(count, 1, "{list}");
}
