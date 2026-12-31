//! The daemon's calls to the user's OpenAI-compatible AI gateways
//! (ai-gateways).

use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use ariadne_api::ai_gateways::AiGatewayModelDto;
use ariadne_api::models::ModelDto;
use ariadne_core::models::ModelRank;
use ariadne_store::{Store, StoreError, StoredAiGateway};
use axum::http::HeaderValue;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE};
use futures_util::future::join_all;
use serde::Deserialize;
use serde_json::Value;

use crate::acp::GatewayModel;

/// The `model_type` of a model that answers decisions.
const DECISION: &str = "decision";

/// The agents that can run a session on a model of a gateway.
const CODING_AGENTS: [&str; 1] = ["claude-acp"];

/// The fields of a model that can give its context window, best first.
const WINDOWS: [&str; 4] = [
    "max_model_len",
    "context_length",
    "context_window",
    "max_context_length",
];

/// The longest error text, which can repeat a gateway's own answer.
const WORDS: usize = 500;

/// The entries of `GET <base_url>/models`.
#[derive(Deserialize)]
struct Listed {
    data: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    id: String,
    #[serde(default)]
    model_type: Option<String>,
    #[serde(flatten)]
    details: BTreeMap<String, Value>,
}

/// Whether the gateway lists `model` as a chat model, which an agent can run
/// on.
pub(crate) fn is_chat(model: &AiGatewayModelDto) -> bool {
    matches!(model.model_type.as_deref(), None | Some("llm" | "vlm"))
}

/// The context window of `model` in tokens, where the gateway gives one.
fn context_window(model: &AiGatewayModelDto) -> Option<u64> {
    WINDOWS
        .iter()
        .filter_map(|field| model.details.get(*field)?.as_u64())
        .find(|tokens| *tokens > 0)
}

/// The catalog rows of `models` of `gateway` for one agent.
fn rows(agent_id: &str, gateway: &str, models: &[String]) -> Vec<ModelDto> {
    models
        .iter()
        .map(|model| ModelDto {
            id: format!("{agent_id}:{gateway}/{model}"),
            agent_id: agent_id.to_owned(),
            description: Some(format!("{model} on the AI gateway {gateway}")),
            efforts: Vec::new(),
            enabled: true,
            rank: Some(ModelRank::Local),
            gateway: Some(gateway.to_owned()),
        })
        .collect()
}

/// The coding models that each gateway listed at the last read, by gateway.
#[derive(Clone, Default)]
pub(crate) struct CodingModels {
    listed: Arc<RwLock<BTreeMap<String, Vec<String>>>>,
    /// Held from a read of the store to the write of what it gave, so an
    /// older read never replaces a newer one.
    reads: Arc<tokio::sync::Mutex<()>>,
}

impl CodingModels {
    /// The rows of `agent_id`: none for an agent that runs on no gateway.
    pub(crate) fn rows(&self, agent_id: &str) -> Vec<ModelDto> {
        if !CODING_AGENTS.contains(&agent_id) {
            return Vec::new();
        }
        self.listed
            .read()
            .unwrap()
            .iter()
            .flat_map(|(gateway, models)| rows(agent_id, gateway, models))
            .collect()
    }

    /// Read every gateway with a coding model again. One that does not answer
    /// within `limit` has no model until the next read.
    pub(crate) async fn read_all(&self, store: &Store, limit: Duration) {
        let _turn = self.reads.lock().await;
        let gateways = match store.list_ai_gateways().await {
            Ok(gateways) => gateways,
            Err(error) => {
                tracing::warn!(%error, "reading the AI gateways failed");
                return;
            }
        };
        let read = join_all(gateways.iter().map(|gateway| offered(gateway, limit))).await;
        *self.listed.write().unwrap() = gateways
            .into_iter()
            .map(|gateway| gateway.name)
            .zip(read)
            .collect();
    }

    /// Read the one gateway `name` again, or drop it where it is gone.
    pub(crate) async fn read_one(&self, store: &Store, name: &str, limit: Duration) {
        let _turn = self.reads.lock().await;
        let models = match store.get_ai_gateway(name).await {
            Ok(gateway) => offered(&gateway, limit).await,
            Err(StoreError::NotFound { .. }) => Vec::new(),
            Err(error) => {
                tracing::warn!(%error, gateway = name, "reading an AI gateway failed");
                return;
            }
        };
        self.listed.write().unwrap().insert(name.to_owned(), models);
    }

    /// Take the new selection of `gateway` with no read of it. `listed` is
    /// what the gateway lists now, where the caller read it. With none, a
    /// model has a row only where it had one.
    pub(crate) async fn select(
        &self,
        gateway: &StoredAiGateway,
        listed: Option<&[AiGatewayModelDto]>,
    ) {
        // A read under way started from the old selection: this goes after it.
        let _turn = self.reads.lock().await;
        let mut held = self.listed.write().unwrap();
        let before = held.remove(&gateway.name).unwrap_or_default();
        let models = match listed {
            Some(listed) => selected(gateway, listed),
            None => {
                let mut models = gateway.coding_models.clone();
                models.retain(|id| before.contains(id));
                models
            }
        };
        held.insert(gateway.name.clone(), models);
    }
}

/// The coding models of `gateway` that `listed` has as chat models.
fn selected(gateway: &StoredAiGateway, listed: &[AiGatewayModelDto]) -> Vec<String> {
    let mut models = gateway.coding_models.clone();
    models.retain(|id| listed.iter().any(|model| model.id == *id && is_chat(model)));
    models
}

/// The coding models of `gateway` that it lists as chat models now.
async fn offered(gateway: &StoredAiGateway, limit: Duration) -> Vec<String> {
    if gateway.coding_models.is_empty() {
        return Vec::new();
    }
    match models(gateway, limit).await {
        Ok(listed) => selected(gateway, &listed),
        Err(error) => {
            tracing::warn!(gateway = %gateway.name, %error, "the AI gateway offers no coding model");
            Vec::new()
        }
    }
}

/// The gateway and its model that `pin` can name: `<agent>:<gateway>/<model>`
/// with an agent that runs on gateways and a gateway of this daemon.
pub(crate) async fn named_by(
    store: &Store,
    pin: &str,
) -> Result<Option<(StoredAiGateway, String)>, StoreError> {
    let Some((name, model)) = pin
        .split_once(':')
        .filter(|(agent, _)| CODING_AGENTS.contains(agent))
        .and_then(|(_, model)| model.split_once('/'))
    else {
        return Ok(None);
    };
    match store.get_ai_gateway(name).await {
        Ok(gateway) => Ok(Some((gateway, model.to_owned()))),
        Err(StoreError::NotFound { .. }) => Ok(None),
        Err(error) => Err(error),
    }
}

/// What a session of `agent_id` on `model` of `gateway` starts with. The
/// gateway must list the model as a chat model, with a context window that is
/// large enough for the agent.
pub(crate) async fn launch(
    gateway: StoredAiGateway,
    model: String,
    agent_id: &str,
    limit: Duration,
) -> anyhow::Result<GatewayModel> {
    let name = &gateway.name;
    let listed = models(&gateway, limit)
        .await
        .map_err(|error| anyhow::anyhow!("AI gateway {name}: {error}"))?;
    let Some(entry) = listed
        .iter()
        .find(|entry| entry.id == model && is_chat(entry))
    else {
        anyhow::bail!("AI gateway {name} lists no chat model {model}");
    };
    let window = context_window(entry);
    if let (Some(window), Some(least)) = (window, crate::acp::least_context_window(agent_id)) {
        anyhow::ensure!(
            window >= least,
            "{model} of AI gateway {name} has a context window of {window} tokens; {agent_id} needs {least} or more"
        );
    }
    Ok(GatewayModel {
        base_url: gateway.base_url,
        api_key: gateway.api_key,
        model,
        context_window: window,
    })
}

/// The `Authorization` value of a request to `gateway`, or `None` for a
/// gateway with no key. The value is marked sensitive, so no log shows it.
pub(crate) fn bearer(gateway: &StoredAiGateway) -> Option<HeaderValue> {
    let key = gateway.api_key.as_deref()?;
    let mut value = HeaderValue::from_str(&format!("Bearer {key}")).ok()?;
    value.set_sensitive(true);
    Some(value)
}

/// The models `gateway` lists, read within `timeout`. The error says why
/// there are none, in the gateway's own words where it answered, and never
/// holds the key.
pub(crate) async fn models(
    gateway: &StoredAiGateway,
    timeout: Duration,
) -> Result<Vec<AiGatewayModelDto>, String> {
    tokio::time::timeout(timeout, read_models(gateway))
        .await
        .unwrap_or_else(|_| Err(format!("no answer within {timeout:?}")))
        // The key goes before the cut, which could leave a part of it.
        .map_err(|error| redact(gateway, error).chars().take(WORDS).collect())
}

async fn read_models(gateway: &StoredAiGateway) -> Result<Vec<AiGatewayModelDto>, String> {
    // The alternate form of anyhow prints each cause: reqwest's own text
    // names only the URL.
    let failed = |error: reqwest::Error| format!("{:#}", anyhow::Error::from(error));
    // A redirect is an answer that is not 2xx, so it is a refusal too.
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(failed)?;
    let mut request = client.get(format!("{}/models", gateway.base_url));
    if let Some(value) = bearer(gateway) {
        request = request.header(AUTHORIZATION, value);
    }
    let response = request.send().await.map_err(failed)?;
    let status = response.status();
    let body = response.bytes().await.map_err(failed)?;
    if !status.is_success() {
        return Err(format!("{status}: {}", words(&body)));
    }
    let listed: Listed = serde_json::from_slice(&body)
        .map_err(|error| format!("the answer is not a model list: {error}"))?;
    Ok(listed
        .data
        .into_iter()
        .map(|entry| AiGatewayModelDto {
            decision: entry.model_type.as_deref() == Some(DECISION),
            id: entry.id,
            model_type: entry.model_type,
            details: entry
                .details
                .into_iter()
                .map(|(field, value)| (redact(gateway, field), redact_value(gateway, value)))
                .collect(),
        })
        .collect())
}

/// Ask a decision model of `gateway`: `POST <base_url>/systemone` with
/// `body`, which names the model. The caller bounds the time it takes.
pub(crate) async fn systemone(gateway: &StoredAiGateway, body: &Value) -> anyhow::Result<Value> {
    // A redirect is not followed: it would send the request elsewhere. It is
    // an answer that is not 2xx, so it is a refusal too.
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let mut request = client
        .post(format!("{}/systemone", gateway.base_url))
        .header(CONTENT_TYPE, "application/json")
        .body(serde_json::to_vec(body)?);
    if let Some(value) = bearer(gateway) {
        request = request.header(AUTHORIZATION, value);
    }
    let response = request.send().await?;
    let status = response.status();
    anyhow::ensure!(status.is_success(), "the gateway answered {status}");
    Ok(serde_json::from_slice(&response.bytes().await?)?)
}

/// `text` with the gateway's key replaced, as it is and as JSON writes it.
fn redact(gateway: &StoredAiGateway, text: String) -> String {
    match gateway.api_key.as_deref() {
        Some(key) => hide(key, &text),
        None => text,
    }
}

/// `text` with `key` replaced, as it is and as JSON writes it.
pub(crate) fn hide(key: &str, text: &str) -> String {
    let quoted = Value::from(key).to_string();
    text.replace(&quoted[1..quoted.len() - 1], "[key]")
        .replace(key, "[key]")
}

/// `payload` of an event with `key` replaced in each text. A field that
/// identifies or classifies something stays: a short key can be a part of an
/// ID by chance, and the daemon looks things up by it.
pub(crate) fn hide_in_event(key: &str, payload: &mut Value) {
    match payload {
        Value::String(text) => *text = hide(key, text),
        Value::Array(items) => items.iter_mut().for_each(|item| hide_in_event(key, item)),
        Value::Object(fields) => {
            for (field, value) in fields {
                let names = field == "id"
                    || field.ends_with("_id")
                    || field.ends_with("Id")
                    || matches!(field.as_str(), "kind" | "status" | "type" | "sessionUpdate");
                if !(names && value.is_string()) {
                    hide_in_event(key, value);
                }
            }
        }
        _ => {}
    }
}

/// `value` with the gateway's key replaced in each text and field name.
fn redact_value(gateway: &StoredAiGateway, value: Value) -> Value {
    match value {
        Value::String(text) => Value::String(redact(gateway, text)),
        Value::Array(items) => items
            .into_iter()
            .map(|item| redact_value(gateway, item))
            .collect(),
        Value::Object(fields) => fields
            .into_iter()
            .map(|(field, value)| (redact(gateway, field), redact_value(gateway, value)))
            .collect(),
        other => other,
    }
}

/// What a refusal says: the message of an OpenAI error body, else its text.
fn words(body: &[u8]) -> String {
    let message = serde_json::from_slice::<Value>(body)
        .ok()
        .and_then(|body| body["error"]["message"].as_str().map(str::to_owned));
    message.unwrap_or_else(|| String::from_utf8_lossy(body).trim().to_owned())
}
