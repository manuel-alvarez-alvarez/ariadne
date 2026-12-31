//! The token prices of the models of claude, codex and antigravity
//! (model-prices).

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

use crate::common::acp::{
    StubAcpAgent, discovery_accepted, registry_home_as, script, stub_acp_agent,
};
use crate::common::daemon::Daemon;
use crate::common::{
    Harness, QUIET, RUNS_OUT, TIMEOUT, eventually, eventually_some, harness, store_copy,
};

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

/// A second [`Prices`] over the same store, as a restarted daemon loads it.
async fn loaded(h: &Harness) -> Prices {
    Prices::load(&h.store, h.launcher.registry.clone()).await
}

/// Give the daemon the prices of `document`, a models.dev document.
pub(crate) async fn fetched(h: &Harness, document: String) {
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

/// What claude-acp 0.120.1 offered on the ready hosts on 2026-12-29: the
/// value, the name and the description of each model option.
const CLAUDE_OFFERED: [(&str, &str, &str); 15] = [
    ("default", "Default (recommended)", "Opus 5.6"),
    ("opus", "Opus 5.6", "For complex work and everyday tasks"),
    ("fable", "Fable 5.2", "For your toughest challenges"),
    ("sonnet", "Sonnet 5.6", "Most efficient for simpler tasks"),
    ("haiku", "Haiku 5.5", "Fastest for quick answers"),
    ("claude-opus-5-5", "Opus 5.5", "For complex work"),
    ("claude-sonnet-5-5", "Sonnet 5.5", "Most efficient"),
    (
        "claude-fable-5-1",
        "Fable 5.1",
        "For your toughest challenges",
    ),
    ("claude-haiku-4-5-20251001", "Haiku 4.5", "Fastest"),
    ("claude-sonnet-5", "Sonnet 5", "Most efficient"),
    ("claude-opus-5", "Opus 5", "For complex work"),
    ("claude-fable-5", "Fable 5", "For your toughest challenges"),
    ("claude-opus-4-8", "Opus 4.8", "For complex work"),
    ("claude-opus-4-7", "Opus 4.7", "For complex work"),
    ("claude-opus-4-6", "Opus 4.6", "For complex work"),
];

/// What codex-acp and antigravity-acp offered there, the models of AI
/// gateways left out.
const OFFERED: [(&str, &[&str]); 2] = [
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

/// A daemon whose claude-acp is a stub that offers `models`, each one a
/// value, a name and a description.
struct Claude {
    h: Harness,
    _stub: StubAcpAgent,
    _dir: tempfile::TempDir,
}

async fn claude(models: &[(&str, &str, &str)]) -> Claude {
    let dir = tempfile::tempdir().unwrap();
    let options: Vec<Value> = models
        .iter()
        .map(|(value, name, description)| {
            json!({"value": value, "name": name, "description": description})
        })
        .collect();
    let mut script = script();
    // A version, so discovery keeps the catalog in the store.
    script["agent_info"] = json!({"name": "claude", "version": "1.0"});
    script["config_options"] = json!([{"id": "model", "name": "Model", "category": "model",
        "type": "select", "currentValue": models[0].0, "options": options}]);
    let stub = stub_acp_agent(dir.path(), script);
    let h = harness()
        .home(registry_home_as(&stub, "claude-acp"))
        .discover_agents()
        .await;
    discovery_accepted(&h, &stub, "claude-acp").await;
    Claude {
        h,
        _stub: stub,
        _dir: dir,
    }
}

impl Claude {
    async fn price(&self, model: &str) -> Option<Price> {
        self.h.state.prices.price("claude-acp", model).await
    }
}

#[tokio::test]
async fn each_model_that_the_three_agents_offer_has_a_price_in_the_snapshot() {
    let claude = claude(&CLAUDE_OFFERED).await;
    let offered = CLAUDE_OFFERED
        .iter()
        .map(|(value, ..)| ("claude-acp", *value))
        .chain(
            OFFERED
                .iter()
                .flat_map(|(agent, models)| models.iter().map(move |model| (*agent, *model))),
        );

    let mut without = Vec::new();
    for (agent, model) in offered {
        let id = format!("{agent}:{model}");
        if claude.h.state.prices.price(agent, &id).await.is_none() {
            without.push(id);
        }
    }

    assert_eq!(without, Vec::<String>::new());
}

#[tokio::test]
async fn a_gateway_model_and_a_local_model_have_no_price() {
    let claude = claude(&CLAUDE_OFFERED).await;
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
        let price = claude.h.state.prices.price(agent, model).await;
        assert_eq!(price, None, "{agent} {model}");
    }
}

/// The table has a newer version of each family than the agent names: the
/// alias keeps the price of the model that the agent runs.
#[tokio::test]
async fn a_claude_alias_takes_the_price_of_the_model_that_the_agent_names() {
    let claude = claude(&[
        ("default", "Default (recommended)", "Opus 98"),
        ("opus", "Opus 98", "For complex work"),
        ("sonnet", "Sonnet 98.1", "Most efficient"),
        ("haiku", "Haiku 98", "Fastest"),
        ("fable", "Fable 98.2", "For your toughest challenges"),
    ])
    .await;
    fetched(
        &claude.h,
        document(json!({
            "claude-opus-98": cost(1.0),
            "claude-opus-99": cost(2.0),
            "claude-sonnet-98-1": cost(3.0),
            "claude-sonnet-99": cost(4.0),
            "claude-haiku-98": cost(5.0),
            "claude-haiku-99": cost(6.0),
            "claude-fable-98-2": cost(7.0),
            "claude-fable-99": cost(8.0),
        })),
    )
    .await;

    assert_eq!(claude.price("claude-acp:opus").await, priced(1.0));
    assert_eq!(claude.price("default").await, priced(1.0));
    assert_eq!(claude.price("sonnet").await, priced(3.0));
    assert_eq!(claude.price("sonnet[1m]").await, priced(3.0));
    assert_eq!(claude.price("haiku").await, priced(5.0));
    assert_eq!(claude.price("fable").await, priced(7.0));
}

#[tokio::test]
async fn a_claude_alias_that_names_no_model_of_the_table_has_no_price() {
    let claude = claude(&[
        ("default", "Default (recommended)", "Our best model"),
        // A version that the table lacks.
        ("opus", "Opus 97", "For complex work"),
        // Another family.
        ("sonnet", "Opus 5.6", "Most efficient"),
        // No version.
        ("haiku", "Haiku", "Fastest"),
        // More than a version.
        ("fable", "Fable 5.2 Fast", "For your toughest challenges"),
    ])
    .await;

    for alias in ["default", "opus", "sonnet", "haiku", "fable"] {
        assert_eq!(claude.price(alias).await, None, "{alias}");
    }
}

/// A catalog that an earlier daemon kept has no names: the agent is asked
/// again rather than left with aliases that name no model.
#[tokio::test]
async fn a_catalog_kept_without_names_is_read_again() {
    let claude = claude(&[("opus", "Opus 5.6", "For complex work")]).await;
    let store = &claude.h.store;
    let kept = store.list_acp_catalogs().await.unwrap().remove(0);
    let mut catalog: Value = serde_json::from_str(&kept.catalog).unwrap();
    for model in catalog["models"].as_array_mut().unwrap() {
        model.as_object_mut().unwrap().remove("name").unwrap();
    }
    store
        .put_acp_catalog(
            &kept.agent_id,
            &kept.command(),
            &kept.version,
            &catalog.to_string(),
        )
        .await
        .unwrap();

    claude.h.launcher.registry.discover().await;

    assert!(claude.price("opus").await.is_some());
}

#[tokio::test]
async fn a_claude_alias_has_no_price_without_a_claude_agent() {
    let h = harness().await;
    for alias in ["default", "opus", "sonnet", "haiku", "fable"] {
        assert_eq!(h.state.prices.price("claude-acp", alias).await, None);
    }
}

#[tokio::test]
async fn a_real_model_id_takes_its_own_price_and_a_suffix_does_not_count() {
    let h = harness().await;
    fetched(&h, document(json!({"claude-opus-99": cost(2.0)}))).await;
    let price = async |agent: &str, model: &str| h.state.prices.price(agent, model).await;

    assert_eq!(price("claude-acp", "claude-opus-99").await, priced(2.0));
    assert_eq!(price("claude-acp", "claude-opus-99[1m]").await, priced(2.0));
    assert_eq!(price("codex-acp", "codex-acp:gpt-new").await, priced(3.0));
    assert_eq!(
        price("antigravity-acp", "claude-opus-99").await,
        priced(2.0)
    );
    assert_eq!(price("antigravity-acp", "gemini-4-neon").await, priced(4.0));
    assert_eq!(price("codex-acp", "codex-auto-review").await, None);
    assert_eq!(price("claude-acp", "<synthetic>").await, None);
}

#[tokio::test]
async fn an_antigravity_orchestrator_takes_the_price_of_the_model_it_names() {
    let h = harness().await;
    fetched(&h, document(json!({"claude-opus-99": cost(2.0)}))).await;
    let price = async |model: &str| h.state.prices.price("antigravity-acp", model).await;

    assert_eq!(price("gemini-pro-orchestrator-neon").await, priced(4.0));
    assert_eq!(price("gemini-pro-orchestrator").await, priced(6.0));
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
        h.state.prices.price("claude-acp", "claude-opus-99").await,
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

    let restarted = loaded(&h).await;
    assert_eq!(
        restarted.price("claude-acp", "claude-opus-99").await,
        priced(2.0)
    );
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

    let restarted = loaded(&h).await;

    // Anthropic's list price in the shipped snapshot.
    let shipped = restarted.price("claude-acp", "claude-opus-5-5").await;
    assert_eq!(shipped.unwrap().input, 4.0);
    assert_eq!(
        restarted.price("claude-acp", "claude-opus-99").await,
        priced(2.0)
    );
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

/// A good document with one more model of `anthropic`, written as `model`.
fn with_one(model: Value) -> String {
    document(json!({"claude-opus-100": cost(1.0), "claude-bad": model}))
}

#[tokio::test]
async fn a_failed_or_malformed_fetch_keeps_the_last_table_and_warns() {
    let h = harness().await;
    let good = document(json!({"claude-opus-99": cost(2.0)}));
    fetched(&h, good).await;
    let before = table(&h).await;
    let stored = h.store.model_prices().await.unwrap().unwrap();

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
            "openai": {"models": {"gpt-image": {}}},
            "google": {"models": {"gemini-4-neon": cost(4.0)}},
        })
        .to_string()),
        // One malformed model beside a good one of its provider.
        Ok(with_one(json!("free"))),
        Ok(with_one(json!({"cost": "free"}))),
        Ok(with_one(json!({"cost": [1, 2]}))),
        Ok(with_one(json!({"cost": {"input": "free", "output": 1}}))),
        Ok(with_one(json!({"cost": {"input": 1}}))),
        Ok(with_one(json!({"cost": {"input": 1, "output": -1}}))),
        Ok(with_one(
            json!({"cost": {"input": 1, "output": 1, "cache_read": "0.1"}}),
        )),
        // An explicit null is a value, not an absent one.
        Ok(with_one(json!({"cost": null}))),
        Ok(with_one(
            json!({"cost": {"input": 1, "output": 1, "cache_read": null}}),
        )),
        Ok(with_one(
            json!({"cost": {"input": 1, "output": 1, "cache_write": null}}),
        )),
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
    let kept = h.store.model_prices().await.unwrap().unwrap();
    assert_eq!(kept.document, stored.document);
    assert_eq!(kept.fetched_at, stored.fetched_at);
    assert_eq!(
        serde_json::to_value(loaded(&h).await.table()).unwrap(),
        before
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

/// Run the daily loop, then run it again as a restarted daemon does, and
/// answer how often models.dev was asked.
async fn requests_over_a_restart(h: &Harness, answer: Result<String, String>) -> usize {
    let succeeds = answer.is_ok();
    let models_dev = ModelsDev::new(answer);
    let run = |prices: Prices| {
        start(
            prices,
            h.store.clone(),
            Arc::new(models_dev.clone()),
            h.timeouts,
        )
    };

    let first = run(h.state.prices.clone());
    eventually(TIMEOUT, "the first fetch", async || {
        models_dev.requests() == 1
    })
    .await;
    if succeeds {
        // The abort would cancel a save that is still under way.
        eventually(TIMEOUT, "the fetch to be kept", async || {
            table(h).await["fetched_at"].is_string()
        })
        .await;
    }
    // Long enough for many checks of the clock.
    tokio::time::sleep(QUIET).await;
    first.abort();
    let restarted = run(loaded(h).await);
    tokio::time::sleep(QUIET).await;
    restarted.abort();

    models_dev.requests()
}

#[tokio::test]
async fn the_daemon_fetches_once_in_an_interval_and_not_again_after_a_restart() {
    let h = harness().await;
    let good = document(json!({"claude-opus-99": cost(2.0)}));

    assert_eq!(requests_over_a_restart(&h, Ok(good)).await, 1);
    assert!(table(&h).await["fetched_at"].is_string());
}

#[tokio::test]
async fn a_restart_after_a_failed_fetch_does_not_fetch_within_the_interval() {
    let h = harness().await;

    let requests = requests_over_a_restart(&h, Err("no network".into())).await;

    assert_eq!(requests, 1);
    let kept = h.store.model_prices().await.unwrap().unwrap();
    chrono::DateTime::parse_from_rfc3339(&kept.attempted_at).unwrap();
    assert_eq!(kept.fetched_at, None);
}

/// The requests that a real `ariadned` sends over HTTPS, read off the proxy
/// it is given: no byte leaves the machine.
struct Proxied {
    proxy: std::net::TcpListener,
    _daemon: Daemon,
    _dir: tempfile::TempDir,
}

impl Proxied {
    /// Start `ariadned` through `spawn`, with a proxy of this test.
    async fn start(spawn: fn(&std::path::Path, &[(&str, &str)]) -> Daemon) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        store_copy(&home.join("ariadne.db")).await;
        std::fs::write(home.join("config.toml"), "prevent_sleep = false\n").unwrap();
        let proxy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        proxy.set_nonblocking(true).unwrap();
        let url = format!("http://{}", proxy.local_addr().unwrap());
        let user_home = dir.path().display().to_string();
        let daemon = spawn(
            &home,
            &[
                ("HOME", user_home.as_str()),
                ("HTTPS_PROXY", url.as_str()),
                ("NO_PROXY", ""),
            ],
        );
        let client = ariadne_client::Client::for_home(Some(home));
        eventually(TIMEOUT, "the daemon to answer", async || {
            client.health().await.is_ok()
        })
        .await;
        Self {
            proxy,
            _daemon: daemon,
            _dir: dir,
        }
    }

    /// The first line of the next request, if one is waiting.
    fn request(&self) -> Option<String> {
        let (stream, _) = self.proxy.accept().ok()?;
        stream.set_nonblocking(false).unwrap();
        stream.set_read_timeout(Some(TIMEOUT)).unwrap();
        let mut line = String::new();
        std::io::BufRead::read_line(&mut std::io::BufReader::new(stream), &mut line).unwrap();
        Some(line.trim_end().to_string())
    }
}

#[tokio::test]
async fn the_daemon_binary_fetches_models_dev_when_it_starts() {
    let daemon = Proxied::start(Daemon::spawn_fetching).await;

    let asked = eventually_some(TIMEOUT, "a request", async || daemon.request()).await;

    assert_eq!(asked, "CONNECT models.dev:443 HTTP/1.1");
}

#[tokio::test]
async fn a_daemon_binary_that_a_test_starts_fetches_nothing() {
    let daemon = Proxied::start(Daemon::spawn).await;

    tokio::time::sleep(QUIET).await;

    assert_eq!(daemon.request(), None);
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
