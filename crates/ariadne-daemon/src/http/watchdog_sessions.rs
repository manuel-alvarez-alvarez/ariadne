//! Read-only session evidence for the watchdog (042).
use super::{
    AppState,
    caller::call_ctx,
    convert::session_dto_of,
    error::{ApiError, ApiResult, Json},
};
use ariadne_api::watchdog::WatchdogSessionDto;
use ariadne_core::Seat;
use axum::{
    extract::{Path, State},
    http::HeaderMap,
};

#[utoipa::path(get, path = "/v1/watchdog/sessions/{id}", tag = "watchdog",
    params(("id" = String, Path)),
    responses((status = 200, body = WatchdogSessionDto), (status = 403), (status = 404)))]
pub(super) async fn get(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<Json<WatchdogSessionDto>> {
    let caller = call_ctx(&state.store, &headers).await?;
    if let Some(session) = caller.session {
        let live = state
            .store
            .list_sessions(ariadne_store::SessionFilter {
                live_only: true,
                ..Default::default()
            })
            .await?;
        if session.seat() != Some(Seat::Watchdog)
            || !state.store.watchdog_setting().await?.enabled
            || !live
                .iter()
                .any(|s| s.id == session.id && s.seat() == Some(Seat::Watchdog))
        {
            return Err(ApiError::forbidden(
                "Only the user or the live watchdog can read watchdog evidence.",
            ));
        }
    }
    if let Some(rest) = id.strip_prefix("far~")
        && let Some((task_id, _)) = rest.split_once('~')
        && let Some(reference) = state.store.source_task_reference(task_id).await?
    {
        return Err(ApiError::new(
            axum::http::StatusCode::UNPROCESSABLE_ENTITY,
            "far_subject",
            format!("Session {id} belongs to host {}.", reference.host),
        ));
    }
    let session = state.store.get_session(&id).await?;
    let dto = session_dto_of(&state.store, session).await?;
    let events = state.store.list_session_events(&id).await?;
    let mut text = String::new();
    for event in events {
        let payload: serde_json::Value = serde_json::from_str(&event.payload).unwrap_or_default();
        if !payload["subagent"].is_null() {
            continue;
        }
        if event.kind == "user_prompt_submit" {
            text.clear();
        }
        if event.kind == "agent_message" {
            text.push_str(payload["text"].as_str().unwrap_or_default());
        }
    }
    let text: String = text.chars().take(2000).collect();
    Ok(Json(WatchdogSessionDto {
        id: dto.id,
        seat: dto.seat,
        status: dto.status,
        model: dto.model,
        goal_id: dto.goal_id,
        task_id: dto.task_id,
        step: dto.step,
        attention_reason: dto.attention_reason,
        last_activity_at: dto.last_activity_at,
        context_used: dto.context_used,
        context_size: dto.context_size,
        last_turn: crate::agents::prompts::fence(&text),
    }))
}
