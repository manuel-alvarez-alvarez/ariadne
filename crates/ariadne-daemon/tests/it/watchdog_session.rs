//! Watchdog session lifecycle (042).
use super::common::{Harness, QUIET, TIMEOUT, eventually, harness};
use ariadne_core::{Seat, SessionStatus};
use ariadne_daemon::scheduler::{self, SchedEvent};
use ariadne_store::{AgentPin, AgentSession, SessionFilter};
use serde_json::{Value, json};

async fn reconcile(h: &Harness) {
    h.sched
        .as_ref()
        .unwrap()
        .send(SchedEvent::FullReconcile)
        .unwrap();
    h.flush_scheduler().await;
}
async fn enable(h: &Harness) -> AgentSession {
    h.store
        .update_watchdog_setting(Some(true), Some("stub:test-model"), None)
        .await
        .unwrap();
    reconcile(h).await;
    current(h).await
}
async fn current(h: &Harness) -> AgentSession {
    let row: Value = h.get("/v1/watchdog").await;
    h.store
        .get_session(row["session_id"].as_str().expect("a live watchdog"))
        .await
        .unwrap()
}
async fn ready(h: &Harness, session: &AgentSession) {
    eventually(TIMEOUT, "the watchdog to finish startup", async || {
        h.store
            .get_session(&session.id)
            .await
            .unwrap()
            .internal_session_id
            .is_some()
            && h.agent_is_running(session)
    })
    .await;
}

#[tokio::test]
async fn an_idle_watchdog_at_the_context_limit_is_renewed() {
    use super::common::next_event;
    use ariadne_api::stream::DomainEvent;
    let h = harness().scheduler().await;
    let mut events = h.bus.subscribe();
    let first = enable(&h).await;
    ready(&h, &first).await;
    let first = h.store.get_session(&first.id).await.unwrap();
    h.store
        .set_session_context_window(&first.id, first.launch_id.as_deref().unwrap(), 70, 100)
        .await
        .unwrap();
    reconcile(&h).await;
    let next = current(&h).await;
    assert_ne!(next.id, first.id);
    assert_eq!(
        h.store.get_session(&first.id).await.unwrap().status(),
        SessionStatus::Exited
    );
    next_event(&mut events, |e| matches!(&e.event, DomainEvent::WatchdogUpdated(dto) if dto.session_id.as_deref() == Some(next.id.as_str()))).await;
}

#[tokio::test]
async fn an_interrupted_renewal_retires_the_live_row_before_replacement() {
    let h = harness().scheduler().await;
    let first = enable(&h).await;
    ready(&h, &first).await;
    h.store
        .create_event(ariadne_store::NewAgentEvent {
            session_id: Some(first.id.clone()),
            task_id: None,
            kind: "watchdog.renewed".into(),
            payload: json!({}),
        })
        .await
        .unwrap();
    reconcile(&h).await;
    let next = current(&h).await;
    assert_ne!(next.id, first.id);
    assert_eq!(
        h.store.get_session(&first.id).await.unwrap().status(),
        SessionStatus::Exited
    );
    assert!(!h.agent_is_running(&first));
}

#[tokio::test]
async fn a_watchdog_in_a_turn_is_not_renewed() {
    let h = harness().scheduler().await;
    let release = h.dir.path().join("release-renewal");
    let reached = h.dir.path().join("release-renewal.reached");
    let mut script = super::common::acp::script();
    script["prompts"] = json!([{"updates":[],"wait_for":release}]);
    h.agent.reprogram(script);
    let first = enable(&h).await;
    ready(&h, &first).await;
    h.launcher
        .acp
        .send_prompt(&first.id, "Check incidents".into())
        .unwrap();
    eventually(TIMEOUT, "the held turn", async || reached.exists()).await;
    let first = h.store.get_session(&first.id).await.unwrap();
    h.store
        .set_session_context_window(&first.id, first.launch_id.as_deref().unwrap(), 70, 100)
        .await
        .unwrap();
    reconcile(&h).await;
    assert_eq!(current(&h).await.id, first.id);
    std::fs::write(release, "").unwrap();
    eventually(TIMEOUT, "renewal after the turn", async || {
        let row: Value = h.get("/v1/watchdog").await;
        row["session_id"].as_str().is_some_and(|id| id != first.id)
    })
    .await;
}

#[tokio::test]
async fn a_new_session_gets_the_notes_and_open_incidents() {
    let h = harness().scheduler().await;
    let mut script = super::common::acp::script();
    script["prompts"] = json!([{"updates":[]}]);
    h.agent.reprogram(script);
    h.store
        .write_watchdog_notes("Remember this", "user")
        .await
        .unwrap();
    h.store
        .update_watchdog_setting(Some(true), Some("stub:test-model"), None)
        .await
        .unwrap();
    let incident = h
        .store
        .observe_watchdog_incident(
            "forge_fetch_failed",
            &json!({"type":"repository","id":"repo","label":"Repository"}),
            "repo",
            &json!({"error":"offline"}),
        )
        .await
        .unwrap()
        .unwrap();
    reconcile(&h).await;
    let session = current(&h).await;
    eventually(TIMEOUT, "the first prompt", async || {
        !h.agent.prompts_for(&session.id).is_empty()
    })
    .await;
    let prompt = &h.agent.prompts_for(&session.id)[0];
    assert!(prompt.contains("Remember this"));
    assert!(prompt.contains(&incident.id));
    assert_eq!(prompt.matches(&incident.id).count(), 1);
    assert!(prompt.contains("<<<untrusted>>>"));
}

/// A pass that read the switch as off can still run when the user enables
/// the watchdog. It closes no incident of the new setting, so the first
/// prompt of the new session carries it.
#[tokio::test]
async fn a_stale_switch_off_pass_keeps_a_new_incident_for_the_first_prompt() {
    let h = harness().scheduler().await;
    let mut script = super::common::acp::script();
    script["prompts"] = json!([{"updates":[]}]);
    h.agent.reprogram(script);
    reconcile(&h).await;
    // The pass reads the switch, then waits for this lock before it acts.
    let held = h.store.lock_watchdog_setting().await;
    h.sched
        .as_ref()
        .unwrap()
        .send(SchedEvent::FullReconcile)
        .unwrap();
    let mut passed = std::pin::pin!(h.flush_scheduler());
    assert!(tokio::time::timeout(QUIET, &mut passed).await.is_err());
    h.store
        .update_watchdog_setting(Some(true), Some("stub:test-model"), None)
        .await
        .unwrap();
    let incident = h
        .store
        .observe_watchdog_incident(
            "forge_fetch_failed",
            &json!({"type":"repository","id":"repo","label":"Repository"}),
            "repo",
            &json!({"error":"offline"}),
        )
        .await
        .unwrap()
        .unwrap();
    drop(held);
    passed.await;
    let row = h.store.watchdog_incident(&incident.id).await.unwrap();
    assert_eq!(row.close_reason, None);
    reconcile(&h).await;
    let session = current(&h).await;
    eventually(TIMEOUT, "the first prompt", async || {
        !h.agent.prompts_for(&session.id).is_empty()
    })
    .await;
    assert!(h.agent.prompts_for(&session.id)[0].contains(&incident.id));
}

#[tokio::test]
async fn renewal_delivers_twenty_one_open_incidents_once_in_batches() {
    let h = harness().scheduler().await;
    let release = h.dir.path().join("release-handoff");
    let reached = h.dir.path().join("release-handoff.reached");
    let mut script = super::common::acp::script();
    script["prompts"] = json!([{"updates":[],"wait_for":release}]);
    h.agent.reprogram(script);
    let first = enable(&h).await;
    ready(&h, &first).await;
    h.launcher
        .acp
        .send_prompt(&first.id, "Check incidents".into())
        .unwrap();
    eventually(TIMEOUT, "the held turn", async || reached.exists()).await;
    let mut ids = Vec::new();
    for i in 0..21 {
        let row = h
            .store
            .observe_watchdog_incident(
                "log",
                &json!({"type":"location","id":i.to_string()}),
                &format!("handoff:{i}"),
                &json!({"text":"incident"}),
            )
            .await
            .unwrap()
            .unwrap();
        ids.push(row.id);
    }
    let told = h
        .store
        .observe_watchdog_incident(
            "log",
            &json!({"type":"location","id":"previous"}),
            "handoff:previous",
            &json!({"text":"previous incident"}),
        )
        .await
        .unwrap()
        .unwrap();
    h.store
        .tell_watchdog_incidents(std::slice::from_ref(&told.id))
        .await
        .unwrap();
    let first = h.store.get_session(&first.id).await.unwrap();
    h.store
        .set_session_context_window(&first.id, first.launch_id.as_deref().unwrap(), 70, 100)
        .await
        .unwrap();
    std::fs::write(release, "").unwrap();
    eventually(
        TIMEOUT,
        "the replacement and incident delivery",
        async || {
            let row: Value = h.get("/v1/watchdog").await;
            row["session_id"].as_str().is_some_and(|id| id != first.id)
                && h.store
                    .watchdog_incidents(Some("open"), None, i64::MAX)
                    .await
                    .unwrap()
                    .is_empty()
        },
    )
    .await;
    let next = current(&h).await;
    let prompts = h.agent.prompts_for(&next.id);
    assert_eq!(prompts[0].matches(&told.id).count(), 1);
    assert_eq!(
        h.store.watchdog_incident(&told.id).await.unwrap().state,
        "told"
    );
    assert_eq!(prompts.len(), 2);
    assert_eq!(
        ids.iter()
            .filter(|id| prompts[0].contains(id.as_str()))
            .count(),
        20
    );
    for id in ids {
        assert_eq!(
            prompts
                .iter()
                .map(|p| p.matches(&id).count())
                .sum::<usize>(),
            1,
            "{id}"
        );
    }
}

#[tokio::test]
async fn a_watchdog_with_no_window_size_is_renewed_after_a_hundred_turns() {
    let h = harness().scheduler().await;
    let mut script = super::common::acp::script();
    script["prompts"] = json!([{"updates":[]}]);
    h.agent.reprogram(script);
    let first = enable(&h).await;
    ready(&h, &first).await;
    let first = h.store.get_session(&first.id).await.unwrap();
    for _ in 0..100 {
        h.store
            .create_event(ariadne_store::NewAgentEvent {
                session_id: Some(first.id.clone()),
                task_id: None,
                kind: "user_prompt_submit".into(),
                payload: json!({"launch_id": first.launch_id}),
            })
            .await
            .unwrap();
    }
    reconcile(&h).await;
    let row: Value = h.get("/v1/watchdog").await;
    assert!(
        row["session_id"].as_str().is_some_and(|id| id != first.id),
        "{row}"
    );
}

#[tokio::test]
async fn a_user_edit_of_the_notes_is_told_once() {
    let h = harness().scheduler().await;
    let mut script = super::common::acp::script();
    script["prompts"] = json!([{"updates":[]}]);
    h.agent.reprogram(script);
    let session = enable(&h).await;
    ready(&h, &session).await;
    h.json::<Value>(
        super::common::put_json("/v1/watchdog/notes", json!({"body":"Remember"})),
        axum::http::StatusCode::OK,
    )
    .await;
    h.store
        .write_watchdog_notes("Watchdog replacement", "watchdog")
        .await
        .unwrap();
    for key in ["first", "second"] {
        h.store
            .observe_watchdog_incident(
                "log",
                &json!({"type":"location","id":key}),
                key,
                &json!({"text":key}),
            )
            .await
            .unwrap();
        reconcile(&h).await;
        eventually(TIMEOUT, "the incident delivery", async || {
            h.store
                .watchdog_incidents(Some("open"), None, i64::MAX)
                .await
                .unwrap()
                .is_empty()
        })
        .await;
    }
    assert_eq!(
        h.agent
            .prompts_for(&session.id)
            .iter()
            .filter(|p| p.contains("The user changed the notes."))
            .count(),
        1
    );
}

#[tokio::test]
async fn turning_the_switch_on_starts_one_session_with_no_goal_or_task() {
    let h = harness().scheduler().await;
    h.store
        .update_watchdog_setting(Some(true), Some("stub:test-model"), None)
        .await
        .unwrap();
    h.sched
        .as_ref()
        .unwrap()
        .send(ariadne_daemon::scheduler::SchedEvent::FullReconcile)
        .unwrap();
    h.flush_scheduler().await;
    let row: Value = h.get("/v1/watchdog").await;
    let id = row["session_id"]
        .as_str()
        .expect("the watchdog session runs");
    let session = h.store.get_session(id).await.unwrap();
    assert_eq!(session.seat.as_deref(), Some("watchdog"));
    assert!(session.goal_id.is_none());
    assert!(session.task_id.is_none());
    assert!(session.pull_request_id.is_none());
    assert!(session.worktree_path.is_none());
    assert!(h.agent_is_running(&session));
    h.sched
        .as_ref()
        .unwrap()
        .send(ariadne_daemon::scheduler::SchedEvent::FullReconcile)
        .unwrap();
    h.flush_scheduler().await;
    let again: Value = h.get("/v1/watchdog").await;
    assert_eq!(again["session_id"], id);
}

#[tokio::test]
async fn a_daemon_start_starts_the_watchdog_session() {
    let h = harness().await;
    h.store
        .update_watchdog_setting(Some(true), Some("stub:test-model"), None)
        .await
        .unwrap();
    let sched = scheduler::start(h.store.clone(), h.launcher.clone(), false, h.timeouts);
    scheduler::flush_for_test(&sched).await;
    let session = current(&h).await;
    assert!(h.agent_is_running(&session));
    assert_eq!(session.seat(), Some(Seat::Watchdog));
}

#[tokio::test]
async fn a_watchdog_whose_agent_went_away_is_resumed_in_its_row() {
    let h = harness().scheduler().await;
    let first = enable(&h).await;
    ready(&h, &first).await;
    h.launcher.acp.kill_and_wait(&first.id).await;
    reconcile(&h).await;
    let resumed = current(&h).await;
    ready(&h, &resumed).await;
    assert_eq!(resumed.id, first.id);
    assert_ne!(resumed.launch_id, first.launch_id);
    assert_eq!(
        h.launch_file(&resumed.id).unwrap().resume_session_id,
        Some("stub-session".into())
    );
}

#[tokio::test]
async fn a_daemon_restart_resumes_the_stored_watchdog_conversation() {
    let h = harness().await;
    h.store
        .update_watchdog_setting(Some(true), Some("stub:test-model"), None)
        .await
        .unwrap();
    let first = h
        .launcher
        .spawn_watchdog_session(AgentPin {
            model: "stub:test-model".into(),
            effort: None,
        })
        .await
        .unwrap();
    ready(&h, &first).await;
    h.launcher.acp.kill_and_wait(&first.id).await;
    let sched = scheduler::start(h.store.clone(), h.launcher.clone(), false, h.timeouts);
    scheduler::flush_for_test(&sched).await;
    let resumed = current(&h).await;
    ready(&h, &resumed).await;
    assert_eq!(resumed.id, first.id);
    assert_eq!(
        h.launch_file(&resumed.id).unwrap().resume_session_id,
        Some("stub-session".into())
    );
}

#[tokio::test]
async fn the_session_works_in_its_own_directory_on_the_setting_model() {
    let h = harness().scheduler().await;
    let session = enable(&h).await;
    ready(&h, &session).await;
    let calls = h.agent.calls_of("session/new");
    assert_eq!(
        calls.last().unwrap()["cwd"],
        h.launcher.cfg.root.join("watchdog").to_str().unwrap()
    );
    let launch = h.launch_file(&session.id).unwrap();
    assert_eq!(launch.model, "test-model");
    assert_eq!(launch.effort, None);
    let env = &launch.mcp_servers[0].env;
    assert!(
        env.iter()
            .any(|e| e.name == "ARIADNE_SEAT" && e.value == "watchdog")
    );
    assert!(!env.iter().any(|e| matches!(
        e.name.as_str(),
        "ARIADNE_GOAL_ID" | "ARIADNE_TASK_ID" | "ARIADNE_PULL_REQUEST_ID"
    )));
}

#[tokio::test]
async fn a_model_change_switches_the_live_session() {
    let h = harness().scheduler().await;
    let first = enable(&h).await;
    ready(&h, &first).await;
    h.store
        .update_watchdog_setting(None, Some("stub:next-model"), Some(Some("high")))
        .await
        .unwrap();
    reconcile(&h).await;
    let next = current(&h).await;
    assert_eq!(next.model, "stub:next-model");
    assert_eq!(next.effort.as_deref(), Some("high"));
    assert_eq!(
        h.store
            .list_sessions(SessionFilter {
                live_only: true,
                ..Default::default()
            })
            .await
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn an_idle_watchdog_is_never_nudged() {
    let h = harness().scheduler().await;
    let first = enable(&h).await;
    ready(&h, &first).await;
    h.launched_ago(&first, 3600).await;
    h.idle_for(&first, 3600).await;
    let prompts = h.agent.prompts_for(&first.id);
    reconcile(&h).await;
    let after = current(&h).await;
    assert_eq!(after.launch_id, first.launch_id);
    assert!(after.attention_reason.is_none());
    assert_eq!(h.agent.prompts_for(&first.id), prompts);
    let attention: Value = h.get("/v1/attention").await;
    assert!(attention["items"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn turning_the_switch_off_closes_each_incident_as_switched_off_and_keeps_its_disposition() {
    let h = harness().scheduler().await;
    let session = enable(&h).await;
    let incident = h
        .store
        .observe_watchdog_incident(
            "forge_fetch_failed",
            &json!({"type":"repository","id":"repo","label":"repo"}),
            "fold",
            &json!({}),
        )
        .await
        .unwrap()
        .unwrap();
    h.store
        .decide_watchdog_incident(&incident.id, "handled", None, None)
        .await
        .unwrap();
    h.store
        .update_watchdog_setting(Some(false), None, None)
        .await
        .unwrap();
    reconcile(&h).await;
    assert!(!h.agent_is_running(&session));
    assert_eq!(
        h.store.get_session(&session.id).await.unwrap().status(),
        SessionStatus::Exited
    );
    let row: Value = h.get("/v1/watchdog").await;
    assert_eq!(row["state"], "off");
    assert_eq!(row["session_id"], Value::Null);
    let closed = h.store.watchdog_incident(&incident.id).await.unwrap();
    assert_eq!(closed.state, "closed");
    assert_eq!(closed.close_reason.as_deref(), Some("switched_off"));
    assert_eq!(closed.disposition.as_deref(), Some("handled"));
}

#[tokio::test]
async fn a_start_and_an_end_publish_watchdog_updated() {
    use super::common::next_event;
    use ariadne_api::stream::DomainEvent;
    let h = harness().scheduler().await;
    let mut events = h.bus.subscribe();
    let session = enable(&h).await;
    next_event(&mut events, |e| matches!(&e.event, DomainEvent::WatchdogUpdated(dto) if dto.session_id.as_deref() == Some(session.id.as_str()))).await;
    h.store
        .update_watchdog_setting(Some(false), None, None)
        .await
        .unwrap();
    reconcile(&h).await;
    next_event(&mut events, |e| matches!(&e.event, DomainEvent::WatchdogUpdated(dto) if dto.state == "off" && dto.session_id.is_none())).await;
}

#[tokio::test]
async fn turning_the_switch_off_and_on_starts_on_the_users_pin_again() {
    let h = harness().scheduler().await;
    let first = enable(&h).await;
    ready(&h, &first).await;
    h.store
        .create_event(ariadne_store::NewAgentEvent {
            session_id: Some(first.id.clone()),
            task_id: None,
            kind: "watchdog.given_up".into(),
            payload: json!({"reason":"The watchdog cannot start.","launch_id":first.launch_id}),
        })
        .await
        .unwrap();
    h.launcher.kill_session(&first.id).await.unwrap();
    reconcile(&h).await;
    let given_up: Value = h.get("/v1/watchdog").await;
    assert_eq!(given_up["state"], "given_up");
    h.store
        .update_watchdog_setting(Some(false), None, None)
        .await
        .unwrap();
    reconcile(&h).await;
    h.store
        .update_watchdog_setting(Some(true), None, None)
        .await
        .unwrap();
    reconcile(&h).await;
    let next = current(&h).await;
    assert_ne!(next.id, first.id);
    let obsolete = h
        .launcher
        .revive_session(&first.id, None)
        .await
        .unwrap_err();
    assert!(obsolete.to_string().contains("newer watchdog"));
    assert_eq!(next.model, "stub:test-model");
    assert!(h.agent_is_running(&next));
    let attention: Value = h.get("/v1/attention").await;
    assert!(
        !attention["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["id"] == "watchdog:session")
    );
}

#[tokio::test]
async fn an_effort_change_switches_the_live_session_between_turns() {
    let h = harness().scheduler().await;
    let first = enable(&h).await;
    ready(&h, &first).await;
    h.store
        .update_watchdog_setting(None, None, Some(Some("high")))
        .await
        .unwrap();
    reconcile(&h).await;
    let next = current(&h).await;
    assert_eq!(next.model, "stub:test-model");
    assert_eq!(next.effort.as_deref(), Some("high"));
    assert!(
        h.agent
            .calls_of("session/set_config_option")
            .iter()
            .any(|p| p["value"] == "high")
    );
}

#[tokio::test]
async fn a_model_change_waits_for_the_running_turn_to_end() {
    let h = harness().scheduler().await;
    let release = h.dir.path().join("release-watchdog");
    let reached = h.dir.path().join("release-watchdog.reached");
    let mut script = super::common::acp::script();
    script["prompts"] = json!([{"updates":[],"wait_for":release}]);
    h.agent.reprogram(script);
    let first = enable(&h).await;
    ready(&h, &first).await;
    h.launcher
        .acp
        .send_prompt(&first.id, "Read the current state.".into())
        .unwrap();
    eventually(TIMEOUT, "the watchdog to enter its held turn", async || {
        reached.exists()
    })
    .await;
    h.store
        .update_watchdog_setting(None, Some("stub:next-model"), None)
        .await
        .unwrap();
    reconcile(&h).await;
    assert_eq!(current(&h).await.model, "stub:test-model");
    std::fs::write(&release, "go").unwrap();
    eventually(TIMEOUT, "the watchdog to move to the new pin", async || {
        h.store.get_session(&first.id).await.unwrap().model == "stub:next-model"
    })
    .await;
}

#[tokio::test]
async fn concurrent_watchdog_launches_start_one_agent() {
    let h = harness().await;
    let pin = AgentPin {
        model: "stub:test-model".into(),
        effort: None,
    };
    let (a, b) = tokio::join!(
        h.launcher.spawn_watchdog_session(pin.clone()),
        h.launcher.spawn_watchdog_session(pin)
    );
    assert_ne!(a.is_ok(), b.is_ok());
    let rows = h
        .store
        .list_sessions(SessionFilter::default())
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert!(h.agent_is_running(&rows[0]));
}

#[tokio::test]
async fn a_watchdog_that_cannot_start_gives_one_item_after_three_attempts() {
    use super::common::next_event;
    use ariadne_api::stream::DomainEvent;
    let h = harness().cannot_spawn().scheduler().await;
    let mut events = h.bus.subscribe();
    h.store
        .update_watchdog_setting(Some(true), Some("stub:test-model"), None)
        .await
        .unwrap();
    for _ in 0..5 {
        reconcile(&h).await;
    }
    next_event(
        &mut events,
        |e| matches!(&e.event, DomainEvent::WatchdogUpdated(dto) if dto.state == "given_up"),
    )
    .await;
    let rows = h
        .store
        .list_sessions(SessionFilter::default())
        .await
        .unwrap();
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().all(|s| s.status() == SessionStatus::Exited));
    let row: Value = h.get("/v1/watchdog").await;
    assert_eq!(row["state"], "given_up");
    let attention: Value = h.get("/v1/attention").await;
    let items: Vec<_> = attention["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["id"] == "watchdog:session")
        .collect();
    assert_eq!(items.len(), 1);
    assert!(
        items[0]["summary"]
            .as_str()
            .unwrap()
            .contains("cannot start")
    );
}

#[tokio::test]
async fn a_console_resume_without_a_conversation_starts_a_fresh_agent_in_the_same_row() {
    let h = harness().await;
    h.store
        .update_watchdog_setting(Some(true), Some("stub:test-model"), None)
        .await
        .unwrap();
    let row = h
        .store
        .create_session(ariadne_store::NewSession {
            goal_id: None,
            task_id: None,
            seat: Some(Seat::Watchdog),
            task_agent_id: None,
            model: "stub:test-model".into(),
            effort: None,
            worktree_path: None,
            pull_request_id: None,
        })
        .await
        .unwrap();
    h.store
        .set_session_status(&row.id, SessionStatus::Exited)
        .await
        .unwrap();
    h.store
        .create_event(ariadne_store::NewAgentEvent {
            session_id: Some(row.id.clone()),
            task_id: None,
            kind: "watchdog.given_up".into(),
            payload: json!({"reason":"The watchdog cannot start.","launch_id":null}),
        })
        .await
        .unwrap();
    let resumed = h.launcher.revive_session(&row.id, None).await.unwrap();
    assert_eq!(resumed.id, row.id);
    ready(&h, &resumed).await;
    assert!(h.agent_is_running(&resumed));
    assert_eq!(h.launch_file(&row.id).unwrap().resume_session_id, None);
    let state: Value = h.get("/v1/watchdog").await;
    assert_eq!(state["state"], "running");
    let list: Value = h.get("/v1/attention").await;
    assert!(
        !list["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["id"] == "watchdog:session")
    );
}

#[tokio::test]
async fn a_later_pin_record_does_not_clear_a_policy_violation() {
    let h = harness().scheduler().await;
    let session = enable(&h).await;
    ready(&h, &session).await;
    h.store
        .create_event(ariadne_store::NewAgentEvent {
            session_id: Some(session.id.clone()),
            task_id: None,
            kind: "watchdog_policy_violation".into(),
            payload: json!({"agent":"stub","tool":"Write","launch_id":session.launch_id}),
        })
        .await
        .unwrap();
    h.store
        .create_event(ariadne_store::NewAgentEvent {
            session_id: Some(session.id.clone()),
            task_id: None,
            kind: "watchdog.pin".into(),
            payload: json!({"model":session.model,"effort":session.effort}),
        })
        .await
        .unwrap();
    h.launcher.kill_session(&session.id).await.unwrap();
    reconcile(&h).await;
    let state: Value = h.get("/v1/watchdog").await;
    assert_eq!(state["state"], "given_up");
    assert!(!h.agent_is_running(&session));
}

#[tokio::test]
async fn a_user_pin_change_restarts_a_stopped_watchdog() {
    let h = harness().scheduler().await;
    let session = enable(&h).await;
    ready(&h, &session).await;
    h.store
        .create_event(ariadne_store::NewAgentEvent {
            session_id: Some(session.id.clone()),
            task_id: None,
            kind: "watchdog.given_up".into(),
            payload: json!({"reason":"The watchdog stopped.","launch_id":session.launch_id}),
        })
        .await
        .unwrap();
    h.launcher.kill_session(&session.id).await.unwrap();
    h.store
        .update_watchdog_setting(None, Some("stub:next-model"), None)
        .await
        .unwrap();
    reconcile(&h).await;
    let resumed = current(&h).await;
    assert_eq!(resumed.model, "stub:next-model");
    assert_ne!(resumed.launch_id, session.launch_id);
    assert!(h.agent_is_running(&resumed));
}

#[tokio::test]
async fn a_failed_watchdog_resume_leaves_no_starting_row() {
    let h = harness().await;
    h.store
        .update_watchdog_setting(Some(true), Some("stub:test-model"), None)
        .await
        .unwrap();
    let row = h
        .launcher
        .spawn_watchdog_session(AgentPin {
            model: "stub:test-model".into(),
            effort: None,
        })
        .await
        .unwrap();
    ready(&h, &row).await;
    h.launcher.kill_session(&row.id).await.unwrap();
    std::fs::remove_file(&h.agent.bin).unwrap();
    assert!(h.launcher.revive_session(&row.id, None).await.is_err());
    assert_eq!(
        h.store.get_session(&row.id).await.unwrap().status(),
        SessionStatus::Exited
    );
}

#[tokio::test]
async fn generic_delivery_keeps_a_reopened_location_out_of_the_next_prompt() {
    let h = harness().scheduler().await;
    let mut script = super::common::acp::script();
    script["prompts"] = json!([{"updates":[]}]);
    h.agent.reprogram(script);
    let session = enable(&h).await;
    ready(&h, &session).await;
    let subject = json!({"type":"location","id":"delivery:1"});
    let first = h
        .store
        .observe_watchdog_incident(
            "log",
            &subject,
            "log:delivery:1",
            &json!({"message":"first"}),
        )
        .await
        .unwrap()
        .unwrap();
    eventually(TIMEOUT, "confirmed generic delivery", async || {
        reconcile(&h).await;
        h.store
            .watchdog_incident(&first.id)
            .await
            .unwrap()
            .told_at
            .is_some()
    })
    .await;
    h.store
        .close_watchdog_incidents(&first.fold_key, "cause_ended", None)
        .await
        .unwrap();
    let next = h
        .store
        .observe_watchdog_incident(
            "log",
            &subject,
            &first.fold_key,
            &json!({"message":"repeat"}),
        )
        .await
        .unwrap()
        .unwrap();
    let other = h
        .store
        .observe_watchdog_incident(
            "api_internal_error",
            &json!({"type":"location","id":"other"}),
            "api_internal_error:other",
            &json!({}),
        )
        .await
        .unwrap()
        .unwrap();
    eventually(TIMEOUT, "delivery of the other location", async || {
        reconcile(&h).await;
        h.store
            .watchdog_incident(&other.id)
            .await
            .unwrap()
            .told_at
            .is_some()
    })
    .await;
    assert_eq!(
        h.store.watchdog_incident(&next.id).await.unwrap().told_at,
        None
    );
    assert!(
        !h.agent
            .prompts_for(&session.id)
            .iter()
            .any(|prompt| prompt.contains(&next.id))
    );
}

#[tokio::test]
async fn cancelling_an_unwritten_incident_prompt_releases_its_location_for_delivery() {
    let h = harness().scheduler().await;
    let mut script = super::common::acp::script();
    script["prompts"] = json!([{"updates":[]}]);
    script["stored_sessions"] = json!(["stub-session"]);
    h.agent.reprogram(script);
    let session = enable(&h).await;
    ready(&h, &session).await;
    eventually(TIMEOUT, "the completed protocol setup", async || {
        h.store
            .list_session_events(&session.id)
            .await
            .unwrap()
            .iter()
            .any(|event| event.kind == "session_start")
    })
    .await;
    // Hold durable event emission after the claim and before prompt transmission.
    let held = h.store.event_order().lock().await;
    let incident = h
        .store
        .observe_watchdog_incident(
            "log",
            &json!({"type":"location","id":"cancelled:1"}),
            "log:cancelled:1",
            &json!({}),
        )
        .await
        .unwrap()
        .unwrap();
    reconcile(&h).await;
    eventually(TIMEOUT, "the delivery claim", async || {
        !h.store.watchdog_delivery_ready(&incident.id).await.unwrap()
    })
    .await;
    assert_eq!(
        h.store
            .watchdog_incident(&incident.id)
            .await
            .unwrap()
            .told_at,
        None
    );
    assert!(h.agent.prompts_for(&session.id).is_empty());
    let runtime = h.launcher.acp.clone();
    let id = session.id.clone();
    let killer = tokio::spawn(async move {
        runtime.kill_and_wait(&id).await;
    });
    let released = futures_util::FutureExt::catch_unwind(std::panic::AssertUnwindSafe(eventually(
        TIMEOUT,
        "the cancelled claim to be released",
        async || h.store.watchdog_delivery_ready(&incident.id).await.unwrap(),
    )))
    .await;
    drop(held);
    killer.await.unwrap();
    assert!(
        released.is_ok(),
        "cancellation retained the unsent delivery claim"
    );
    assert_eq!(
        h.store
            .watchdog_incident(&incident.id)
            .await
            .unwrap()
            .told_at,
        None
    );
    eventually(
        TIMEOUT,
        "retry delivery without restarting the daemon",
        async || {
            reconcile(&h).await;
            h.store
                .watchdog_incident(&incident.id)
                .await
                .unwrap()
                .told_at
                .is_some()
        },
    )
    .await;
    eventually(TIMEOUT, "the retried incident at the agent", async || {
        h.agent
            .prompts_for(&session.id)
            .iter()
            .any(|prompt| prompt.contains(&incident.id))
    })
    .await;
}
