//! Sending one ACP call and waiting for the agent's answer.
//!
//! Every request is one of the SDK's typed `v1::schema` requests and comes
//! back as the response that request declares, so the shapes on the wire are
//! the protocol's rather than this crate's idea of them.

use agent_client_protocol::v1::ConnectionTo;
use agent_client_protocol::{Agent, JsonRpcRequest};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `session/prompt`, answered as the JSON the agent sent.
///
/// The one call whose answer is not read through the SDK. What a turn spent
/// is the point of it, and the adapters disagree about where that lives and
/// what it is called: one puts it under `_meta.quota.token_count` with
/// `cachedInputTokens`, another at `usage` with `cachedReadTokens`, and the
/// typed response models the second only behind an unstable feature. Read as
/// JSON, both are found; read through the type, neither is certain to be.
#[derive(Debug, Clone, Serialize, Deserialize, agent_client_protocol::JsonRpcRequest)]
#[request(method = "session/prompt", response = Value)]
#[serde(transparent)]
pub(crate) struct PromptTurn(pub(crate) Value);

/// `_session/steering`: a message for the turn that runs (acp-runtime,
/// "Steering request").
///
/// An extension of the adapters, so the SDK has no type for it.
#[derive(Debug, Clone, Serialize, Deserialize, agent_client_protocol::JsonRpcRequest)]
#[request(method = "_session/steering", response = Value)]
#[serde(transparent)]
pub(crate) struct Steer(pub(crate) Value);

/// The agent asks the user to authenticate before retrying the call.
pub(crate) fn auth_required(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<agent_client_protocol::Error>()
        .is_some_and(|error| i32::from(error.code) == -32000)
}

/// Send `request` and wait for its answer.
///
/// `method` names the call in the error: the SDK's carries the JSON-RPC code
/// and message an agent refused with, which does not say which call it was.
pub(crate) async fn call<R>(
    cx: &ConnectionTo<Agent>,
    method: &str,
    request: R,
) -> Result<R::Response>
where
    R: JsonRpcRequest + Send,
{
    cx.send_request(request)
        .block_task()
        .await
        .with_context(|| format!("ACP {method} failed"))
}
