//! Questions owned by the watchdog or an explicitly selected orchestrator (042).
use super::{
    AppState,
    caller::call_ctx,
    error::{ApiError, ApiResult, Json},
};
use ariadne_api::sessions::{AnswerQuestionRequest, QuestionAction};
use ariadne_core::{Actor, Seat};
use ariadne_store::{WatchdogAction, WatchdogIncident};
use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use serde_json::{Value, json};

#[derive(serde::Deserialize, serde::Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct AnswerRequest {
    incident_id: Option<String>,
    session_id: String,
    action: QuestionAction,
    content: Option<serde_json::Map<String, Value>>,
}
#[derive(serde::Deserialize, serde::Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct RouteRequest {
    incident_id: Option<String>,
    session_id: String,
    to: String,
}
async fn incident(state: &AppState, session: &str, question: &str) -> ApiResult<WatchdogIncident> {
    super::watchdog_actions::local_session(state, session).await?;
    crate::attention::questions::items(&state.store, &state.launcher).await?;
    state
        .store
        .watchdog_incidents(None, Some("question"), i64::MAX)
        .await?
        .into_iter()
        .find(|r| r.fold_key == format!("question:{question}") && r.subject["id"] == session)
        .ok_or_else(|| {
            ApiError::new(
                StatusCode::NOT_FOUND,
                "question_closed",
                "No open question incident exists.",
            )
        })
}
async fn reserve(
    state: &AppState,
    row: &WatchdogIncident,
    action: &str,
    args: Value,
) -> ApiResult<String> {
    let audit = WatchdogAction {
        id: ariadne_core::id::new_id(),
        incident_id: Some(row.id.clone()),
        action: action.into(),
        subject: json!({"type":"incident","id":row.id}),
        arguments: args,
        outcome: "refused".into(),
        reason: None,
        at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
    };
    if let Some(reason) = state
        .store
        .reserve_watchdog_action(
            &audit,
            &format!("incident:{}", row.id),
            crate::watchdog::limits::action_limit(action),
            None,
        )
        .await?
    {
        crate::metrics::record_watchdog_action(action, "refused");
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            if row.disposition.is_some() {
                "incident_decided"
            } else {
                "watchdog_limit"
            },
            reason,
        ));
    }
    Ok(audit.id)
}
async fn finish(state: &AppState, id: &str, action: &str, result: &ApiResult<()>) -> ApiResult<()> {
    state
        .store
        .finish_watchdog_action(
            id,
            result.as_ref().err().map(|e| e.body.error.message.as_str()),
        )
        .await?;
    crate::metrics::record_watchdog_action(action, if result.is_ok() { "done" } else { "refused" });
    Ok(())
}
fn undecided(row: &WatchdogIncident) -> ApiResult<()> {
    if row.disposition.is_some() {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "incident_decided",
            format!("Incident {} already has a decision.", row.id),
        ));
    }
    Ok(())
}

#[utoipa::path(post,path="/v1/watchdog/questions/{question_id}/answer",tag="watchdog",params(("question_id"=String,Path)),request_body=AnswerRequest,responses((status=204),(status=403),(status=404),(status=409)))]
pub(super) async fn answer(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(question): Path<String>,
    Json(req): Json<AnswerRequest>,
) -> ApiResult<StatusCode> {
    let ctx = call_ctx(&state.store, &headers).await?;
    let by = match ctx.actor {
        Actor::Watchdog => {
            super::watchdog_actions::watchdog(&state, &headers).await?;
            "watchdog"
        }
        Actor::Orchestrator if ctx.session.as_ref().is_some_and(|s| s.status().is_live()) => {
            "orchestrator"
        }
        _ => {
            return Err(ApiError::forbidden(
                "Only the watchdog or the routed orchestrator can answer.",
            ));
        }
    };
    if by == "orchestrator"
        && let Some(rest) = req.session_id.strip_prefix("far~")
        && let Some((task_id, session)) = rest.split_once('~')
    {
        return forward_answer(&state, &ctx, task_id, session, &question, &req).await;
    }
    let row = incident(&state, &req.session_id, &question).await?;
    if by == "orchestrator"
        && row.evidence["routed_to"] != json!(ctx.session.as_ref().map(|s| &s.id))
    {
        return Err(ApiError::forbidden(
            "This question was not routed to this orchestrator.",
        ));
    }
    let audit_id = if by == "watchdog" {
        Some(reserve(&state, &row, "answer_question", json!(req)).await?)
    } else {
        None
    };
    let result = deliver_answer(
        &state,
        &row,
        &req.session_id,
        &question,
        req.action,
        req.content.as_ref(),
        by,
    )
    .await;
    if let Some(id) = audit_id {
        finish(&state, &id, "answer_question", &result).await?;
    }
    result?;
    Ok(StatusCode::NO_CONTENT)
}

/// Give the answer to the asking session, and record it on the incident.
async fn deliver_answer(
    state: &AppState,
    row: &WatchdogIncident,
    session: &str,
    question: &str,
    action: QuestionAction,
    content: Option<&serde_json::Map<String, Value>>,
    by: &str,
) -> ApiResult<()> {
    let _answer_guard = state.launcher.acp.question_answer_guard(session).await;
    if !state.launcher.acp.has_question(session, question) {
        return Err(ApiError::conflict("The question is closed."));
    }
    if by == "watchdog" {
        undecided(row)?;
    }
    let answer = AnswerQuestionRequest {
        action,
        content: content.cloned(),
    };
    if let Some(problem) = crate::acp_questions::answer_problem(&answer) {
        return Err(ApiError::bad_request(problem));
    }
    let mut recorded = crate::acp_questions::result_of(action, content);
    recorded["_closed_by"] = json!(by);
    state
        .store
        .answer_watchdog_incident(&row.id, &recorded, by == "orchestrator")
        .await?;
    match state.launcher.acp.answer_question_as(
        session,
        question,
        crate::acp_questions::result_of(action, content),
        by,
    ) {
        crate::acp_questions::Answered::Sent => Ok(()),
        _ => Err(ApiError::conflict("The question is closed.")),
    }
}

/// The source orchestrator's answer to a question of a worker session: the
/// source sends it to the worker of the task (042 rule 88).
async fn forward_answer(
    state: &AppState,
    ctx: &super::caller::CallCtx,
    task_id: &str,
    session: &str,
    question: &str,
    req: &AnswerRequest,
) -> ApiResult<StatusCode> {
    let reference = state
        .store
        .source_task_reference(task_id)
        .await?
        .ok_or_else(|| {
            ApiError::new(
                StatusCode::NOT_FOUND,
                "question_closed",
                format!("Task {task_id} is no task of a worker."),
            )
        })?;
    if ctx.session.as_ref().and_then(|s| s.goal_id.as_deref()) != Some(reference.goal_id.as_str()) {
        return Err(ApiError::forbidden("This task belongs to another goal."));
    }
    let host = reference.host;
    let client = super::tasks::far_client(state, &host)?;
    let request = ariadne_api::messages::RemoteAnswerRequest {
        source_daemon_id: state.store.daemon_id().await?,
        session_id: session.to_string(),
        action: req.action,
        content: req.content.clone(),
    };
    client
        .send_no_content(
            axum::http::Method::POST,
            &format!("/v1/remote-tasks/{task_id}/questions/{question}/answer"),
            Some(&request),
        )
        .await
        .map_err(|error| match error {
            ariadne_client::ClientError::Api {
                status: StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED,
                ..
            } => ApiError::new(
                StatusCode::CONFLICT,
                "host_takes_no_answer",
                format!("Host {host} takes no answer. Update the host."),
            ),
            error => super::tasks::far_error(&host, error),
        })?;
    Ok(StatusCode::NO_CONTENT)
}

/// The answer of the source orchestrator to a question that this worker's
/// watchdog routed to it (042 rule 88).
#[utoipa::path(post,path="/v1/remote-tasks/{id}/questions/{question_id}/answer",tag="tasks",params(("id"=String,Path),("question_id"=String,Path)),request_body=ariadne_api::messages::RemoteAnswerRequest,responses((status=204),(status=400),(status=403),(status=409)))]
pub(super) async fn answer_from_source(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((id, question)): Path<(String, String)>,
    Json(req): Json<ariadne_api::messages::RemoteAnswerRequest>,
) -> ApiResult<StatusCode> {
    super::remote_tasks::source_only(&headers)?;
    let context = state.store.remote_task_context(&id).await?;
    if context.as_ref().map(|c| c.source_daemon_id.as_str()) != Some(req.source_daemon_id.as_str())
    {
        return Err(ApiError::forbidden(
            "Only the source of the task can answer its question.",
        ));
    }
    let closed = || {
        ApiError::new(
            StatusCode::CONFLICT,
            "question_closed",
            "The question is closed.",
        )
    };
    let asker = state
        .store
        .get_session(&req.session_id)
        .await
        .map_err(|_| closed())?;
    if asker.task_id.as_deref() != Some(id.as_str()) {
        return Err(ApiError::forbidden(
            "The session is not a session of this task.",
        ));
    }
    let row = incident(&state, &req.session_id, &question)
        .await
        .map_err(|e| {
            if e.status == StatusCode::NOT_FOUND {
                closed()
            } else {
                e
            }
        })?;
    if row.evidence["routed_to"] != json!(format!("source:{}", req.source_daemon_id)) {
        return Err(ApiError::forbidden(
            "This question was not routed to the source orchestrator.",
        ));
    }
    deliver_answer(
        &state,
        &row,
        &req.session_id,
        &question,
        req.action,
        req.content.as_ref(),
        "orchestrator",
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The lock of the routes of one question, held across the write and the send.
async fn route_guard(question: &str) -> tokio::sync::OwnedMutexGuard<()> {
    static LOCKS: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<tokio::sync::Mutex<()>>>>,
    > = std::sync::OnceLock::new();
    let lock = {
        let mut locks = LOCKS.get_or_init(Default::default).lock().unwrap();
        locks.retain(|_, lock| std::sync::Arc::strong_count(lock) > 1);
        locks.entry(question.to_string()).or_default().clone()
    };
    lock.lock_owned().await
}

#[utoipa::path(post,path="/v1/watchdog/questions/{question_id}/route",tag="watchdog",params(("question_id"=String,Path)),request_body=RouteRequest,responses((status=200,body=ariadne_api::watchdog::IncidentDto),(status=403),(status=404),(status=409)))]
pub(super) async fn route(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(question): Path<String>,
    Json(req): Json<RouteRequest>,
) -> ApiResult<Json<ariadne_api::watchdog::IncidentDto>> {
    super::watchdog_actions::watchdog(&state, &headers).await?;
    // One route at a time per question: a failed send never rolls back a
    // send that another route made (042 rule 89).
    let _one_route = route_guard(&question).await;
    let row = incident(&state, &req.session_id, &question).await?;
    let audit_id = reserve(&state, &row, "route_question", json!(req)).await?;
    let result = async {
        undecided(&row)?;
        if req.to == "user" {
            state.store.decide_watchdog_incident(&row.id, "raised", None, None).await?;
            return Ok(());
        }
        if req.to != "orchestrator" { return Err(ApiError::bad_request("Select user or orchestrator.")); }
        let asker = state.store.get_session(&req.session_id).await?;
        if let Some(task_id) = &asker.task_id
            && let Some(context) = state.store.remote_task_context(task_id).await?
        {
            return route_to_source(&state, &row, &asker, &question, &context.source_daemon_id).await;
        }
        let fail = || ApiError::new(StatusCode::CONFLICT, "no_route", "Route this question to user instead.");
        if asker.seat() != Some(Seat::Agent) { return Err(fail()); }
        let task = state.store.get_task(asker.task_id.as_deref().ok_or_else(fail)?).await?;
        let goal = task.goal_id.as_deref().ok_or_else(fail)?;
        let target = state.store.list_sessions(ariadne_store::SessionFilter::default()).await?.into_iter()
            .filter(|s| s.goal_id.as_deref() == Some(goal) && s.seat() == Some(Seat::Orchestrator) && s.status().is_live())
            .max_by(|a,b| a.id.cmp(&b.id)).ok_or_else(fail)?;
        if target.id == asker.id { return Err(fail()); }
        let asked = state.launcher.acp.open_questions(&asker.id).await.into_iter().find(|q| q.id == question).ok_or_else(fail)?;
        let column = match &asker.task_agent_id { Some(id) => state.store.get_task_agent(id).await?.step, None => String::new() };
        let attempt = state.store.route_watchdog_question(&row.id, &target.id).await?;
        state.launcher.acp.send_post(&target.id, format!("The watchdog routed a question from task {} ({}), column {}. Answer with answer_question using session_id {} and question_id {}.\n{}\n{}", task.id, task.title, column, asker.id, question,
            crate::agents::prompts::fence(&asked.message), crate::agents::prompts::fence(&asked.schema.to_string())))
            .map_err(|e| ApiError::conflict(e.to_string()))?;
        state.store.confirm_watchdog_question_route(&row.id, &attempt).await?;
        Ok(())
    }.await;
    finish(&state, &audit_id, "route_question", &result).await?;
    result?;
    Ok(Json(crate::watchdog::incident_dto(
        state.store.watchdog_incident(&row.id).await?,
    )))
}

/// Route the question of an agent of a task of a source to the orchestrator
/// on that source (042 rule 87). A source with no stream that takes the frame
/// is refused, and the user is the address that works (rule 89).
async fn route_to_source(
    state: &AppState,
    row: &WatchdogIncident,
    asker: &ariadne_store::AgentSession,
    question: &str,
    source: &str,
) -> ApiResult<()> {
    if asker.seat() != Some(Seat::Agent) {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "no_route",
            "Route this question to user instead.",
        ));
    }
    if !state.source_posts.takes_watchdog(source) {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "no_route",
            "The source daemon takes no watchdog text. Route this question to user instead.",
        ));
    }
    let task_id = asker.task_id.clone().unwrap_or_default();
    let asked = state
        .launcher
        .acp
        .open_questions(&asker.id)
        .await
        .into_iter()
        .find(|q| q.id == question)
        .ok_or_else(|| {
            ApiError::new(
                StatusCode::CONFLICT,
                "no_route",
                "Route this question to user instead.",
            )
        })?;
    let column = match &asker.task_agent_id {
        Some(id) => state.store.get_task_agent(id).await?.step,
        None => String::new(),
    };
    let owner = format!("source:{source}");
    let attempt = state.store.route_watchdog_question(&row.id, &owner).await?;
    let frame = ariadne_api::messages::WatchdogQuestionDto {
        id: ariadne_core::id::new_id(),
        task_id,
        column,
        session_id: asker.id.clone(),
        question_id: question.to_string(),
        message: asked.message,
        schema: asked.schema,
    };
    if !state.source_posts.send_watchdog(
        source,
        crate::source_posts::SourceFrame::WatchdogQuestion(frame),
    ) {
        // The last capable stream closed: the source owns nothing, so put
        // the route back and let the user be the address that works.
        state
            .store
            .restore_watchdog_question_route(&row.id, &attempt)
            .await?;
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "no_route",
            "The source daemon takes no watchdog text. Route this question to user instead.",
        ));
    }
    state
        .store
        .confirm_watchdog_question_route(&row.id, &attempt)
        .await?;
    Ok(())
}

#[derive(serde::Deserialize, serde::Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct PermissionRequest {
    incident_id: Option<String>,
    decision: String,
}
#[utoipa::path(post,path="/v1/watchdog/permissions/{session_id}/answer",tag="watchdog",params(("session_id"=String,Path)),request_body=PermissionRequest,responses((status=200,body=ariadne_api::watchdog::IncidentDto),(status=403),(status=404),(status=409)))]
pub(super) async fn permission(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(session): Path<String>,
    Json(req): Json<PermissionRequest>,
) -> ApiResult<Json<ariadne_api::watchdog::IncidentDto>> {
    super::watchdog_actions::watchdog(&state, &headers).await?;
    if !matches!(req.decision.as_str(), "allow" | "deny" | "raise") {
        return Err(ApiError::bad_request("Select allow, deny or raise."));
    }
    let _answer_guard = state.launcher.acp.permission_answer_guard(&session).await;
    let active_incident = state
        .launcher
        .acp
        .watchdog_permission_incident(&session)
        .ok_or_else(|| {
            ApiError::new(
                StatusCode::NOT_FOUND,
                "permission_closed",
                "No eligible request waits on the watchdog.",
            )
        })?;
    if req
        .incident_id
        .as_ref()
        .is_some_and(|id| id != &active_incident)
    {
        return Err(ApiError::conflict(
            "This incident does not own the active permission request.",
        ));
    }
    let row = state
        .store
        .watchdog_incidents(None, Some("permission"), i64::MAX)
        .await?
        .into_iter()
        .find(|r| r.subject["id"] == session && r.id == active_incident)
        .ok_or_else(|| {
            ApiError::new(
                StatusCode::NOT_FOUND,
                "permission_closed",
                "No open permission incident exists.",
            )
        })?;
    let audit_id = reserve(&state, &row, "answer_permission", json!(req)).await?;
    let result = async {
        if !state.launcher.acp.permission_pending(&session) {
            return Err(ApiError::conflict("The permission request is closed."));
        }
        undecided(&row)?;
        if req.decision == "raise" {
            state
                .store
                .decide_watchdog_incident(&row.id, "raised", None, None)
                .await?;
        } else {
            state
                .store
                .answer_watchdog_incident(&row.id, &json!(req.decision), false)
                .await?;
        }
        if !state
            .launcher
            .acp
            .answer_watchdog_permission(&session, &row.id, &req.decision)
        {
            return Err(ApiError::conflict("The permission request is closed."));
        }
        Ok(())
    }
    .await;
    finish(&state, &audit_id, "answer_permission", &result).await?;
    result?;
    Ok(Json(crate::watchdog::incident_dto(
        state.store.watchdog_incident(&row.id).await?,
    )))
}
