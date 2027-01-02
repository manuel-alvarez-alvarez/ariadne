//! Integration tests for the AI permission settings behind
//! `/v1/permissions/ai` (the-ai-permission-mode): the gateway and model they
//! select, what a change is refused for, and what the status says of the model.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::{Value, json};

use ariadne_api::error::ErrorBody;
use ariadne_api::permissions::{
    AiModelInUseDto, AiModelSource, AiPermissionsState, AiPermissionsStatusDto,
    TestAiPermissionResponse,
};
use ariadne_api::repositories::RepositoryDto;
use ariadne_api::stream::DomainEvent;
use ariadne_core::PermissionMode;
use ariadne_daemon::timeouts::Timeouts;

use crate::common::gateway::{self, CHAT_MODEL, Listing, MODEL};
use crate::common::{
    Harness, QUIET, RUNS_OUT, TIMEOUT, delete, eventually, harness, next_event, post, post_json,
    put_json,
};

async fn status(h: &Harness) -> AiPermissionsStatusDto {
    h.get("/v1/permissions/ai").await
}

fn update(body: Value) -> Request<Body> {
    put_json("/v1/permissions/ai", body)
}

async fn updated(h: &Harness, body: Value) -> AiPermissionsStatusDto {
    h.json(update(body), StatusCode::OK).await
}

/// The message of a refused update, which is `invalid_request` and leaves
/// the settings as they were.
async fn refused(h: &Harness, body: Value) -> String {
    let before = h.store.ai_permission_settings().await.unwrap();
    let error: ErrorBody = h
        .json(update(body.clone()), StatusCode::UNPROCESSABLE_ENTITY)
        .await;
    assert_eq!(error.error.code, "invalid_request", "{body}");
    assert_eq!(
        h.store.ai_permission_settings().await.unwrap(),
        before,
        "{body} wrote something"
    );
    error.error.message
}

#[tokio::test]
async fn a_fresh_daemon_is_off_with_the_default_pair_and_no_selection() {
    let h = harness().await;
    let body: Value = h.get("/v1/permissions/ai").await;
    assert_eq!(
        body,
        json!({"enabled": false, "allow_threshold": 0.0201, "deny_threshold": 0.6321,
               "gateway": null, "model": null, "in_use": null, "state": "disabled",
               "unavailable_reason": null})
    );
}

#[tokio::test]
async fn turning_on_a_listed_decision_model_is_ready_and_says_so_on_the_stream() {
    let stub = Listing::start().await;
    let h = harness().await;
    gateway::register(&h, &stub.base_url).await;
    let mut events = h.bus.subscribe();

    let on = updated(
        &h,
        json!({"enabled": true, "gateway": "stub", "model": MODEL}),
    )
    .await;
    assert!(on.enabled);
    assert_eq!(on.gateway.as_deref(), Some("stub"));
    assert_eq!(on.model.as_deref(), Some(MODEL));
    assert_eq!(on.state, AiPermissionsState::Ready);
    assert_eq!(on.unavailable_reason, None);
    let published = next_event(&mut events, |e| e.event.kind() == "ai_permissions_updated").await;
    assert_eq!(
        serde_json::to_value(&published.event).unwrap()["data"],
        serde_json::to_value(&on).unwrap()
    );
    assert_eq!(status(&h).await, on);

    // Off again, the selection stays and the gateway is not asked.
    let off = updated(&h, json!({"enabled": false})).await;
    assert_eq!(off.state, AiPermissionsState::Disabled);
    assert_eq!(off.model.as_deref(), Some(MODEL));
    let asked = stub.asked();
    status(&h).await;
    assert_eq!(stub.asked(), asked, "a model that is off asks no gateway");
}

#[tokio::test]
async fn turning_on_what_cannot_answer_is_refused_and_writes_nothing() {
    let stub = Listing::start().await;
    let h = harness().await;
    gateway::register(&h, &stub.base_url).await;
    let mut dead = Listing::start().await;
    dead.stop().await;
    h.store
        .create_ai_gateway("dead", &dead.base_url, None)
        .await
        .unwrap();

    for (body, reason) in [
        (json!({}), "no model is selected"),
        (
            json!({"gateway": "gone", "model": MODEL}),
            "AI gateway gone does not exist",
        ),
        (json!({"gateway": "stub"}), "no model is selected"),
        (
            json!({"gateway": "stub", "model": "absent"}),
            "AI gateway stub does not list the model absent",
        ),
        (
            json!({"gateway": "stub", "model": CHAT_MODEL}),
            "is not a decision model",
        ),
        (
            json!({"gateway": "dead", "model": MODEL}),
            "AI gateway dead: ",
        ),
    ] {
        let mut body = body;
        body["enabled"] = json!(true);
        let message = refused(&h, body.clone()).await;
        assert!(message.contains(reason), "{body}: {message}");
    }
}

/// A request reads the stored selection: the gateway gets the question, and
/// no read of its models first.
#[tokio::test]
async fn a_request_reads_no_models_before_it_asks() {
    let stub = Listing::start().await;
    let h = harness().await;
    gateway::select(&h, &stub.base_url).await;
    let asked = stub.asked();
    let answer: TestAiPermissionResponse = h
        .json(
            post_json(
                "/v1/permissions/ai/test",
                json!({"tool": "Bash", "input": {}}),
            ),
            StatusCode::OK,
        )
        .await;
    // This stub has no `/systemone`, so the question itself failed.
    assert_eq!(answer.ai_error.as_deref(), Some("failed"));
    assert_eq!(stub.asked(), asked);
}

/// A selection that is made while the model is off is stored unread, and a
/// `null` clears it; an absent field stays.
#[tokio::test]
async fn a_null_clears_a_selection_and_an_absent_field_keeps_it() {
    let h = harness().await;
    let chosen = updated(&h, json!({"gateway": "later", "model": "d3"})).await;
    assert_eq!(chosen.gateway.as_deref(), Some("later"));
    assert_eq!(chosen.state, AiPermissionsState::Disabled);

    let cleared = updated(&h, json!({"model": null})).await;
    assert_eq!(cleared.gateway.as_deref(), Some("later"));
    assert_eq!(cleared.model, None);
    let cleared = updated(&h, json!({"gateway": null})).await;
    assert_eq!(cleared.gateway, None);
}

/// A model that is on and stops being there is `unavailable`, and the reason
/// names which part is missing.
#[tokio::test]
async fn the_status_names_why_a_model_that_is_on_cannot_answer() {
    let mut stub = Listing::start().await;
    let h = harness().await;
    gateway::select(&h, &stub.base_url).await;

    let unavailable = |status: AiPermissionsStatusDto| {
        assert!(status.enabled, "{status:?}");
        assert_eq!(status.state, AiPermissionsState::Unavailable, "{status:?}");
        status.unavailable_reason.unwrap()
    };
    let reason = unavailable(updated(&h, json!({"model": "absent"})).await);
    assert_eq!(reason, "AI gateway stub does not list the model absent");
    let reason = unavailable(updated(&h, json!({"model": CHAT_MODEL})).await);
    assert_eq!(
        reason,
        format!("the model {CHAT_MODEL} of AI gateway stub is not a decision model")
    );
    let reason = unavailable(updated(&h, json!({"model": null})).await);
    assert_eq!(reason, "no model is selected");
    updated(&h, json!({"model": MODEL})).await;

    stub.stop().await;
    let reason = unavailable(status(&h).await);
    assert!(reason.starts_with("AI gateway stub: "), "{reason}");

    let (deleted, _) = h.send(delete("/v1/ai-gateways/stub")).await;
    assert_eq!(deleted, StatusCode::NO_CONTENT);
    let reason = unavailable(status(&h).await);
    assert_eq!(reason, "AI gateway stub does not exist");
    let reason = unavailable(updated(&h, json!({"gateway": null})).await);
    assert_eq!(reason, "no AI gateway is selected");
}

/// The status waits for a silent gateway no longer than its own bound.
#[tokio::test]
async fn the_status_bounds_a_gateway_that_does_not_answer() {
    // Accepts no connection: the listener's queue holds it unanswered.
    let silent = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base_url = format!("http://{}/v1", silent.local_addr().unwrap());
    let h = harness()
        .timeouts(Timeouts {
            ai_gateway_models: RUNS_OUT,
            ..Timeouts::default()
        })
        .await;
    gateway::register(&h, &base_url).await;
    h.store
        .update_ai_permission_settings(ariadne_store::AiPermissionSettingsUpdate {
            enabled: Some(true),
            gateway: Some(Some("stub".into())),
            model: Some(Some(MODEL.into())),
            ..Default::default()
        })
        .await
        .unwrap();
    let reason = status(&h).await.unavailable_reason.unwrap();
    assert!(reason.contains("no answer within"), "{reason}");
}

#[tokio::test]
async fn the_thresholds_are_validated_and_kept() {
    let h = harness().await;
    for (body, words) in [
        (json!({"allow_threshold": 1.5}), "between 0 and 1"),
        (json!({"deny_threshold": -0.1}), "between 0 and 1"),
        (
            json!({"allow_threshold": 0.7}),
            "must be less than deny threshold",
        ),
        (
            json!({"allow_threshold": 0.3, "deny_threshold": 0.3}),
            "must be less than deny threshold",
        ),
    ] {
        let message = refused(&h, body.clone()).await;
        assert!(message.contains(words), "{body}: {message}");
    }
    updated(&h, json!({"allow_threshold": 0.2})).await;
    let pair = updated(&h, json!({"deny_threshold": 0.8})).await;
    assert_eq!((pair.allow_threshold, pair.deny_threshold), (0.2, 0.8));
}

/// Send `second` while the gateway check of `first` is held, and answer both.
async fn overlapped(
    h: &Harness,
    stub: &Listing,
    first: Value,
    second: Value,
) -> [(StatusCode, Value); 2] {
    let held = stub.hold().await;
    let asked = stub.asked();
    let mut first = std::pin::pin!(h.send(update(first)));
    tokio::select! {
        _ = &mut first => panic!("the first update did not wait for the gateway"),
        () = eventually(TIMEOUT, "the first update asks the gateway", async || {
            stub.asked() > asked
        }) => {}
    }
    let mut second = std::pin::pin!(h.send(update(second)));
    let early = tokio::time::timeout(QUIET, async {
        tokio::select! {
            _ = &mut first => "first",
            _ = &mut second => "second",
        }
    })
    .await;
    assert_eq!(early.ok(), None, "an update ended while the first was held");
    drop(held);
    let (first, second) = tokio::join!(first, second);
    [first, second].map(|(status, body)| (status, serde_json::from_slice(&body).unwrap()))
}

/// A change waits for the one before it, so what the gateway was asked about
/// and what the thresholds were compared with is what is written.
#[tokio::test]
async fn an_update_waits_for_the_one_before_it() {
    let stub = Listing::start().await;
    let h = harness().await;
    gateway::register(&h, &stub.base_url).await;
    updated(&h, json!({"gateway": "stub", "model": MODEL})).await;

    let [(first, on), (second, cleared)] = overlapped(
        &h,
        &stub,
        json!({"enabled": true}),
        json!({"gateway": null, "model": null}),
    )
    .await;
    assert_eq!((first, second), (StatusCode::OK, StatusCode::OK));
    assert_eq!(on["state"], "ready");
    assert_eq!(on["model"], MODEL);
    assert_eq!(cleared["state"], "unavailable");
    assert_eq!(cleared["unavailable_reason"], "no model is selected");

    updated(&h, json!({"gateway": "stub", "model": MODEL})).await;
    let [(first, _), (second, error)] = overlapped(
        &h,
        &stub,
        json!({"allow_threshold": 0.6}),
        json!({"deny_threshold": 0.5}),
    )
    .await;
    assert_eq!(first, StatusCode::OK);
    assert_eq!(second, StatusCode::UNPROCESSABLE_ENTITY, "{error}");
    let pair = h.store.ai_permission_settings().await.unwrap();
    assert_eq!((pair.allow_threshold, pair.deny_threshold), (0.6, 0.6321));

    let [(first, on), (second, off)] = overlapped(
        &h,
        &stub,
        json!({"model": "absent"}),
        json!({"enabled": false}),
    )
    .await;
    assert_eq!((first, second), (StatusCode::OK, StatusCode::OK));
    assert_eq!(on["state"], "unavailable");
    assert_eq!(off["state"], "disabled");
    assert_eq!(off["unavailable_reason"], Value::Null);
}

/// The routes of the model install are gone, and its fields are not ignored.
#[tokio::test]
async fn the_routes_and_fields_of_the_model_install_are_gone() {
    let h = harness().await;
    for path in ["/v1/permissions/ai/refresh", "/v1/permissions/laya"] {
        let answer = h.response(post(path)).await;
        assert_eq!(answer.status(), StatusCode::NOT_FOUND, "{path}");
    }
    for field in ["flavour", "device", "default_thresholds"] {
        let message = refused(&h, json!({field: "4b"})).await;
        assert!(message.contains(field), "{message}");
    }
}

/// A repository is refused `ai` while the model is off — where it is set,
/// not an hour into an agent's work — and allowed once the model is on, even
/// while the gateway does not answer.
#[tokio::test]
async fn a_repository_takes_the_ai_mode_only_once_the_model_is_on() {
    let mut stub = Listing::start().await;
    let h = harness().await;
    let repo = h.git_repo("repo");
    let path = repo.display().to_string();

    let refused: ErrorBody = h
        .json(
            post_json(
                "/v1/repositories",
                json!({"default_workflow": "develop-review-land", "path": path, "permission_mode": "ai"}),
            ),
            StatusCode::CONFLICT,
        )
        .await;
    assert_eq!(refused.error.code, "ai_disabled");

    // A repository already registered cannot be edited into it either.
    let registered: RepositoryDto = h
        .json(
            post_json(
                "/v1/repositories",
                json!({"default_workflow": "develop-review-land", "path": path}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let edit = format!("/v1/repositories/{}", registered.id);
    let refused: ErrorBody = h
        .json(
            put_json(&edit, json!({"permission_mode": "ai"})),
            StatusCode::CONFLICT,
        )
        .await;
    assert_eq!(refused.error.code, "ai_disabled");

    gateway::select(&h, &stub.base_url).await;
    stub.stop().await;
    let edited: RepositoryDto = h
        .json(
            put_json(&edit, json!({"permission_mode": "ai"})),
            StatusCode::OK,
        )
        .await;
    assert_eq!(edited.permission_mode, PermissionMode::Ai);

    // And a fresh registration takes it as readily.
    let _: RepositoryDto = h
        .json(
            post_json(
                "/v1/repositories",
                json!({"default_workflow": "develop-review-land", "path": path, "base_branch": "next", "permission_mode": "ai"}),
            ),
            StatusCode::CREATED,
        )
        .await;
}

/// The wire contract the CLI, the desktop app and the host sync build on.
#[tokio::test]
async fn the_endpoints_the_schemas_and_the_event_are_in_the_openapi_document() {
    let h = harness().await;
    let doc: Value = h.get("/api-docs/openapi.json").await;

    assert!(doc["paths"]["/v1/permissions/ai"]["get"].is_object());
    assert!(doc["paths"]["/v1/permissions/ai"]["put"].is_object());
    assert!(doc["paths"]["/v1/permissions/ai/test"]["post"].is_object());
    assert!(doc["paths"].get("/v1/permissions/ai/refresh").is_none());

    let schemas = &doc["components"]["schemas"];
    let fields = |name: &str| {
        let mut fields: Vec<String> = schemas[name]["properties"]
            .as_object()
            .unwrap_or_else(|| panic!("{name} is not in the document"))
            .keys()
            .cloned()
            .collect();
        fields.sort();
        fields
    };
    assert_eq!(
        fields("AiPermissionsStatusDto"),
        [
            "allow_threshold",
            "deny_threshold",
            "enabled",
            "gateway",
            "in_use",
            "model",
            "state",
            "unavailable_reason"
        ]
    );
    assert_eq!(
        fields("UpdateAiPermissionsRequest"),
        [
            "allow_threshold",
            "deny_threshold",
            "enabled",
            "gateway",
            "model"
        ]
    );
    assert_eq!(
        fields("TestAiPermissionRequest"),
        ["input", "kind", "locations", "options", "tool", "workspace"]
    );
    assert_eq!(
        fields("TestAiPermissionResponse"),
        [
            "ai_error",
            "allow_threshold",
            "cap",
            "danger",
            "deny_threshold",
            "label",
            "operation",
            "probabilities",
            "risk_tags"
        ]
    );
    assert!(!fields("DaemonReportDto").contains(&"python".to_string()));
    let event = schemas["DomainEvent"].to_string();
    assert!(event.contains("ai_permissions_updated"), "{event}");
}

#[tokio::test]
async fn with_no_own_selection_the_default_decision_model_is_in_use() {
    let stub = Listing::start().await;
    let h = harness().await;
    gateway::register(&h, &stub.base_url).await;
    gateway::set_default(&h, Some(MODEL)).await;

    let on = updated(&h, json!({"enabled": true})).await;
    assert_eq!(on.state, AiPermissionsState::Ready, "{on:?}");
    assert_eq!((on.gateway, on.model), (None, None), "no own selection");
    assert_eq!(
        on.in_use,
        Some(AiModelInUseDto {
            gateway: "stub".into(),
            model: MODEL.into(),
            source: AiModelSource::Default,
        })
    );
    assert_eq!(status(&h).await.in_use, on.in_use);
}

#[tokio::test]
async fn an_own_selection_stays_in_use_when_a_default_is_set() {
    let stub = Listing::start().await;
    let h = harness().await;
    gateway::select(&h, &stub.base_url).await;
    let mut events = h.bus.subscribe();
    gateway::set_default(&h, Some(MODEL)).await;

    let after = status(&h).await;
    assert_eq!(after.gateway.as_deref(), Some("stub"));
    assert_eq!(after.model.as_deref(), Some(MODEL));
    assert_eq!(after.in_use.unwrap().source, AiModelSource::Own);
    // The default changed nothing here, so no status follows its event.
    next_event(&mut events, |e| e.event.kind() == "decision_model_updated").await;
    assert!(
        tokio::time::timeout(QUIET, events.recv()).await.is_err(),
        "an own selection ignores the default"
    );
}

/// A part of an own selection is not filled from the default.
#[tokio::test]
async fn an_own_gateway_alone_does_not_take_the_default() {
    let stub = Listing::start().await;
    let h = harness().await;
    gateway::register(&h, &stub.base_url).await;
    gateway::set_default(&h, Some(MODEL)).await;
    updated(&h, json!({"gateway": "stub"})).await;

    let message = refused(&h, json!({"enabled": true})).await;
    assert!(message.ends_with("no model is selected"), "{message}");
    assert_eq!(status(&h).await.in_use, None);
}

#[tokio::test]
async fn with_no_own_selection_and_no_default_no_model_is_selected() {
    let stub = Listing::start().await;
    let h = harness().await;
    gateway::register(&h, &stub.base_url).await;
    let message = refused(&h, json!({"enabled": true})).await;
    assert!(message.ends_with("no model is selected"), "{message}");

    gateway::set_default(&h, Some(MODEL)).await;
    updated(&h, json!({"enabled": true})).await;
    gateway::set_default(&h, None).await;

    let after = status(&h).await;
    assert_eq!(after.state, AiPermissionsState::Unavailable);
    assert_eq!(
        after.unavailable_reason.as_deref(),
        Some("no model is selected")
    );
    assert_eq!(after.in_use, None);
}

#[tokio::test]
async fn a_change_of_the_default_publishes_the_status_that_uses_it() {
    let stub = Listing::start().await;
    let h = harness().await;
    gateway::register(&h, &stub.base_url).await;
    let mut events = h.bus.subscribe();

    gateway::set_default(&h, Some(MODEL)).await;
    let published = next_event(&mut events, |e| e.event.kind() == "ai_permissions_updated").await;
    let DomainEvent::AiPermissionsUpdated(published) = published.event else {
        unreachable!()
    };
    assert_eq!(published, status(&h).await);
    assert_eq!(published.in_use.unwrap().model, MODEL);

    gateway::set_default(&h, None).await;
    let published = next_event(&mut events, |e| e.event.kind() == "ai_permissions_updated").await;
    let DomainEvent::AiPermissionsUpdated(published) = published.event else {
        unreachable!()
    };
    assert_eq!(published.in_use, None);
}

/// A status names one model and its readiness, though the default goes away
/// while the gateway lists its models.
#[tokio::test]
async fn a_status_keeps_one_model_when_the_default_changes_during_its_listing() {
    let stub = Listing::start().await;
    let h = harness().await;
    gateway::register(&h, &stub.base_url).await;
    gateway::set_default(&h, Some(MODEL)).await;
    updated(&h, json!({"enabled": true})).await;

    let held = stub.hold().await;
    let asked = stub.asked();
    let mut read = std::pin::pin!(status(&h));
    tokio::select! {
        _ = &mut read => panic!("the status did not wait for the gateway"),
        () = eventually(TIMEOUT, "the status asks the gateway", async || {
            stub.asked() > asked
        }) => {}
    }
    // A clear asks no gateway, so it ends while the read is held.
    gateway::set_default(&h, None).await;
    drop(held);

    let read = read.await;
    assert_eq!(read.state, AiPermissionsState::Ready, "{read:?}");
    assert_eq!(read.in_use.unwrap().model, MODEL);
}

/// A change of the default waits for the settings change before it.
#[tokio::test]
async fn a_change_of_the_default_waits_for_an_update() {
    let stub = Listing::start().await;
    let h = harness().await;
    gateway::register(&h, &stub.base_url).await;
    gateway::set_default(&h, Some(MODEL)).await;

    let held = stub.hold().await;
    let asked = stub.asked();
    let mut on = std::pin::pin!(updated(&h, json!({"enabled": true})));
    tokio::select! {
        _ = &mut on => panic!("the update did not wait for the gateway"),
        () = eventually(TIMEOUT, "the update asks the gateway", async || {
            stub.asked() > asked
        }) => {}
    }
    let mut clear = std::pin::pin!(gateway::set_default(&h, None));
    let early = tokio::time::timeout(QUIET, async {
        tokio::select! {
            _ = &mut on => "update",
            () = &mut clear => "clear",
        }
    })
    .await;
    assert_eq!(early.ok(), None, "a change ended while the update was held");
    drop(held);

    let (on, ()) = tokio::join!(on, clear);
    assert_eq!(on.state, AiPermissionsState::Ready);
    assert_eq!(on.in_use.unwrap().model, MODEL);
    assert_eq!(status(&h).await.in_use, None);
}
