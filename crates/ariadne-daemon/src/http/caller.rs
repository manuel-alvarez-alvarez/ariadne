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
        // The agent of a fan-out step is a step agent on its own task. It
        // is the orchestrator of the subtasks of its step alone, which
        // [`task_ctx`] gives it.
        Some(Seat::Orchestrator) if session.orchestrates_task() => Actor::Agent,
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

/// [`call_ctx`] for a call on task `task_id`. The agent of a fan-out step is
/// the orchestrator of each subtask of that step (goal-and-task-lifecycle,
/// "Orchestrator of a subtask"), and an agent on each other task.
pub(super) async fn task_ctx(
    store: &Store,
    headers: &HeaderMap,
    task_id: &str,
) -> ApiResult<CallCtx> {
    let mut ctx = call_ctx(store, headers).await?;
    let Some(session) = ctx.session.as_ref().filter(|s| s.orchestrates_task()) else {
        return Ok(ctx);
    };
    let Ok(task) = store.get_task(task_id).await else {
        return Ok(ctx);
    };
    let (Some(parent_id), Some(step)) = (&task.parent_id, &task.parent_step) else {
        return Ok(ctx);
    };
    if session.task_id.as_ref() != Some(parent_id) {
        return Ok(ctx);
    }
    let parent = store.get_task(parent_id).await?;
    let steps = store.task_steps(&parent).await?;
    let column = ariadne_store::agent_column(&steps, step);
    let works_step = store
        .list_task_agents(parent_id)
        .await?
        .iter()
        .any(|agent| agent.step == column && Some(&agent.id) == session.task_agent_id.as_ref());
    if works_step {
        ctx.actor = Actor::Orchestrator;
    }
    Ok(ctx)
}

/// Ensure an agent session is scoped to the given task (users pass freely).
/// An explainer reads its task and acts on none (explanations).
pub(super) fn ensure_task_scope(ctx: &CallCtx, task_id: &str) -> ApiResult<()> {
    if let Some(session) = &ctx.session
        && (session.task_id.as_deref() != Some(task_id) || session.seat() == Some(Seat::Explainer))
        && ctx.actor != Actor::Orchestrator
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
