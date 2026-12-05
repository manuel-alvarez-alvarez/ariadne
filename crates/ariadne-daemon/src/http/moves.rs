//! `POST /v1/tasks/{id}/move`: a task with no running agent moves to
//! another host (037). It keeps its id, ticket, agents, dependencies and
//! goal, and its current column starts afresh on the new host.

use axum::extract::{Path, State};
use axum::http::HeaderMap;

use ariadne_api::tasks::{
    AgentAssignment, CreateRemoteTaskRequest, LOCAL_HOST, MoveTaskRequest, RemoteTaskMove,
    SourceGoalReference, TaskDto, TaskWorkflowContext,
};
use ariadne_api::workflows::WorkflowStepDto;
use ariadne_core::{Actor, GoalStatus, TaskStatus};
use ariadne_store::{
    Goal, GoalStep, MoveHere, Repository, RevokedTaskCopy, SourceTaskReference, Task,
};

use super::AppState;
use super::caller::{call_ctx, ensure_task_scope};
use super::convert::task_dto_of;
use super::error::{ApiError, ApiResult, Json};
use super::tasks::{check_host, far_client, far_error, resolve_agents};

/// Move a task that has no running agent to another host.
#[utoipa::path(post, path = "/v1/tasks/{id}/move", tag = "tasks",
    request_body = MoveTaskRequest,
    params(("id" = String, Path, description = "task id")),
    responses((status = 200, body = TaskDto),
        (status = 400, description = "an unknown host, or a model the host does not list"),
        (status = 403), (status = 404),
        (status = 409, description = "the task cannot move, or the host is not eligible"),
        (status = 502, description = "a host did not answer")))]
pub(super) async fn move_task(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<MoveTaskRequest>,
) -> ApiResult<Json<TaskDto>> {
    let ctx = call_ctx(&state.store, &headers).await?;
    if !matches!(ctx.actor, Actor::Orchestrator | Actor::User) {
        return Err(ApiError::forbidden(
            "only the orchestrator or the user may move a task",
        ));
    }
    ensure_task_scope(&ctx, &id)?;
    let task = state.store.get_task(&id).await?;
    if let Some(session) = &ctx.session
        && session.goal_id != task.goal_id
    {
        return Err(ApiError::forbidden("task belongs to another goal"));
    }
    let reference = state.store.source_task_reference(&id).await?;
    let dto = task_dto_of(&state.store, task.clone()).await?;
    let goal = match &task.goal_id {
        Some(goal) => Some(state.store.get_goal(goal).await?),
        None => None,
    };
    check_movable(&state, &task, &dto, reference.as_ref(), goal.as_ref()).await?;
    let assignments = assignments(&dto, reference.as_ref())?;
    let repo = state.store.get_repository(&task.repo_id).await?;
    let models: Vec<String> = assignments.iter().map(|a| a.model.clone()).collect();

    // The move counts as a placement: the next one sees the task on its
    // new host.
    let _placing = state.placement.clone().lock_owned().await;
    let to = match req.host.as_deref() {
        Some(host) if host == dto.host => {
            return Err(ApiError::conflict(format!(
                "the task is already on host {host}"
            )));
        }
        Some(LOCAL_HOST) => LOCAL_HOST.to_string(),
        Some(host) => {
            check_host(&state, host, &repo, &models, ctx.actor != Actor::User).await?;
            host.to_string()
        }
        None => placed(&state, &repo, &models, goal.is_none(), &dto.host).await?,
    };
    let local_agents = if to == LOCAL_HOST {
        Some(resolve_agents(&state, &assignments, ctx.actor == Actor::User).await?)
    } else {
        None
    };
    let moved = match (&reference, local_agents) {
        (None, _) => {
            let request = remote_request(&state, &task, &dto, goal.as_ref(), assignments).await?;
            let (worker_id, answer) = send(&state, &id, &to, &repo, request).await?;
            let cache = serde_json::to_string(&answer).expect("a task serializes");
            let swapped = state
                .store
                .move_local_task_to_source(&id, new_reference(&id, &task, &to, &worker_id, cache))
                .await;
            if swapped.is_err() {
                // The draft never got authorization: cancel it on the host.
                spawn_cancel(&state, revoked(&id, &to, &worker_id));
            }
            state.launcher.branches.unwatch(&id);
            swapped?
        }
        (Some(reference), Some(agents)) => {
            let here = MoveHere {
                title: dto.title.clone(),
                description: dto.description.clone(),
                agents,
                workflow: dto.workflow.clone(),
                steps: goal_steps(&dto.steps),
                step: dto.step.clone(),
            };
            let task = state
                .store
                .move_source_task_here(&id, &reference.host, &reference.worker_id, here)
                .await?;
            spawn_cancel(&state, revoked(&id, &reference.host, &reference.worker_id));
            task
        }
        (Some(reference), None) => {
            let request = remote_request(&state, &task, &dto, goal.as_ref(), assignments).await?;
            let (worker_id, answer) = send(&state, &id, &to, &repo, request).await?;
            let cache = serde_json::to_string(&answer).expect("a task serializes");
            let target = SourceTaskReference {
                host: to.clone(),
                worker_id: worker_id.clone(),
                request: None,
                cache,
                ..reference.clone()
            };
            let swapped = state
                .store
                .move_source_task(&id, &reference.host, &reference.worker_id, &target)
                .await;
            match swapped {
                Ok(task) => {
                    spawn_cancel(&state, revoked(&id, &reference.host, &reference.worker_id));
                    task
                }
                Err(error) => {
                    spawn_cancel(&state, revoked(&id, &to, &worker_id));
                    return Err(error.into());
                }
            }
        }
    };
    state.notify_scheduler(&id);
    Ok(Json(task_dto_of(&state.store, moved).await?))
}

/// Refuse a task that cannot move (037): one of another daemon, a legacy
/// far task, the task of a request operation or of a linked goal's origin,
/// one being cancelled, one that is not pending, ready or failed, one with
/// a running agent, and one whose goal takes no work.
async fn check_movable(
    state: &AppState,
    task: &Task,
    dto: &TaskDto,
    reference: Option<&SourceTaskReference>,
    goal: Option<&Goal>,
) -> ApiResult<()> {
    if state.store.remote_task_context(&task.id).await?.is_some() {
        return Err(ApiError::conflict(
            "another daemon owns this task; move it from that daemon",
        ));
    }
    if reference.is_none() && task.host.is_some() {
        return Err(ApiError::conflict(
            "a far task of a linked goal cannot move; cancel it and create it again",
        ));
    }
    if task.origin_task_id.is_some() {
        return Err(ApiError::conflict(
            "this task runs a far task of another daemon; it stays on this daemon",
        ));
    }
    if state
        .store
        .task_pull_request(&task.id)
        .await?
        .is_some_and(|link| link.operation().is_some())
    {
        return Err(ApiError::conflict(
            "the task of a pull request operation cannot move",
        ));
    }
    if reference.is_some_and(|r| r.cancel_requested != 0) {
        return Err(ApiError::conflict(
            "the task is being cancelled; it cannot move",
        ));
    }
    if !matches!(
        dto.status,
        TaskStatus::Pending | TaskStatus::Ready | TaskStatus::Failed
    ) {
        return Err(ApiError::conflict(format!(
            "a {} task cannot move; only a pending, ready or failed task can",
            dto.status.as_str()
        )));
    }
    if let Some(agent) = dto.agents.iter().find(|a| a.session_id.is_some()) {
        return Err(ApiError::conflict(format!(
            "the agent of column {} is running; a task with a running agent cannot move",
            if agent.step.is_empty() {
                "of the task"
            } else {
                &agent.step
            }
        )));
    }
    if let Some(goal) = goal
        && !matches!(goal.status(), GoalStatus::Planning | GoalStatus::Active)
    {
        return Err(ApiError::conflict(format!(
            "the goal is {}; its tasks cannot move",
            goal.status
        )));
    }
    Ok(())
}

/// The staffing of the task as it is now. A reference whose create the
/// worker has not acknowledged keeps it in its request.
fn assignments(
    dto: &TaskDto,
    reference: Option<&SourceTaskReference>,
) -> ApiResult<Vec<AgentAssignment>> {
    if let Some(request) = reference.and_then(|r| r.request.as_deref()) {
        let request: CreateRemoteTaskRequest = serde_json::from_str(request)
            .map_err(|e| ariadne_store::StoreError::Invalid(e.to_string()))?;
        return Ok(request.agents);
    }
    Ok(dto
        .agents
        .iter()
        .map(|agent| AgentAssignment {
            step: (!agent.step.is_empty()).then(|| agent.step.clone()),
            skills: agent.skills.clone(),
            model: agent.model.clone(),
            effort: agent.effort.clone(),
            brief: agent.brief.clone(),
        })
        .collect())
}

/// The best eligible host other than `from` (037).
async fn placed(
    state: &AppState,
    repo: &Repository,
    models: &[String],
    goal_less: bool,
    from: &str,
) -> ApiResult<String> {
    match super::placement::place_task(state, repo, models, goal_less, &[from.to_string()]).await? {
        Ok(host) => Ok(host),
        Err(refusals) => {
            let reasons: Vec<String> = refusals
                .into_iter()
                .map(|r| format!("{}: {}", r.host, r.reason))
                .collect();
            Err(ApiError::conflict(format!(
                "no other host is eligible for this task. {}",
                reasons.join(". ")
            )))
        }
    }
}

/// The worker draft of the task, as a move sends it.
async fn remote_request(
    state: &AppState,
    task: &Task,
    dto: &TaskDto,
    goal: Option<&Goal>,
    agents: Vec<AgentAssignment>,
) -> ApiResult<CreateRemoteTaskRequest> {
    let source_id = state.store.daemon_id().await?;
    let workflow = match goal {
        Some(goal) => TaskWorkflowContext {
            name: goal.workflow.clone(),
            steps: state
                .store
                .goal_steps(&goal.id)
                .await?
                .into_iter()
                .map(super::convert::step_dto)
                .collect::<Result<Vec<_>, _>>()?,
        },
        None => TaskWorkflowContext {
            name: dto.workflow.clone().unwrap_or_default(),
            steps: dto.steps.clone(),
        },
    };
    Ok(CreateRemoteTaskRequest {
        // The host's id of the repository replaces this in `send`.
        repo_id: task.repo_id.clone(),
        title: dto.title.clone(),
        description: dto.description.clone(),
        source_goal: goal.map(|goal| SourceGoalReference {
            daemon_id: source_id.clone(),
            goal_id: goal.id.clone(),
            title: goal.title.clone(),
            description: goal.description.clone(),
        }),
        source_daemon_id: goal.is_none().then_some(source_id),
        workflow,
        agents,
        moved: Some(RemoteTaskMove {
            step: dto.step.clone(),
        }),
    })
}

/// Send the draft of task `id` to the worker of `host`. A copy of the task
/// that this worker holds from an earlier move is cancelled first. Answers
/// the worker's id and its draft. Nothing changes here on a refusal.
async fn send(
    state: &AppState,
    id: &str,
    host: &str,
    repo: &Repository,
    mut request: CreateRemoteTaskRequest,
) -> ApiResult<(String, TaskDto)> {
    let client = far_client(state, host)?;
    let protocol =
        super::source_tasks::worker_protocol(state, host, &client, request.source_goal.is_none())
            .await?;
    if !protocol
        .capabilities
        .iter()
        .any(|c| c == ariadne_api::tasks::TASK_MOVES)
    {
        return Err(ApiError::conflict(format!(
            "upgrade Ariadne on host {host}: {} is required",
            ariadne_api::tasks::TASK_MOVES
        )));
    }
    let local = state
        .store
        .list_repositories()
        .await?
        .into_iter()
        .map(super::convert::repository_dto)
        .collect();
    let paired = crate::hosts::host_repositories(local, &client)
        .await
        .map_err(|e| far_error(host, e))?;
    request.repo_id = paired
        .get(&repo.id)
        .ok_or_else(|| ApiError::conflict(crate::far::lacks_repository(host, repo)))?
        .clone();
    let copy = revoked(id, host, &protocol.daemon_id);
    if state
        .store
        .revoked_task_copies(host)
        .await?
        .iter()
        .any(|c| c.task_id == copy.task_id && c.worker_id == copy.worker_id)
    {
        cancel_copy(state, &client, &copy).await?;
    }
    let answer: TaskDto = client
        .put_json(&format!("/v1/remote-tasks/{id}"), &request)
        .await
        .map_err(|e| far_error(host, e))?;
    Ok((protocol.daemon_id, answer))
}

/// The source reference of local task `task`, moved to `host`.
fn new_reference(
    id: &str,
    task: &Task,
    host: &str,
    worker_id: &str,
    cache: String,
) -> SourceTaskReference {
    let ts = chrono::Utc::now().to_rfc3339();
    SourceTaskReference {
        id: id.into(),
        goal_id: task.goal_id.clone().unwrap_or_default(),
        repo_id: task.repo_id.clone(),
        host: host.into(),
        worker_id: worker_id.into(),
        request: None,
        cache,
        stale: 0,
        cancel_requested: 0,
        retry_requested: 0,
        dependency_failure: None,
        failure_operation_id: None,
        failure_revision: None,
        authorization_revision: None,
        progress_id: None,
        progress_at: None,
        created_at: task.created_at.clone(),
        updated_at: ts,
    }
}

fn revoked(id: &str, host: &str, worker_id: &str) -> RevokedTaskCopy {
    RevokedTaskCopy {
        task_id: id.into(),
        host: host.into(),
        worker_id: worker_id.into(),
        created_at: String::new(),
    }
}

/// Cancel `copy` on its worker, and forget it. A copy that has ended there,
/// or that the worker never made, is forgotten too.
async fn cancel_copy(
    state: &AppState,
    client: &ariadne_client::Client,
    copy: &RevokedTaskCopy,
) -> ApiResult<()> {
    match client
        .post_empty::<TaskDto>(&format!("/v1/tasks/{}/cancel", copy.task_id))
        .await
    {
        Ok(_) => {}
        Err(ariadne_client::ClientError::Api { status, .. })
            if status == axum::http::StatusCode::CONFLICT
                || status == axum::http::StatusCode::NOT_FOUND => {}
        Err(error) => return Err(far_error(&copy.host, error)),
    }
    state.store.remove_revoked_task_copy(copy).await?;
    Ok(())
}

/// Cancel `copy` on its worker now, where the host is ready and still names
/// that worker. Otherwise the host's follower cancels it when the host
/// answers again.
fn spawn_cancel(state: &AppState, copy: RevokedTaskCopy) {
    let state = state.clone();
    tokio::spawn(async move {
        let Ok(client) = far_client(&state, &copy.host) else {
            return;
        };
        let protocol: Result<ariadne_api::tasks::RemoteTaskProtocol, _> =
            client.get_json("/v1/remote-tasks/protocol").await;
        if !protocol.is_ok_and(|p| p.daemon_id == copy.worker_id) {
            return;
        }
        if let Err(error) = cancel_copy(&state, &client, &copy).await {
            tracing::warn!(host = %copy.host, task = %copy.task_id, error = %error.body.error.message, "cannot cancel the copy of a moved task yet");
        }
    });
}

/// The columns of a task of no goal, as the store keeps them.
fn goal_steps(steps: &[WorkflowStepDto]) -> Vec<GoalStep> {
    steps
        .iter()
        .enumerate()
        .map(|(ordinal, step)| GoalStep {
            goal_id: String::new(),
            ordinal: ordinal as i64,
            id: step.id.clone(),
            title: step.title.clone(),
            description: step.description.clone(),
            skills: serde_json::to_string(&step.skills).expect("skill names serialize"),
            ranks: serde_json::to_string(&step.ranks).expect("ranks serialize"),
            gate: step.gate.map(|gate| gate.as_str().to_string()),
        })
        .collect()
}
