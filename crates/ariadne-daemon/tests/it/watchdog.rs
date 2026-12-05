//! Watchdog user contract (042).
use super::common::{harness, put_json};
use axum::http::StatusCode;
use serde_json::{Value, json};

#[tokio::test]
async fn turning_the_watchdog_on_with_no_model_is_refused() {
    let h = harness().await;
    let error = h
        .error(
            put_json("/v1/watchdog", json!({"enabled":true})),
            StatusCode::UNPROCESSABLE_ENTITY,
        )
        .await;
    assert_eq!(error.error.code, "watchdog_model_required");
    let row: Value = h.get("/v1/watchdog").await;
    assert_eq!(row["enabled"], false);
    assert_eq!(row["session_id"], Value::Null);
}
/// The held-wait limit starts at 600 s, changes alone, and refuses a value
/// outside 60 s to one day.
#[tokio::test]
async fn the_held_wait_limit_is_read_and_changed_alone() {
    let h = harness().await;
    let row: Value = h.get("/v1/watchdog").await;
    assert_eq!(row["held_wait_secs"], 600);
    let row: Value = h
        .json(
            put_json("/v1/watchdog", json!({"held_wait_secs":120})),
            StatusCode::OK,
        )
        .await;
    assert_eq!(row["held_wait_secs"], 120);
    assert_eq!(row["enabled"], false);
    assert_eq!(row["model"], Value::Null);
    for wrong in [59, 86_401] {
        let error = h
            .error(
                put_json("/v1/watchdog", json!({"held_wait_secs":wrong})),
                StatusCode::UNPROCESSABLE_ENTITY,
            )
            .await;
        assert_eq!(error.error.code, "watchdog_held_wait_invalid");
    }
    let row: Value = h.get("/v1/watchdog").await;
    assert_eq!(row["held_wait_secs"], 120);
}

#[tokio::test]
async fn an_agent_cannot_change_the_setting() {
    let h = harness().await;
    let cast = h.active_cast().await;
    let session = h.agent_session(&cast, "develop").await;
    h.error(
        agent_put("/v1/watchdog", &session.id, json!({"enabled":false})),
        StatusCode::FORBIDDEN,
    )
    .await;
}
#[tokio::test]
async fn notes_over_the_size_limit_are_refused() {
    let h = harness().await;
    h.error(
        put_json("/v1/watchdog/notes", json!({"body":"x".repeat(32769)})),
        StatusCode::UNPROCESSABLE_ENTITY,
    )
    .await;
    let row: Value = h.get("/v1/watchdog/notes").await;
    assert_eq!(row["body"], "");
}
#[tokio::test]
async fn the_notes_take_the_user_and_refuse_another_session() {
    let h = harness().await;
    let row: Value = h
        .json(
            put_json("/v1/watchdog/notes", json!({"body":"Keep this note."})),
            StatusCode::OK,
        )
        .await;
    assert_eq!(row["body"], "Keep this note.");
    assert_eq!(row["updated_by"], "user");
    let cast = h.active_cast().await;
    let session = h.agent_session(&cast, "develop").await;
    h.error(
        agent_put("/v1/watchdog/notes", &session.id, json!({"body":"Replace"})),
        StatusCode::FORBIDDEN,
    )
    .await;
    let row: Value = h.get("/v1/watchdog/notes").await;
    assert_eq!(row["body"], "Keep this note.");
}

#[tokio::test]
async fn the_live_watchdog_writes_notes_as_watchdog() {
    let h = harness().await;
    h.store
        .update_watchdog_setting(Some(true), Some("stub:test-model"), None)
        .await
        .unwrap();
    let session = h
        .store
        .create_session(ariadne_store::NewSession {
            seat: Some(ariadne_core::Seat::Watchdog),
            model: "stub:test-model".into(),
            goal_id: None,
            task_id: None,
            task_agent_id: None,
            effort: None,
            worktree_path: None,
            pull_request_id: None,
        })
        .await
        .unwrap();
    let row: Value = h
        .json(
            agent_put(
                "/v1/watchdog/notes",
                &session.id,
                json!({"body":"Remember"}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(row["body"], "Remember");
    assert_eq!(row["updated_by"], "watchdog");
}
#[tokio::test]
async fn the_watchdog_can_write_notes_thirty_times_per_hour() {
    let h = harness().await;
    h.store
        .update_watchdog_setting(Some(true), Some("stub:test-model"), None)
        .await
        .unwrap();
    let session = h
        .store
        .create_session(ariadne_store::NewSession {
            seat: Some(ariadne_core::Seat::Watchdog),
            model: "stub:test-model".into(),
            goal_id: None,
            task_id: None,
            task_agent_id: None,
            effort: None,
            worktree_path: None,
            pull_request_id: None,
        })
        .await
        .unwrap();
    let old = ariadne_store::WatchdogAction {
        id: "old-notes-write".into(),
        incident_id: None,
        action: "write_notes".into(),
        subject: json!({"type":"notes","id":"watchdog"}),
        arguments: json!({"body":"old"}),
        outcome: "refused".into(),
        reason: None,
        at: "2000-01-01T00:00:00.000Z".into(),
    };
    h.store
        .reserve_watchdog_action(&old, "notes:watchdog", 30, Some("1999-12-31T23:00:00.000Z"))
        .await
        .unwrap();
    h.store.finish_watchdog_action(&old.id, None).await.unwrap();
    for _ in 0..30 {
        h.json::<Value>(
            agent_put(
                "/v1/watchdog/notes",
                &session.id,
                json!({"body":"Remember"}),
            ),
            StatusCode::OK,
        )
        .await;
    }
    let error = h
        .error(
            agent_put(
                "/v1/watchdog/notes",
                &session.id,
                json!({"body":"Too many"}),
            ),
            StatusCode::CONFLICT,
        )
        .await;
    assert_eq!(error.error.code, "watchdog_limit");
    let row: Value = h.get("/v1/watchdog/notes").await;
    assert_eq!(row["body"], "Remember");
    h.json::<Value>(
        put_json("/v1/watchdog/notes", json!({"body":"User edit"})),
        StatusCode::OK,
    )
    .await;
}

#[tokio::test]
async fn the_incident_routes_filter_by_state_and_kind() {
    let h = harness().await;
    h.store
        .update_watchdog_setting(Some(true), Some("codex-acp:model"), None)
        .await
        .unwrap();
    let row = h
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
    let list: Value = h
        .get("/v1/watchdog/incidents?kind=forge_fetch_failed")
        .await;
    assert_eq!(list["incidents"].as_array().unwrap().len(), 1);
    let detail: Value = h.get(&format!("/v1/watchdog/incidents/{}", row.id)).await;
    assert_eq!(detail["evidence"]["error"], "offline");
    assert_eq!(detail["actions"], json!([]));
    h.store
        .close_watchdog_incidents("repo", "cause_ended", None)
        .await
        .unwrap();
    let list: Value = h.get("/v1/watchdog/incidents").await;
    assert_eq!(list["incidents"], json!([]));
    let list: Value = h.get("/v1/watchdog/incidents?state=closed").await;
    assert_eq!(list["incidents"].as_array().unwrap().len(), 1);
}

fn agent_put(uri: &str, id: &str, body: Value) -> axum::http::Request<axum::body::Body> {
    let mut request = put_json(uri, body);
    request
        .headers_mut()
        .insert(ariadne_api::SESSION_HEADER, id.parse().unwrap());
    request
}

#[tokio::test]
async fn an_incident_past_its_deadline_becomes_a_watchdog_item() {
    let h = harness().await;
    h.store
        .update_watchdog_setting(Some(true), Some("codex-acp:model"), None)
        .await
        .unwrap();
    let row = h
        .store
        .observe_watchdog_incident(
            "forge_fetch_failed",
            &json!({"type":"repository","id":"repo","label":"Repository"}),
            "repo",
            &json!({}),
        )
        .await
        .unwrap()
        .unwrap();
    let pool = sqlx::SqlitePool::connect(&format!(
        "sqlite://{}",
        h.dir.path().join("test.db").display()
    ))
    .await
    .unwrap();
    sqlx::query("UPDATE watchdog_incidents SET deadline_at='2000-01-01T00:00:00.000Z'")
        .execute(&pool)
        .await
        .unwrap();
    let list: Value = h.get("/v1/attention").await;
    let item = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == format!("watchdog:{}", row.id))
        .unwrap();
    assert_eq!(item["producer"], "watchdog");
    assert_eq!(item["target"]["kind"], "watchdog");
    assert_eq!(item["target"]["incident_id"], row.id);
    h.store
        .close_watchdog_incidents("repo", "cause_ended", None)
        .await
        .unwrap();
    let list: Value = h.get("/v1/attention").await;
    assert!(
        list["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|i| i["id"] != format!("watchdog:{}", row.id))
    );
    pool.close().await;
}

#[tokio::test]
async fn a_second_decision_is_refused_and_the_first_stays() {
    let h = harness().await;
    h.store
        .update_watchdog_setting(Some(true), Some("codex-acp:model"), None)
        .await
        .unwrap();
    let subject = json!({"type":"repository","id":"repo","label":"Repository"});
    let row = h
        .store
        .observe_watchdog_incident("forge_fetch_failed", &subject, "repo", &json!({}))
        .await
        .unwrap()
        .unwrap();
    h.store
        .decide_watchdog_incident(&row.id, "handled", None, None)
        .await
        .unwrap();
    assert!(
        h.store
            .decide_watchdog_incident(&row.id, "dismissed", None, None)
            .await
            .is_err()
    );
    let row = h.store.watchdog_incident(&row.id).await.unwrap();
    assert_eq!(row.disposition.as_deref(), Some("handled"));
    assert_eq!(row.state, "open");
    let row = h
        .store
        .observe_watchdog_incident("forge_fetch_failed", &subject, "repo", &json!({}))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.count, 2);
    assert_eq!(row.disposition.as_deref(), Some("handled"));
}

#[tokio::test]
async fn a_failed_route_restores_its_own_write_and_no_later_one() {
    let h = harness().await;
    h.store
        .update_watchdog_setting(Some(true), Some("codex-acp:model"), None)
        .await
        .unwrap();
    let subject = json!({"type":"session","id":"s","label":"Session"});
    let row = h
        .store
        .observe_watchdog_incident("question", &subject, "q", &json!({}))
        .await
        .unwrap()
        .unwrap();
    // A route whose send failed owns nothing, and neither does an earlier
    // one that is still pending when it fails after the later one.
    let first = h
        .store
        .route_watchdog_question(&row.id, "source:daemon")
        .await
        .unwrap();
    let second = h
        .store
        .route_watchdog_question(&row.id, "source:daemon")
        .await
        .unwrap();
    h.store
        .restore_watchdog_question_route(&row.id, &first)
        .await
        .unwrap();
    let kept = h.store.watchdog_incident(&row.id).await.unwrap();
    assert_eq!(kept.evidence["routed_to"], "source:daemon");
    h.store
        .restore_watchdog_question_route(&row.id, &second)
        .await
        .unwrap();
    let none = h.store.watchdog_incident(&row.id).await.unwrap();
    assert!(none.evidence.get("routed_to").is_none(), "{none:?}");
    assert_eq!(none.state, row.state);

    // A delivered route comes back when a later one fails.
    let sent = h
        .store
        .route_watchdog_question(&row.id, "source:daemon")
        .await
        .unwrap();
    h.store
        .confirm_watchdog_question_route(&row.id, &sent)
        .await
        .unwrap();
    let failed = h
        .store
        .route_watchdog_question(&row.id, "other-session")
        .await
        .unwrap();
    h.store
        .restore_watchdog_question_route(&row.id, &failed)
        .await
        .unwrap();
    let back = h.store.watchdog_incident(&row.id).await.unwrap();
    assert_eq!(back.evidence["routed_to"], "source:daemon");
    assert_eq!(back.state, "told");
}

#[tokio::test]
async fn the_user_reads_and_clears_the_mutes() {
    let h = harness().await;
    let row = h
        .store
        .mute_watchdog_location("daemon::sample:1", "No action needed")
        .await
        .unwrap();
    let list: Value = h.get("/v1/watchdog/mutes").await;
    assert_eq!(list["mutes"][0]["id"], row.id);
    let (status, _) = h
        .send(super::common::delete(&format!(
            "/v1/watchdog/mutes/{}",
            row.id
        )))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let list: Value = h.get("/v1/watchdog/mutes").await;
    assert_eq!(list["mutes"], json!([]));
    let (status, _) = h
        .send(super::common::delete(&format!(
            "/v1/watchdog/mutes/{}",
            row.id
        )))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_setting_is_read_and_changed_field_by_field() {
    use super::common::acp::{discovery_accepted, registry_home_as, script, stub_acp_agent};
    let dir = tempfile::tempdir().unwrap();
    let mut offer = script();
    offer["config_options"] = json!([
 {"id":"model","name":"Model","category":"model","type":"select","currentValue":"model","options":[{"value":"model","name":"Model"}]},
 {"id":"effort","name":"Effort","category":"thought_level","type":"select","currentValue":"low","options":[{"value":"low","name":"Low"}]}]);
    let stub = stub_acp_agent(dir.path(), offer);
    let h = harness()
        .home(registry_home_as(&stub, "codex-acp"))
        .discover_agents()
        .await;
    discovery_accepted(&h, &stub, "codex-acp").await;
    let row: Value = h
        .json(
            put_json(
                "/v1/watchdog",
                json!({"model":"codex-acp:model","effort":"low"}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(row["enabled"], false);
    assert_eq!(row["model"], "codex-acp:model");
    let row: Value = h
        .json(
            put_json("/v1/watchdog", json!({"enabled":true})),
            StatusCode::OK,
        )
        .await;
    assert_eq!(row["effort"], "low");
    assert_eq!(row["state"], "starting");
    h.error(
        put_json("/v1/watchdog", json!({"effort":"unknown"})),
        StatusCode::UNPROCESSABLE_ENTITY,
    )
    .await;
    h.error(
        put_json("/v1/watchdog", json!({"model":"codex-acp:unknown"})),
        StatusCode::UNPROCESSABLE_ENTITY,
    )
    .await;
    h.store
        .set_model_enabled("codex-acp:model", false)
        .await
        .unwrap();
    h.error(
        put_json("/v1/watchdog", json!({"enabled":true})),
        StatusCode::UNPROCESSABLE_ENTITY,
    )
    .await;
    let row: Value = h.get("/v1/watchdog").await;
    assert_eq!(row["effort"], "low");
    assert_eq!(row["model"], "codex-acp:model");
}

#[tokio::test]
async fn a_failed_forge_fetch_records_an_incident_that_a_good_fetch_ends() {
    use super::common::forge::stub_forge_cli;
    use super::common::{TIMEOUT, eventually, with_forge};
    let stub = stub_forge_cli(json!([
    {"args":["pr","list"],"exit":1,"stderr":"forge is offline"},
    {"args":["api","user"],"exit":0,"stdout":"{}"}
    ]));
    let h = harness().forge_cli(&stub).await;
    h.store
        .update_watchdog_setting(Some(true), Some("codex-acp:model"), None)
        .await
        .unwrap();
    let repo = h.repository(&h.git_repo("repo")).await;
    with_forge(&h, &repo).await;
    eventually(TIMEOUT, "the failed forge incident", async || {
        !h.store
            .watchdog_incidents(None, Some("forge_fetch_failed"), 100)
            .await
            .unwrap()
            .is_empty()
    })
    .await;
    let first = h
        .store
        .watchdog_incidents(None, Some("forge_fetch_failed"), 100)
        .await
        .unwrap()
        .remove(0);
    assert_eq!(first.subject["id"], repo.id);
    assert!(
        first.evidence["error"]
            .as_str()
            .unwrap()
            .contains("forge is offline")
    );
    h.state.forge_poll.wake(&repo.id);
    eventually(TIMEOUT, "the repeated forge incident", async || {
        h.store.watchdog_incident(&first.id).await.unwrap().count >= 2
    })
    .await;
    stub.reprogram(json!([
    {"args":["pr","list"],"exit":0,"stdout":"[]"},
    {"args":["api","repos/acme/widgets/issues?state=open&per_page=100"],"exit":0,"stdout":"[]"}
    ]));
    h.state.forge_poll.wake(&repo.id);
    eventually(TIMEOUT, "the recovered forge incident", async || {
        h.store.watchdog_incident(&first.id).await.unwrap().state == "closed"
    })
    .await;
    assert_eq!(
        h.store
            .watchdog_incident(&first.id)
            .await
            .unwrap()
            .close_reason
            .as_deref(),
        Some("cause_ended")
    );
}

#[tokio::test]
async fn incidents_folds_and_backstops_are_counted() {
    use super::common::{TIMEOUT, eventually, next_event};
    use ariadne_api::stream::DomainEvent;
    let h = harness().await;
    let mut events = h.bus.subscribe();
    h.store
        .update_watchdog_setting(Some(true), Some("codex-acp:model"), None)
        .await
        .unwrap();
    next_event(&mut events, |e| {
        matches!(e.event, DomainEvent::WatchdogUpdated(_))
    })
    .await;
    let subject = json!({"type":"repository","id":"repo","label":"Repository"});
    let row = h
        .store
        .observe_watchdog_incident("forge_fetch_failed", &subject, "repo", &json!({}))
        .await
        .unwrap()
        .unwrap();
    next_event(&mut events, |e| {
        matches!(e.event, DomainEvent::WatchdogIncident(_))
    })
    .await;
    assert_eq!(
        h.metric(
            "ariadne.watchdog.incidents",
            &[("kind", "forge_fetch_failed")]
        )
        .await,
        1.0
    );
    h.store
        .observe_watchdog_incident("forge_fetch_failed", &subject, "repo", &json!({}))
        .await
        .unwrap();
    eventually(TIMEOUT, "the fold counter", async || {
        h.metric("ariadne.watchdog.folds", &[("kind", "forge_fetch_failed")])
            .await
            == 1.0
    })
    .await;
    let pool = sqlx::SqlitePool::connect(&format!(
        "sqlite://{}",
        h.dir.path().join("test.db").display()
    ))
    .await
    .unwrap();
    sqlx::query("UPDATE watchdog_incidents SET deadline_at='2000-01-01T00:00:00.000Z'")
        .execute(&pool)
        .await
        .unwrap();
    h.store.backstop_watchdog_incidents().await.unwrap();
    next_event(&mut events,|e|matches!(&e.event,DomainEvent::WatchdogIncident(r) if r.disposition.as_deref()==Some("backstop"))).await;
    assert_eq!(
        h.metric(
            "ariadne.watchdog.backstops",
            &[("kind", "forge_fetch_failed")]
        )
        .await,
        1.0
    );
    assert_eq!(
        h.metric(
            "ariadne.watchdog.handle_time_count",
            &[("kind", "forge_fetch_failed"), ("disposition", "backstop")]
        )
        .await,
        1.0
    );
    assert_eq!(
        h.metric(
            "ariadne.watchdog.incidents.open",
            &[("kind", "forge_fetch_failed"), ("state", "with_user")]
        )
        .await,
        1.0
    );
    h.store
        .close_watchdog_incidents("repo", "cause_ended", None)
        .await
        .unwrap();
    next_event(
        &mut events,
        |e| matches!(&e.event,DomainEvent::WatchdogIncident(r) if r.state=="closed"),
    )
    .await;
    assert_eq!(
        h.metric(
            "ariadne.watchdog.backstops",
            &[("kind", "forge_fetch_failed")]
        )
        .await,
        1.0
    );
    assert_eq!(
        h.metric(
            "ariadne.watchdog.incidents.open",
            &[("kind", "forge_fetch_failed"), ("state", "with_user")]
        )
        .await,
        0.0
    );
    assert_eq!(h.store.watchdog_incident(&row.id).await.unwrap().count, 2);
    pool.close().await;
}

#[tokio::test]
async fn each_watchdog_record_change_reaches_the_stream() {
    use super::common::next_event;
    use ariadne_api::stream::DomainEvent;
    let h = harness().await;
    let mut events = h.bus.subscribe();
    h.store
        .update_watchdog_setting(Some(false), Some("codex-acp:model"), None)
        .await
        .unwrap();
    next_event(&mut events,|e|matches!(&e.event,DomainEvent::WatchdogUpdated(r) if r.model.as_deref()==Some("codex-acp:model"))).await;
    let _: Value = h
        .json(
            put_json("/v1/watchdog/notes", json!({"body":"A note"})),
            StatusCode::OK,
        )
        .await;
    next_event(
        &mut events,
        |e| matches!(&e.event,DomainEvent::WatchdogNotesUpdated(r) if r.body=="A note"),
    )
    .await;
    let mute = h
        .store
        .mute_watchdog_location("file:1", "noise")
        .await
        .unwrap();
    next_event(
        &mut events,
        |e| matches!(&e.event,DomainEvent::WatchdogMutesUpdated(r) if r.mutes.len()==1),
    )
    .await;
    h.store.clear_watchdog_mute(&mute.id).await.unwrap();
    next_event(
        &mut events,
        |e| matches!(&e.event,DomainEvent::WatchdogMutesUpdated(r) if r.mutes.is_empty()),
    )
    .await;
}

#[tokio::test]
async fn openapi_carries_the_watchdog_routes() {
    let h = harness().await;
    let doc: Value = h.get("/api-docs/openapi.json").await;
    for (path, methods) in [
        ("/v1/watchdog", vec!["get", "put"]),
        ("/v1/watchdog/incidents", vec!["get"]),
        ("/v1/watchdog/incidents/{id}", vec!["get"]),
        ("/v1/watchdog/notes", vec!["get", "put"]),
        ("/v1/watchdog/mutes", vec!["get"]),
        ("/v1/watchdog/mutes/{id}", vec!["delete"]),
    ] {
        for method in methods {
            assert!(doc["paths"][path][method].is_object(), "{method} {path}");
        }
    }
}

#[tokio::test]
async fn a_model_of_an_agent_with_no_launch_restriction_is_refused() {
    use super::common::acp::{discovery_accepted, registry_home_as, script, stub_acp_agent};
    let dir = tempfile::tempdir().unwrap();
    let mut offer = script();
    offer["config_options"] = json!([{"id":"model","name":"Model","category":"model","type":"select","currentValue":"model","options":[{"value":"model","name":"Model"}]}]);
    let stub = stub_acp_agent(dir.path(), offer);
    let h = harness()
        .home(registry_home_as(&stub, "unsupported"))
        .discover_agents()
        .await;
    discovery_accepted(&h, &stub, "unsupported").await;
    let error = h
        .error(
            put_json(
                "/v1/watchdog",
                json!({"model":"unsupported:model","enabled":true}),
            ),
            StatusCode::UNPROCESSABLE_ENTITY,
        )
        .await;
    assert_eq!(error.error.code, "watchdog_agent_unsupported");
    let row: Value = h.get("/v1/watchdog").await;
    assert_eq!(row["enabled"], false);
    assert!(row["model"].is_null());
}

#[tokio::test]
async fn an_event_kind_ends_one_hour_after_its_last_observation() {
    let h = harness().await;
    h.store
        .update_watchdog_setting(Some(true), Some("codex-acp:model"), None)
        .await
        .unwrap();
    let subject = json!({"type":"location","id":"route","label":"Route"});
    let row = h
        .store
        .observe_watchdog_incident("api_internal_error", &subject, "route", &json!({}))
        .await
        .unwrap()
        .unwrap();
    let pool = sqlx::SqlitePool::connect(&format!(
        "sqlite://{}",
        h.dir.path().join("test.db").display()
    ))
    .await
    .unwrap();
    sqlx::query("UPDATE watchdog_incidents SET first_seen_at='2000-01-01T00:00:00.000Z'")
        .execute(&pool)
        .await
        .unwrap();
    h.store.maintain_watchdog_incidents().await.unwrap();
    assert_ne!(
        h.store.watchdog_incident(&row.id).await.unwrap().state,
        "closed"
    );
    sqlx::query("UPDATE watchdog_incidents SET last_seen_at='2000-01-01T00:00:00.000Z'")
        .execute(&pool)
        .await
        .unwrap();
    h.store.maintain_watchdog_incidents().await.unwrap();
    let closed = h.store.watchdog_incident(&row.id).await.unwrap();
    assert_eq!(closed.state, "closed");
    assert_eq!(closed.close_reason.as_deref(), Some("cause_ended"));
    pool.close().await;
}

#[tokio::test]
async fn a_fold_publishes_nothing() {
    use super::common::{QUIET, next_event};
    use ariadne_api::stream::DomainEvent;
    let h = harness().await;
    h.store
        .update_watchdog_setting(Some(true), Some("codex-acp:model"), None)
        .await
        .unwrap();
    let mut events = h.bus.subscribe();
    let subject = json!({"type":"repository","id":"repo","label":"Repository"});
    h.store
        .observe_watchdog_incident("forge_fetch_failed", &subject, "repo", &json!({}))
        .await
        .unwrap();
    next_event(&mut events, |e| {
        matches!(e.event, DomainEvent::WatchdogIncident(_))
    })
    .await;
    h.store
        .observe_watchdog_incident("forge_fetch_failed", &subject, "repo", &json!({}))
        .await
        .unwrap();
    assert!(
        tokio::time::timeout(QUIET, async {
            loop {
                if matches!(
                    events.recv().await.unwrap().event,
                    DomainEvent::WatchdogIncident(_)
                ) {
                    break;
                }
            }
        })
        .await
        .is_err()
    );
}

#[tokio::test]
async fn the_item_targets_the_subject_or_the_watchdog_page() {
    let h = harness().await;
    h.store
        .update_watchdog_setting(Some(true), Some("codex-acp:model"), None)
        .await
        .unwrap();
    for (subject, expected) in [
        ("session", "console"),
        ("task", "task"),
        ("goal", "goal"),
        ("pull_request", "pull_request"),
        ("repository", "watchdog"),
        ("host", "watchdog"),
        ("daemon", "watchdog"),
        ("location", "watchdog"),
    ] {
        let row = h
            .store
            .observe_watchdog_incident(
                "forge_fetch_failed",
                &json!({"type":subject,"id":subject,"label":subject}),
                subject,
                &json!({}),
            )
            .await
            .unwrap()
            .unwrap();
        h.store
            .decide_watchdog_incident(&row.id, "raised", Some("Act"), Some("Read"))
            .await
            .unwrap();
        let list: Value = h.get("/v1/attention").await;
        let item = list["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["id"] == format!("watchdog:{}", row.id))
            .unwrap();
        assert_eq!(item["target"]["kind"], expected);
        let key = match expected {
            "console" => "session_id",
            "task" => "task_id",
            "goal" => "goal_id",
            "pull_request" => "pull_request_id",
            _ => "incident_id",
        };
        assert_eq!(
            item["target"][key],
            if expected == "watchdog" {
                row.id.as_str()
            } else {
                subject
            }
        );
    }
}

#[tokio::test]
async fn with_no_watchdog_session_each_incident_becomes_an_item_at_its_limit() {
    let h = harness().await;
    h.store
        .update_watchdog_setting(Some(true), Some("codex-acp:model"), None)
        .await
        .unwrap();
    let setting: Value = h.get("/v1/watchdog").await;
    assert!(setting["session_id"].is_null());
    let kinds = [
        "forge_fetch_failed",
        "session_quiet",
        "session_exhausted",
        "task_failed",
        "launch_failed",
        "session_error",
        "session_disconnected",
        "question",
        "permission",
        "host_down",
        "host_sync_failed",
        "far_host_unreachable",
        "forge_rate_limited",
        "webhook_refused",
        "hook_reconcile_error",
        "tunnel_down",
        "api_internal_error",
        "background_loop_failed",
        "relay_failed",
        "task_held_wait",
        "log",
    ];
    let mut rows = Vec::new();
    for kind in kinds {
        rows.push(
            h.store
                .observe_watchdog_incident(
                    kind,
                    &json!({"type":"daemon","id":"daemon","label":"Daemon"}),
                    kind,
                    &json!({}),
                )
                .await
                .unwrap()
                .unwrap(),
        );
    }
    let pool = sqlx::SqlitePool::connect(&format!(
        "sqlite://{}",
        h.dir.path().join("test.db").display()
    ))
    .await
    .unwrap();
    sqlx::query("UPDATE watchdog_incidents SET deadline_at='2000-01-01T00:00:00.000Z'")
        .execute(&pool)
        .await
        .unwrap();
    let list: Value = h.get("/v1/attention").await;
    for row in rows {
        let current = h.store.watchdog_incident(&row.id).await.unwrap();
        assert_eq!(current.state, "with_user");
        assert_eq!(current.disposition.as_deref(), Some("backstop"));
        let visible = list["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["id"] == format!("watchdog:{}", row.id));
        assert_eq!(
            visible,
            !matches!(
                row.kind.as_str(),
                "question" | "permission" | "session_error"
            )
        );
    }
    pool.close().await;
}

#[tokio::test]
async fn concurrent_setting_updates_never_store_an_unlisted_pair() {
    use super::common::acp::{discovery_accepted, script, stub_acp_agent};
    let one = tempfile::tempdir().unwrap();
    let two = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let offer = |efforts: Value| {
        let mut s = script();
        s["config_options"] = json!([
        {"id":"model","name":"Model","category":"model","type":"select","currentValue":"model","options":[{"value":"model","name":"Model"}]},
        {"id":"effort","name":"Effort","category":"thought_level","type":"select","currentValue":"low","options":efforts}]);
        s
    };
    let a = stub_acp_agent(
        one.path(),
        offer(json!([{"value":"low","name":"Low"},{"value":"high","name":"High"}])),
    );
    let b = stub_acp_agent(two.path(), offer(json!([{"value":"low","name":"Low"}])));
    std::fs::write(home.path().join("config.toml"),format!("[[acp_agents]]\nid = \"codex-acp\"\ncommand = [{:?}]\n[[acp_agents]]\nid = \"opencode\"\ncommand = [{:?}]\n",a.bin,b.bin)).unwrap();
    let h = harness()
        .home(home.path().to_path_buf())
        .discover_agents()
        .await;
    discovery_accepted(&h, &a, "codex-acp").await;
    discovery_accepted(&h, &b, "opencode").await;
    for _ in 0..8 {
        h.store
            .update_watchdog_setting(Some(false), Some("codex-acp:model"), Some(Some("low")))
            .await
            .unwrap();
        let (model, effort) = tokio::join!(
            h.send(put_json("/v1/watchdog", json!({"model":"opencode:model"}))),
            h.send(put_json("/v1/watchdog", json!({"effort":"high"})))
        );
        assert!(
            model.0 == StatusCode::UNPROCESSABLE_ENTITY
                || effort.0 == StatusCode::UNPROCESSABLE_ENTITY
        );
        let row: Value = h.get("/v1/watchdog").await;
        assert!(row["model"] != "opencode:model" || row["effort"] == "low");
    }
}

#[tokio::test]
async fn watchdog_items_publish_attention_changes_when_they_appear_and_clear() {
    use super::common::next_event;
    use ariadne_api::stream::DomainEvent;
    let h = harness().await;
    h.store
        .update_watchdog_setting(Some(true), Some("codex-acp:model"), None)
        .await
        .unwrap();
    let row = h
        .store
        .observe_watchdog_incident(
            "forge_fetch_failed",
            &json!({"type":"repository","id":"repo","label":"Repository"}),
            "repo",
            &json!({}),
        )
        .await
        .unwrap()
        .unwrap();
    let mut events = h.bus.subscribe();
    let pool = sqlx::SqlitePool::connect(&format!(
        "sqlite://{}",
        h.dir.path().join("test.db").display()
    ))
    .await
    .unwrap();
    sqlx::query("UPDATE watchdog_incidents SET deadline_at='2000-01-01T00:00:00.000Z'")
        .execute(&pool)
        .await
        .unwrap();
    h.store.backstop_watchdog_incidents().await.unwrap();
    next_event(&mut events, |e| {
        matches!(e.event, DomainEvent::AttentionChanged(_))
    })
    .await;
    let list: Value = h.get("/v1/attention").await;
    assert!(
        list["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["id"] == format!("watchdog:{}", row.id))
    );
    h.store
        .close_watchdog_incidents("repo", "cause_ended", None)
        .await
        .unwrap();
    next_event(&mut events, |e| {
        matches!(e.event, DomainEvent::AttentionChanged(_))
    })
    .await;
    let list: Value = h.get("/v1/attention").await;
    assert!(
        list["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|i| i["id"] != format!("watchdog:{}", row.id))
    );
    pool.close().await;
}

#[tokio::test]
async fn null_effort_resets_to_auto_while_an_omitted_effort_stays() {
    use super::common::acp::{discovery_accepted, script, stub_acp_agent};
    let agent_dir = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let mut discovery = script();
    discovery["config_options"] = json!([
        {"id":"model","name":"Model","category":"model","type":"select","currentValue":"model","options":[{"value":"model","name":"Model"}]},
        {"id":"effort","name":"Effort","category":"thought_level","type":"select","currentValue":"low","options":[{"value":"low","name":"Low"},{"value":"high","name":"High"}]}
    ]);
    let agent = stub_acp_agent(agent_dir.path(), discovery);
    std::fs::write(
        home.path().join("config.toml"),
        format!(
            "[[acp_agents]]\nid = \"codex-acp\"\ncommand = [{:?}]\n",
            agent.bin
        ),
    )
    .unwrap();
    let h = harness()
        .home(home.path().to_path_buf())
        .discover_agents()
        .await;
    discovery_accepted(&h, &agent, "codex-acp").await;
    let _: Value = h
        .json(
            put_json(
                "/v1/watchdog",
                json!({"model":"codex-acp:model", "effort":"high"}),
            ),
            StatusCode::OK,
        )
        .await;
    let kept: Value = h
        .json(
            put_json("/v1/watchdog", json!({"enabled":false})),
            StatusCode::OK,
        )
        .await;
    assert_eq!(kept["effort"], "high");
    let cleared: Value = h
        .json(
            put_json("/v1/watchdog", json!({"effort":null})),
            StatusCode::OK,
        )
        .await;
    assert_eq!(cleared["effort"], Value::Null);
    let saved: Value = h.get("/v1/watchdog").await;
    assert_eq!(saved["effort"], Value::Null);
    assert_eq!(saved["model"], "codex-acp:model");
}
