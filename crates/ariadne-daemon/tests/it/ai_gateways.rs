//! AI gateways: the rows, their keys and the models each one lists
//! (ai-gateways).

use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get as route_get;
use serde_json::{Value, json};

use ariadne_api::stream::DomainEvent;
use ariadne_daemon::timeouts::Timeouts;

use crate::common::{Harness, RUNS_OUT, delete, get, harness, next_event, post_json, put_json};

/// How the stub gateway answers `GET /v1/models`.
#[derive(Clone)]
enum Answer {
    Json(StatusCode, Value),
    Text(StatusCode, String),
    /// A `302` with this text, to a path that lists models.
    Moved(&'static str),
    Hang,
}

#[derive(Clone)]
struct Stub {
    answer: Answer,
    /// The `Authorization` value of each request, or `None` without one.
    keys: Arc<Mutex<Vec<Option<String>>>>,
}

struct Gateway {
    base_url: String,
    keys: Arc<Mutex<Vec<Option<String>>>>,
    task: tokio::task::JoinHandle<()>,
}

impl Gateway {
    async fn start(answer: Answer) -> Self {
        let keys = Arc::new(Mutex::new(Vec::new()));
        let app = axum::Router::new()
            .route("/v1/models", route_get(listed))
            .route(
                "/elsewhere",
                route_get(|| async { axum::Json(json!({"data": [{"id": "moved"}]})) }),
            )
            .with_state(Stub {
                answer,
                keys: keys.clone(),
            });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base_url = format!("http://{}/v1", listener.local_addr().unwrap());
        let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self {
            base_url,
            keys,
            task,
        }
    }
}

impl Drop for Gateway {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn listed(State(stub): State<Stub>, headers: HeaderMap) -> Response {
    stub.keys.lock().unwrap().push(
        headers
            .get("authorization")
            .map(|value| value.to_str().unwrap().to_owned()),
    );
    match stub.answer {
        Answer::Json(status, body) => (status, axum::Json(body)).into_response(),
        Answer::Text(status, body) => (status, body).into_response(),
        Answer::Moved(body) => {
            let headers = Redirect::to("/elsewhere").into_response().headers().clone();
            (StatusCode::FOUND, headers, body).into_response()
        }
        Answer::Hang => std::future::pending().await,
    }
}

async fn add(h: &Harness, body: Value) -> Value {
    h.json(post_json("/v1/ai-gateways", body), StatusCode::CREATED)
        .await
}

#[tokio::test]
async fn the_routes_create_read_replace_and_delete_a_gateway() {
    let h = harness().await;
    let created = add(
        &h,
        json!({"name": "omlx", "base_url": "http://127.0.0.1:8000/v1/"}),
    )
    .await;
    assert_eq!(created["name"], "omlx");
    assert_eq!(created["base_url"], "http://127.0.0.1:8000/v1");
    assert_eq!(created["api_key_set"], false);

    let taken = h
        .error(
            post_json(
                "/v1/ai-gateways",
                json!({"name": "omlx", "base_url": "http://other/v1"}),
            ),
            StatusCode::CONFLICT,
        )
        .await;
    assert_eq!(taken.error.code, "conflict");

    let replaced: Value = h
        .json(
            put_json(
                "/v1/ai-gateways/omlx",
                json!({"base_url": "https://gw.test/v1"}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(replaced["base_url"], "https://gw.test/v1");
    let _: Value = h
        .json(
            put_json("/v1/ai-gateways/added", json!({"base_url": "http://b/v1"})),
            StatusCode::OK,
        )
        .await;
    let read: Value = h.get("/v1/ai-gateways/omlx").await;
    assert_eq!(read, replaced);
    let all: Vec<Value> = h.get("/v1/ai-gateways").await;
    let names: Vec<&str> = all.iter().map(|g| g["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["added", "omlx"]);

    let (status, _) = h.send(delete("/v1/ai-gateways/omlx")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    for request in [
        get("/v1/ai-gateways/omlx"),
        get("/v1/ai-gateways/omlx/models"),
        delete("/v1/ai-gateways/omlx"),
    ] {
        let gone = h.error(request, StatusCode::NOT_FOUND).await;
        assert_eq!(gone.error.code, "unknown_ai_gateway");
    }
}

#[tokio::test]
async fn an_update_keeps_or_clears_the_key_and_no_answer_carries_it() {
    let h = harness().await;
    let base = "http://127.0.0.1:8000/v1";
    let put = |body: Value| put_json("/v1/ai-gateways/omlx", body);
    let mut answers = vec![
        add(
            &h,
            json!({"name": "omlx", "base_url": base, "api_key": "s3cret"}),
        )
        .await,
    ];
    let stored = || async { h.store.get_ai_gateway("omlx").await.unwrap().api_key };

    answers.push(h.json(put(json!({"base_url": base})), StatusCode::OK).await);
    assert_eq!(stored().await.as_deref(), Some("s3cret"));
    let changed = json!({"base_url": base, "api_key": "other-s3cret"});
    answers.push(h.json(put(changed), StatusCode::OK).await);
    assert_eq!(stored().await.as_deref(), Some("other-s3cret"));
    answers.push(h.get("/v1/ai-gateways/omlx").await);
    answers.push(h.get("/v1/ai-gateways").await);
    for answer in &answers {
        let text = answer.to_string();
        assert!(text.contains("\"api_key_set\":true"), "{text}");
        assert!(!text.contains("s3cret"), "{text}");
        assert!(!text.contains("\"api_key\""), "{text}");
    }

    let cleared: Value = h
        .json(
            put(json!({"base_url": base, "api_key": ""})),
            StatusCode::OK,
        )
        .await;
    assert_eq!(cleared["api_key_set"], false);
    assert_eq!(stored().await, None);
}

#[tokio::test]
async fn a_bad_field_is_a_400_that_names_it() {
    let h = harness().await;
    let good = "http://127.0.0.1:8000/v1";
    for (name, base_url, key, field) in [
        ("a b", good, "k", "ai_gateways.a b.name"),
        ("", good, "k", "ai_gateways..name"),
        ("local", good, "k", "ai_gateways.local.name"),
        ("gw", "not a url", "k", "ai_gateways.gw.base_url"),
        ("gw", "ftp://box/v1", "k", "ai_gateways.gw.base_url"),
        ("gw", "http://box/v1?a=b", "k", "ai_gateways.gw.base_url"),
        ("gw", good, "two\nlines", "ai_gateways.gw.api_key"),
    ] {
        let body = json!({"name": name, "base_url": base_url, "api_key": key});
        let error = h
            .error(post_json("/v1/ai-gateways", body), StatusCode::BAD_REQUEST)
            .await;
        assert!(error.error.message.contains(field), "{:?}", error.error);
    }
    let error = h
        .error(
            put_json("/v1/ai-gateways/gw", json!({"base_url": "ftp://box"})),
            StatusCode::BAD_REQUEST,
        )
        .await;
    assert!(error.error.message.contains("ai_gateways.gw.base_url"));
    let all: Vec<Value> = h.get("/v1/ai-gateways").await;
    assert!(all.is_empty(), "{all:?}");
}

#[tokio::test]
async fn each_change_publishes_the_gateway_without_its_key() {
    let h = harness().await;
    let mut events = h.bus.subscribe();
    let base = "http://127.0.0.1:8000/v1";
    add(
        &h,
        json!({"name": "omlx", "base_url": base, "api_key": "s3cret"}),
    )
    .await;
    let _: Value = h
        .json(
            put_json("/v1/ai-gateways/omlx", json!({"base_url": "http://b/v1"})),
            StatusCode::OK,
        )
        .await;
    h.send(delete("/v1/ai-gateways/omlx")).await;
    for (kind, url) in [
        ("ai_gateway_updated", base),
        ("ai_gateway_updated", "http://b/v1"),
        ("ai_gateway_deleted", "http://b/v1"),
    ] {
        let event = next_event(&mut events, |e| {
            matches!(
                e.event,
                DomainEvent::AiGatewayUpdated(_) | DomainEvent::AiGatewayDeleted(_)
            )
        })
        .await
        .event;
        assert_eq!(event.kind(), kind);
        let payload = event.payload();
        assert_eq!(payload["name"], "omlx");
        assert_eq!(payload["base_url"], url);
        assert_eq!(payload["api_key_set"], true);
        assert!(!payload.to_string().contains("s3cret"), "{payload}");
    }
}

#[tokio::test]
async fn models_marks_the_decision_models_and_sends_the_key() {
    let gateway = Gateway::start(Answer::Json(
        StatusCode::OK,
        json!({"object": "list", "data": [
            {"id": "d3-ultra-27B-MLX-8bit", "object": "model", "owned_by": "omlx",
             "model_type": "decision", "max_model_len": 262144},
            {"id": "chat", "object": "model", "model_type": "llm"},
            {"id": "plain", "object": "model"},
        ]}),
    ))
    .await;
    let h = harness().await;
    add(
        &h,
        json!({"name": "keyed", "base_url": gateway.base_url, "api_key": "s3cret"}),
    )
    .await;
    add(&h, json!({"name": "open", "base_url": gateway.base_url})).await;
    let models: Value = h.get("/v1/ai-gateways/keyed/models").await;
    assert_eq!(
        models,
        json!({"items": [
            {"id": "d3-ultra-27B-MLX-8bit", "model_type": "decision", "decision": true,
             "details": {"object": "model", "owned_by": "omlx", "max_model_len": 262144}},
            {"id": "chat", "model_type": "llm", "decision": false,
             "details": {"object": "model"}},
            {"id": "plain", "model_type": null, "decision": false,
             "details": {"object": "model"}},
        ]})
    );
    let _: Value = h.get("/v1/ai-gateways/open/models").await;
    assert_eq!(
        *gateway.keys.lock().unwrap(),
        [Some("Bearer s3cret".to_owned()), None]
    );
}

#[tokio::test]
async fn model_details_never_repeat_the_key() {
    let key = "s3cret";
    let gateway = Gateway::start(Answer::Json(
        StatusCode::OK,
        json!({"data": [{
            "id": "chat",
            "note": format!("key {key}"),
            "links": [{"url": format!("http://a/?key={key}"), key: 1}],
            "size": 7,
        }]}),
    ))
    .await;
    let h = harness().await;
    add(
        &h,
        json!({"name": "gw", "base_url": gateway.base_url, "api_key": key}),
    )
    .await;
    let models: Value = h.get("/v1/ai-gateways/gw/models").await;
    assert_eq!(
        models["items"][0]["details"],
        json!({
            "note": "key [key]",
            "links": [{"url": "http://a/?key=[key]", "[key]": 1}],
            "size": 7,
        })
    );
}

/// The `502` that the gateway at `base_url` gives, as its message.
async fn unreachable(h: &Harness, base_url: &str) -> String {
    let _: Value = h
        .json(
            put_json("/v1/ai-gateways/gw", json!({"base_url": base_url})),
            StatusCode::OK,
        )
        .await;
    let error = h
        .error(get("/v1/ai-gateways/gw/models"), StatusCode::BAD_GATEWAY)
        .await;
    assert_eq!(error.error.code, "ai_gateway_unreachable");
    error.error.message
}

#[tokio::test]
async fn a_refusal_is_a_502_with_the_gateways_own_words() {
    let h = harness().await;
    let refusing = Gateway::start(Answer::Json(
        StatusCode::UNAUTHORIZED,
        json!({"error": {"message": "Invalid API key provided"}}),
    ))
    .await;
    let message = unreachable(&h, &refusing.base_url).await;
    let error = h
        .error(
            put_json(
                "/v1/decision-model",
                json!({"gateway": "gw", "model": "chosen"}),
            ),
            StatusCode::BAD_GATEWAY,
        )
        .await;
    assert_eq!(error.error.code, "ai_gateway_unreachable");
    assert_eq!(error.error.message, message);
    assert!(message.contains("401"), "{message}");
    assert!(message.contains("Invalid API key provided"), "{message}");

    let odd = Gateway::start(Answer::Json(StatusCode::OK, json!({"models": []}))).await;
    let message = unreachable(&h, &odd.base_url).await;
    assert!(message.contains("not a model list"), "{message}");

    // A port that was bound and let go: nothing listens there.
    let free = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = free.local_addr().unwrap();
    drop(free);
    unreachable(&h, &format!("http://{address}/v1")).await;
}

#[tokio::test]
async fn a_gateway_error_never_repeats_the_key() {
    let h = harness().await;
    // JSON and debug text write this key with an escaped quote.
    let key = "sk-first\"second-third";
    let denied = StatusCode::UNAUTHORIZED;
    let answers = [
        Answer::Json(
            denied,
            json!({"error": {"message": format!("no key {key} here")}}),
        ),
        Answer::Json(denied, json!({"detail": format!("no key {key} here")})),
        Answer::Text(denied, format!("no key {key} here")),
        // The cut of a long answer falls inside the key.
        Answer::Text(denied, format!("{}{key}", "x".repeat(470))),
        Answer::Json(StatusCode::OK, json!({"data": key})),
    ];
    for answer in answers {
        let gateway = Gateway::start(answer).await;
        let _: Value = h
            .json(
                put_json(
                    "/v1/ai-gateways/gw",
                    json!({"base_url": gateway.base_url, "api_key": key}),
                ),
                StatusCode::OK,
            )
            .await;
        let message = unreachable(&h, &gateway.base_url).await;
        assert!(!message.contains("sk-first"), "{message}");
        assert!(!message.contains("second"), "{message}");
    }
}

#[tokio::test]
async fn a_redirect_is_a_502_and_is_not_followed() {
    let h = harness().await;
    let gateway = Gateway::start(Answer::Moved("the API moved")).await;
    let message = unreachable(&h, &gateway.base_url).await;
    assert!(message.contains("302"), "{message}");
    assert!(message.contains("the API moved"), "{message}");
}

#[tokio::test]
async fn a_gateway_that_hangs_is_a_502_when_the_timeout_runs_out() {
    let h = harness()
        .timeouts(Timeouts {
            ai_gateway_models: RUNS_OUT,
            ..Timeouts::default()
        })
        .await;
    let hanging = Gateway::start(Answer::Hang).await;
    let message = unreachable(&h, &hanging.base_url).await;
    assert!(message.contains("no answer within"), "{message}");
}

#[test]
fn a_model_list_is_bounded_by_three_seconds() {
    assert_eq!(Timeouts::default().ai_gateway_models.as_secs(), 3);
}

#[tokio::test]
async fn openapi_carries_the_routes_the_dtos_and_the_events() {
    let h = harness().await;
    let document: Value = h.get("/api-docs/openapi.json").await;
    for (path, methods) in [
        ("/v1/ai-gateways", vec!["get", "post"]),
        ("/v1/ai-gateways/{name}", vec!["get", "put", "delete"]),
        ("/v1/ai-gateways/{name}/models", vec!["get"]),
        ("/v1/decision-model", vec!["get", "put"]),
    ] {
        for method in methods {
            assert!(
                document["paths"][path][method].is_object(),
                "{method} {path}"
            );
        }
    }
    let schemas = &document["components"]["schemas"];
    for name in [
        "AiGatewayDto",
        "CreateAiGatewayRequest",
        "UpdateAiGatewayRequest",
        "AiGatewayModelDto",
        "AiGatewayModelsResponse",
        "DecisionModelDto",
    ] {
        assert!(schemas[name].is_object(), "{name}");
    }
    assert!(schemas["AiGatewayDto"]["properties"]["api_key"].is_null());
    let event = schemas["DomainEvent"].to_string();
    assert!(event.contains("ai_gateway_updated"), "{event}");
    assert!(event.contains("ai_gateway_deleted"), "{event}");
    assert!(event.contains("decision_model_updated"), "{event}");
}

#[tokio::test]
async fn the_default_can_be_set_and_cleared_even_after_gateway_deletion() {
    use crate::common::gateway::{self, Listing, MODEL};
    let h = harness().await;
    let stub = Listing::start().await;
    gateway::register(&h, &stub.base_url).await;
    let mut events = h.bus.subscribe();
    let route = "/v1/decision-model";
    let blank = json!({"gateway": null, "model": null});
    let chosen = json!({"gateway": "stub", "model": MODEL});
    assert_eq!(h.get::<Value>(route).await, blank);
    for expected in [chosen.clone(), chosen.clone(), blank.clone()] {
        if expected == blank {
            let (status, _) = h.send(delete("/v1/ai-gateways/stub")).await;
            assert_eq!(status, StatusCode::NO_CONTENT);
            assert_eq!(h.get::<Value>(route).await, chosen);
        }
        let answer: Value = h
            .json(put_json(route, expected.clone()), StatusCode::OK)
            .await;
        assert_eq!(answer, expected);
        let event = next_event(&mut events, |e| e.event.kind() == "decision_model_updated").await;
        assert_eq!(event.event.payload(), expected);
        assert_eq!(h.get::<Value>(route).await, expected);
    }
}

#[tokio::test]
async fn only_a_complete_pair_from_the_gateways_decision_models_is_accepted() {
    use crate::common::gateway::{self, CHAT_MODEL, Listing, MODEL};
    let h = harness().await;
    let stub = Listing::start().await;
    gateway::register(&h, &stub.base_url).await;
    for (body, reason) in [
        (json!({"gateway": "missing", "model": MODEL}), "missing"),
        (
            json!({"gateway": "stub", "model": CHAT_MODEL}),
            "not a decision model",
        ),
        (
            json!({"gateway": "stub", "model": "unlisted"}),
            "not a decision model",
        ),
        (json!({"gateway": null, "model": MODEL}), "both"),
    ] {
        let error = h
            .error(
                put_json("/v1/decision-model", body),
                StatusCode::BAD_REQUEST,
            )
            .await;
        assert!(error.error.message.contains(reason), "{error:?}");
    }
    let error = h
        .error(
            put_json("/v1/decision-model", json!({"gateway": "stub"})),
            StatusCode::UNPROCESSABLE_ENTITY,
        )
        .await;
    assert!(error.error.message.contains("model"));
    assert_eq!(
        h.get::<Value>("/v1/decision-model").await,
        json!({"gateway": null, "model": null})
    );
}
