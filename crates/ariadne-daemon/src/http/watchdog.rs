//! User routes for the watchdog records (042).
use super::{
    AppState,
    error::{ApiError, ApiResult, Json},
};
use crate::watchdog::setting;
use ariadne_api::{SESSION_HEADER, watchdog::*};
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
};
/// The bounds of `held_wait_secs` (042 rule 3).
const HELD_WAIT_MIN_SECS: i64 = 60;
const HELD_WAIT_MAX_SECS: i64 = 86_400;
fn user(headers: &HeaderMap) -> ApiResult<()> {
    if headers.contains_key(SESSION_HEADER) {
        return Err(ApiError::forbidden(
            "Only the user can change the watchdog.",
        ));
    }
    Ok(())
}
#[utoipa::path(get,path="/v1/watchdog",tag="watchdog",responses((status=200,body=WatchdogDto)))]
pub(super) async fn get(
    State(s): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<WatchdogDto>> {
    super::watchdog_actions::read(&s, &headers).await?;
    Ok(Json(setting(&s.store).await?))
}
#[utoipa::path(put,path="/v1/watchdog",tag="watchdog",request_body=UpdateWatchdogRequest,responses((status=200,body=WatchdogDto),(status=403),(status=422)))]
pub(super) async fn update(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<UpdateWatchdogRequest>,
) -> ApiResult<Json<WatchdogDto>> {
    user(&headers)?;
    let _guard = s.store.lock_watchdog_setting().await;
    let old = s.store.watchdog_setting().await?;
    let model = req.model.as_ref().or(old.model.as_ref());
    let effort = req
        .effort
        .as_ref()
        .map_or(old.effort.as_ref(), |e| e.as_ref());
    let invalid =
        |code: &str, message: &str| ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, code, message);
    if let Some(secs) = req.held_wait_secs
        && !(HELD_WAIT_MIN_SECS..=HELD_WAIT_MAX_SECS).contains(&secs)
    {
        return Err(invalid(
            "watchdog_held_wait_invalid",
            "Set the held wait from 60 to 86400 seconds.",
        ));
    }
    if req.enabled.unwrap_or(old.enabled) && model.is_none() {
        return Err(invalid(
            "watchdog_model_required",
            "Select a watchdog model first.",
        ));
    }
    if let Some(model) = model
        && (req.enabled == Some(true) || req.model.is_some() || req.effort.is_some())
    {
        let catalog = s.agent_registry.models().await;
        let entry = catalog.iter().find(|m| &m.id == model).ok_or_else(|| {
            invalid(
                "watchdog_model_unknown",
                "The catalog does not list this model.",
            )
        })?;
        if !entry.enabled || s.store.disabled_models().await?.contains(model) {
            return Err(invalid("watchdog_model_disabled", "The model is disabled."));
        }
        if !matches!(
            entry.agent_id.as_str(),
            "claude-acp" | "codex-acp" | "opencode" | "opencode-v2"
        ) {
            return Err(invalid(
                "watchdog_agent_unsupported",
                "The agent has no watchdog launch restriction.",
            ));
        }
        if let Some(effort) = effort
            && !entry.efforts.iter().any(|e| &e.id == effort)
        {
            return Err(invalid(
                "watchdog_effort_invalid",
                "The model does not list this effort.",
            ));
        }
    } else if model.is_none() && effort.is_some() {
        return Err(invalid(
            "watchdog_model_required",
            "Select a watchdog model first.",
        ));
    }
    if let Some(secs) = req.held_wait_secs {
        s.store.set_watchdog_held_wait(secs).await?;
    }
    if req.enabled.is_some() || req.model.is_some() || req.effort.is_some() {
        s.store
            .update_watchdog_setting(
                req.enabled,
                req.model.as_deref(),
                req.effort.as_ref().map(|e| e.as_deref()),
            )
            .await?;
    }
    s.wake(crate::scheduler::SchedEvent::FullReconcile);
    Ok(Json(setting(&s.store).await?))
}
#[utoipa::path(get,path="/v1/watchdog/incidents",tag="watchdog",params(IncidentQuery),responses((status=200,body=IncidentsResponse)))]
pub(super) async fn incidents(
    State(s): State<AppState>,
    Query(q): Query<IncidentQuery>,
    headers: HeaderMap,
) -> ApiResult<Json<IncidentsResponse>> {
    super::watchdog_actions::read(&s, &headers).await?;
    Ok(Json(IncidentsResponse {
        incidents: s
            .store
            .watchdog_incidents(
                q.state.as_deref(),
                q.kind.as_deref(),
                q.limit.unwrap_or(100).clamp(1, 10000),
            )
            .await?
            .into_iter()
            .map(crate::watchdog::incident_dto)
            .collect(),
    }))
}
#[utoipa::path(get,path="/v1/watchdog/incidents/{id}",tag="watchdog",params(("id"=String,Path)),responses((status=200,body=IncidentDetailDto),(status=404)))]
pub(super) async fn incident(
    State(s): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<IncidentDetailDto>> {
    super::watchdog_actions::read(&s, &headers).await?;
    Ok(Json(IncidentDetailDto {
        incident: crate::watchdog::incident_dto(s.store.watchdog_incident(&id).await?),
        actions: s
            .store
            .watchdog_actions(&id)
            .await?
            .into_iter()
            .map(crate::watchdog::action_dto)
            .collect(),
    }))
}
#[utoipa::path(get,path="/v1/watchdog/notes",tag="watchdog",responses((status=200,body=NotesDto)))]
pub(super) async fn notes(
    State(s): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<NotesDto>> {
    super::watchdog_actions::read(&s, &headers).await?;
    Ok(Json(crate::watchdog::notes_dto(
        s.store.watchdog_notes().await?,
    )))
}
#[utoipa::path(put,path="/v1/watchdog/notes",tag="watchdog",request_body=WriteNotesRequest,responses((status=200,body=NotesDto),(status=403),(status=422)))]
pub(super) async fn write_notes(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<WriteNotesRequest>,
) -> ApiResult<Json<NotesDto>> {
    let writer = if headers.contains_key(SESSION_HEADER) {
        super::watchdog_actions::watchdog(&s, &headers).await?;
        "watchdog"
    } else {
        "user"
    };
    if req.body.len() > 32768 {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "watchdog_notes_too_large",
            "The notes exceed 32 KiB.",
        ));
    }
    let reservation = if writer == "watchdog" {
        let now = chrono::Utc::now();
        let row = ariadne_store::WatchdogAction {
            id: ariadne_core::id::new_id(),
            incident_id: None,
            action: "write_notes".into(),
            subject: serde_json::json!({"type":"notes","id":"watchdog"}),
            arguments: serde_json::json!({"body":req.body}),
            outcome: "refused".into(),
            reason: None,
            at: now.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        };
        let since = (now - chrono::Duration::seconds(crate::scheduler::WATCHDOG_NOTES_WINDOW_SECS))
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        if let Some(reason) = s
            .store
            .reserve_watchdog_action(
                &row,
                "notes:watchdog",
                crate::scheduler::WATCHDOG_NOTES_WRITES,
                Some(&since),
            )
            .await?
        {
            crate::metrics::record_watchdog_action("write_notes", "refused");
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                "watchdog_limit",
                reason,
            ));
        }
        Some(row.id)
    } else {
        None
    };
    let result = s.store.write_watchdog_notes(&req.body, writer).await;
    if let Some(id) = reservation {
        let reason = result.as_ref().err().map(ToString::to_string);
        s.store
            .finish_watchdog_action(&id, reason.as_deref())
            .await?;
        crate::metrics::record_watchdog_action(
            "write_notes",
            if reason.is_some() { "refused" } else { "done" },
        );
    }
    let result = result?;
    if writer == "user"
        && let Some(id) = setting(&s.store).await?.session_id
    {
        s.store
            .create_event(ariadne_store::NewAgentEvent {
                session_id: Some(id),
                task_id: None,
                kind: "watchdog.notes_changed".into(),
                payload: serde_json::json!({}),
            })
            .await?;
    }
    Ok(Json(crate::watchdog::notes_dto(result)))
}
#[utoipa::path(get,path="/v1/watchdog/mutes",tag="watchdog",responses((status=200,body=MutesResponse)))]
pub(super) async fn mutes(
    State(s): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<MutesResponse>> {
    super::watchdog_actions::read(&s, &headers).await?;
    Ok(Json(MutesResponse {
        mutes: s
            .store
            .watchdog_mutes()
            .await?
            .into_iter()
            .map(crate::watchdog::mute_dto)
            .collect(),
    }))
}
#[utoipa::path(delete,path="/v1/watchdog/mutes/{id}",tag="watchdog",params(("id"=String,Path)),responses((status=204),(status=403),(status=404)))]
pub(super) async fn unmute(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    user(&headers)?;
    s.store.clear_watchdog_mute(&id).await?;
    Ok(StatusCode::NO_CONTENT)
}
