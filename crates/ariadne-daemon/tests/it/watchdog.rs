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
