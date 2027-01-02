//! Source coordination for tasks owned by a persistent worker.
use ariadne_api::tasks::{
    CreateRemoteTaskRequest, SourceGoalReference, TaskDto, TaskWorkflowContext,
};
use ariadne_core::{Landing, id::new_id};
use ariadne_store::defaults::specification_tool_skill;
use ariadne_store::{Goal, SourceTaskReference, Store, StoreError, Task};
use axum::http::StatusCode;
use serde_json::{Value, json};

use super::{
    AppState,
    error::{ApiError, ApiResult, Json},
};

/// The draft of a new task for its worker, before anything is written: the
/// reference that this daemon keeps of it, with the request in it.
pub(super) struct Draft {
    pub(super) reference: SourceTaskReference,
    depends_on: Vec<String>,
    request: CreateRemoteTaskRequest,
    client: ariadne_client::Client,
    connection: Connection,
}

/// What the create of a task can name beside its work.
pub(super) struct Named<'a> {
    pub(super) base_branch: Option<&'a str>,
    pub(super) issue_url: Option<String>,
}

/// Make the draft of a task that `host` runs. Refused where the host cannot
/// take one from this daemon.
pub(super) async fn draft(
    state: &AppState,
    goal: Option<&Goal>,
    Named {
        base_branch,
        issue_url,
    }: Named<'_>,
    workflow: TaskWorkflowContext,
    repo_id: &str,
    host: &str,
    request: ariadne_api::tasks::CreateTaskRequest,
) -> ApiResult<Draft> {
    let ariadne_api::tasks::CreateTaskRequest {
        title,
        description,
        mut agents,
        depends_on: dependencies,
        ..
    } = request;
    let (title, title_source) = if goal.is_none() {
        ariadne_store::creation_title(&title, &description)?
    } else {
        (&*title, None)
    };
    let connection = Connection::new(state, host);
    let client = super::tasks::far_client(state, host)?;
    let protocol = worker_protocol(state, host, &client, goal.is_none()).await?;
    check_named_base_support(host, &protocol, base_branch.is_some())?;
    check_title_support(host, &protocol, title_source)?;
    check_issue_support(host, &protocol, issue_url.is_some())?;
    let local = state
        .store
        .list_repositories()
        .await?
        .into_iter()
        .map(super::convert::repository_dto)
        .collect();
    let paired = crate::hosts::host_repositories(local, &client)
        .await
        .map_err(|e| super::tasks::far_error(host, e))?;
    let worker_repo = paired
        .get(repo_id)
        .ok_or_else(|| ApiError::conflict("worker repository is unavailable"))?;
    if let Some(goal) = goal {
        check_active_staffing(&state.store, goal, &agents).await?;
    }
    let repository = state.store.get_repository(repo_id).await?;
    let landing = repository.landing();
    name_tool_skill(&workflow, landing, &repository.specification, &mut agents)?;
    let source_id = state.store.daemon_id().await?;
    let request = CreateRemoteTaskRequest {
        repo_id: worker_repo.clone(),
        base_branch: base_branch.map(str::to_owned),
        landing: protocol.takes_tree().then_some(landing),
        title: title.into(),
        title_source: title_source.map(str::to_owned),
        title_session_id: None,
        description: description.clone(),
        issue_url,
        agents,
        source_daemon_id: goal.is_none().then_some(source_id.clone()),
        source_goal: goal.map(|goal| SourceGoalReference {
            daemon_id: source_id.clone(),
            goal_id: goal.id.clone(),
            title: goal.title.clone(),
            description: goal.description.clone(),
        }),
        workflow,
        moved: None,
    };
    let id = new_id();
    let timestamp = chrono::Utc::now().to_rfc3339();
    let cache = json!({"id":id,"goal_id":goal.map(|g| &g.id),"repo_id":repo_id,"title":title,"title_source":title_source,"description":description,"issue_url":request.issue_url,
        "workflow": (!request.workflow.name.is_empty()).then_some(&request.workflow.name), "steps": request.workflow.steps,
        "status":"pending","step":null,"branch":"","landing":landing,"agents":[],"depends_on":dependencies,
        "worktree_path":null,"stalled":false,"merge_commit":null,"pr_url":null,"reason":null,
        "usage":ariadne_api::tasks::TaskUsageDto::default(),
        "created_at":timestamp,"updated_at":timestamp});
    Ok(Draft {
        reference: SourceTaskReference {
            id: id.clone(),
            goal_id: goal.map(|g| g.id.clone()).unwrap_or_default(),
            repo_id: repo_id.into(),
            base_branch: request.base_branch.clone(),
            landing: landing.as_str().into(),
            host: host.into(),
            worker_id: protocol.daemon_id.clone(),
            request: Some(serde_json::to_string(&request).unwrap()),
            cache: cache.to_string(),
            stale: 1,
            cancel_requested: 0,
            retry_requested: 0,
            dependency_failure: None,
            failure_operation_id: None,
            failure_revision: None,
            authorization_revision: None,
            progress_id: None,
            progress_at: None,
            created_at: timestamp.clone(),
            updated_at: timestamp,
            move_id: String::new(),
            start_step: None,
            moving: None,
            move_plan: None,
            move_waits: 0,
        },
        depends_on: dependencies,
        request,
        client,
        connection,
    })
}

/// Name the skill of the specification tool `tool` on each agent that gets it
/// (specification-tools, "Skill of the tool on a worker host"). Such an agent
/// names all its skills, because one that names any gets no skill of its
/// column.
fn name_tool_skill(
    workflow: &TaskWorkflowContext,
    landing: Landing,
    tool: &str,
    agents: &mut [ariadne_api::tasks::AgentAssignment],
) -> ApiResult<()> {
    let steps = super::convert::saved_steps("", &workflow.steps)?;
    for agent in agents {
        let named = agent.skills.clone();
        let mut skills = match ariadne_store::agent_parts(&steps)
            .find(|part| Some(&part.id) == agent.step.as_ref())
        {
            Some(step) => ariadne_store::staffed_skills(&steps, step, landing, named)?,
            None => named,
        };
        if let Some(skill) = specification_tool_skill(&skills, tool) {
            skills.push(skill.to_string());
            agent.skills = skills;
        }
    }
    Ok(())
}

impl Draft {
    /// Send the draft to its worker. The same draft again makes no second
    /// task there.
    pub(super) async fn send(&self) -> Result<TaskDto, ariadne_client::ClientError> {
        let path = format!("/v1/remote-tasks/{}", self.reference.id);
        self.client.put_json(&path, &self.request).await
    }

    /// Record what the worker made of the draft, once the reference is
    /// stored. An answer from before the host left is not recorded: the
    /// host's follower asks again.
    pub(super) async fn acknowledged(&mut self, state: &AppState, task: TaskDto) -> ApiResult<()> {
        let id = &self.reference.id;
        if self.connection.current(state)
            && let Err(error) = state
                .store
                .cache_source_task(
                    id,
                    &self.reference.worker_id,
                    &serde_json::to_value(task).unwrap(),
                    true,
                )
                .await
            // A task that moved to this daemon meanwhile has no reference.
            && state.store.source_task_reference(id).await?.is_some()
        {
            return Err(error.into());
        }
        Ok(())
    }
}

/// Whether the worker refused a draft, and so made no task of it. A lost
/// answer is no refusal.
pub(super) fn refused(error: &ariadne_client::ClientError) -> bool {
    matches!(error, ariadne_client::ClientError::Api { status, .. } if status.is_client_error())
}

/// Create the task of `draft`: reserve it here, then send it to its worker.
pub(super) async fn create_draft(
    state: &AppState,
    mut draft: Draft,
) -> ApiResult<(StatusCode, Json<TaskDto>)> {
    let SourceTaskReference {
        id,
        host,
        worker_id,
        ..
    } = draft.reference.clone();
    state
        .store
        .reserve_source_task(draft.reference.clone(), &draft.depends_on)
        .await?;
    // A lost response leaves the reservation for the host follower to replay.
    match draft.send().await {
        Ok(task) => draft.acknowledged(state, task).await?,
        Err(error)
            if refused(&error)
                // A task that moved meanwhile stays: the refusal is of its old copy.
                && state
                    .store
                    .remove_source_reservation(&id, &host, &worker_id)
                    .await? =>
        {
            return Err(super::tasks::far_error(&host, error));
        }
        Err(_) => {}
    }
    state.notify_scheduler(&id);
    Ok((
        StatusCode::CREATED,
        Json(super::convert::task_dto_of(&state.store, state.store.get_task(&id).await?).await?),
    ))
}

/// What the daemon of `host` says it runs far tasks by. Refused where it
/// cannot take a new one from this daemon, or, where `goal_less`, one with no
/// goal.
pub(super) async fn worker_protocol(
    state: &AppState,
    host: &str,
    client: &ariadne_client::Client,
    goal_less: bool,
) -> ApiResult<ariadne_api::tasks::RemoteTaskProtocol> {
    let protocol: ariadne_api::tasks::RemoteTaskProtocol = client
        .get_json("/v1/remote-tasks/protocol")
        .await
        .map_err(|error| match &error {
            ariadne_client::ClientError::Api { status, .. }
                if *status == StatusCode::NOT_FOUND
                    || *status == StatusCode::METHOD_NOT_ALLOWED =>
            {
                ApiError::conflict(format!(
                    "upgrade Ariadne on host {host}: remote-tasks-v1 is required"
                ))
            }
            ariadne_client::ClientError::Decode(_) => ApiError::conflict(format!(
                "upgrade Ariadne on host {host}: remote-tasks-v1 is required"
            )),
            _ => super::tasks::far_error(host, error),
        })?;
    if !protocol
        .capabilities
        .iter()
        .any(|c| c == ariadne_api::tasks::SOURCE_DEPENDENCY_CONTROLS)
        || protocol.protocol != "remote-tasks-v1"
        || protocol.daemon_id.is_empty()
        || protocol.daemon_id == state.store.daemon_id().await?
    {
        return Err(ApiError::conflict(format!(
            "upgrade or correct host {host}: a distinct remote-tasks-v1 worker with source-dependency-controls-v1 is required"
        )));
    }
    if goal_less
        && !protocol
            .capabilities
            .iter()
            .any(|c| c == "goal-less-tasks-v1")
    {
        return Err(ApiError::conflict(format!(
            "upgrade Ariadne on host {host}: goal-less-tasks-v1 is required"
        )));
    }
    Ok(protocol)
}

/// Provisional title provenance must reach the execution owner.
pub(super) fn check_title_support(
    host: &str,
    protocol: &ariadne_api::tasks::RemoteTaskProtocol,
    title_source: Option<&str>,
) -> ApiResult<()> {
    if title_source.is_some()
        && !protocol
            .capabilities
            .iter()
            .any(|c| c == ariadne_api::tasks::TASK_TITLES)
    {
        return Err(ApiError::conflict(format!(
            "upgrade Ariadne on host {host}: {} is required",
            ariadne_api::tasks::TASK_TITLES
        )));
    }
    Ok(())
}

/// The worker briefs the agent that closes the issue of the task.
pub(super) fn check_issue_support(
    host: &str,
    protocol: &ariadne_api::tasks::RemoteTaskProtocol,
    issue: bool,
) -> ApiResult<()> {
    if issue && !protocol.takes_tree() {
        return Err(ApiError::conflict(format!(
            "upgrade Ariadne on host {host}: {} is required",
            ariadne_api::tasks::TASK_TREE
        )));
    }
    Ok(())
}

pub(super) fn check_named_base_support(
    host: &str,
    protocol: &ariadne_api::tasks::RemoteTaskProtocol,
    named_base: bool,
) -> ApiResult<()> {
    let capability = ariadne_api::tasks::NAMED_BASE;
    if named_base && !protocol.capabilities.iter().any(|c| c == capability) {
        return Err(ApiError::conflict(format!(
            "upgrade Ariadne on host {host}: {capability} is required"
        )));
    }
    Ok(())
}

pub(crate) async fn project(store: &Store, task: &Task) -> Result<TaskDto, StoreError> {
    let reference = store
        .source_task_reference(&task.id)
        .await?
        .ok_or_else(|| StoreError::Invalid("missing source reference".into()))?;
    let id = &task.id;
    let depends_on = store.list_task_dependencies(id).await?;
    let stacked_on = store.task_stacked_on(id).await?;
    let mut dto = reference_dto(id, reference, depends_on, stacked_on)?;
    if dto.base_branch.is_empty() {
        dto.base_branch = store.task_base_branch(task).await?;
    }
    Ok(dto)
}

/// [`project`] with the dependencies the caller loaded.
pub(crate) fn reference_dto(
    id: &str,
    reference: SourceTaskReference,
    depends_on: Vec<String>,
    stacked_on: Vec<String>,
) -> Result<TaskDto, StoreError> {
    let mut dto: TaskDto =
        serde_json::from_str(&reference.cache).map_err(|e| StoreError::Invalid(e.to_string()))?;
    // The source owns the landing: a worker of an older release answers none.
    dto.landing = reference.landing.parse().map_err(StoreError::Invalid)?;
    dto.host = reference.host;
    dto.host_daemon_id = reference.worker_id;
    dto.repo_id = reference.repo_id;
    dto.host_unreachable = reference.stale != 0;
    dto.depends_on = depends_on;
    dto.stacked_on = stacked_on;
    for agent in &mut dto.agents {
        if let Some(session) = &mut agent.session_id {
            *session = format!("far~{id}~{session}");
        }
    }
    Ok(dto)
}

pub(super) async fn forward(
    axum::extract::State(state): axum::extract::State<AppState>,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    match route(&state, request, next).await {
        Ok(response) => response,
        Err(error) => error.into_response(),
    }
}

async fn route(
    state: &AppState,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> ApiResult<axum::response::Response> {
    use axum::response::IntoResponse;
    let path = request.uri().path().to_string();
    let target = request
        .uri()
        .path_and_query()
        .map(|v| v.as_str())
        .unwrap_or(&path)
        .to_string();
    if path == "/v1/events" && request.method() == axum::http::Method::GET {
        let query = request.uri().query().unwrap_or_default();
        let parsed = serde_urlencoded::from_str::<ariadne_api::events::EventListQuery>(query)
            .and_then(|events| {
                serde_urlencoded::from_str::<ariadne_api::Page>(query).map(|page| (events, page))
            })
            .ok();
        // A query that does not parse stays with the local listing, which
        // refuses it.
        if let Some((events, page)) = parsed {
            let far = match (&events.session, &events.task) {
                (Some(session), _) => session
                    .strip_prefix("far~")
                    .and_then(|rest| rest.split_once('~'))
                    .map(|(task, session)| (task.to_owned(), Some(session.to_owned()))),
                (None, Some(task)) => Some((task.clone(), None)),
                (None, None) => None,
            };
            if let Some((task_id, session)) = far
                && let Some(reference) = state.store.source_task_reference(&task_id).await?
            {
                return super::source_sessions::events(
                    state,
                    request.headers(),
                    reference,
                    session.as_deref(),
                    events,
                    page,
                )
                .await;
            }
        }
    }
    if let Some(rest) = path.strip_prefix("/v1/sessions/far~")
        && let Some((task_id, rest)) = rest.split_once('~')
    {
        let (session_id, suffix) = rest.split_once('/').unwrap_or((rest, ""));
        // The retired event routes are gone here too: the worker is never
        // asked, so even an older worker that still serves them answers none.
        if matches!(suffix, "console" | "console/stream") {
            return Ok(next.run(request).await);
        }
        if let Some(reference) = state.store.source_task_reference(task_id).await? {
            if suffix == "switch" {
                return Ok(next.run(request).await);
            }
            return super::source_sessions::route(state, request, reference, session_id, suffix)
                .await;
        }
    }
    let Some(rest) = path.strip_prefix("/v1/tasks/") else {
        return Ok(next.run(request).await);
    };
    let (id, suffix) = rest
        .split_once('/')
        .map_or((rest, ""), |(id, tail)| (id, tail));
    let Some(reference) = state.store.source_task_reference(id).await? else {
        return Ok(next.run(request).await);
    };
    // A post keeps the rules of `posts-to-a-session`, and its route sends it to
    // the worker. A move is this daemon's own (hosts).
    if suffix == "messages"
        || suffix == "posts"
        || suffix == "move"
        || suffix == "title"
        || suffix.is_empty() && request.method() == axum::http::Method::GET
    {
        return Ok(next.run(request).await);
    }
    // A move decides the owner first: a control of the old copy would be
    // lost with it (hosts).
    if reference.moving.is_some() && request.method() != axum::http::Method::GET {
        return Err(ApiError::conflict(
            "the task is moving to another host; read it again after the move",
        ));
    }
    let ctx = super::caller::call_ctx(&state.store, request.headers()).await?;
    super::caller::ensure_task_scope(&ctx, id)?;
    if ctx
        .session
        .as_ref()
        .is_some_and(|s| s.goal_id.as_deref() != Some(&reference.goal_id))
    {
        return Err(ApiError::forbidden("task belongs to another goal"));
    }
    if !matches!(
        ctx.actor,
        ariadne_core::Actor::User | ariadne_core::Actor::Orchestrator
    ) && request.method() != axum::http::Method::GET
    {
        return Err(ApiError::forbidden(
            "only the source orchestrator or user may control remote tasks",
        ));
    }
    // The worker hears the word of the user, and not who asked for it here.
    if matches!(suffix, "approve" | "send-back") {
        super::steps::only_the_user(request.headers())?;
    }
    if suffix == "explanations" && request.method() == axum::http::Method::POST {
        super::explanations::only_the_user(state, request.headers()).await?;
    }
    if suffix.is_empty() && request.method() == axum::http::Method::DELETE {
        if ctx.actor != ariadne_core::Actor::User {
            return Err(ApiError::forbidden("only the user may delete a task"));
        }
        state
            .store
            .check_task_deletable(&state.store.get_task(id).await?)
            .await?;
        // The worker of the reference, and not another one that now answers
        // under the name of its host.
        if state
            .hosts
            .list()
            .iter()
            .any(|host| host.name == reference.host)
        {
            let protocol: ariadne_api::tasks::RemoteTaskProtocol =
                super::tasks::far_client(state, &reference.host)?
                    .get_json("/v1/remote-tasks/protocol")
                    .await
                    .map_err(|e| super::tasks::far_error(&reference.host, e))?;
            if protocol.daemon_id != reference.worker_id {
                return Err(ApiError::conflict(
                    "host now names a different worker; restore the original worker",
                ));
            }
        }
        super::tasks::delete_far(state, &reference.host, &format!("/v1/remote-tasks/{id}")).await?;
        return Ok(super::tasks::delete_here(state, id).await?.into_response());
    }
    if suffix == "cancel" && request.method() == axum::http::Method::POST {
        let task = state.store.request_source_cancel(id).await?;
        state.notify_scheduler(id);
        return Ok(Json(project(&state.store, &task).await?).into_response());
    }
    if suffix == "retry" && request.method() == axum::http::Method::POST {
        let task = state.store.request_source_retry(id).await?;
        state.notify_scheduler(id);
        return Ok(Json(project(&state.store, &task).await?).into_response());
    }
    if suffix == "transitions" && request.method() == axum::http::Method::POST {
        let bytes = axum::body::to_bytes(request.into_body(), 2 * 1024 * 1024)
            .await
            .map_err(|e| ApiError::bad_request(e.to_string()))?;
        let transition: ariadne_api::tasks::TransitionRequest =
            serde_json::from_slice(&bytes).map_err(|e| ApiError::bad_request(e.to_string()))?;
        let task = match transition.to {
            ariadne_core::TaskStatus::Cancelled => state.store.request_source_cancel(id).await?,
            ariadne_core::TaskStatus::Ready => state.store.request_source_retry(id).await?,
            _ => {
                return Err(ApiError::forbidden(
                    "use worker agent step operations to advance execution",
                ));
            }
        };
        state.notify_scheduler(id);
        return Ok(Json(project(&state.store, &task).await?).into_response());
    }
    let request = if suffix.is_empty() && request.method() == axum::http::Method::PATCH {
        let (parts, body) = request.into_parts();
        let bytes = axum::body::to_bytes(body, 2 * 1024 * 1024)
            .await
            .map_err(|e| ApiError::bad_request(e.to_string()))?;
        let edit: ariadne_api::tasks::UpdateTaskRequest =
            serde_json::from_slice(&bytes).map_err(|e| ApiError::bad_request(e.to_string()))?;
        if edit.agents.is_none()
            && edit.title.is_none()
            && edit.description.is_none()
            && let Some(dependencies) = edit.depends_on
        {
            state.store.set_task_dependencies(id, &dependencies).await?;
            state.notify_scheduler(id);
            return Ok(
                Json(project(&state.store, &state.store.get_task(id).await?).await?)
                    .into_response(),
            );
        }
        axum::extract::Request::from_parts(parts, axum::body::Body::from(bytes))
    } else {
        request
    };
    let mut connection = Connection::new(state, &reference.host);
    let mut client = super::tasks::far_client(state, &reference.host)?;
    let protocol: ariadne_api::tasks::RemoteTaskProtocol = client
        .get_json("/v1/remote-tasks/protocol")
        .await
        .map_err(|e| super::tasks::far_error(&reference.host, e))?;
    if protocol.daemon_id != reference.worker_id {
        return Err(ApiError::conflict(
            "host now names a different worker; restore the original worker",
        ));
    }
    let method = request.method().clone();
    let content_type = request
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let mut bytes = axum::body::to_bytes(request.into_body(), 2 * 1024 * 1024)
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))?
        .to_vec();
    if suffix.is_empty() && method == axum::http::Method::PATCH {
        let update: ariadne_api::tasks::UpdateTaskRequest =
            serde_json::from_slice(&bytes).map_err(|e| ApiError::bad_request(e.to_string()))?;
        if let Some(assignments) = &update.agents {
            if !reference.goal_id.is_empty() {
                let goal = state.store.get_goal(&reference.goal_id).await?;
                check_active_staffing(&state.store, &goal, assignments).await?;
            }
            let repo = state.store.get_repository(&reference.repo_id).await?;
            super::tasks::check_host(
                state,
                &reference.host,
                &repo,
                &super::tasks::models_of(assignments),
                ctx.actor != ariadne_core::Actor::User,
            )
            .await?;
        }
        let mut edit: Value =
            serde_json::from_slice(&bytes).map_err(|e| ApiError::bad_request(e.to_string()))?;
        if reference.authorization_revision.is_some()
            && !serde_json::from_str::<TaskDto>(&reference.cache)
                .map_err(|e| ApiError::conflict(e.to_string()))?
                .execution_context
                .is_some_and(|c| c.authorized)
        {
            return Err(ApiError::conflict(
                "worker authorization is pending; read the task again before editing",
            ));
        }
        if let Some(dependencies) = edit.as_object_mut().and_then(|o| o.remove("depends_on")) {
            if reference.authorization_revision.is_some() {
                return Err(ApiError::conflict(
                    "dependencies cannot change after execution authorization",
                ));
            }
            let dependencies: Vec<String> = serde_json::from_value(dependencies)
                .map_err(|e| ApiError::bad_request(e.to_string()))?;
            state.store.set_task_dependencies(id, &dependencies).await?;
        }
        if edit.as_object().is_some_and(|o| o.is_empty()) {
            state.notify_scheduler(id);
            return Ok(
                Json(project(&state.store, &state.store.get_task(id).await?).await?)
                    .into_response(),
            );
        }
        bytes = serde_json::to_vec(&edit).unwrap();
    }
    if suffix == "explanations" {
        // The worker answers once its agent took the pick (explanations).
        let timeouts = state.hosts.timeouts();
        client = client.with_request_timeout(timeouts.explainer_setup + timeouts.far_call);
    }
    let response = client
        .forward(method, &target, content_type.as_deref(), bytes)
        .await
        .map_err(|e| super::tasks::far_error(&reference.host, e))?;
    if (200..300).contains(&response.status)
        && connection.current(state)
        && let Ok(task) = serde_json::from_slice::<TaskDto>(&response.body)
    {
        state
            .store
            .cache_source_task(
                id,
                &reference.worker_id,
                &serde_json::to_value(task).unwrap(),
                true,
            )
            .await?;
        state.notify_scheduler(id);
        return Ok(
            Json(project(&state.store, &state.store.get_task(id).await?).await?).into_response(),
        );
    }
    let mut body = response.body;
    // The worker names the explainer by its own session id. The source holds
    // no such session: it answers the `far~` id its session routes read
    // (hosts).
    if (200..300).contains(&response.status)
        && matches!(suffix, "explanation" | "explanations")
        && let Ok(mut explanation) = serde_json::from_slice::<Value>(&body)
        && let Some(session) = explanation["session_id"].as_str()
    {
        explanation["session_id"] = format!("far~{id}~{session}").into();
        body = serde_json::to_vec(&explanation).unwrap();
    }
    let mut answer = (StatusCode::from_u16(response.status).unwrap(), body).into_response();
    if let Some(content_type) = response.content_type {
        answer
            .headers_mut()
            .insert("content-type", content_type.parse().unwrap());
    }
    Ok(answer)
}

/// An HTTP response from a previous host connection cannot refresh source progress.
struct Connection {
    host: String,
    endpoint: Option<String>,
    events: tokio::sync::broadcast::Receiver<crate::bus::BusEvent>,
}

impl Connection {
    fn new(state: &AppState, host: &str) -> Self {
        let events = state.events.subscribe();
        let endpoint = state
            .hosts
            .list()
            .iter()
            .find(|h| h.name == host)
            .and_then(crate::hosts::ready_endpoint);
        Self {
            host: host.into(),
            endpoint,
            events,
        }
    }

    fn current(&mut self, state: &AppState) -> bool {
        use ariadne_api::stream::DomainEvent;
        loop {
            match self.events.try_recv() {
                Ok(event) => match event.event {
                    DomainEvent::HostUpdated(host) if host.name == self.host => {
                        if crate::hosts::ready_endpoint(&host) != self.endpoint {
                            return false;
                        }
                    }
                    DomainEvent::HostDeleted(host) if host.name == self.host => return false,
                    _ => {}
                },
                Err(tokio::sync::broadcast::error::TryRecvError::Empty) => break,
                Err(_) => return false,
            }
        }
        self.endpoint.is_some()
            && state
                .hosts
                .list()
                .iter()
                .find(|h| h.name == self.host)
                .and_then(crate::hosts::ready_endpoint)
                == self.endpoint
    }
}

async fn check_active_staffing(
    store: &Store,
    goal: &Goal,
    agents: &[ariadne_api::tasks::AgentAssignment],
) -> ApiResult<()> {
    if goal.status() != ariadne_core::GoalStatus::Active {
        return Ok(());
    }
    let steps = store.goal_steps(&goal.id).await?;
    let staffed: Vec<String> = agents.iter().filter_map(|a| a.step.clone()).collect();
    let missing = ariadne_store::unstaffed_columns(&steps, &staffed);
    if !missing.is_empty() {
        return Err(ApiError::conflict(format!(
            "staff every column before adding active work: {}",
            missing.join(", ")
        )));
    }
    Ok(())
}
