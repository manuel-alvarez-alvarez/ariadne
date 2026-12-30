//! Integration tests for dashboard CRUD and validation.

use crate::common;
use ariadne_api::dashboards::DashboardDto;
use ariadne_api::stream::DomainEvent;
use ariadne_store::telemetry::{MetricKind, MetricPoint, NewLogRecord};
use axum::http::StatusCode;
use common::{Harness, delete, get, harness, next_event, post_json, put_json};
use serde_json::{Value, json};

fn document(name: &str) -> serde_json::Value {
    serde_json::json!({"kind":"Dashboard","metadata":{"name":name},"spec":{}})
}

#[tokio::test]
async fn dashboard_routes_keep_the_document_and_publish_fat_events() {
    let h = harness().await;
    let mut rx = h.bus.subscribe();
    let created: DashboardDto = h
        .json(
            post_json(
                "/v1/dashboards",
                serde_json::json!({"name":"mine","document":document("mine")}),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(created.name, "mine");
    assert!(!created.builtin);
    assert_eq!(created.document, document("mine"));
    let event = next_event(&mut rx, |e| e.event.kind() == "dashboard_created").await;
    assert!(matches!(event.event, DomainEvent::DashboardCreated(_)));
    let updated: DashboardDto = h
        .json(
            put_json(
                "/v1/dashboards/mine",
                serde_json::json!({"document":document("mine")}),
            ),
            StatusCode::OK,
        )
        .await;
    assert!(!updated.document_is_default);
    assert_eq!(
        h.send(delete("/v1/dashboards/mine")).await.0,
        StatusCode::NO_CONTENT
    );
    let event = next_event(&mut rx, |e| e.event.kind() == "dashboard_deleted").await;
    let DomainEvent::DashboardDeleted(deleted) = event.event else {
        unreachable!("matched on kind above");
    };
    assert_eq!(deleted.name, "mine");
}

#[tokio::test]
async fn dashboard_documents_must_be_named_perses_dashboards() {
    let h = harness().await;
    let err = h.error(post_json("/v1/dashboards", serde_json::json!({"name":"mine","document":{"kind":"NotDashboard","metadata":{"name":"other"},"spec":[]}})), StatusCode::UNPROCESSABLE_ENTITY).await;
    assert_eq!(err.error.code, "invalid_request");
    assert!(err.error.message.contains("kind"));
    assert_eq!(
        h.send(get("/v1/dashboards/default")).await.0,
        StatusCode::OK
    );
    let err = h
        .error(delete("/v1/dashboards/default"), StatusCode::CONFLICT)
        .await;
    assert_eq!(err.error.code, "dashboard_builtin");
}

#[tokio::test]
async fn resetting_a_built_in_dashboard_restores_its_shipped_document() {
    let h = harness().await;
    let shipped: DashboardDto = h.json(get("/v1/dashboards/default"), StatusCode::OK).await;
    let override_document = document("default");
    let updated: DashboardDto = h
        .json(
            put_json(
                "/v1/dashboards/default",
                serde_json::json!({"document": override_document}),
            ),
            StatusCode::OK,
        )
        .await;
    assert!(!updated.document_is_default);

    let reset: DashboardDto = h
        .json(
            post_json("/v1/dashboards/default/reset", serde_json::json!({})),
            StatusCode::OK,
        )
        .await;
    assert!(reset.document_is_default);
    assert_eq!(reset.document, shipped.document);
    assert_ne!(reset.document, document("default"));

    let _: DashboardDto = h
        .json(
            post_json(
                "/v1/dashboards",
                serde_json::json!({"name":"mine","document":document("mine")}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let err = h
        .error(
            post_json("/v1/dashboards/mine/reset", serde_json::json!({})),
            StatusCode::CONFLICT,
        )
        .await;
    assert_eq!(err.error.code, "conflict");
}

/// 2026-02-01T10:00:00Z, in Unix seconds.
const Q: i64 = 1_769_940_000;

fn at(offset_seconds: i64) -> String {
    chrono::DateTime::from_timestamp(Q + offset_seconds, 0)
        .unwrap()
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// Two samples of the same value, 4 and 2 minutes before `Q`: enough for
/// `increase()` over the sweep's 5 minute window to read a real `0`, never
/// an absent series.
fn steady(name: &str, unit: Option<&str>, labels: Value, value: f64) -> Vec<MetricPoint> {
    [-240, -120]
        .into_iter()
        .map(|offset| MetricPoint {
            name: name.into(),
            kind: MetricKind::Counter,
            unit: unit.map(str::to_string),
            description: None,
            labels: labels.clone(),
            timestamp: at(offset),
            value,
        })
        .collect()
}

/// The series behind the shipped dashboard's one 0/0 division (Success rate)
/// and its one empty-histogram quantile family (Scheduler pass), and the
/// counters of its other panels, held flat rather than absent over the sweep
/// below (036).
async fn seed_zero_increase_series(h: &Harness) {
    let mut points = Vec::new();
    points.extend(steady(
        "ariadne.tasks_ended",
        None,
        json!({"status": "finished", "repo": "ariadne", "model": "claude-sonnet-5"}),
        5.0,
    ));
    points.extend(steady(
        "ariadne.tokens",
        None,
        json!({"kind": "input", "repo": "ariadne", "model": "claude-sonnet-5"}),
        100.0,
    ));
    points.extend(steady(
        "ariadne.cost",
        Some("USD"),
        json!({"repo": "ariadne", "model": "claude-sonnet-5"}),
        1.0,
    ));
    for (le, count) in [("1", 2.0), ("5", 6.0), ("+Inf", 8.0)] {
        points.extend(steady(
            "ariadne.scheduler_tick_duration_bucket",
            Some("s"),
            json!({"le": le}),
            count,
        ));
    }
    h.telemetry_store.write_metrics(&points).await.unwrap();
}

fn uri(path: &str, params: &[(&str, &str)]) -> String {
    format!("{path}?{}", serde_urlencoded::to_string(params).unwrap())
}

async fn instant_query(h: &Harness, query: &str, time: &str) -> Value {
    let body: Value = h
        .json(
            get(&uri("/api/v1/query", &[("query", query), ("time", time)])),
            StatusCode::OK,
        )
        .await;
    assert_eq!(body["status"], "success", "{query}: {body}");
    body["data"].clone()
}

#[tokio::test]
async fn no_panel_query_in_the_shipped_dashboard_gives_nan_over_an_empty_range() {
    let h = harness().await;
    seed_zero_increase_series(&h).await;

    let dashboard: DashboardDto = h.json(get("/v1/dashboards/default"), StatusCode::OK).await;
    let panels = dashboard.document["spec"]["panels"]
        .as_object()
        .expect("the shipped document carries a panels object");
    let time = Q.to_string();

    for (name, panel) in panels {
        for query in panel["spec"]["queries"].as_array().into_iter().flatten() {
            let plugin = &query["spec"]["plugin"];
            // A Loki query carries no PromQL.
            if plugin["kind"] != "PrometheusTimeSeriesQuery" {
                continue;
            }
            let raw = plugin["spec"]["query"].as_str().expect("a query string");
            let promql = raw
                .replace("${repo:regexliteral}", ".*")
                .replace("${model:regexliteral}", ".*")
                .replace("$__range", "5m")
                .replace("$__rate_interval", "5m")
                .replace("$bucket", "5m");
            let data = instant_query(&h, &promql, &time).await;
            assert!(
                !data.to_string().contains("NaN"),
                "{name} gave NaN for {raw:?}: {data}"
            );
        }
    }
}

/// The cost panels name the counter as the store exports it, `ariadne.cost`
/// in USD as `ariadne_cost_total` (035), and give the charge itself: here the
/// one export of a model that spent once, read just after it and at the last
/// instant its window holds it.
#[tokio::test]
async fn the_cost_panels_of_the_shipped_dashboard_read_the_cost_counter() {
    let h = harness().await;
    let spend = MetricPoint {
        name: "ariadne.cost".into(),
        kind: MetricKind::Counter,
        unit: Some("USD".into()),
        description: None,
        labels: json!({"repo": "ariadne", "model": "claude-sonnet-5"}),
        timestamp: at(0),
        value: 1.0,
    };
    let spend = std::slice::from_ref(&spend);
    h.telemetry_store
        .write_metrics_from_zero(spend, spend)
        .await
        .unwrap();

    let dashboard: DashboardDto = h.json(get("/v1/dashboards/default"), StatusCode::OK).await;
    for name in ["cost-over-time", "cost"] {
        let promql = dashboard.document["spec"]["panels"][name]["spec"]["queries"][0]["spec"]
            ["plugin"]["spec"]["query"]
            .as_str()
            .expect("a query string")
            .replace("${repo:regexliteral}", ".*")
            .replace("${model:regexliteral}", ".*")
            .replace("$__range", "5m")
            .replace("$bucket", "5m");
        for time in [format!("{}", Q + 1), format!("{}.999", Q + 299)] {
            let data = instant_query(&h, &promql, &time).await;
            let cost = data["result"][0]["value"][1].as_str();
            assert_eq!(cost, Some("1"), "{name} at {time}: {data}");
        }
    }
}

/// The Cost panel adds the cost of each model and repository that the two
/// variables select, and of no other. The variables offer the repositories
/// and the models of the cost.
#[tokio::test]
async fn the_cost_panel_totals_the_cost_the_variables_select() {
    let h = harness().await;
    let spend = |repo: &str, model: &str, value: f64| MetricPoint {
        name: "ariadne.cost".into(),
        kind: MetricKind::Counter,
        unit: Some("USD".into()),
        description: None,
        labels: json!({"repo": repo, "model": model}),
        timestamp: at(0),
        value,
    };
    let spends = [
        spend("one", "opus", 1.0),
        spend("one", "gpt", 2.0),
        spend("two", "opus", 4.0),
    ];
    h.telemetry_store
        .write_metrics_from_zero(&spends, &spends)
        .await
        .unwrap();

    let dashboard: DashboardDto = h.json(get("/v1/dashboards/default"), StatusCode::OK).await;
    let raw = dashboard.document["spec"]["panels"]["cost"]["spec"]["queries"][0]["spec"]["plugin"]
        ["spec"]["query"]
        .as_str()
        .expect("a query string");
    for (repo, model, total) in [
        (".*", ".*", "7"),
        ("one", ".*", "3"),
        (".*", "opus", "5"),
        ("two", "opus", "4"),
    ] {
        let promql = raw
            .replace("${repo:regexliteral}", repo)
            .replace("${model:regexliteral}", model)
            .replace("$__range", "5m");
        let data = instant_query(&h, &promql, &(Q + 1).to_string()).await;
        assert_eq!(data["result"].as_array().map(Vec::len), Some(1), "{data}");
        assert_eq!(data["result"][0]["value"][1], total, "{repo} {model}");
    }

    // Each picker offers what the cost alone was recorded under.
    let variables = dashboard.document["spec"]["variables"]
        .as_array()
        .expect("the shipped document carries variables");
    for (label, values) in [("repo", ["one", "two"]), ("model", ["gpt", "opus"])] {
        let variable = variables
            .iter()
            .find(|variable| variable["spec"]["name"] == label)
            .expect("the variable of the label");
        let matcher = variable["spec"]["plugin"]["spec"]["matchers"][0]
            .as_str()
            .expect("a matcher");
        let path = format!("/api/v1/label/{label}/values");
        let answer: Value = h
            .json(get(&uri(&path, &[("match[]", matcher)])), StatusCode::OK)
            .await;
        assert_eq!(answer["data"], json!(values), "{label}: {answer}");
    }
}

/// The log table asks for the warnings and the errors of every service, and
/// for no other level.
#[tokio::test]
async fn the_log_table_of_the_shipped_dashboard_reads_warnings_and_errors_alone() {
    let h = harness().await;
    let record = |level: &str, service: &str| NewLogRecord {
        ts: at(-60),
        observed_ts: at(-60),
        severity_number: None,
        severity_text: Some(level.into()),
        body: Some(format!("{service} {level}")),
        service: Some(service.into()),
        scope: None,
        target: None,
        attributes: json!({}),
        trace_id: None,
        span_id: None,
    };
    h.telemetry_store
        .write_logs(&[
            record("DEBUG", "ariadned"),
            record("INFO", "ariadned"),
            record("WARN", "ariadned"),
            record("ERROR", "ariadned"),
            record("INFO", "ariadne-desktop"),
            record("ERROR", "ariadne-desktop"),
        ])
        .await
        .unwrap();

    let dashboard: DashboardDto = h.json(get("/v1/dashboards/default"), StatusCode::OK).await;
    let query = dashboard.document["spec"]["panels"]["warnings-and-errors"]["spec"]["queries"][0]
        ["spec"]["plugin"]["spec"]["query"]
        .as_str()
        .expect("a query string");
    let (start, end) = ((Q - 300).to_string(), Q.to_string());
    let params = [("query", query), ("start", &start), ("end", &end)];
    let body: Value = h
        .json(
            get(&uri("/loki/api/v1/query_range", &params)),
            StatusCode::OK,
        )
        .await;
    let mut lines: Vec<&str> = body["data"]["result"]
        .as_array()
        .expect("log streams")
        .iter()
        .flat_map(|stream| stream["values"].as_array().expect("log lines"))
        .map(|line| line[1].as_str().expect("a log line"))
        .collect();
    lines.sort();
    assert_eq!(
        lines,
        ["ariadne-desktop ERROR", "ariadned ERROR", "ariadned WARN"]
    );
}

/// Past the raw retention an hour reads its rollup, which keeps what the
/// hour charged across a restart of the daemon.
#[tokio::test]
async fn the_cost_panels_keep_the_charges_of_a_rolled_up_hour_across_a_restart() {
    let h = harness().await;
    let spend = |offset: i64, value: f64| MetricPoint {
        name: "ariadne.cost".into(),
        kind: MetricKind::Counter,
        unit: Some("USD".into()),
        description: None,
        labels: json!({"repo": "ariadne", "model": "claude-sonnet-5"}),
        timestamp: at(offset),
        value,
    };
    // $5, then a new process of the daemon spends $3, in one hour.
    for point in [spend(60, 5.0), spend(120, 3.0)] {
        let point = std::slice::from_ref(&point);
        h.telemetry_store
            .write_metrics_from_zero(point, point)
            .await
            .unwrap();
    }
    // That process still holds its total when the raw samples expire.
    h.telemetry_store
        .write_metrics(&[spend(7200, 3.0)])
        .await
        .unwrap();
    h.telemetry_store
        .enforce_retention(&at(7200), &at(3600), &at(0), &at(-86_400))
        .await
        .unwrap();

    let dashboard: DashboardDto = h.json(get("/v1/dashboards/default"), StatusCode::OK).await;
    for name in ["cost-over-time", "cost"] {
        let promql = dashboard.document["spec"]["panels"][name]["spec"]["queries"][0]["spec"]
            ["plugin"]["spec"]["query"]
            .as_str()
            .expect("a query string")
            .replace("${repo:regexliteral}", ".*")
            .replace("${model:regexliteral}", ".*")
            .replace("$__range", "4h")
            .replace("$bucket", "4h");
        let data = instant_query(&h, &promql, &(Q + 3 * 3600).to_string()).await;
        let cost = data["result"][0]["value"][1].as_str();
        assert_eq!(cost, Some("8"), "{name}: {data}");
    }
}

/// Consecutive windows of an hour each give that hour's charge, from the raw
/// samples and then from the rollups, also the charge that shows first in the
/// first sample of its hour.
#[tokio::test]
async fn the_cost_panels_give_each_hour_its_own_charge_from_raw_samples_and_rollups() {
    let h = harness().await;
    let spend = |offset: i64, value: f64| MetricPoint {
        name: "ariadne.cost".into(),
        kind: MetricKind::Counter,
        unit: Some("USD".into()),
        description: None,
        labels: json!({"repo": "ariadne", "model": "claude-sonnet-5"}),
        timestamp: at(offset),
        value,
    };
    // $5 in hour one, $3 in hour two, and then nothing.
    let first = [spend(60, 5.0)];
    h.telemetry_store
        .write_metrics_from_zero(&first, &first)
        .await
        .unwrap();
    for point in [spend(3660, 8.0), spend(7260, 8.0)] {
        h.telemetry_store.write_metrics(&[point]).await.unwrap();
    }

    let dashboard: DashboardDto = h.json(get("/v1/dashboards/default"), StatusCode::OK).await;
    let charges = async |range: &str, times: &[i64]| {
        let mut charges = Vec::new();
        for name in ["cost-over-time", "cost"] {
            let promql =
                dashboard.document["spec"]["panels"][name]["spec"]["queries"][0]["spec"]["plugin"]
                    ["spec"]["query"]
                    .as_str()
                    .expect("a query string")
                    .replace("${repo:regexliteral}", ".*")
                    .replace("${model:regexliteral}", ".*")
                    .replace("$__range", range)
                    .replace("$bucket", range);
            for time in times {
                let data = instant_query(&h, &promql, &(Q + time).to_string()).await;
                charges.push(data["result"][0]["value"][1].as_str().map(String::from));
            }
        }
        charges
    };
    let expected = ["5", "3", "5", "3"].map(|charge| Some(charge.to_string()));
    let hours = [3600, 7200];
    assert_eq!(charges("1h", &hours).await, expected, "from raw samples");

    h.telemetry_store
        .enforce_retention(&at(7200), &at(7200), &at(0), &at(-86_400))
        .await
        .unwrap();
    assert_eq!(charges("1h", &hours).await, expected, "from the rollups");
    // A window that starts inside an hour counts from the end of the hour before.
    let three = [Some("3".to_string()), Some("3".to_string())];
    assert_eq!(charges("1h", &[7800]).await, three, "at ten past the hour");
    // The bars read the quarter rows: nothing was charged in that half hour.
    // The total reads the hourly rows.
    let half = [None, Some("3".to_string())];
    assert_eq!(charges("30m", &[7200]).await, half, "over half an hour");
}

/// The query of the first target of one panel of the shipped dashboard, over
/// every repository and model, with `window` for the width of its bars.
fn bar_query(dashboard: &DashboardDto, panel: &str, window: &str) -> String {
    dashboard.document["spec"]["panels"][panel]["spec"]["queries"][0]["spec"]["plugin"]["spec"]
        ["query"]
        .as_str()
        .expect("a query string")
        .replace("${repo:regexliteral}", ".*")
        .replace("${model:regexliteral}", ".*")
        .replace("$bucket", window)
}

/// The three bar charts, each with the counter its first query reads.
const BARS: [(&str, &str, Option<&str>, &str); 3] = [
    ("cost-over-time", "ariadne.cost", Some("USD"), "{}"),
    (
        "tokens-over-time",
        "ariadne.tokens",
        None,
        r#"{"kind": "input"}"#,
    ),
    (
        "tasks-over-time",
        "ariadne.tasks_ended",
        None,
        r#"{"status": "finished"}"#,
    ),
];

fn counter(name: &str, unit: Option<&str>, labels: &str, offset: i64, value: f64) -> MetricPoint {
    let mut labels: Value = serde_json::from_str(labels).unwrap();
    labels["repo"] = json!("ariadne");
    labels["model"] = json!("claude-sonnet-5");
    MetricPoint {
        name: name.into(),
        kind: MetricKind::Counter,
        unit: unit.map(str::to_string),
        description: None,
        labels,
        timestamp: at(offset),
        value,
    }
}

/// One export of the daemon: each of the counters of [`BARS`] at `value`.
fn export(offset: i64, value: f64) -> Vec<MetricPoint> {
    BARS.iter()
        .map(|&(_, name, unit, labels)| counter(name, unit, labels, offset, value))
        .collect()
}

/// A bar of a period that is not complete holds what the counter rose between
/// its samples, with nothing extrapolated to the edges of the period.
#[tokio::test]
async fn the_bars_give_what_their_counter_rose_and_extrapolate_nothing() {
    let h = harness().await;
    for (offset, value) in [(-120, 10.0), (-60, 30.0)] {
        h.telemetry_store
            .write_metrics(&export(offset, value))
            .await
            .unwrap();
    }

    let dashboard: DashboardDto = h.json(get("/v1/dashboards/default"), StatusCode::OK).await;
    for (panel, ..) in BARS {
        let query = bar_query(&dashboard, panel, "1h");
        let data = instant_query(&h, &query, &Q.to_string()).await;
        assert_eq!(data["result"][0]["value"][1], "20", "{panel}: {data}");
    }
}

/// Past the raw retention, each bar still holds what was counted in its own
/// period where two periods meet inside an hour, as they do at midnight in a
/// zone with an offset of a half or a quarter of an hour.
#[tokio::test]
async fn the_bars_keep_each_charge_in_its_period_past_the_raw_retention() {
    let h = harness().await;
    // In the hour from Q: 5 before a quarter past, 2 and then a restart of the
    // daemon with 1 before half past, 3 before a quarter to, and 4 after it.
    let start = export(-60, 0.0);
    h.telemetry_store
        .write_metrics_from_zero(&start, &start)
        .await
        .unwrap();
    for (offset, value) in [
        (600, 5.0),
        (1200, 7.0),
        (1500, 1.0),
        (2400, 4.0),
        (3000, 8.0),
    ] {
        h.telemetry_store
            .write_metrics(&export(offset, value))
            .await
            .unwrap();
    }
    h.telemetry_store
        .enforce_retention(&at(10_800), &at(10_800), &at(0), &at(-86_400))
        .await
        .unwrap();

    let dashboard: DashboardDto = h.json(get("/v1/dashboards/default"), StatusCode::OK).await;
    for (panel, ..) in BARS {
        let query = bar_query(&dashboard, panel, "3600s");
        // Two bars of an hour that meet at a quarter past, at half past and at
        // a quarter to. The 15 counted in the hour from Q is whole in the two.
        for (boundary, before, after) in [(900, "5", "10"), (1800, "8", "7"), (2700, "11", "4")] {
            let mut bars = Vec::new();
            for end in [boundary, boundary + 3600] {
                let data = instant_query(&h, &query, &(Q + end).to_string()).await;
                bars.push(data["result"][0]["value"][1].clone());
            }
            assert_eq!(bars, [json!(before), json!(after)], "{panel} at {boundary}");
        }
    }
}

#[tokio::test]
async fn every_named_series_of_the_shipped_dashboard_carries_the_host() {
    let h = harness().await;
    let dashboard: DashboardDto = h.json(get("/v1/dashboards/default"), StatusCode::OK).await;
    let panels = dashboard.document["spec"]["panels"]
        .as_object()
        .expect("the shipped document carries a panels object");

    let mut named = 0;
    for (name, panel) in panels {
        for query in panel["spec"]["queries"].as_array().into_iter().flatten() {
            let spec = &query["spec"]["plugin"]["spec"];
            let Some(format) = spec["seriesNameFormat"].as_str() else {
                continue;
            };
            named += 1;
            // The query on every host answers its own series, and `all` adds a
            // `host` label to each (037, rule 18); the name is what tells two
            // hosts' series of one panel apart.
            assert!(
                format.contains("{{host}}"),
                "{name} names its series {format:?}, which two hosts share"
            );
        }
    }
    assert!(named > 0, "the shipped dashboard names no series");
}
