//! `ariadne ai-gateway` through the executable and a stub daemon (ai-gateways).
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::Request;
use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Json};
use serde_json::{Value, json};

type Seen = Arc<Mutex<Vec<(String, String, Value)>>>;

fn gateway(key: bool) -> Value {
    json!({
        "name": "omlx", "base_url": "http://127.0.0.1:8000/v1", "api_key_set": key,
        "coding_models": ["qwen", "glm"],
        "created_at": "2026-12-28T00:00:00Z", "updated_at": "2026-12-28T00:00:00Z"
    })
}

/// A daemon that records each request, holds the one gateway `omlx`, and
/// answers a 404 for the name `gone`.
async fn daemon() -> (String, Seen) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let seen: Seen = Arc::default();
    let log = Arc::clone(&seen);
    let app = Router::new().fallback(move |method: Method, request: Request| {
        let log = Arc::clone(&log);
        async move {
            let path = request.uri().path().to_owned();
            let bytes = axum::body::to_bytes(request.into_body(), usize::MAX)
                .await
                .unwrap();
            let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
            log.lock()
                .unwrap()
                .push((method.to_string(), path.clone(), body.clone()));
            if path.ends_with("/gone") {
                let error = json!({"error": {"code": "unknown_ai_gateway", "message": "AI gateway not found: gone"}});
                return (StatusCode::NOT_FOUND, Json(error)).into_response();
            }
            if path.ends_with("/models") {
                return Json(json!({"items": [
                    {"id": "d3-ultra", "model_type": "decision", "decision": true},
                    {"id": "plain", "model_type": null, "decision": false}
                ]}))
                .into_response();
            }
            match (method, path.as_str()) {
                (Method::GET, "/v1/decision-model") => {
                    Json(json!({"gateway": "omlx", "model": "d3-ultra"})).into_response()
                }
                (Method::PUT, "/v1/decision-model") => Json(body).into_response(),
                (Method::PUT, "/v1/ai-gateways/omlx/coding-models") => {
                    let mut changed = gateway(true);
                    changed["coding_models"] = body["models"].clone();
                    Json(changed).into_response()
                }
                (Method::GET, "/v1/ai-gateways") => {
                    let mut open = gateway(false);
                    open["name"] = json!("open");
                    Json(json!([gateway(true), open])).into_response()
                }
                (Method::POST, _) => (StatusCode::CREATED, Json(gateway(true))).into_response(),
                (Method::DELETE, _) => StatusCode::NO_CONTENT.into_response(),
                _ => Json(gateway(true)).into_response(),
            }
        }
    });
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (endpoint, seen)
}

/// Run `ariadne ai-gateway ARGS`: the exit code, stdout and stderr.
async fn run(endpoint: &str, args: &[&str]) -> (Option<i32>, String, String) {
    let output = tokio::process::Command::new(env!("CARGO_BIN_EXE_ariadne"))
        .args(["--endpoint", endpoint, "ai-gateway"])
        .args(args)
        .env("ARIADNE_TELEMETRY", "off")
        .output()
        .await
        .unwrap();
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// The cells of the table row that starts with `name`.
fn cells(table: &str, name: &str) -> Vec<String> {
    table
        .lines()
        .map(|line| line.split_whitespace().map(str::to_owned).collect())
        .find(|cells: &Vec<String>| cells.first().is_some_and(|first| first == name))
        .unwrap_or_else(|| panic!("no row {name} in {table}"))
}

#[tokio::test]
async fn ls_prints_the_url_and_whether_a_key_is_set() {
    let (endpoint, _) = daemon().await;
    let (code, table, error) = run(&endpoint, &["ls"]).await;
    assert_eq!(code, Some(0), "{error}");
    assert_eq!(
        cells(&table, "omlx"),
        ["omlx", "http://127.0.0.1:8000/v1", "set"]
    );
    assert_eq!(
        cells(&table, "open"),
        ["open", "http://127.0.0.1:8000/v1", "—"]
    );
}

#[tokio::test]
async fn models_marks_the_decision_models_and_the_default() {
    let (endpoint, seen) = daemon().await;
    let (code, table, error) = run(&endpoint, &["models", "omlx"]).await;
    assert_eq!(code, Some(0), "{error}");
    assert_eq!(
        cells(&table, "d3-ultra"),
        ["d3-ultra", "decision", "✓", "✓"]
    );
    assert_eq!(cells(&table, "plain"), ["plain", "—", "—", "—"]);
    assert_eq!(seen.lock().unwrap()[0].1, "/v1/ai-gateways/omlx/models");
}

#[tokio::test]
async fn add_posts_the_gateway_and_prints_its_row() {
    let (endpoint, seen) = daemon().await;
    let url = "http://127.0.0.1:8000/v1";
    let (code, table, error) = run(
        &endpoint,
        &["add", "omlx", "--base-url", url, "--api-key", "s3cret"],
    )
    .await;
    assert_eq!(code, Some(0), "{error}");
    assert_eq!(cells(&table, "omlx"), ["omlx", url, "set"]);
    assert_eq!(
        *seen.lock().unwrap(),
        [(
            "POST".to_owned(),
            "/v1/ai-gateways".to_owned(),
            json!({"name": "omlx", "base_url": url, "api_key": "s3cret"})
        )]
    );
}

/// The route writes the whole row, so an edit sends the URL that stays, and
/// sends a key only where a flag names one.
#[tokio::test]
async fn edit_changes_only_what_a_flag_names() {
    let kept = "http://127.0.0.1:8000/v1";
    for (args, sent) in [
        (
            vec!["--base-url", "http://box/v1"],
            json!({"base_url": "http://box/v1"}),
        ),
        (
            vec!["--api-key", "new"],
            json!({"base_url": kept, "api_key": "new"}),
        ),
        (
            vec!["--clear-api-key"],
            json!({"base_url": kept, "api_key": ""}),
        ),
    ] {
        let (endpoint, seen) = daemon().await;
        let mut full = vec!["edit", "omlx"];
        full.extend(&args);
        let (code, _, error) = run(&endpoint, &full).await;
        assert_eq!(code, Some(0), "{args:?}: {error}");
        let seen = seen.lock().unwrap();
        let (method, path, body) = seen.last().unwrap();
        assert_eq!(
            (method.as_str(), path.as_str()),
            ("PUT", "/v1/ai-gateways/omlx")
        );
        assert_eq!(*body, sent, "{args:?}");
    }
}

#[tokio::test]
async fn edit_writes_nothing_with_no_flag_two_key_flags_or_an_unknown_name() {
    let (endpoint, seen) = daemon().await;
    for args in [
        vec!["edit", "omlx"],
        vec!["edit", "omlx", "--api-key", "k", "--clear-api-key"],
    ] {
        let (code, _, error) = run(&endpoint, &args).await;
        assert_eq!(code, Some(2), "{args:?}: {error}");
    }
    assert!(seen.lock().unwrap().is_empty());
    let (code, _, error) = run(&endpoint, &["edit", "gone", "--api-key", "k"]).await;
    assert_ne!(code, Some(0));
    assert!(error.contains("AI gateway not found: gone"), "{error}");
    assert!(
        seen.lock()
            .unwrap()
            .iter()
            .all(|(method, ..)| method == "GET")
    );
}

#[tokio::test]
async fn rm_deletes_the_gateway_and_prints_its_name() {
    let (endpoint, seen) = daemon().await;
    let (code, out, error) = run(&endpoint, &["rm", "omlx"]).await;
    assert_eq!(code, Some(0), "{error}");
    assert_eq!(out.trim(), "omlx");
    let seen = seen.lock().unwrap();
    assert_eq!(
        (seen[0].0.as_str(), seen[0].1.as_str()),
        ("DELETE", "/v1/ai-gateways/omlx")
    );
}

#[tokio::test]
async fn default_reads_sets_and_clears_the_pair() {
    let (endpoint, seen) = daemon().await;
    for (args, expected) in [
        (vec!["default"], "d3-ultra"),
        (vec!["default", "omlx", "chat"], "chat"),
        (vec!["default", "--clear"], "No default decision model"),
    ] {
        let (code, output, error) = run(&endpoint, &args).await;
        assert_eq!(code, Some(0), "{error}");
        assert!(output.contains(expected), "{output}");
    }
    let seen = seen.lock().unwrap();
    assert_eq!(
        seen.as_slice(),
        [
            ("GET".into(), "/v1/decision-model".into(), Value::Null),
            (
                "PUT".into(),
                "/v1/decision-model".into(),
                json!({"gateway":"omlx","model":"chat"})
            ),
            (
                "PUT".into(),
                "/v1/decision-model".into(),
                json!({"gateway":null,"model":null})
            ),
        ]
    );
}

#[tokio::test]
async fn default_refuses_writes_to_other_hosts() {
    let (endpoint, seen) = daemon().await;
    for args in [
        &["default", "--host", "far", "omlx", "d3-ultra"][..],
        &["default", "--host", "all", "--clear"][..],
    ] {
        let (code, _, error) = run(&endpoint, args).await;
        assert_ne!(code, Some(0));
        assert!(error.contains("run it with --host local"), "{error}");
    }
    assert!(
        seen.lock()
            .unwrap()
            .iter()
            .all(|(method, _, _)| method == "GET")
    );
}

#[tokio::test]
async fn coding_shows_adds_and_removes_the_coding_models() {
    for (args, sent, shown) in [
        (vec!["coding", "ls", "omlx"], None, vec!["qwen", "glm"]),
        (
            vec!["coding", "add", "omlx", "org/new"],
            Some(json!({"models": ["qwen", "glm", "org/new"]})),
            vec!["qwen", "glm", "org/new"],
        ),
        (
            vec!["coding", "rm", "omlx", "qwen"],
            Some(json!({"models": ["glm"]})),
            vec!["glm"],
        ),
    ] {
        let (endpoint, seen) = daemon().await;
        let (code, table, error) = run(&endpoint, &args).await;
        assert_eq!(code, Some(0), "{args:?}: {error}");
        let ids: Vec<&str> = table.lines().skip(1).map(str::trim).collect();
        assert_eq!(ids, shown, "{table}");
        let seen = seen.lock().unwrap();
        let write = seen.iter().find(|(method, ..)| method != "GET");
        assert_eq!(
            write.map(|(method, path, body)| (method.as_str(), path.as_str(), body)),
            sent.as_ref()
                .map(|body| ("PUT", "/v1/ai-gateways/omlx/coding-models", body))
        );
    }
}

#[tokio::test]
async fn coding_writes_nothing_for_a_model_that_is_not_selected_or_another_host() {
    for (args, reason) in [
        (
            vec!["coding", "rm", "omlx", "other"],
            "other is not a coding model of AI gateway omlx",
        ),
        (
            vec!["coding", "add", "gone", "qwen"],
            "AI gateway not found: gone",
        ),
        (
            vec!["coding", "add", "--host", "far", "omlx", "qwen"],
            "run it with --host local",
        ),
        (
            vec!["coding", "ls", "--host", "far", "omlx"],
            "run it with --host local",
        ),
    ] {
        let (endpoint, seen) = daemon().await;
        let (code, _, error) = run(&endpoint, &args).await;
        assert_ne!(code, Some(0));
        assert!(error.contains(reason), "{error}");
        let seen = seen.lock().unwrap();
        assert!(seen.iter().all(|(method, ..)| method == "GET"), "{seen:?}");
    }
}
