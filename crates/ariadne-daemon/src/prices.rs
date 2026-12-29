//! The token prices of the models of claude, codex and antigravity (045).
//!
//! The daemon ships a snapshot of models.dev under `models-dev/` and fetches
//! the same document once a day. Both are reduced to the fields of a price,
//! so one shape serves the snapshot, the store and the table.

use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use ariadne_api::agents::AcpAgentStatus;
use ariadne_api::prices::{ModelPriceDto, PriceSource, PriceTableDto};
pub use ariadne_core::Price;
use ariadne_core::models::agent_of;
use ariadne_store::Store;

use crate::acp_discovery::{AgentRegistry, IndexFetch};
use crate::timeouts::Timeouts;

/// The one source of the prices. The request names it and nothing else.
pub const SOURCE_URL: &str = "https://models.dev/api.json";

/// The providers of models.dev whose models the three agents run.
const PROVIDERS: [&str; 3] = ["anthropic", "openai", "google"];

/// The families that claude-acp has an alias for.
const CLAUDE_FAMILIES: [&str; 4] = ["opus", "sonnet", "haiku", "fable"];

/// The snapshot the daemon ships, which `examples/price-snapshot.rs` writes.
const SNAPSHOT: &str = include_str!("../models-dev/prices.json");

/// The cost of a model as models.dev writes it: a cache price can be absent.
#[derive(Clone, Copy, Serialize, Deserialize)]
struct Cost {
    input: f64,
    output: f64,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    cache_read: Option<f64>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    cache_write: Option<f64>,
}

/// A cache price that is there is a number: a `null` is not an absent one.
fn present<'de, D: serde::Deserializer<'de>>(
    value: D,
) -> std::result::Result<Option<f64>, D::Error> {
    f64::deserialize(value).map(Some)
}

impl Cost {
    /// A cache price that models.dev leaves out is the input price: the
    /// provider bills those tokens as input.
    fn price(self) -> Price {
        Price {
            input: self.input,
            cache_read: self.cache_read.unwrap_or(self.input),
            cache_write: self.cache_write.unwrap_or(self.input),
            output: self.output,
        }
    }

    fn is_usable(self) -> bool {
        [
            Some(self.input),
            Some(self.output),
            self.cache_read,
            self.cache_write,
        ]
        .into_iter()
        .flatten()
        .all(|value| value >= 0.0)
    }
}

/// Model costs by provider and then by model id.
type Providers = BTreeMap<String, BTreeMap<String, Cost>>;

#[derive(Serialize, Deserialize)]
struct Snapshot {
    taken_at: String,
    providers: Providers,
}

/// Keep of a models.dev document only what a price needs: the base cost of
/// each model of the three providers, with no context tier. A model with no
/// cost is left out. A document with a malformed model or cost, or where a
/// provider has no price at all, is refused whole.
fn reduce(document: &str) -> Result<Providers> {
    let document: Value = serde_json::from_str(document).context("the document is not JSON")?;
    PROVIDERS
        .iter()
        .map(|&provider| {
            let mut models = BTreeMap::new();
            for (id, model) in document[provider]["models"]
                .as_object()
                .into_iter()
                .flatten()
            {
                let malformed = || format!("the price of {provider} {id} is malformed");
                anyhow::ensure!(model.is_object(), "{}", malformed());
                let Some(cost) = model.get("cost") else {
                    continue;
                };
                // A list would read as the fields of a cost in their order.
                anyhow::ensure!(cost.is_object(), "{}", malformed());
                let cost = Cost::deserialize(cost).with_context(malformed)?;
                anyhow::ensure!(cost.is_usable(), "{}", malformed());
                models.insert(id.clone(), cost);
            }
            anyhow::ensure!(
                !models.is_empty(),
                "the document has no price of {provider}"
            );
            Ok((provider.to_string(), models))
        })
        .collect()
}

/// The snapshot file of a models.dev document fetched at `taken_at`.
pub fn snapshot_of(document: &str, taken_at: &str) -> Result<String> {
    let snapshot = Snapshot {
        taken_at: taken_at.to_string(),
        providers: reduce(document)?,
    };
    Ok(serde_json::to_string_pretty(&snapshot)? + "\n")
}

struct Table {
    fetched_at: Option<String>,
    rows: BTreeMap<(String, String), (Cost, PriceSource)>,
}

impl Table {
    /// The snapshot with the kept fetch over it. A snapshot newer than the
    /// fetch, as after an upgrade with no network, goes over the fetch.
    fn new(fetched: Option<(Providers, String)>) -> Self {
        let snapshot: Snapshot =
            serde_json::from_str(SNAPSHOT).expect("the shipped price snapshot is valid");
        let mut layers = vec![(snapshot.providers, PriceSource::Snapshot)];
        let mut fetched_at = None;
        if let Some((providers, at)) = fetched {
            let newer = time(&at) > time(&snapshot.taken_at);
            layers.insert(usize::from(newer), (providers, PriceSource::Fetch));
            fetched_at = Some(at);
        }
        let rows = layers
            .into_iter()
            .flat_map(|(providers, source)| {
                providers.into_iter().flat_map(move |(provider, models)| {
                    models
                        .into_iter()
                        .map(move |(model, cost)| ((provider.clone(), model), (cost, source)))
                })
            })
            .collect();
        Self { fetched_at, rows }
    }

    fn get(&self, provider: &str, model: &str) -> Option<Price> {
        self.rows
            .get(&(provider.to_string(), model.to_string()))
            .map(|(cost, _)| cost.price())
    }
}

/// The model id that claude-acp names with `text`: `Opus 5.6` is
/// `claude-opus-5-6`. Anything else names no model for certain.
fn claude_model(alias: &str, text: &str) -> Option<String> {
    let (family, version) = text.split_once(' ')?;
    let family = family.to_ascii_lowercase();
    let known = match alias {
        "default" => CLAUDE_FAMILIES.contains(&family.as_str()),
        _ => family == alias,
    };
    let numbers: Vec<&str> = version.split('.').collect();
    let plain = numbers.len() <= 2
        && numbers
            .iter()
            .all(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()));
    (known && plain).then(|| format!("claude-{family}-{}", numbers.join("-")))
}

fn time(text: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(text)
        .ok()
        .map(|at| at.to_utc())
}

/// The price table in use, and the agents that say what their aliases run. A
/// clone shares both.
#[derive(Clone)]
pub struct Prices {
    table: Arc<RwLock<Table>>,
    agents: AgentRegistry,
}

impl Prices {
    /// The snapshot with the fetch that `store` keeps.
    pub async fn load(store: &Store, agents: AgentRegistry) -> Self {
        let kept = match store.model_prices().await {
            Ok(kept) => kept
                .and_then(|kept| kept.document.zip(kept.fetched_at))
                .map(|(document, fetched_at)| {
                    serde_json::from_str(&document).map(|providers| (providers, fetched_at))
                })
                .transpose()
                .map_err(anyhow::Error::from),
            Err(error) => Err(error.into()),
        };
        let kept = kept.unwrap_or_else(|error| {
            tracing::warn!(error = %error, "reading the kept model prices failed");
            None
        });
        Self {
            table: Arc::new(RwLock::new(Table::new(kept))),
            agents,
        }
    }

    /// Fetch models.dev, keep the reduced document and use it. A failure
    /// records a warning and changes nothing.
    pub async fn refresh(&self, store: &Store, fetch: &dyn IndexFetch, timeouts: Timeouts) {
        if let Err(error) = self.try_refresh(store, fetch, timeouts).await {
            tracing::warn!(error = %format!("{error:#}"), "fetching the model prices failed");
        }
    }

    async fn try_refresh(
        &self,
        store: &Store,
        fetch: &dyn IndexFetch,
        timeouts: Timeouts,
    ) -> Result<()> {
        store.mark_model_prices_attempt().await?;
        let document = fetch.fetch(SOURCE_URL, timeouts.price_download).await?;
        let providers = reduce(&document)?;
        let fetched_at = store
            .put_model_prices(&serde_json::to_string(&providers)?)
            .await?;
        let table = Table::new(Some((providers, fetched_at)));
        *self.table.write().unwrap() = table;
        Ok(())
    }

    /// The price of `model` as the agent `agent_id` runs it, or none.
    ///
    /// `model` is a session's model, such as `claude-acp:sonnet`, or a real
    /// model id of a transcript. A suffix in brackets, such as `[1m]`, does
    /// not count. Only the three agents have prices; a model of an AI gateway
    /// and a local model match no row. A claude alias is the model that this
    /// daemon's claude-acp says it runs.
    pub async fn price(&self, agent_id: &str, model: &str) -> Option<Price> {
        let providers: &[&str] = match agent_id {
            "claude-acp" => &["anthropic"],
            "codex-acp" => &["openai"],
            "antigravity-acp" => &["google", "anthropic"],
            _ => return None,
        };
        let model = model
            .strip_prefix(agent_id)
            .and_then(|rest| rest.strip_prefix(':'))
            .unwrap_or(model);
        let model = model
            .strip_suffix(']')
            .and_then(|rest| rest.rsplit_once('['))
            .map_or(model, |(name, _)| name);
        let named;
        let model = match (agent_id, model) {
            ("claude-acp", alias) if alias == "default" || CLAUDE_FAMILIES.contains(&alias) => {
                let (name, description) = self.agents.model_option(agent_id, alias).await?;
                // `default` is named "Default (recommended)": its description
                // names the model.
                let text = if alias == "default" {
                    description?
                } else {
                    name
                };
                named = claude_model(alias, &text)?;
                named.as_str()
            }
            // Antigravity's orchestrator presets, which models.dev does not
            // list: each one names the model it runs on.
            ("antigravity-acp", "gemini-pro-orchestrator") => "gemini-4-carbon",
            ("antigravity-acp", "gemini-pro-orchestrator-neon") => "gemini-4-neon",
            _ => model,
        };
        let table = self.table.read().unwrap();
        providers
            .iter()
            .find_map(|provider| table.get(provider, model))
    }

    /// Give the usage from before there were costs one cost each (012): what
    /// its tokens cost now, at the price of its session's model. A failure
    /// records a warning, and the next start does what is left.
    ///
    /// A model with no price settles its usage without a cost. The exception
    /// is a model of an agent that did not answer this start: its aliases name
    /// no model until it does, so its usage waits for the next start.
    pub async fn backfill(&self, store: &Store) {
        if let Err(error) = self.try_backfill(store).await {
            tracing::warn!(error = %error, "giving the past usage its cost failed");
        }
    }

    async fn try_backfill(&self, store: &Store) -> ariadne_store::Result<()> {
        let models = store.models_without_cost().await?;
        if models.is_empty() {
            return Ok(());
        }
        let silent: Vec<String> = self
            .agents
            .agents()
            .await
            .into_iter()
            .filter(|agent| agent.status == AcpAgentStatus::Rejected)
            .map(|agent| agent.id)
            .collect();
        let mut settled = Vec::new();
        for model in models {
            let agent = agent_of(&model);
            let price = self.price(agent, &model).await;
            if price.is_some() || !silent.iter().any(|id| id == agent) {
                settled.push((model, price));
            }
        }
        store.backfill_costs(&settled).await
    }

    /// Every row, and when models.dev was last fetched.
    pub fn table(&self) -> PriceTableDto {
        let table = self.table.read().unwrap();
        PriceTableDto {
            fetched_at: table.fetched_at.clone(),
            prices: table
                .rows
                .iter()
                .map(|((provider, model), (cost, source))| {
                    let price = cost.price();
                    ModelPriceDto {
                        provider: provider.clone(),
                        model: model.clone(),
                        input: price.input,
                        cache_read: price.cache_read,
                        cache_write: price.cache_write,
                        output: price.output,
                        source: *source,
                    }
                })
                .collect(),
        }
    }
}

/// Fetch the prices once in each `price_interval`, counted on the clock from
/// the last attempt, which the store keeps across restarts.
pub fn start(
    prices: Prices,
    store: Store,
    fetch: Arc<dyn IndexFetch>,
    timeouts: Timeouts,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut last = match store.model_prices().await {
            Ok(kept) => kept.and_then(|kept| time(&kept.attempted_at)),
            Err(error) => {
                tracing::warn!(error = %error, "reading the last price fetch failed");
                None
            }
        };
        loop {
            // A time in the future, after a clock that moved back, is due.
            let due = last.is_none_or(|last| {
                (Utc::now() - last)
                    .to_std()
                    .map_or(true, |age| age >= timeouts.price_interval)
            });
            if due {
                last = Some(Utc::now());
                prices.refresh(&store, fetch.as_ref(), timeouts).await;
            }
            tokio::time::sleep(timeouts.price_check).await;
        }
    })
}
