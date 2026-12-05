//! Bounded watchdog actions reuse the ordinary session and task operations (042).
use super::{
    AppState,
    caller::{CallCtx, call_ctx},
    error::{ApiError, ApiResult, Json},
};
use ariadne_core::{Actor, Seat, TaskStatus};
use ariadne_store::WatchdogAction;
use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use serde_json::{Value, json};

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ActionRequest {
    pub incident_id: Option<String>,
    pub body: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub reason: Option<String>,
    pub disposition: Option<String>,
    pub note: Option<String>,
    pub summary: Option<String>,
    pub required_action: Option<String>,
    /// Only a move names a host, so no other action row carries the field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
}

pub(super) async fn watchdog(state: &AppState, headers: &HeaderMap) -> ApiResult<CallCtx> {
    let ctx = call_ctx(&state.store, headers).await.map_err(|_| only())?;
    if ctx.actor != Actor::Watchdog
        || !ctx.session.as_ref().is_some_and(|s| s.status().is_live())
        || !state.store.watchdog_setting().await?.enabled
    {
        return Err(only());
    }
    let current = crate::watchdog::setting(&state.store).await?;
    if ctx.session.as_ref().map(|s| &s.id) != current.session_id.as_ref() {
        return Err(only());
    }
    Ok(ctx)
}
fn only() -> ApiError {
    ApiError::new(
        StatusCode::FORBIDDEN,
        "watchdog_only",
        "Only the live watchdog can act on this subject.",
    )
}

pub(super) async fn read(state: &AppState, headers: &HeaderMap) -> ApiResult<()> {
    if headers.contains_key(ariadne_api::SESSION_HEADER) {
        watchdog(state, headers).await?;
    }
    Ok(())
}
fn invalid(message: impl Into<String>) -> ApiError {
    ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, "invalid_request", message)
}
fn field<'a>(value: &'a Option<String>, name: &str) -> ApiResult<&'a str> {
    value
        .as_deref()
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| invalid(format!("Supply a nonempty {name}.")))
}
pub(super) async fn local_task(state: &AppState, id: &str) -> ApiResult<ariadne_store::Task> {
    if let Some(reference) = state.store.source_task_reference(id).await? {
        return Err(far(id, &reference.host));
    }
    let task = state.store.get_task(id).await?;
    if let Some(host) = &task.host {
        return Err(far(id, host));
    }
    Ok(task)
}
/// A task whose worker reference this daemon holds: its own, or a far task
/// of its goals (037 rule 135). A worker's copy of another daemon's task is
/// that daemon's to move (042 rule 51).
async fn movable_task(state: &AppState, id: &str) -> ApiResult<()> {
    if let Some(context) = state.store.remote_task_context(id).await? {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "far_subject",
            format!(
                "Subject {id} belongs to source daemon {}. Its watchdog moves the task.",
                context.source_daemon_id
            ),
        ));
    }
    if state.store.source_task_reference(id).await?.is_some() {
        return Ok(());
    }
    local_task(state, id).await.map(|_| ())
}
fn far(id: &str, host: &str) -> ApiError {
    ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        "far_subject",
        format!("Subject {id} belongs to host {host}."),
    )
}
pub(super) async fn local_session(
    state: &AppState,
    id: &str,
) -> ApiResult<ariadne_store::AgentSession> {
    if let Some(rest) = id.strip_prefix("far~")
        && let Some((task, _)) = rest.split_once('~')
    {
        local_task(state, task).await?;
    }
    let session = state.store.get_session(id).await?;
    if let Some(task) = &session.task_id {
        local_task(state, task).await?;
    }
    if session.seat() == Some(Seat::Watchdog) {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "watchdog_session",
            format!("Session {id} is the watchdog."),
        ));
    }
    Ok(session)
}

async fn action(
    state: AppState,
    headers: HeaderMap,
    id: String,
    action: &str,
    req: ActionRequest,
) -> ApiResult<Value> {
    let ctx = watchdog(&state, &headers).await?;
    let mut recorded = false;
    let result = action_inner(&state, &headers, &id, action, &req, &ctx, &mut recorded).await;
    if !recorded && let Err(error) = &result {
        let incident_id = if matches!(action, "resolve_incident" | "raise_user_item") {
            Some(id.to_string())
        } else {
            req.incident_id.clone()
        };
        let incident_id = match incident_id {
            Some(id) if state.store.watchdog_incident(&id).await.is_ok() => Some(id),
            _ => None,
        };
        state.store.record_watchdog_action(WatchdogAction {
            id:ariadne_core::id::new_id(),incident_id,action:action.into(),
            subject:json!({"type":if matches!(action,"resolve_incident"|"raise_user_item") {"incident"} else if action.ends_with("task") {"task"} else {"session"},"id":id}),
            arguments:serde_json::to_value(&req).expect("request serializes"), outcome:"refused".into(),
            reason:Some(error.body.error.message.clone()),at:chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis,true),
        }).await?;
        crate::metrics::record_watchdog_action(action, "refused");
    }
    result
}

async fn action_inner(
    state: &AppState,
    headers: &HeaderMap,
    id: &str,
    action: &str,
    req: &ActionRequest,
    ctx: &CallCtx,
    recorded: &mut bool,
) -> ApiResult<Value> {
    let incident_action = matches!(action, "resolve_incident" | "raise_user_item");
    let session_action = matches!(
        action,
        "send_to_session" | "relaunch_session" | "switch_session"
    );
    let subject = if incident_action {
        let row = state.store.watchdog_incident(id).await?;
        if action == "raise_user_item" {
            row.subject
        } else {
            json!({"type":"incident","id":id})
        }
    } else if session_action {
        local_session(state, id).await?;
        json!({"type":"session","id":id})
    } else if action == "move_task" {
        movable_task(state, id).await?;
        json!({"type":"task","id":id})
    } else {
        local_task(state, id).await?;
        json!({"type":"task","id":id})
    };
    let incident_id = if incident_action {
        Some(id.to_string())
    } else {
        req.incident_id.clone()
    };
    if let Some(incident) = &incident_id {
        state.store.watchdog_incident(incident).await?;
    }
    let key = format!(
        "{}:{}",
        subject["type"].as_str().unwrap_or("subject"),
        subject["id"].as_str().unwrap_or("unknown")
    );
    let limit = crate::watchdog::limits::action_limit(action);
    let row = WatchdogAction {
        id: ariadne_core::id::new_id(),
        incident_id,
        action: action.into(),
        subject,
        arguments: serde_json::to_value(req).expect("request serializes"),
        outcome: "refused".into(),
        reason: None,
        at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
    };
    let refusal = state
        .store
        .reserve_watchdog_action(&row, &key, limit, None)
        .await?;
    *recorded = true;
    if let Some(reason) = refusal {
        crate::metrics::record_watchdog_action(action, "refused");
        if incident_action {
            let incident = state.store.watchdog_incident(id).await?;
            if incident.state == "closed" || incident.disposition.is_some() {
                let reason = format!("Incident {id} already ended or has a decision.");
                state
                    .store
                    .finish_watchdog_action(&row.id, Some(&reason))
                    .await?;
                return Err(ApiError::new(
                    StatusCode::CONFLICT,
                    if incident.state == "closed" {
                        "incident_closed"
                    } else {
                        "incident_decided"
                    },
                    reason,
                ));
            }
        }
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "watchdog_limit",
            reason,
        ));
    }
    let result = execute(state, ctx, &row.id, id, action, req, headers.clone()).await;
    // A move that waits for the old host has not ended: its slot stays taken,
    // and the host's follower ends the row (042 rule 52).
    if let Err(error) = &result
        && error.body.error.code == super::moves::MOVE_PENDING
    {
        return result;
    }
    let reason = result.as_ref().err().map(|e| e.body.error.message.clone());
    state
        .store
        .finish_watchdog_action(&row.id, reason.as_deref())
        .await?;
    crate::metrics::record_watchdog_action(
        action,
        if reason.is_some() { "refused" } else { "done" },
    );
    result
}

async fn execute(
    state: &AppState,
    ctx: &CallCtx,
    action_id: &str,
    id: &str,
    action: &str,
    req: &ActionRequest,
    headers: HeaderMap,
) -> ApiResult<Value> {
    match action {
        "resolve_incident" | "raise_user_item" => {
            let row = state.store.watchdog_incident(id).await?;
            if row.state == "closed" {
                return Err(ApiError::new(
                    StatusCode::CONFLICT,
                    "incident_closed",
                    format!("Incident {id} is closed."),
                ));
            }
            if row.disposition.is_some() {
                return Err(ApiError::new(
                    StatusCode::CONFLICT,
                    "incident_decided",
                    format!("Incident {id} already has a decision."),
                ));
            }
            if (action == "resolve_incident"
                && matches!(row.kind.as_str(), "question" | "permission"))
                || (action == "raise_user_item" && row.kind == "permission")
            {
                return Err(ApiError::new(
                    StatusCode::CONFLICT,
                    "request_action_required",
                    "Answer or route the pending request with its question or permission tool.",
                ));
            }
            let (disposition, summary, required) = if action == "raise_user_item" {
                (
                    "raised",
                    Some(field(&req.summary, "summary")?),
                    Some(field(&req.required_action, "required_action")?),
                )
            } else {
                let disposition = field(&req.disposition, "disposition")?;
                if !matches!(disposition, "handled" | "dismissed") {
                    return Err(invalid("Select handled or dismissed."));
                }
                (disposition, Some(field(&req.note, "note")?), None)
            };
            let row = state
                .store
                .decide_watchdog_incident(id, disposition, summary, required)
                .await
                .map_err(|e| match e {
                    ariadne_store::StoreError::Conflict(_) => ApiError::new(
                        StatusCode::CONFLICT,
                        "incident_decided",
                        format!("Incident {id} already has a decision."),
                    ),
                    e => e.into(),
                })?;
            Ok(serde_json::to_value(crate::watchdog::incident_dto(row))
                .expect("incident serializes"))
        }
        "send_to_session" => {
            let session = local_session(state, id).await?;
            if !session.status().is_live() {
                return Err(ApiError::new(
                    StatusCode::CONFLICT,
                    "session_not_live",
                    format!("Session {id} is not live."),
                ));
            }
            let body = field(&req.body, "body")?;
            state
                .launcher
                .acp
                .send_post(
                    id,
                    format!(
                        "The watchdog sent this text. No reply is possible.\n{}",
                        crate::agents::prompts::fence(body)
                    ),
                )
                .map_err(|e| ApiError::conflict(e.to_string()))?;
            Ok(json!({"session_id":id}))
        }
        "send_to_source" => {
            let task = state.store.get_task(id).await?;
            let body = field(&req.body, "body")?;
            let Some(context) = state.store.remote_task_context(id).await? else {
                return Err(ApiError::new(
                    StatusCode::CONFLICT,
                    "no_source_goal",
                    format!("Task {id} has no source goal."),
                ));
            };
            let post = ariadne_api::messages::WatchdogPostDto {
                id: ariadne_core::id::new_id(),
                task_id: id.to_string(),
                column: task.step.clone().unwrap_or_default(),
                body: body.to_string(),
            };
            if !state.source_posts.send_watchdog(
                &context.source_daemon_id,
                crate::source_posts::SourceFrame::WatchdogPost(post),
            ) {
                return Err(source_too_old());
            }
            Ok(json!({"task_id":id}))
        }
        "relaunch_session" => {
            let session = local_session(state, id).await?;
            if !crate::attention::work_is_active(&state.store, &session).await {
                return Err(ApiError::new(
                    StatusCode::CONFLICT,
                    "work_not_active",
                    format!("Session {id} has no active work."),
                ));
            }
            let next = state
                .launcher
                .relaunch_session(
                    id,
                    "The watchdog relaunched this session. Continue the current work.",
                )
                .await
                .map_err(|e| ApiError::conflict(e.to_string()))?;
            if let Some(task) = &next.task_id {
                state.wake(crate::scheduler::SchedEvent::WatchdogRelaunch(task.clone()));
            }
            Ok(json!({"session_id":next.id,"launch_id":next.launch_id}))
        }
        "switch_session" => {
            let model = field(&req.model, "model")?;
            if model == "default"
                || !state
                    .agent_registry
                    .models()
                    .await
                    .iter()
                    .any(|m| m.id == model)
            {
                return Err(invalid(format!("Select a listed model for session {id}.")));
            }
            let Json(dto) = super::sessions::switch_for_caller(
                State(state.clone()),
                Path(id.into()),
                headers,
                Json(ariadne_api::sessions::SwitchSessionRequest {
                    model: model.into(),
                    effort: req.effort.clone(),
                }),
            )
            .await?;
            Ok(serde_json::to_value(dto).expect("session serializes"))
        }
        "move_task" => {
            let Json(task) = super::moves::move_for_watchdog(
                state.clone(),
                ctx.session.clone(),
                action_id.to_string(),
                id.to_string(),
                ariadne_api::tasks::MoveTaskRequest {
                    host: req.host.clone(),
                },
            )
            .await?;
            Ok(json!({"id":task.id,"host":task.host,"status":task.status,"step":task.step}))
        }
        _ => {
            let (to, reason) = match action {
                "fail_task" => (
                    TaskStatus::Failed,
                    format!(
                        "The watchdog failed the task: {}",
                        field(&req.reason, "reason")?
                    ),
                ),
                "retry_task" => (TaskStatus::Ready, "The watchdog retried the task.".into()),
                "cancel_task" => (
                    TaskStatus::Cancelled,
                    format!(
                        "The watchdog cancelled the task: {}",
                        field(&req.reason, "reason")?
                    ),
                ),
                _ => unreachable!("registered action"),
            };
            if to == TaskStatus::Cancelled {
                let Json(task) =
                    super::tasks::cancel_with_reason(state, ctx, id, Some(reason)).await?;
                return Ok(json!({"id":task.id,"status":task.status,"step":task.step}));
            }
            let task = super::tasks::apply_transition(
                state,
                ctx,
                id,
                ariadne_api::tasks::TransitionRequest {
                    to,
                    reason: Some(reason),
                    merge_commit: None,
                },
            )
            .await?;
            Ok(json!({"id":task.id,"status":task.status,"step":task.step}))
        }
    }
}

#[derive(serde::Serialize, utoipa::ToSchema)]
struct SessionAck {
    session_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    launch_id: Option<String>,
}
#[derive(serde::Serialize, utoipa::ToSchema)]
struct TaskAck {
    id: String,
    status: TaskStatus,
    step: Option<String>,
}

#[derive(serde::Deserialize, serde::Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ResolveRequest {
    incident_id: Option<String>,
    disposition: String,
    note: String,
}

#[utoipa::path(post,path="/v1/watchdog/incidents/{id}/resolve",tag="watchdog",params(("id"=String,Path)),request_body=ResolveRequest,responses((status=200,body=ariadne_api::watchdog::IncidentDto),(status=403),(status=404),(status=409),(status=422)))]
pub(super) async fn resolve(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<ResolveRequest>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let req = serde_json::from_value(serde_json::to_value(req).expect("request serializes"))
        .expect("action request fields agree");
    Ok((
        StatusCode::from_u16(200).expect("valid status"),
        Json(action(state, headers, id, "resolve_incident", req).await?),
    ))
}

#[derive(serde::Deserialize, serde::Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct RaiseRequest {
    incident_id: Option<String>,
    summary: String,
    required_action: String,
}

#[utoipa::path(post,path="/v1/watchdog/incidents/{id}/raise",tag="watchdog",params(("id"=String,Path)),request_body=RaiseRequest,responses((status=200,body=ariadne_api::watchdog::IncidentDto),(status=403),(status=404),(status=409),(status=422)))]
pub(super) async fn raise(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<RaiseRequest>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let req = serde_json::from_value(serde_json::to_value(req).expect("request serializes"))
        .expect("action request fields agree");
    Ok((
        StatusCode::from_u16(200).expect("valid status"),
        Json(action(state, headers, id, "raise_user_item", req).await?),
    ))
}

#[derive(serde::Deserialize, serde::Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct SendRequest {
    incident_id: Option<String>,
    body: String,
}

#[utoipa::path(post,path="/v1/watchdog/sessions/{id}/send",tag="watchdog",params(("id"=String,Path)),request_body=SendRequest,responses((status=202,body=SessionAck),(status=403),(status=404),(status=409),(status=422)))]
pub(super) async fn send(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<SendRequest>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let req = serde_json::from_value(serde_json::to_value(req).expect("request serializes"))
        .expect("action request fields agree");
    Ok((
        StatusCode::from_u16(202).expect("valid status"),
        Json(action(state, headers, id, "send_to_session", req).await?),
    ))
}

/// The refusal of a send or a route that the source cannot take (042 rule 89).
pub(super) fn source_too_old() -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        "source_too_old",
        "The source daemon takes no watchdog text. Raise it to user instead.",
    )
}

#[derive(serde::Deserialize, serde::Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct SourcePostRequest {
    incident_id: Option<String>,
    task_id: String,
    body: String,
}

#[utoipa::path(post,path="/v1/watchdog/source-posts",tag="watchdog",request_body=SourcePostRequest,responses((status=202),(status=403),(status=404),(status=409),(status=422)))]
pub(super) async fn send_to_source(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<SourcePostRequest>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let task_id = req.task_id;
    let req = ActionRequest {
        incident_id: req.incident_id,
        body: Some(req.body),
        model: None,
        effort: None,
        reason: None,
        disposition: None,
        note: None,
        summary: None,
        required_action: None,
        host: None,
    };
    Ok((
        StatusCode::ACCEPTED,
        Json(action(state, headers, task_id, "send_to_source", req).await?),
    ))
}

#[derive(serde::Deserialize, serde::Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct RelaunchRequest {
    incident_id: Option<String>,
}

#[utoipa::path(post,path="/v1/watchdog/sessions/{id}/relaunch",tag="watchdog",params(("id"=String,Path)),request_body=RelaunchRequest,responses((status=202,body=SessionAck),(status=403),(status=404),(status=409),(status=422)))]
pub(super) async fn relaunch(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<RelaunchRequest>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let req = serde_json::from_value(serde_json::to_value(req).expect("request serializes"))
        .expect("action request fields agree");
    Ok((
        StatusCode::from_u16(202).expect("valid status"),
        Json(action(state, headers, id, "relaunch_session", req).await?),
    ))
}

#[derive(serde::Deserialize, serde::Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct SwitchRequest {
    incident_id: Option<String>,
    model: String,
    effort: Option<String>,
}

#[utoipa::path(post,path="/v1/watchdog/sessions/{id}/switch",tag="watchdog",params(("id"=String,Path)),request_body=SwitchRequest,responses((status=200,body=ariadne_api::sessions::SessionDto),(status=403),(status=404),(status=409),(status=422)))]
pub(super) async fn switch(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<SwitchRequest>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let req = serde_json::from_value(serde_json::to_value(req).expect("request serializes"))
        .expect("action request fields agree");
    Ok((
        StatusCode::from_u16(200).expect("valid status"),
        Json(action(state, headers, id, "switch_session", req).await?),
    ))
}

#[derive(serde::Deserialize, serde::Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct FailRequest {
    incident_id: Option<String>,
    reason: String,
}

#[utoipa::path(post,path="/v1/watchdog/tasks/{id}/fail",tag="watchdog",params(("id"=String,Path)),request_body=FailRequest,responses((status=200,body=TaskAck),(status=403),(status=404),(status=409),(status=422)))]
pub(super) async fn fail(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<FailRequest>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let req = serde_json::from_value(serde_json::to_value(req).expect("request serializes"))
        .expect("action request fields agree");
    Ok((
        StatusCode::from_u16(200).expect("valid status"),
        Json(action(state, headers, id, "fail_task", req).await?),
    ))
}

#[derive(serde::Deserialize, serde::Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct RetryRequest {
    incident_id: Option<String>,
}

#[utoipa::path(post,path="/v1/watchdog/tasks/{id}/retry",tag="watchdog",params(("id"=String,Path)),request_body=RetryRequest,responses((status=200,body=TaskAck),(status=403),(status=404),(status=409),(status=422)))]
pub(super) async fn retry(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<RetryRequest>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let req = serde_json::from_value(serde_json::to_value(req).expect("request serializes"))
        .expect("action request fields agree");
    Ok((
        StatusCode::from_u16(200).expect("valid status"),
        Json(action(state, headers, id, "retry_task", req).await?),
    ))
}

#[derive(serde::Deserialize, serde::Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct CancelRequest {
    incident_id: Option<String>,
    reason: String,
}

#[utoipa::path(post,path="/v1/watchdog/tasks/{id}/cancel",tag="watchdog",params(("id"=String,Path)),request_body=CancelRequest,responses((status=200,body=TaskAck),(status=403),(status=404),(status=409),(status=422)))]
pub(super) async fn cancel(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<CancelRequest>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let req = serde_json::from_value(serde_json::to_value(req).expect("request serializes"))
        .expect("action request fields agree");
    Ok((
        StatusCode::from_u16(200).expect("valid status"),
        Json(action(state, headers, id, "cancel_task", req).await?),
    ))
}

#[derive(serde::Deserialize, serde::Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct MoveRequest {
    incident_id: Option<String>,
    /// A host name, or `local`. Omit it to place the task on the best other
    /// host.
    host: Option<String>,
}

#[derive(serde::Serialize, utoipa::ToSchema)]
struct MoveAck {
    id: String,
    host: String,
    status: TaskStatus,
    step: Option<String>,
}

#[utoipa::path(post,path="/v1/watchdog/tasks/{id}/move",tag="watchdog",params(("id"=String,Path)),request_body=MoveRequest,responses((status=200,body=MoveAck),(status=403),(status=404),(status=409,description="a refusal with its reason, or the code `move_pending` where the move waits for the old host"),(status=422)))]
pub(super) async fn move_task(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<MoveRequest>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let req = serde_json::from_value(serde_json::to_value(req).expect("request serializes"))
        .expect("action request fields agree");
    Ok((
        StatusCode::OK,
        Json(action(state, headers, id, "move_task", req).await?),
    ))
}

#[derive(serde::Deserialize, serde::Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct MuteRequest {
    location: String,
    reason: String,
    incident_id: Option<String>,
}

#[utoipa::path(post,path="/v1/watchdog/mutes",tag="watchdog",request_body=MuteRequest,responses((status=201,body=ariadne_api::watchdog::MuteDto),(status=403),(status=404),(status=409),(status=422)))]
pub(super) async fn mute(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<MuteRequest>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    watchdog(&state, &headers).await?;
    let now = chrono::Utc::now();
    let row = WatchdogAction {
        id: ariadne_core::id::new_id(),
        incident_id: match &req.incident_id {
            Some(id) if state.store.watchdog_incident(id).await.is_ok() => Some(id.clone()),
            _ => None,
        },
        action: "mute_location".into(),
        subject: json!({"type":"location","id":req.location}),
        arguments: serde_json::to_value(&req).expect("request serializes"),
        outcome: "refused".into(),
        reason: None,
        at: now.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
    };
    let since =
        (now - chrono::Duration::hours(1)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    if let Some(reason) = state
        .store
        .reserve_watchdog_action(&row, "daemon:watchdog", 10, Some(&since))
        .await?
    {
        crate::metrics::record_watchdog_action("mute_location", "refused");
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "watchdog_limit",
            reason,
        ));
    }
    let result: ApiResult<Value> = async {
        if req.location.trim().is_empty() || req.reason.trim().is_empty() {
            return Err(invalid("Supply a nonempty location and reason."));
        }
        if let Some(id) = &req.incident_id {
            state.store.watchdog_incident(id).await?;
        }
        match state
            .store
            .watchdog_location_kind(&req.location)
            .await?
            .as_deref()
        {
            Some("log") => (),
            Some(_) => {
                return Err(ApiError::new(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "not_a_log_location",
                    "Select a log incident location.",
                ));
            }
            None => {
                return Err(ApiError::new(
                    StatusCode::NOT_FOUND,
                    "not_found",
                    "The location has no incident.",
                ));
            }
        }
        let mute = state
            .store
            .mute_watchdog_location(&req.location, &req.reason)
            .await
            .map_err(|e| match e {
                ariadne_store::StoreError::Conflict(message) => {
                    ApiError::new(StatusCode::CONFLICT, "already_muted", message)
                }
                e => e.into(),
            })?;
        Ok(serde_json::to_value(crate::watchdog::mute_dto(mute)).expect("mute serializes"))
    }
    .await;
    let reason = result.as_ref().err().map(|e| e.body.error.message.clone());
    state
        .store
        .finish_watchdog_action(&row.id, reason.as_deref())
        .await?;
    crate::metrics::record_watchdog_action(
        "mute_location",
        if reason.is_some() { "refused" } else { "done" },
    );
    Ok((StatusCode::CREATED, Json(result?)))
}
