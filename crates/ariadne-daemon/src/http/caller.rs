//! Who a request is from, and what that lets them act on.
//!
//! Agent-originated requests (via the MCP server) carry `X-Ariadne-Session`;
//! everything else (CLI, curl, web) is the user. The unix socket is the trust
//! boundary — the header is context, not cryptographic auth.

use axum::http::HeaderMap;

use ariadne_api::SESSION_HEADER;
use ariadne_core::{Actor, Seat};
use ariadne_store::{AgentSession, Store};

use super::error::{ApiError, ApiResult};

/// Resolved identity of the caller.
pub(super) struct CallCtx {
    pub actor: Actor,
    /// Present when the call came from an agent session.
    pub session: Option<AgentSession>,
}

impl CallCtx {
    pub(super) fn user() -> Self {
        Self {
            actor: Actor::User,
            session: None,
        }
    }
}

pub(super) async fn call_ctx(store: &Store, headers: &HeaderMap) -> ApiResult<CallCtx> {
    let Some(raw) = headers.get(SESSION_HEADER) else {
        return Ok(CallCtx::user());
    };
    let session_id = raw
        .to_str()
        .map_err(|_| ApiError::bad_request("invalid X-Ariadne-Session header"))?;
    let session = store
        .get_session(session_id)
        .await
        .map_err(|_| ApiError::forbidden(format!("unknown agent session: {session_id}")))?;
    let actor = match session.seat() {
        None => return Err(ApiError::forbidden("session has no seat")),
        Some(Seat::Orchestrator) => Actor::Orchestrator,
        // A review or keeper session (reviewing-a-request,
        // babysitting-a-request-by-hand) acts on its request alone, through the
        // request routes; on a task it has the authority of an agent that works
        // none, which is what every task route then refuses.
        Some(Seat::Agent | Seat::Reviewer | Seat::Keeper | Seat::Explainer) => Actor::Agent,
    };
    Ok(CallCtx {
        actor,
        session: Some(session),
    })
}

/// Ensure an agent session is scoped to the given task (users pass freely).
/// An explainer reads its task and acts on none (explanations).
pub(super) fn ensure_task_scope(ctx: &CallCtx, task_id: &str) -> ApiResult<()> {
    if let Some(session) = &ctx.session
        && (session.task_id.as_deref() != Some(task_id) || session.seat() == Some(Seat::Explainer))
        && session.seat() != Some(Seat::Orchestrator)
    {
        return Err(ApiError::forbidden(format!(
            "session {} is not assigned to task {task_id}",
            session.id
        )));
    }
    Ok(())
}

pub(super) fn nonblank_title(title: &str) -> ApiResult<&str> {
    let title = title.trim();
    if title.is_empty() {
        return Err(ApiError::bad_request("provide a nonblank title"));
    }
    Ok(title)
}
