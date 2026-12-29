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

use ariadne_api::prices::{ModelPriceDto, PriceSource, PriceTableDto};
use ariadne_store::Store;

use crate::acp_discovery::IndexFetch;
use crate::timeouts::Timeouts;

/// The one source of the prices. The request names it and nothing else.
pub const SOURCE_URL: &str = "https://models.dev/api.json";

/// The providers of models.dev whose models the three agents run.
const PROVIDERS: [&str; 3] = ["anthropic", "openai", "google"];

/// The snapshot the daemon ships, which `examples/price-snapshot.rs` writes.
const SNAPSHOT: &str = include_str!("../models-dev/prices.json");

/// The price of a model, in USD for each million tokens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Price {
    pub input: f64,
    pub cache_read: f64,
    pub cache_write: f64,
    pub output: f64,
}

/// The cost of a model as models.dev writes it: a cache price can be absent.
#[derive(Clone, Copy, Serialize, Deserialize)]
struct Cost {
    input: f64,
    output: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cache_read: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cache_write: Option<f64>,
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
/// readable cost is left out. A document where a provider has no price at all
/// is refused.
fn reduce(document: &str) -> Result<Providers> {
    let document: Value = serde_json::from_str(document).context("the document is not JSON")?;
    PROVIDERS
        .iter()
        .map(|&provider| {
            let models: BTreeMap<String, Cost> = document[provider]["models"]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(id, model)| {
                    let cost = Cost::deserialize(&model["cost"]).ok()?;
                    cost.is_usable().then(|| (id.clone(), cost))
                })
                .collect();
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

    /// The model of the highest version that a Claude family name stands for,
    /// e.g. `claude-opus-5-6` for `opus`. An id with a date stands after the
    /// same version without one.
    fn latest_claude(&self, family: &str) -> Option<&str> {
        let prefix = format!("claude-{family}-");
        self.rows
            .keys()
            .filter(|(provider, _)| provider == "anthropic")
            .filter_map(|(_, model)| {
                let version = claude_version(model.strip_prefix(&prefix)?)?;
                Some((version, model.as_str()))
            })
            .max_by_key(|(version, _)| *version)
            .map(|(_, model)| model)
    }
}

/// `5`, `5-6` or either with an eight-digit date, as (major, minor, undated).
/// Anything else, such as a `-fast` variant, is no version.
fn claude_version(text: &str) -> Option<(u32, u32, bool)> {
    let mut parts: Vec<&str> = text.split('-').collect();
    let undated = !parts.last().is_some_and(|part| part.len() == 8);
    if !undated {
        parts.pop();
    }
    match parts[..] {
        [major] => Some((major.parse().ok()?, 0, undated)),
        [major, minor] => Some((major.parse().ok()?, minor.parse().ok()?, undated)),
        _ => None,
    }
}

fn time(text: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(text)
        .ok()
        .map(|at| at.to_utc())
}

/// The price table in use. A clone shares it.
#[derive(Clone)]
pub struct Prices {
    table: Arc<RwLock<Table>>,
}

/// The table of the snapshot alone.
impl Default for Prices {
    fn default() -> Self {
        Self {
            table: Arc::new(RwLock::new(Table::new(None))),
        }
    }
}

impl Prices {
    /// The snapshot with the fetch that `store` keeps.
    pub async fn load(store: &Store) -> Self {
        let kept = match store.model_prices().await {
            Ok(Some((document, fetched_at))) => serde_json::from_str(&document)
                .map(|providers| Some((providers, fetched_at)))
                .map_err(anyhow::Error::from),
            Ok(None) => Ok(None),
            Err(error) => Err(error.into()),
        };
        let kept = kept.unwrap_or_else(|error| {
            tracing::warn!(error = %error, "reading the kept model prices failed");
            None
        });
        Self {
            table: Arc::new(RwLock::new(Table::new(kept))),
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
    /// and a local model match no row.
    pub fn price(&self, agent_id: &str, model: &str) -> Option<Price> {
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
        let table = self.table.read().unwrap();
        let model = match (agent_id, model) {
            // claude-acp describes `default` as the current Opus.
            ("claude-acp", "default") => table.latest_claude("opus")?,
            ("claude-acp", "opus" | "sonnet" | "haiku" | "fable") => table.latest_claude(model)?,
            // Antigravity's orchestrator presets, which models.dev does not
            // list: each one names the model it runs on.
            ("antigravity-acp", "gemini-pro-orchestrator") => "gemini-4-carbon",
            ("antigravity-acp", "gemini-pro-orchestrator-neon") => "gemini-4-neon",
            _ => model,
        };
        providers
            .iter()
            .find_map(|provider| table.get(provider, model))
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
/// the last kept fetch or the last attempt.
pub fn start(
    prices: Prices,
    store: Store,
    fetch: Arc<dyn IndexFetch>,
    timeouts: Timeouts,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut last = prices.table().fetched_at.as_deref().and_then(time);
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
