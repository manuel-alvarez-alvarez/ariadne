//! The token prices of the models of claude, codex and antigravity (045).

use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::future::BoxFuture;
use serde_json::{Value, json};
use tracing_subscriber::layer::SubscriberExt;

use ariadne_daemon::acp_discovery::{HttpsFetch, IndexFetch};
use ariadne_daemon::prices::{Price, Prices, snapshot_of, start};
use ariadne_daemon::timeouts::Timeouts;

use crate::common::{Harness, QUIET, RUNS_OUT, TIMEOUT, eventually, harness};

/// models.dev as a test writes it: each answer stands until the next one.
#[derive(Clone)]
struct ModelsDev {
    answer: Arc<Mutex<Result<String, String>>>,
    asked: Arc<Mutex<Vec<String>>>,
}

impl ModelsDev {
    fn new(answer: Result<String, String>) -> Self {
        Self {
            answer: Arc::new(Mutex::new(answer)),
            asked: Arc::default(),
        }
    }

    fn answers(&self, answer: Result<String, String>) {
        *self.answer.lock().unwrap() = answer;
    }

    fn requests(&self) -> usize {
        self.asked.lock().unwrap().len()
    }
}

impl IndexFetch for ModelsDev {
    fn fetch<'a>(&'a self, url: &'a str, _: Duration) -> BoxFuture<'a, anyhow::Result<String>> {
        self.asked.lock().unwrap().push(url.to_string());
        let answer = self.answer.lock().unwrap().clone();
        Box::pin(async move { answer.map_err(anyhow::Error::msg) })
    }
}

fn cost(input: f64) -> Value {
    json!({"cost": {"input": input, "output": input * 5.0,
                    "cache_read": input / 10.0, "cache_write": input * 1.25}})
}

/// The price that [`cost`] writes.
fn priced(input: f64) -> Option<Price> {
    Some(Price {
        input,
        cache_read: input / 10.0,
        cache_write: input * 1.25,
        output: input * 5.0,
    })
}

/// A models.dev document with `anthropic` models, and one model of each of the
/// other two providers.
fn document(anthropic: Value) -> String {
    json!({
        "anthropic": {"models": anthropic},
        "openai": {"models": {"gpt-new": cost(3.0)}},
        "google": {"models": {"gemini-4-neon": cost(4.0), "gemini-4-carbon": cost(6.0)}},
    })
    .to_string()
}

async fn fetched(h: &Harness, document: String) {
    let models_dev = ModelsDev::new(Ok(document));
    h.state
        .prices
        .refresh(&h.store, &models_dev, h.timeouts)
        .await;
}

async fn table(h: &Harness) -> Value {
    h.get("/v1/prices").await
}

fn row<'a>(table: &'a Value, provider: &str, model: &str) -> &'a Value {
    table["prices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["provider"] == provider && row["model"] == model)
        .unwrap_or_else(|| panic!("no row of {provider} {model}"))
}

/// What the three agents offered on the ready hosts on 2026-12-29, the
/// models of AI gateways left out.
const OFFERED: [(&str, &[&str]); 3] = [
    (
        "claude-acp",
        &[
            "default",
            "opus",
            "fable",
            "sonnet",
            "haiku",
            "claude-opus-5-5",
            "claude-sonnet-5-5",
            "claude-fable-5-1",
            "claude-haiku-4-5-20251001",
            "claude-sonnet-5",
            "claude-opus-5",
            "claude-fable-5",
            "claude-opus-4-8",
            "claude-opus-4-7",
            "claude-opus-4-6",
        ],
    ),
    (
        "codex-acp",
        &[
            "gpt-6.3-astra",
            "gpt-6.2-astra",
            "gpt-6.2-sol",
            "gpt-6.1-terra",
            "gpt-6.1-sol",
            "gpt-6-astra",
            "gpt-6-sol",
            "gpt-6-luna",
            "gpt-5.6-luna",
        ],
    ),
    (
        "antigravity-acp",
        &[
            "gemini-4-neon",
            "gemini-4-carbon",
            "gemini-helium",
            "gemini-4-hydrogen",
            "gemini-pro-orchestrator-neon",
            "gemini-pro-orchestrator",
            "claude-opus-5-5",
            "claude-sonnet-5-5",
        ],
    ),
];

#[test]
fn each_model_that_the_three_agents_offer_has_a_price_in_the_snapshot() {
    let prices = Prices::default();
    let without: Vec<String> = OFFERED
        .iter()
        .flat_map(|(agent, models)| models.iter().map(move |model| (agent, model)))
        .filter(|(agent, model)| prices.price(agent, &format!("{agent}:{model}")).is_none())
        .map(|(agent, model)| format!("{agent}:{model}"))
        .collect();
    assert_eq!(without, Vec::<String>::new());
}

#[test]
fn a_gateway_model_and_a_local_model_have_no_price() {
    let prices = Prices::default();
    for (agent, model) in [
        ("claude-acp", "claude-acp:OMLX/Qwen4-35B-A3B-oQ6h-ngram-mtp"),
        ("claude-acp", "claude-acp:OMLX/claude-opus-5-5"),
        ("claude-acp", "OMLX/opus"),
        ("opencode", "opencode:ollama/llama3"),
        ("my-agent", "claude-opus-5-5"),
        ("codex-acp", "claude-opus-5-5"),
        ("codex-acp", "sonnet"),
        ("antigravity-acp", "default"),
    ] {
        assert_eq!(prices.price(agent, model), None, "{agent} {model}");
    }
}

#[tokio::test]
async fn a_claude_alias_takes_the_price_of_the_highest_version_of_its_family() {
    let h = harness().await;
    fetched(
        &h,
        document(json!({
            "claude-sonnet-98-9": cost(1.0),
            "claude-sonnet-99": cost(2.0),
            "claude-sonnet-99-2": cost(3.0),
            "claude-sonnet-99-20990101": cost(4.0),
            "claude-sonnet-99-3-fast": cost(5.0),
            "claude-opus-99-10": cost(6.0),
            "claude-opus-99-9": cost(7.0),
            "claude-haiku-99": cost(8.0),
            "claude-fable-99-1-20990101": cost(9.0),
        })),
    )
    .await;
    let price = |model: &str| h.state.prices.price("claude-acp", model);

    assert_eq!(price("claude-acp:sonnet"), priced(3.0));
    assert_eq!(price("opus"), priced(6.0));
    assert_eq!(price("haiku"), priced(8.0));
    assert_eq!(price("fable"), priced(9.0));
    assert_eq!(price("claude-acp:default"), priced(6.0), "default is opus");
    assert_eq!(price("claude-acp:opus[1m]"), priced(6.0));
}

#[tokio::test]
async fn a_real_model_id_takes_its_own_price_and_a_suffix_does_not_count() {
    let h = harness().await;
    fetched(&h, document(json!({"claude-opus-99": cost(2.0)}))).await;
    let price = |agent: &str, model: &str| h.state.prices.price(agent, model);

    assert_eq!(price("claude-acp", "claude-opus-99"), priced(2.0));
    assert_eq!(price("claude-acp", "claude-opus-99[1m]"), priced(2.0));
    assert_eq!(price("codex-acp", "codex-acp:gpt-new"), priced(3.0));
    assert_eq!(price("antigravity-acp", "claude-opus-99"), priced(2.0));
    assert_eq!(price("antigravity-acp", "gemini-4-neon"), priced(4.0));
    assert_eq!(price("codex-acp", "codex-auto-review"), None);
    assert_eq!(price("claude-acp", "<synthetic>"), None);
}

#[tokio::test]
async fn an_antigravity_orchestrator_takes_the_price_of_the_model_it_names() {
    let h = harness().await;
    fetched(&h, document(json!({"claude-opus-99": cost(2.0)}))).await;
    let price = |model: &str| h.state.prices.price("antigravity-acp", model);

    assert_eq!(price("gemini-pro-orchestrator-neon"), priced(4.0));
    assert_eq!(price("gemini-pro-orchestrator"), priced(6.0));
}

#[tokio::test]
async fn a_cache_price_that_models_dev_leaves_out_is_the_input_price() {
    let h = harness().await;
    fetched(
        &h,
        document(json!({"claude-opus-99": {"cost": {"input": 2, "output": 8}}})),
    )
    .await;

    assert_eq!(
        h.state.prices.price("claude-acp", "claude-opus-99"),
        Some(Price {
            input: 2.0,
            cache_read: 2.0,
            cache_write: 2.0,
            output: 8.0,
        })
    );
}

#[tokio::test]
async fn a_new_daemon_gives_the_prices_of_the_snapshot() {
    let h = harness().await;
    let table = table(&h).await;

    assert_eq!(table["fetched_at"], Value::Null);
    let rows = table["prices"].as_array().unwrap();
    assert!(rows.iter().all(|row| row["source"] == "snapshot"));
    let providers: BTreeSet<&str> = rows
        .iter()
        .map(|row| row["provider"].as_str().unwrap())
        .collect();
    assert_eq!(providers, BTreeSet::from(["anthropic", "google", "openai"]));
    for field in ["input", "cache_read", "cache_write", "output"] {
        assert!(rows.iter().all(|row| row[field].is_f64()), "{field}");
    }
}

#[tokio::test]
async fn a_fetch_is_kept_in_the_store_and_each_row_names_its_source() {
    let h = harness().await;
    fetched(&h, document(json!({"claude-opus-99": cost(2.0)}))).await;

    let table = table(&h).await;
    let fetched_at = table["fetched_at"].as_str().unwrap();
    chrono::DateTime::parse_from_rfc3339(fetched_at).unwrap();
    assert_eq!(
        row(&table, "anthropic", "claude-opus-99"),
        &json!({"provider": "anthropic", "model": "claude-opus-99", "input": 2.0,
                "cache_read": 0.2, "cache_write": 2.5, "output": 10.0, "source": "fetch"}),
    );
    // A model that only the snapshot has stays.
    assert_eq!(
        row(&table, "anthropic", "claude-opus-5-5")["source"],
        "snapshot"
    );

    let restarted = Prices::load(&h.store).await;
    assert_eq!(restarted.price("claude-acp", "opus"), priced(2.0));
    assert_eq!(restarted.table().fetched_at.as_deref(), Some(fetched_at));
}

#[tokio::test]
async fn a_snapshot_newer_than_the_kept_fetch_wins() {
    let h = harness().await;
    fetched(
        &h,
        document(json!({"claude-opus-5-5": cost(77.0), "claude-opus-99": cost(2.0)})),
    )
    .await;
    let db = sqlx::SqlitePool::connect(&format!(
        "sqlite://{}",
        h.dir.path().join("test.db").display()
    ))
    .await
    .unwrap();
    sqlx::query("UPDATE model_prices SET fetched_at = '2020-01-01T00:00:00.000Z'")
        .execute(&db)
        .await
        .unwrap();

    let restarted = Prices::load(&h.store).await;

    let shipped = Prices::default().price("claude-acp", "claude-opus-5-5");
    assert_eq!(restarted.price("claude-acp", "claude-opus-5-5"), shipped);
    assert_eq!(restarted.price("claude-acp", "claude-opus-99"), priced(2.0));
}

/// The warnings that are logged on this thread while the guard lives.
#[derive(Clone, Default)]
struct Warnings(Arc<Mutex<Vec<String>>>);

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for Warnings {
    fn on_event(&self, event: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
        struct Message(String);
        impl tracing::field::Visit for Message {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                if field.name() == "message" {
                    self.0 = format!("{value:?}");
                }
            }
        }
        if *event.metadata().level() == tracing::Level::WARN {
            let mut message = Message(String::new());
            event.record(&mut message);
            self.0.lock().unwrap().push(message.0);
        }
    }
}

#[tokio::test]
async fn a_failed_or_malformed_fetch_keeps_the_last_table_and_warns() {
    let h = harness().await;
    let good = document(json!({"claude-opus-99": cost(2.0)}));
    fetched(&h, good).await;
    let before = table(&h).await;

    let warnings = Warnings::default();
    let _guard =
        tracing::subscriber::set_default(tracing_subscriber::registry().with(warnings.clone()));
    let bad = [
        Err("no network".to_string()),
        Ok("<html>".to_string()),
        Ok("{}".to_string()),
        // One provider gives no price.
        Ok(json!({
            "anthropic": {"models": {"claude-opus-100": cost(1.0)}},
            "openai": {"models": {"gpt-new": {"cost": {"input": "free", "output": 1}}}},
            "google": {"models": {"gemini-4-neon": cost(4.0)}},
        })
        .to_string()),
    ];
    let attempts = bad.len();
    let models_dev = ModelsDev::new(Err("no answer".into()));
    for answer in bad {
        models_dev.answers(answer);
        h.state
            .prices
            .refresh(&h.store, &models_dev, h.timeouts)
            .await;
    }

    assert_eq!(table(&h).await, before);
    assert_eq!(
        Prices::load(&h.store).await.table().prices.len(),
        before["prices"].as_array().unwrap().len()
    );
    let warnings = warnings.0.lock().unwrap();
    assert_eq!(
        *warnings,
        vec!["fetching the model prices failed"; attempts],
    );
}

#[tokio::test]
async fn the_daemon_fetches_again_after_each_interval() {
    let h = harness().await;
    let models_dev = ModelsDev::new(Err("no network".into()));
    let timeouts = Timeouts {
        price_interval: RUNS_OUT,
        price_check: Duration::from_millis(10),
        ..h.timeouts
    };

    let task = start(
        h.state.prices.clone(),
        h.store.clone(),
        Arc::new(models_dev.clone()),
        timeouts,
    );

    eventually(TIMEOUT, "a second fetch", async || {
        models_dev.requests() >= 2
    })
    .await;
    task.abort();
}

#[tokio::test]
async fn the_daemon_fetches_once_in_an_interval_and_not_again_after_a_restart() {
    let h = harness().await;
    let models_dev = ModelsDev::new(Ok(document(json!({"claude-opus-99": cost(2.0)}))));
    let timeouts = Timeouts {
        price_check: Duration::from_millis(10),
        ..h.timeouts
    };
    let run = |prices: Prices| {
        start(
            prices,
            h.store.clone(),
            Arc::new(models_dev.clone()),
            timeouts,
        )
    };

    let first = run(h.state.prices.clone());
    eventually(TIMEOUT, "the first fetch is kept", async || {
        h.state.prices.table().fetched_at.is_some()
    })
    .await;
    tokio::time::sleep(QUIET).await;
    first.abort();
    let restarted = run(Prices::load(&h.store).await);
    tokio::time::sleep(QUIET).await;
    restarted.abort();

    assert_eq!(models_dev.requests(), 1);
}

#[tokio::test]
async fn the_daemon_asks_models_dev_for_its_published_file() {
    let h = harness().await;
    let models_dev = ModelsDev::new(Err("no network".into()));

    h.state
        .prices
        .refresh(&h.store, &models_dev, h.timeouts)
        .await;

    assert_eq!(
        *models_dev.asked.lock().unwrap(),
        ["https://models.dev/api.json"]
    );
}

/// The request of the production fetch, read off a socket: a request line and
/// the two headers that HTTP needs, so no name, no key and no body.
#[tokio::test]
async fn the_fetch_sends_no_data_of_the_user() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = Vec::new();
        let mut byte = [0];
        while !request.ends_with(b"\r\n\r\n") {
            stream.read_exact(&mut byte).unwrap();
            request.push(byte[0]);
        }
        stream
            .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{}")
            .unwrap();
        String::from_utf8(request).unwrap()
    });

    let url = format!("http://127.0.0.1:{port}/api.json");
    let body = HttpsFetch.fetch(&url, TIMEOUT).await.unwrap();

    assert_eq!(body, "{}");
    let request = server.join().unwrap();
    let mut lines: Vec<String> = request
        .trim_end()
        .split("\r\n")
        .map(str::to_lowercase)
        .collect();
    lines.sort();
    assert_eq!(
        lines,
        [
            "accept: */*".to_string(),
            "get /api.json http/1.1".to_string(),
            format!("host: 127.0.0.1:{port}"),
        ]
    );
}

#[test]
fn the_snapshot_holds_only_the_three_providers_and_the_fields_of_a_price() {
    let shipped: Value =
        serde_json::from_str(include_str!("../../models-dev/prices.json")).unwrap();

    let keys = |value: &Value| -> BTreeSet<String> {
        value.as_object().unwrap().keys().cloned().collect()
    };
    assert_eq!(
        keys(&shipped),
        ["providers", "taken_at"].map(str::to_string).into()
    );
    chrono::DateTime::parse_from_rfc3339(shipped["taken_at"].as_str().unwrap()).unwrap();
    assert_eq!(
        keys(&shipped["providers"]),
        ["anthropic", "google", "openai"].map(str::to_string).into()
    );
    let price = BTreeSet::from(["cache_read", "cache_write", "input", "output"]);
    for models in shipped["providers"].as_object().unwrap().values() {
        for (model, fields) in models.as_object().unwrap() {
            for field in fields.as_object().unwrap().keys() {
                assert!(price.contains(field.as_str()), "{model} {field}");
            }
        }
    }
}

#[test]
fn the_snapshot_command_keeps_only_what_a_price_needs() {
    let published = json!({
        "anthropic": {"id": "anthropic", "env": ["ANTHROPIC_API_KEY"], "models": {
            "claude-opus-99": {"id": "claude-opus-99", "name": "Claude Opus 99",
                "limit": {"context": 1}, "cost": {"input": 4, "output": 20,
                "cache_read": 0.2, "cache_write": 5, "input_audio": 4,
                "tiers": [{"input": 8}]}},
            "claude-image": {"id": "claude-image"}}},
        "openai": {"models": {"gpt-new": {"cost": {"input": 1, "output": 2}}}},
        "google": {"models": {"gemini-4-neon": {"cost": {"input": 3, "output": 15}}}},
        "mistral": {"models": {"large": {"cost": {"input": 9, "output": 9}}}},
    });

    let written = snapshot_of(&published.to_string(), "2030-01-02T00:00:00Z").unwrap();

    assert_eq!(
        serde_json::from_str::<Value>(&written).unwrap(),
        json!({"taken_at": "2030-01-02T00:00:00Z", "providers": {
            "anthropic": {"claude-opus-99":
                {"input": 4.0, "output": 20.0, "cache_read": 0.2, "cache_write": 5.0}},
            "google": {"gemini-4-neon": {"input": 3.0, "output": 15.0}},
            "openai": {"gpt-new": {"input": 1.0, "output": 2.0}},
        }}),
    );
}
