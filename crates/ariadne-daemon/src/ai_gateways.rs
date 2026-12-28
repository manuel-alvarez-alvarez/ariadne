//! The daemon's calls to the user's OpenAI-compatible AI gateways (042).

use std::collections::BTreeMap;
use std::time::Duration;

use ariadne_api::ai_gateways::AiGatewayModelDto;
use ariadne_store::StoredAiGateway;
use axum::http::HeaderValue;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE};
use serde::Deserialize;
use serde_json::Value;

/// The `model_type` of a model that answers decisions.
const DECISION: &str = "decision";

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
    let Some(key) = gateway.api_key.as_deref() else {
        return text;
    };
    let quoted = Value::from(key).to_string();
    text.replace(&quoted[1..quoted.len() - 1], "[key]")
        .replace(key, "[key]")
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
