//! Worker draft creation and explicit source authorization.
use super::{
    AppState,
    convert::task_dto_of,
    error::{ApiError, ApiResult, Json},
};
use ariadne_api::tasks::{
    AuthorizeRemoteTaskRequest, CreateRemoteTaskRequest, READ_BATCH, ReadRemoteTasksRequest,
    ReadRemoteTasksResponse, RemoteTaskProtocol, TaskDto,
};
use ariadne_store::NewRemoteTask;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};

pub(super) fn source_only(headers: &HeaderMap) -> ApiResult<()> {
    if headers.contains_key(ariadne_api::SESSION_HEADER) {
        return Err(ApiError::forbidden(
            "an agent session cannot control remote drafts",
        ));
    }
    Ok(())
}

#[utoipa::path(get, path = "/v1/remote-tasks/protocol", tag = "tasks",
    responses((status = 200, body = RemoteTaskProtocol)))]
pub(super) async fn protocol(State(state): State<AppState>) -> ApiResult<Json<RemoteTaskProtocol>> {
    Ok(Json(RemoteTaskProtocol {
        capabilities: vec![
            ariadne_api::tasks::SOURCE_DEPENDENCY_CONTROLS.into(),
            "goal-less-tasks-v1".into(),
            ariadne_api::tasks::LINK_STREAM.into(),
            ariadne_api::tasks::TASK_MOVES.into(),
            ariadne_api::tasks::NAMED_BASE.into(),
            ariadne_api::tasks::TASK_TITLES.into(),
            ariadne_api::tasks::TASK_TREE.into(),
            "sync-digest-v1".into(),
            ariadne_api::fleet::FLEET_STATE.into(),
        ],
        protocol: "remote-tasks-v1".into(),
        daemon_id: state.store.daemon_id().await?,
    }))
}

/// Read many tasks in one request: what a source reads again after a link
/// stream that did not resume (daemon-link, "Batched read when not resumed").
/// The answer keeps the order of `ids`. An id that names no task is in
/// `missing`. A request takes 500 ids at most.
#[utoipa::path(post, path = "/v1/remote-tasks/read", tag = "tasks",
    request_body = ReadRemoteTasksRequest,
    responses((status = 200, body = ReadRemoteTasksResponse), (status = 400), (status = 403)))]
pub(super) async fn read(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ReadRemoteTasksRequest>,
) -> ApiResult<Json<ReadRemoteTasksResponse>> {
    source_only(&headers)?;
    if req.ids.len() > READ_BATCH {
        return Err(ApiError::bad_request(format!(
            "a read takes {READ_BATCH} ids at most"
        )));
    }
    let mut tasks = Vec::with_capacity(req.ids.len());
    let mut missing = Vec::new();
    let asked: std::collections::HashSet<String> = req.ids.iter().cloned().collect();
    let mut below = Vec::new();
    for id in req.ids {
        for subtask in state.store.tree_task_ids(&id).await? {
            if !asked.contains(&subtask) && !below.contains(&subtask) {
                below.push(subtask);
            }
        }
        match state.store.get_task(&id).await {
            Ok(task) => tasks.push(task_dto_of(&state.store, task).await?),
            Err(ariadne_store::StoreError::NotFound { .. }) => missing.push(id),
            Err(error) => return Err(error.into()),
        }
    }
    // Each subtask that this daemon made for one of them, the parent before
    // its subtasks: the source may not know it (daemon-link, "Subtasks in the
    // batched read").
    for id in below {
        match state.store.get_task(&id).await {
            Ok(task) => tasks.push(task_dto_of(&state.store, task).await?),
            Err(ariadne_store::StoreError::NotFound { .. }) => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(Json(ReadRemoteTasksResponse { tasks, missing }))
}

#[utoipa::path(put, path = "/v1/remote-tasks/{id}", tag = "tasks",
    request_body = CreateRemoteTaskRequest, params(("id" = String, Path)),
    responses((status = 201, body = TaskDto), (status = 200, body = TaskDto), (status = 400), (status = 409)))]
pub(super) async fn create(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<CreateRemoteTaskRequest>,
) -> ApiResult<(StatusCode, Json<TaskDto>)> {
    source_only(&headers)?;
    let source = req.source_goal.clone();
    let source_daemon = source
        .as_ref()
        .map(|s| s.daemon_id.clone())
        .or(req.source_daemon_id.clone())
        .unwrap_or_default();
    if id.is_empty()
        || !id.bytes().all(|b| b.is_ascii_alphanumeric())
        || id.len() > 128
        || req.title.trim().is_empty()
        || source_daemon.trim().is_empty()
        || source.as_ref().is_some_and(|s| s.goal_id.trim().is_empty())
        || (source.is_some() && req.workflow.steps.is_empty())
        || (req.workflow.name.is_empty() != req.workflow.steps.is_empty())
    {
        return Err(ApiError::bad_request(
            "provide task identity, source identity, title, and workflow columns",
        ));
    }
    if req
        .title_source
        .as_deref()
        .is_some_and(|origin| source.is_some() || !matches!(origin, "daemon" | "agent"))
    {
        return Err(ApiError::bad_request(
            "invalid title source for the remote task",
        ));
    }
    if req.title_session_id.is_some() && (req.title_source.is_none() || req.moved.is_none()) {
        return Err(ApiError::bad_request(
            "only moved tasks with a title source carry a naming session",
        ));
    }
    if source_daemon == state.store.daemon_id().await? {
        return Err(ApiError::bad_request(
            "a remote task must name another source daemon",
        ));
    }
    let mut seen = std::collections::HashSet::new();
    let ids = req.workflow.steps.iter().flat_map(|step| {
        let members = step.members.iter().flatten().map(|member| &member.id);
        std::iter::once(&step.id).chain(members)
    });
    for id in ids {
        if id.is_empty() || !seen.insert(id) {
            return Err(ApiError::bad_request(
                "workflow columns need unique nonempty IDs",
            ));
        }
    }
    if req.parent.as_ref().is_some_and(|parent| {
        source.is_some() || parent.id.trim().is_empty() || parent.step.trim().is_empty()
    }) {
        return Err(ApiError::bad_request(
            "the parent of a subtask has an id, a title and a step, and no goal beside it",
        ));
    }
    let named_worker = match &req.moved {
        Some(moved) => moved.worker_id.as_ref(),
        None => req.worker_id.as_ref(),
    };
    if let Some(expected) = named_worker {
        let worker_id = state.store.daemon_id().await?;
        if *expected != worker_id {
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                ariadne_api::tasks::ANOTHER_WORKER,
                format!(
                    "this is worker {worker_id}, not worker {expected}; it makes no copy of the \
                     task"
                ),
            ));
        }
    }
    if let Some(moved) = &req.moved
        && (moved.id.is_empty()
            || !moved.id.bytes().all(|b| b.is_ascii_alphanumeric())
            || !crate::gitwt::plain_branch_name(&moved.branch))
    {
        return Err(ApiError::bad_request(
            "a moved task names its move and a plain branch name",
        ));
    }
    let request = serde_json::to_string(&req).map_err(|e| ApiError::bad_request(e.to_string()))?;
    // Repeat delivery remains valid after catalogs change or the task ends.
    // A moved task replaces the copy this worker holds of it, where the
    // store finds that copy cancelled or never authorized (hosts).
    if let Some(prior) = state.store.remote_task_context(&id).await?
        && req.moved.is_none()
    {
        // A request that the release before stored reads the same and is
        // written in another way, so it is compared as this release writes it.
        let prior_request = serde_json::from_str::<CreateRemoteTaskRequest>(&prior.request)
            .and_then(|prior| serde_json::to_string(&prior))
            .unwrap_or(prior.request);
        if prior_request != request {
            return Err(ApiError::conflict(
                "the task ID already has another creation request; edit the task instead",
            ));
        }
        return Ok((
            StatusCode::OK,
            Json(task_dto_of(&state.store, state.store.get_task(&id).await?).await?),
        ));
    }
    // A source of the release before sends neither a landing nor the steps of
    // this release (hosts, "Draft of a source of an older release").
    let Some(landing) = req.landing else {
        return Err(ApiError::conflict(
            "the draft names no landing, so its source runs an older release; update Ariadne \
             on the source, and send the task again",
        ));
    };
    if let Some(base) = &req.base_branch {
        let repo = state.store.get_repository(&req.repo_id).await?;
        super::repositories::valid_base(&state, &repo, base).await?;
    }
    let agents = super::tasks::resolve_agents(&state, &req.agents, false).await?;
    let moved = req.moved.clone();
    let goal_id = source.as_ref().map_or("", |s| s.goal_id.as_str());
    let steps = super::convert::saved_steps(goal_id, &req.workflow.steps)?;
    let (task, created) = state
        .store
        .create_remote_task(NewRemoteTask {
            id,
            repo_id: req.repo_id,
            base_branch: req.base_branch,
            landing,
            title: req.title.clone(),
            title_source: req.title_source,
            title_session_id: req.title_session_id,
            description: req.description.clone(),
            issue_url: req.issue_url,
            source_daemon_id: source_daemon,
            source_goal_id: source
                .as_ref()
                .map(|s| s.goal_id.clone())
                .unwrap_or_default(),
            source_title: source
                .as_ref()
                .map(|s| s.title.clone())
                .unwrap_or_else(|| req.title.clone()),
            source_description: source
                .as_ref()
                .map(|s| s.description.clone())
                .unwrap_or_else(|| req.description.clone()),
            workflow: req.workflow.name,
            steps,
            agents,
            request,
            moved: moved.map(|moved| ariadne_store::RemoteMove {
                id: moved.id,
                step: moved.step,
                branch: moved.branch,
            }),
            parent: req.parent.map(|parent| ariadne_store::RemoteParent {
                id: parent.id,
                title: parent.title,
                step: parent.step,
            }),
        })
        .await?;
    state.notify_scheduler(&task.id);
    Ok((
        if created {
            StatusCode::CREATED
        } else {
            StatusCode::OK
        },
        Json(task_dto_of(&state.store, task).await?),
    ))
}

/// Revoke the copy of a task that a move made (hosts): the source moved the
/// task to another host. A copy that has not started is cancelled in one
/// write, so it never starts. A later copy is left as it is, and so,
/// without `force`, is a copy that started or has a running agent.
#[utoipa::path(post, path = "/v1/remote-tasks/{id}/revoke", tag = "tasks",
    request_body = ariadne_api::tasks::RevokeRemoteTaskRequest, params(("id" = String, Path)),
    responses((status = 200, body = ariadne_api::tasks::RevokeRemoteTaskResponse), (status = 403)))]
pub(super) async fn revoke(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<ariadne_api::tasks::RevokeRemoteTaskRequest>,
) -> ApiResult<Json<ariadne_api::tasks::RevokeRemoteTaskResponse>> {
    use ariadne_api::tasks::RevokeOutcome as Api;
    use ariadne_store::RevokeOutcome as Store;
    source_only(&headers)?;
    let worker_id = state.store.daemon_id().await?;
    if let Some(expected) = &req.worker_id
        && *expected != worker_id
    {
        return Err(ApiError::conflict(format!(
            "this is worker {worker_id}, not worker {expected}; its copy is not here"
        )));
    }
    let outcome = state
        .store
        .revoke_remote_task(
            &id,
            &req.move_id,
            &req.by,
            req.updated_at.as_deref(),
            req.force,
        )
        .await?;
    if outcome == Store::Revoked {
        state.notify_scheduler(&id);
    }
    Ok(Json(ariadne_api::tasks::RevokeRemoteTaskResponse {
        outcome: match outcome {
            Store::Revoked => Api::Revoked,
            Store::Ended => Api::Ended,
            Store::Finished => Api::Finished,
            Store::Newer => Api::Newer,
            Store::Missing => Api::Missing,
            Store::Running => Api::Running,
            Store::Changed => Api::Changed,
        },
        worker_id,
    }))
}

/// Delete the copy of a task that its source deletes (hosts, "Deletion of a
/// far task").
#[utoipa::path(delete, path = "/v1/remote-tasks/{id}", tag = "tasks",
    params(("id" = String, Path)),
    responses((status = 204), (status = 403), (status = 404), (status = 409)))]
pub(super) async fn delete(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    source_only(&headers)?;
    let task = state.store.get_task(&id).await?;
    if !super::tasks::sent_here(&state, &id).await? {
        return Err(ApiError::conflict("the task is no copy of a source's task"));
    }
    state.store.check_task_deletable(&task).await?;
    super::tasks::delete_here(&state, &id).await
}

#[utoipa::path(post, path = "/v1/remote-tasks/{id}/authorize", tag = "tasks",
    request_body = AuthorizeRemoteTaskRequest, params(("id" = String, Path)),
    responses((status = 200, body = TaskDto), (status = 400), (status = 409)))]
pub(super) async fn authorize(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<AuthorizeRemoteTaskRequest>,
) -> ApiResult<Json<TaskDto>> {
    source_only(&headers)?;
    let task = state
        .store
        .authorize_remote_task(&id, req.revision, req.move_id.as_deref())
        .await?;
    state.notify_scheduler(&task.id);
    Ok(Json(task_dto_of(&state.store, task).await?))
}

#[utoipa::path(post, path = "/v1/remote-tasks/{id}/dependency-failure", tag = "tasks",
 request_body = ariadne_api::tasks::FailRemoteDependencyRequest, params(("id" = String, Path)),
 responses((status = 200, body = TaskDto), (status = 400), (status = 403), (status = 409)))]
pub(super) async fn dependency_failure(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<ariadne_api::tasks::FailRemoteDependencyRequest>,
) -> ApiResult<Json<TaskDto>> {
    source_only(&headers)?;
    let task = state
        .store
        .fail_remote_dependency(&id, req.revision, &req.operation_id, &req.reason)
        .await?;
    state.notify_scheduler(&id);
    Ok(Json(task_dto_of(&state.store, task).await?))
}

#[utoipa::path(post, path = "/v1/remote-tasks/{id}/retry-dependency", tag = "tasks",
 request_body = ariadne_api::tasks::RetryRemoteDependencyRequest, params(("id" = String, Path)),
 responses((status = 200, body = TaskDto), (status = 400), (status = 403), (status = 409)))]
pub(super) async fn retry_dependency(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<ariadne_api::tasks::RetryRemoteDependencyRequest>,
) -> ApiResult<Json<TaskDto>> {
    source_only(&headers)?;
    let task = state
        .store
        .retry_remote_dependency(&id, req.revision, &req.operation_id)
        .await?;
    state.notify_scheduler(&id);
    Ok(Json(task_dto_of(&state.store, task).await?))
}
