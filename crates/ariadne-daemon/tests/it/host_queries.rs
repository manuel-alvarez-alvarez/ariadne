//! The query routes of a host and of every host (hosts): the local daemon runs
//! a request on a configured host's daemon, or on all of them, and merges. A
//! PromQL query on all of them runs once, over the series of every host.
//! The far daemon is a second harness served on a loopback port.

use crate::common;

use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::IntoResponse;
use serde_json::{Value, json};

use ariadne_api::hosts::{HostDto, HostStatus};
use ariadne_store::telemetry::{MetricKind, MetricPoint, NewLogRecord};

use common::acp::{discovery_settled, registry_home, script, stub_acp_agent};
use common::{Harness, TIMEOUT, eventually, get, harness, post_json};

/// 2026-01-01T10:00:00Z, in Unix seconds.
const T: i64 = 1_767_261_600;

fn at(offset_seconds: i64) -> String {
    chrono::DateTime::from_timestamp(T + offset_seconds, 0)
        .unwrap()
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// One token counter and one log line, each with `tokens` and `line` to tell
/// the daemons apart.
async fn seed(h: &Harness, tokens: f64, line: &str) {
    h.telemetry_store
        .write_metrics(&[MetricPoint {
            name: "ariadne.tokens".into(),
            kind: MetricKind::Counter,
            unit: Some("{token}".into()),
            description: Some("tokens".into()),
            labels: json!({"seat": "agent"}),
            timestamp: at(-60),
            value: tokens,
        }])
        .await
        .unwrap();
    h.telemetry_store
        .write_logs(&[NewLogRecord {
            ts: at(-60),
            observed_ts: at(-60),
            severity_number: None,
            severity_text: Some("INFO".into()),
            body: Some(line.into()),
            service: Some("ariadned".into()),
            scope: None,
            target: None,
            attributes: json!({}),
            trace_id: None,
            span_id: None,
        }])
        .await
        .unwrap();
}

/// A local daemon with the hosts `far` (the second daemon), `dead` (nothing
/// listens) and `box` (an ssh forward that is not up), and the far daemon.
async fn pair() -> (Harness, Harness, tempfile::TempDir) {
    pair_with(harness().await).await
}

/// [`pair`] with `far` as the far daemon.
async fn pair_with(far: Harness) -> (Harness, Harness, tempfile::TempDir) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let router = far.router.clone();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(
        home.join("host-fixture.toml"),
        // No `ssh` runs: the forward of `box` cannot start.
        format!(
            "ssh_bin = \"{}\"\n\
             [hosts.far]\nendpoint = \"http://{address}\"\n\
             [hosts.dead]\nendpoint = \"http://127.0.0.1:1\"\n\
             [hosts.box]\nendpoint = \"ssh://me@box\"\n",
            dir.path().join("no-ssh").display()
        ),
    )
    .unwrap();
    std::fs::write(
        home.join("config.toml"),
        format!("ssh_bin = {:?}", dir.path().join("no-ssh")),
    )
    .unwrap();
    let local = harness().home(home).await;
    // The checks make `far` ready. `dead` and `box` never are.
    local.state.hosts.start();
    eventually(TIMEOUT, "the host far ready", || async {
        let hosts: Vec<HostDto> = local.get("/v1/hosts").await;
        hosts[1].status == HostStatus::Ready
    })
    .await;
    seed(&local, 30.0, "local line").await;
    seed(&far, 7.0, "far line").await;
    (local, far, dir)
}

fn query_uri(host: &str, path: &str, params: &[(&str, &str)]) -> String {
    format!(
        "/v1/hosts/{host}/{path}?{}",
        serde_urlencoded::to_string(params).unwrap()
    )
}

async fn data(h: &Harness, uri: &str) -> Value {
    let body: Value = h.get(uri).await;
    assert_eq!(body["status"], "success", "{body}");
    body
}

fn instant(host: &str) -> String {
    query_uri(
        host,
        "api/v1/query",
        &[
            ("query", r#"ariadne_tokens_total{seat="agent"}"#),
            ("time", &T.to_string()),
        ],
    )
}

#[tokio::test]
async fn a_named_host_answers_from_its_own_daemon_and_local_from_this_one() {
    let (local, _far, _dir) = pair().await;
    let far = data(&local, &instant("far")).await;
    assert_eq!(far["data"]["result"][0]["value"][1], "7");
    let own = data(&local, &instant("local")).await;
    assert_eq!(own["data"]["result"][0]["value"][1], "30");
    // The answer is the far daemon's, so it carries no host label.
    assert!(far["data"]["result"][0]["metric"]["host"].is_null());
}

#[tokio::test]
async fn an_unknown_host_is_404_and_a_host_that_is_not_ready_is_503() {
    let (local, _far, _dir) = pair().await;
    let error = local
        .error(get(&instant("nowhere")), StatusCode::NOT_FOUND)
        .await;
    assert!(error.error.message.contains("nowhere"), "{error:?}");

    let hosts: Vec<HostDto> = local.get("/v1/hosts").await;
    let status = hosts.iter().find(|h| h.name == "box").unwrap().status;
    let error = local
        .error(get(&instant("box")), StatusCode::SERVICE_UNAVAILABLE)
        .await;
    let status = format!("{status:?}").to_lowercase();
    assert!(error.error.message.contains(&status), "{error:?}");
}

#[tokio::test]
async fn all_merges_every_ready_host_with_a_host_label_and_lists_failures() {
    let (local, _far, _dir) = pair().await;
    let body = data(&local, &instant("all")).await;
    let mut hosts: Vec<(String, String)> = body["data"]["result"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["metric"]["host"].as_str().unwrap().to_string(),
                s["value"][1].as_str().unwrap().to_string(),
            )
        })
        .collect();
    hosts.sort();
    assert_eq!(
        hosts,
        [("far".into(), "7".into()), ("local".into(), "30".into())]
    );
    assert_eq!(body["data"]["resultType"], "vector");
    let warnings = body["warnings"].to_string();
    assert!(warnings.contains("dead"), "{warnings}");
    assert!(warnings.contains("box"), "{warnings}");
}

#[tokio::test]
async fn all_labels_streams_series_and_label_values_with_the_host() {
    let (local, _far, _dir) = pair().await;
    let range = [
        ("query", r#"{service="ariadned"}"#.to_string()),
        ("start", (T - 300).to_string()),
        ("end", (T + 300).to_string()),
    ];
    let range: Vec<(&str, &str)> = range.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let streams = data(&local, &query_uri("all", "loki/api/v1/query_range", &range)).await;
    let mut seen: Vec<(String, String)> = streams["data"]["result"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["stream"]["host"].as_str().unwrap().to_string(),
                s["values"][0][1].as_str().unwrap().to_string(),
            )
        })
        .collect();
    seen.sort();
    assert_eq!(
        seen,
        [
            ("far".into(), "far line".into()),
            ("local".into(), "local line".into())
        ]
    );

    let series = data(
        &local,
        &query_uri(
            "all",
            "api/v1/series",
            &[("match[]", "ariadne_tokens_total")],
        ),
    )
    .await;
    let mut hosts: Vec<&str> = series["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["host"].as_str().unwrap())
        .collect();
    hosts.sort();
    assert_eq!(hosts, ["far", "local"]);

    let labels = data(&local, &query_uri("all", "api/v1/labels", &[])).await;
    assert!(labels["data"].as_array().unwrap().contains(&json!("host")));
    let values = data(&local, &query_uri("all", "api/v1/label/host/values", &[])).await;
    assert_eq!(values["data"], json!(["far", "local"]));
}

#[tokio::test]
async fn a_query_every_host_refuses_answers_its_400() {
    let (local, _far, _dir) = pair().await;
    let (status, body) = local
        .send(get(&query_uri(
            "all",
            "loki/api/v1/query",
            &[("query", "topk(")],
        )))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let body: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(body["errorType"], "bad_data", "{body}");
}

#[tokio::test]
async fn all_keeps_the_flat_shape_of_the_index_stats() {
    let (local, _far, _dir) = pair().await;
    let body: Value = local.get("/v1/hosts/all/loki/api/v1/index/stats").await;
    for key in ["streams", "chunks", "entries", "bytes"] {
        assert_eq!(body[key], 0, "{body}");
    }
    assert!(body["data"].is_null(), "{body}");
    assert!(body["warnings"].to_string().contains("dead"), "{body}");
}

#[tokio::test]
async fn all_keeps_the_warnings_on_a_parsed_query() {
    let (local, _far, _dir) = pair().await;
    let body = data(
        &local,
        &query_uri("all", "api/v1/parse_query", &[("query", "up")]),
    )
    .await;
    assert!(body["warnings"].to_string().contains("dead"), "{body}");
}

#[tokio::test]
async fn all_keeps_an_attribute_already_named_exported_host() {
    let (local, _far, _dir) = pair().await;
    local
        .telemetry_store
        .write_metrics(&[MetricPoint {
            name: "collision".into(),
            kind: MetricKind::Counter,
            unit: None,
            description: None,
            labels: json!({"host": "original", "exported_host": "keep-me"}),
            timestamp: at(-60),
            value: 1.0,
        }])
        .await
        .unwrap();
    let series = data(
        &local,
        &query_uri("all", "api/v1/series", &[("match[]", "collision_total")]),
    )
    .await;
    let set = &series["data"][0];
    assert_eq!(set["host"], "local", "{series}");
    assert_eq!(set["exported_host"], "keep-me", "{series}");
    assert_eq!(set["exported_exported_host"], "original", "{series}");
}

#[tokio::test]
async fn openapi_carries_the_host_query_routes() {
    let h = harness().await;
    let doc: Value = h.get("/api-docs/openapi.json").await;
    for path in [
        "/v1/hosts/{host}/api/v1/query",
        "/v1/hosts/{host}/api/v1/label/{name}/values",
        "/v1/hosts/{host}/loki/api/v1/query_range",
        "/v1/hosts/{host}/-/healthy",
    ] {
        assert!(doc["paths"][path]["get"].is_object(), "{path}");
    }
    assert!(doc["paths"]["/v1/hosts/{host}/api/v1/query"]["post"].is_object());
}

#[tokio::test]
async fn a_host_serves_its_models_and_an_unknown_or_unready_one_is_refused() {
    // The far daemon discovers two models from its own agent. The local one
    // has none, so only the far daemon's catalog can answer with them.
    let stub_dir = tempfile::tempdir().unwrap();
    let mut offer = script();
    offer["config_options"] = json!([{
        "id": "model-id", "name": "Model", "category": "model", "type": "select",
        "currentValue": "old-model",
        "options": [
            {"value": "old-model", "name": "The old one"},
            {"value": "new-model", "name": "The new one"},
        ],
    }]);
    let stub = stub_acp_agent(stub_dir.path(), offer);
    let far = harness().home(registry_home(&stub)).discover_agents().await;
    discovery_settled(&far, &stub).await;
    let (local, far, _dir) = pair_with(far).await;

    let answer: Vec<Value> = local.get("/v1/hosts/far/models").await;
    let want: Vec<Value> = far.get("/v1/models").await;
    let ids: Vec<&str> = answer.iter().map(|m| m["id"].as_str().unwrap()).collect();
    assert!(ids.iter().any(|id| id.ends_with(":old-model")), "{ids:?}");
    assert!(ids.iter().any(|id| id.ends_with(":new-model")), "{ids:?}");
    assert_eq!(answer, want);

    let own: Vec<Value> = local.get("/v1/hosts/local/models").await;
    let local_want: Vec<Value> = local.get("/v1/models").await;
    assert_eq!(own, local_want);
    assert_ne!(own, answer);

    local
        .error(get("/v1/hosts/nowhere/models"), StatusCode::NOT_FOUND)
        .await;
    let error = local
        .error(
            get("/v1/hosts/dead/models"),
            StatusCode::SERVICE_UNAVAILABLE,
        )
        .await;
    assert!(
        error.error.message.contains("connecting") || error.error.message.contains("down"),
        "{error:?}"
    );
}

const SERIES_DATA: &str = "/v1/telemetry/series-data";

/// [`pair`], with each read the far daemon gets: the body of a series
/// request, or the path of a query route.
async fn recorded_pair() -> (Harness, Harness, tempfile::TempDir, Arc<Mutex<Vec<Value>>>) {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&requests);
    let mut far = harness().await;
    far.router =
        far.router
            .clone()
            .layer(middleware::from_fn(move |request: Request, next: Next| {
                let sink = Arc::clone(&sink);
                async move {
                    let path = request.uri().path();
                    if path.starts_with("/api/v1/") {
                        sink.lock().unwrap().push(json!(path));
                    }
                    if path != SERIES_DATA {
                        return next.run(request).await;
                    }
                    let (parts, body) = request.into_parts();
                    let body = axum::body::to_bytes(body, usize::MAX).await.unwrap();
                    sink.lock()
                        .unwrap()
                        .push(serde_json::from_slice(&body).unwrap());
                    next.run(Request::from_parts(parts, Body::from(body))).await
                }
            }));
    let (local, far, dir) = pair_with(far).await;
    (local, far, dir, requests)
}

async fn write(h: &Harness, name: &str, unit: &str, labels: Value, points: &[(i64, f64)]) {
    for (offset, value) in points {
        h.telemetry_store
            .write_metrics(&[MetricPoint {
                name: name.into(),
                kind: MetricKind::Counter,
                unit: Some(unit.into()),
                description: None,
                labels: labels.clone(),
                timestamp: at(*offset),
                value: *value,
            }])
            .await
            .unwrap();
    }
}

/// The answer of an instant query at [`T`] on every host.
async fn on_all(h: &Harness, query: &str) -> Value {
    let time = T.to_string();
    let params = [("query", query), ("time", time.as_str())];
    data(h, &query_uri("all", "api/v1/query", &params)).await
}

/// Each sample of a vector as its labels and value, in label order.
fn samples(body: &Value) -> Vec<(String, String)> {
    assert_eq!(body["data"]["resultType"], "vector", "{body}");
    let mut out: Vec<(String, String)> = body["data"]["result"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["metric"].to_string(),
                s["value"][1].as_str().unwrap().to_string(),
            )
        })
        .collect();
    out.sort();
    out
}

fn pairs(want: &[(&str, &str)]) -> Vec<(String, String)> {
    want.iter()
        .map(|(labels, value)| (labels.to_string(), value.to_string()))
        .collect()
}

#[tokio::test]
async fn series_data_answers_the_points_and_rollups_of_the_named_series() {
    let h = harness().await;
    let labels = json!({"repo": "a"});
    write(
        &h,
        "ariadne.cost",
        "USD",
        labels.clone(),
        &[(-7200, 1.5), (-7140, 4.0)],
    )
    .await;
    h.telemetry_store
        .enforce_retention(&at(-3600), &at(-3600), &at(-86_400), &at(-86_400))
        .await
        .unwrap();
    write(&h, "ariadne.cost", "USD", labels, &[(-60, 6.0)]).await;
    write(&h, "ariadne.other", "{x}", json!({}), &[(-60, 1.0)]).await;
    let request = json!({
        "selectors": [r#"{__name__="ariadne_cost_total",repo=~"a|b"}"#],
        "from_ms": (T - 4 * 3600) * 1000,
        "to_ms": T * 1000,
    });
    let body: Value = h
        .json(post_json(SERIES_DATA, request), StatusCode::OK)
        .await;
    let hour = (T - 7200) * 1000;
    // The quarter rows go too, for `xincrease`.
    assert_eq!(
        body,
        json!({"series": [{
            "labels": {
                "__name__": "ariadne_cost_total",
                "job": "ariadned",
                "repo": "a",
                "service": "ariadned",
            },
            "points": [[(T - 60) * 1000, 6.0]],
            "rollups": [{
                "start": hour, "min": 1.5, "max": 4.0, "sum": 5.5, "count": 2.0,
                "first": 1.5, "last": 4.0, "rise": 2.5,
            }],
            "money": true,
            "quartered": [{
                "start": hour, "width": 900_000, "min": 1.5, "max": 4.0, "sum": 5.5,
                "count": 2.0, "first": 1.5, "last": 4.0, "rise": 2.5,
            }],
        }]})
    );

    let refused = json!({"selectors": ["topk("], "from_ms": 0, "to_ms": 1});
    let (status, body) = h.send(post_json(SERIES_DATA, refused)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let body: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(body["errorType"], "bad_data", "{body}");

    let doc: Value = h.get("/api-docs/openapi.json").await;
    assert!(doc["paths"][SERIES_DATA].is_null());
}

#[tokio::test]
async fn all_evaluates_a_query_once_over_the_series_of_every_host() {
    let (local, far, _dir) = pair().await;
    let total = on_all(&local, "sum(ariadne_tokens_total)").await;
    assert_eq!(samples(&total), pairs(&[("{}", "37")]));
    let by_host = on_all(&local, "sum by (host) (ariadne_tokens_total)").await;
    assert_eq!(
        samples(&by_host),
        pairs(&[(r#"{"host":"far"}"#, "7"), (r#"{"host":"local"}"#, "30")])
    );
    // `without` keeps each label it does not name, the host too.
    let without = on_all(
        &local,
        "sum without (seat, job, service) (ariadne_tokens_total)",
    )
    .await;
    assert_eq!(samples(&without), samples(&by_host));
    let over = on_all(
        &local,
        "max without (host, job, service) (ariadne_tokens_total)",
    )
    .await;
    assert_eq!(samples(&over), pairs(&[(r#"{"seat":"agent"}"#, "30")]));
    let top = on_all(&local, "topk(1, ariadne_tokens_total)").await;
    assert_eq!(top["data"]["result"].as_array().unwrap().len(), 1, "{top}");
    assert_eq!(top["data"]["result"][0]["metric"]["host"], "local");
    // No series, no host: the answer is the one scalar of one daemon.
    let scalar = on_all(&local, "1 + 1").await;
    assert_eq!(
        scalar["data"],
        json!({"resultType": "scalar", "result": [T as f64, "2"]})
    );

    // A counter in USD stays money on the way: $2 and $3 in the window, with
    // no extrapolation.
    for (h, last) in [(&local, 3.0), (&far, 4.0)] {
        let points = [(-400, 1.0), (-240, 1.0), (-60, last)];
        write(h, "ariadne.cost", "USD", json!({}), &points).await;
    }
    let cost = on_all(&local, "sum(increase(ariadne_cost_total[5m]))").await;
    assert_eq!(samples(&cost), pairs(&[("{}", "5")]));
}

#[tokio::test]
async fn all_evaluates_a_form_posted_range_query_over_every_host() {
    let (local, _far, _dir) = pair().await;
    let form = serde_urlencoded::to_string([
        ("query", "sum(ariadne_tokens_total)".to_string()),
        ("start", (T - 120).to_string()),
        ("end", T.to_string()),
        ("step", "60".to_string()),
    ])
    .unwrap();
    let request = Request::post("/v1/hosts/all/api/v1/query_range")
        .header("content-type", "application/x-www-form-urlencoded")
        .body(Body::from(form))
        .unwrap();
    let body: Value = local.json(request, StatusCode::OK).await;
    assert_eq!(
        body["data"],
        json!({"resultType": "matrix", "result": [{
            "metric": {},
            "values": [[(T - 60) as f64, "37"], [T as f64, "37"]],
        }]})
    );
    let warnings = body["warnings"].to_string();
    assert!(warnings.contains("dead"), "{warnings}");
    assert!(warnings.contains("box"), "{warnings}");
}

#[tokio::test]
async fn a_host_matcher_picks_the_hosts_to_read_and_stays_off_the_request() {
    let (local, _far, _dir, requests) = recorded_pair().await;
    let own = on_all(&local, r#"sum(ariadne_tokens_total{host="local"})"#).await;
    assert_eq!(samples(&own), pairs(&[("{}", "30")]));
    assert_eq!(*requests.lock().unwrap(), Vec::<Value>::new());

    let far = on_all(
        &local,
        r#"sum(ariadne_tokens_total{host=~"f.*",seat="agent"}) + sum({host!="far",seat="agent"})"#,
    )
    .await;
    assert_eq!(samples(&far), pairs(&[("{}", "37")]));
    let sent = std::mem::take(&mut *requests.lock().unwrap());
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(
        sent[0]["selectors"],
        json!([r#"{__name__="ariadne_tokens_total",seat="agent"}"#])
    );

    // A selector of the host alone still names every series of it.
    let alone = on_all(&local, r#"count({host="far"})"#).await;
    assert_eq!(samples(&alone), pairs(&[("{}", "1")]));
}

#[tokio::test]
async fn all_moves_a_host_label_to_exported_host_before_it_evaluates() {
    let (local, far, _dir) = pair().await;
    let labels = json!({"host": "original", "exported_host": "keep-me"});
    write(&far, "collision", "{x}", labels, &[(-60, 1.0)]).await;
    write(
        &far,
        "moved",
        "{x}",
        json!({"host": "original"}),
        &[(-60, 2.0)],
    )
    .await;
    let body = on_all(&local, "collision_total").await;
    let metric = &body["data"]["result"][0]["metric"];
    assert_eq!(metric["host"], "far", "{body}");
    assert_eq!(metric["exported_host"], "keep-me", "{body}");
    assert_eq!(metric["exported_exported_host"], "original", "{body}");
    // A matcher on the moved label finds the series on the host.
    let query = r#"sum by (host) (moved_total{exported_host="original"})"#;
    let body = on_all(&local, query).await;
    assert_eq!(samples(&body), pairs(&[(r#"{"host":"far"}"#, "2")]));
}

#[tokio::test]
async fn a_bad_query_on_all_is_refused_before_a_host_is_read() {
    let (local, _far, _dir, requests) = recorded_pair().await;
    let (start, end) = ((T - 60).to_string(), T.to_string());
    for (path, params) in [
        ("api/v1/query", vec![("query", "topk(")]),
        ("api/v1/query", vec![("query", "up"), ("time", "noon")]),
        ("api/v1/query", vec![("query", "up"), ("time", "1e300")]),
        ("api/v1/query", vec![("query", "up offset 9000y")]),
        ("api/v1/query", vec![("query", "up @ 1e15")]),
        (
            "api/v1/query",
            vec![("query", "up @ 100"), ("time", "253402300800")],
        ),
        ("api/v1/query_range", vec![("query", "up")]),
        (
            "api/v1/query_range",
            vec![("query", "up"), ("start", "-1e300"), ("end", "1e300")],
        ),
        (
            "api/v1/query_range",
            vec![("query", "up"), ("start", "9.3e15"), ("end", "9.3e15")],
        ),
        (
            "api/v1/query_range",
            vec![
                ("query", "ariadne_tokens_total[5m]"),
                ("start", &start),
                ("end", &end),
            ],
        ),
    ] {
        let (status, body) = local.send(get(&query_uri("all", path, &params))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{params:?}");
        let body: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["errorType"], "bad_data", "{body}");
    }
    assert_eq!(*requests.lock().unwrap(), Vec::<Value>::new());
}

#[tokio::test]
async fn all_skips_a_daemon_without_series_data_and_warns() {
    let mut far = harness().await;
    far.router = far.router.clone().layer(middleware::from_fn(
        |request: Request, next: Next| async move {
            if request.uri().path() == SERIES_DATA {
                return StatusCode::NOT_FOUND.into_response();
            }
            next.run(request).await
        },
    ));
    let (local, _far, _dir) = pair_with(far).await;
    let body = on_all(&local, "sum(ariadne_tokens_total)").await;
    assert_eq!(samples(&body), pairs(&[("{}", "30")]));
    let warnings = body["warnings"].as_array().unwrap();
    assert!(warnings.contains(&json!("far: status 404")), "{body}");
}

#[tokio::test]
async fn all_ends_a_range_whose_step_is_longer_than_time_itself() {
    let (local, _far, _dir) = pair().await;
    let time = T.to_string();
    let params = [
        ("query", "sum(ariadne_tokens_total)"),
        ("start", &time),
        ("end", &time),
        ("step", "1e300"),
    ];
    let body = data(&local, &query_uri("all", "api/v1/query_range", &params)).await;
    let values = &body["data"]["result"][0]["values"];
    assert_eq!(*values, json!([[T as f64, "37"]]), "{body}");
}

#[tokio::test]
async fn an_infinite_sample_or_rollup_of_a_host_reaches_the_query() {
    let (local, far, _dir) = pair().await;
    for (name, value) in [("high", f64::INFINITY), ("low", f64::NEG_INFINITY)] {
        write(&far, name, "{x}", json!({}), &[(-7200, value)]).await;
    }
    far.telemetry_store
        .enforce_retention(&at(-3600), &at(-3600), &at(-86_400), &at(-86_400))
        .await
        .unwrap();
    for (name, value) in [("up", f64::INFINITY), ("down", f64::NEG_INFINITY)] {
        write(&far, name, "{x}", json!({}), &[(-60, value)]).await;
    }
    for (query, want) in [
        ("sum(up_total)", "+Inf"),
        ("sum(down_total)", "-Inf"),
        ("sum(max_over_time(high_total[4h]))", "+Inf"),
        ("sum(min_over_time(low_total[4h]))", "-Inf"),
    ] {
        let body = on_all(&local, query).await;
        assert_eq!(samples(&body), pairs(&[("{}", want)]), "{query}: {body}");
    }
    // One read that carries the infinite series and an ordinary one.
    let body = on_all(
        &local,
        r#"sum by (__name__) ({__name__=~"up_total|ariadne_tokens_total",host="far"})"#,
    )
    .await;
    assert_eq!(
        samples(&body),
        pairs(&[
            (r#"{"__name__":"ariadne_tokens_total"}"#, "7"),
            (r#"{"__name__":"up_total"}"#, "+Inf"),
        ])
    );
}

#[tokio::test]
async fn xincrease_on_all_reads_the_quarter_rows_of_another_host() {
    let (local, far, _dir) = pair().await;
    // $1 and then $2 more, both before a quarter past the hour.
    let points = [(-7200, 0.0), (-7100, 1.0), (-7000, 3.0)];
    write(&far, "ariadne.cost", "USD", json!({}), &points).await;
    far.telemetry_store
        .enforce_retention(&at(-3600), &at(-3600), &at(-86_400), &at(-86_400))
        .await
        .unwrap();
    // The window ends at half past that hour, where its hourly row says nothing.
    let time = (T - 5400).to_string();
    let params = [
        ("query", "sum(xincrease(ariadne_cost_total[30m]))"),
        ("time", time.as_str()),
    ];
    let body = data(&local, &query_uri("all", "api/v1/query", &params)).await;
    assert_eq!(samples(&body), pairs(&[("{}", "3")]), "{body}");
}

#[tokio::test]
async fn a_host_sends_each_value_exactly_as_it_stores_it() {
    let (local, far, _dir) = pair().await;
    // A plain parse of this decimal reads the next `f64`.
    let exact = 0.45381447547010156;
    let labels = json!({});
    write(
        &far,
        "ariadne.cost",
        "USD",
        labels.clone(),
        &[(-7200, 0.0), (-7140, exact)],
    )
    .await;
    far.telemetry_store
        .enforce_retention(&at(-3600), &at(-3600), &at(-86_400), &at(-86_400))
        .await
        .unwrap();
    write(&far, "raw", "{x}", labels, &[(-60, exact)]).await;
    for query in [
        "sum(raw_total)",
        "sum(increase(ariadne_cost_total[4h]))",
        "sum(max_over_time(ariadne_cost_total[4h]))",
    ] {
        let body = on_all(&local, query).await;
        let want = pairs(&[("{}", "0.45381447547010156")]);
        assert_eq!(samples(&body), want, "{query}: {body}");
    }
}

#[tokio::test]
async fn all_reads_the_samples_before_the_epoch_and_no_later_one() {
    let (local, far, _dir) = pair().await;
    let points = [(-T - 60, 5.0), (-T, 9.0)];
    write(&far, "ancient", "{x}", json!({}), &points).await;
    let params = [("query", "sum(ancient_total)"), ("time", "-30")];
    let body = data(&local, &query_uri("all", "api/v1/query", &params)).await;
    assert_eq!(samples(&body), pairs(&[("{}", "5")]), "{body}");

    let request = |from_ms: i64, to_ms: i64| {
        let selectors = ["ancient_total"];
        post_json(
            SERIES_DATA,
            json!({"selectors": selectors, "from_ms": from_ms, "to_ms": to_ms}),
        )
    };
    let body: Value = far.json(request(-90_000, -30_000), StatusCode::OK).await;
    assert_eq!(body["series"][0]["points"], json!([[-60_000, 5.0]]));
    for (from, to) in [(i64::MIN, 0), (0, i64::MAX)] {
        let (status, body) = far.send(request(from, to)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let body: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["errorType"], "bad_data", "{body}");
    }
}

/// The shipped dashboard on every host: a panel of work, spend or traffic
/// answers one series for all the hosts, and a panel of a daemon's own
/// resources answers one series for each host (dashboards, "Global totals on
/// all hosts", "Series of each host"). On one host the same queries read that
/// daemon alone.
#[tokio::test]
async fn the_shipped_dashboard_totals_work_and_keeps_daemon_resources_per_host() {
    let (local, far, _dir) = pair().await;
    // Each daemon holds the same series, so a total of two hosts is twice one.
    for h in [&local, &far] {
        let task = json!({"status": "finished", "repo": "r", "model": "m"});
        let cancelled = json!({"status": "cancelled", "repo": "r", "model": "m"});
        let failed = json!({"status": "failed", "repo": "r", "model": "m"});
        let spend = json!({"kind": "input", "repo": "r", "model": "m"});
        let cost = json!({"repo": "r", "model": "m"});
        let gauges = [
            ("ariadne.tasks_active", json!({})),
            ("ariadne.attention_pending", json!({})),
            ("ariadne.sessions_live", json!({})),
            ("process.memory.usage_bytes", json!({})),
            ("ariadne.db_size_bytes", json!({"file": "ariadne.db"})),
        ];
        let counters = [
            ("ariadne.tasks_ended", task),
            ("ariadne.tasks_ended", cancelled),
            ("ariadne.tasks_ended", failed),
            ("ariadne.tokens", spend),
            ("ariadne.cost", cost),
            ("ariadne.acp_launches", json!({"outcome": "ok"})),
            (
                "http.server.request.duration_count",
                json!({"http.response.status_code": "200"}),
            ),
            (
                "http.server.request.duration_bucket",
                json!({"http.response.status_code": "200", "le": "+Inf"}),
            ),
            ("ariadne.scheduler_tick_duration_bucket", json!({"le": "1"})),
            (
                "ariadne.scheduler_tick_duration_bucket",
                json!({"le": "+Inf"}),
            ),
        ];
        for (name, labels) in gauges {
            h.telemetry_store
                .write_metrics(&[MetricPoint {
                    name: name.into(),
                    kind: MetricKind::Gauge,
                    unit: None,
                    description: None,
                    labels,
                    timestamp: at(-60),
                    value: 2.0,
                }])
                .await
                .unwrap();
        }
        for (name, labels) in counters {
            let unit = match name {
                "ariadne.cost" => "USD",
                "ariadne.scheduler_tick_duration_bucket"
                | "http.server.request.duration_count"
                | "http.server.request.duration_bucket" => "s",
                _ => "",
            };
            write(h, name, unit, labels, &[(-240, 1.0), (-60, 3.0)]).await;
        }
    }

    let dashboard: Value = local.get("/v1/dashboards/default").await;
    let panels = dashboard["document"]["spec"]["panels"].as_object().unwrap();
    let per_host = ["scheduler-tick", "memory", "db-size"];
    let mut read = 0;
    for (name, panel) in panels {
        for query in panel["spec"]["queries"].as_array().unwrap() {
            let plugin = &query["spec"]["plugin"];
            if plugin["kind"] != "PrometheusTimeSeriesQuery" {
                continue;
            }
            read += 1;
            let promql = plugin["spec"]["query"]
                .as_str()
                .unwrap()
                .replace("${repo:regexliteral}", ".*")
                .replace("${model:regexliteral}", ".*")
                .replace("$__range", "5m")
                .replace("$__rate_interval", "5m")
                .replace("$bucket", "5m");
            let format = plugin["spec"]["seriesNameFormat"].as_str().unwrap_or("");
            let hosts = |body: &Value| -> Vec<Option<String>> {
                let mut hosts: Vec<_> = body["data"]["result"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|series| series["metric"]["host"].as_str().map(str::to_string))
                    .collect();
                hosts.sort();
                hosts
            };
            let all = on_all(&local, &promql).await;
            let time = T.to_string();
            let params = [("query", promql.as_str()), ("time", time.as_str())];
            let one = data(&local, &query_uri("local", "api/v1/query", &params)).await;
            if per_host.contains(&name.as_str()) {
                assert!(format.contains("{{host}}"), "{name}: {format}");
                assert_eq!(
                    hosts(&all),
                    [Some("far".into()), Some("local".into())],
                    "{name}: {all}"
                );
            } else {
                assert!(!format.contains("{{host}}"), "{name}: {format}");
                assert_eq!(hosts(&all), [None], "{name}: {all}");
            }
            // One daemon alone answers one series, which names no other host.
            assert_eq!(hosts(&one).len(), 1, "{name}: {one}");
            if ["active-tasks", "needs-you", "live-sessions"].contains(&name.as_str()) {
                assert_eq!(all["data"]["result"][0]["value"][1], "4", "{name}: {all}");
                assert_eq!(one["data"]["result"][0]["value"][1], "2", "{name}: {one}");
            }
        }
    }
    assert_eq!(read, 17, "every Prometheus query of the document");
}
