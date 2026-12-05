//! `POST /v1/tasks/{id}/move`: a task with no running agent moves to
//! another host (037). It keeps its id, ticket, branch, agents, dependencies
//! and goal, and its column starts afresh on the new host.
//!
//! The handoff never lets two copies run:
//! - The draft on a far new host has no authorization, so it cannot start
//!   before the swap names its worker. It is recorded before it is sent, so
//!   a move that does not finish has it cancelled.
//! - A source reference is marked as moving before its old copy is revoked:
//!   no worker answer is cached on it, and no authorization is claimed.
//! - The old worker revokes its copy in one write, which a start of the copy
//!   cannot cross. A copy that started is left, and the move is refused.
//! - A copy that may hold authorization moves only where its worker answers
//!   the revoke. A copy with none cannot start, so a move off a host that
//!   does not answer records it as revoked, for the host's follower.

use axum::extract::{Path, State};
use axum::http::HeaderMap;

use ariadne_api::tasks::{
    AgentAssignment, CreateRemoteTaskRequest, LOCAL_HOST, MoveTaskRequest, RemoteTaskMove,
    RevokeOutcome, SourceGoalReference, TaskDto, TaskWorkflowContext,
};
use ariadne_api::workflows::WorkflowStepDto;
use ariadne_client::Client;
use ariadne_core::id::new_id;
use ariadne_core::{Actor, GoalStatus, TaskStatus};
use ariadne_store::{
    Goal, GoalStep, MoveHere, MoveSnapshot, Repository, RevokedTaskCopy, SourceTaskReference, Task,
};

use super::AppState;
use super::caller::{call_ctx, ensure_task_scope};
use super::convert::task_dto_of;
use super::error::{ApiError, ApiResult, Json};
use super::tasks::{check_host, far_client, far_error, resolve_agents};
use crate::far::{revoke_copy, takes_moves};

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
    // One move or placement at a time: each reads the owner it moves from
    // under the lock, and the next one sees the task on its new host.
    let _placing = state.placement.clone().lock_owned().await;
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
    let start = Start {
        move_id: new_id(),
        step: start_step(&state, &dto, reference.as_ref()).await?,
        branch: dto.branch.clone(),
    };
    let moved = match &reference {
        None => {
            let request = remote_request(&state, &dto, goal.as_ref(), assignments, &start).await?;
            let draft = send(&state, &id, &to, &repo, request, None, &start).await?;
            let snapshot = MoveSnapshot {
                status: task.status.clone(),
                updated_at: task.updated_at.clone(),
            };
            let reference = new_reference(&task, &draft, &start);
            match state
                .store
                .move_local_task_to_source(&id, &snapshot, reference)
                .await
            {
                Ok(task) => {
                    state.launcher.branches.unwatch(&id);
                    // A wait for this daemon's hold is not the task's now.
                    state.store.set_task_wait(&id, None).await?;
                    task
                }
                Err(error) => {
                    abandon(&state, &draft.copy).await;
                    return Err(error.into());
                }
            }
        }
        Some(reference) if to == LOCAL_HOST => {
            let agents = resolve_agents(&state, &assignments, ctx.actor == Actor::User).await?;
            let revoked = hand_off(&state, reference, &dto, &start.move_id).await?;
            let here = MoveHere {
                title: dto.title.clone(),
                description: dto.description.clone(),
                branch: start.branch.clone(),
                agents,
                workflow: dto.workflow.clone(),
                steps: goal_steps(&dto.steps),
                step: start.step.clone(),
            };
            let swapped = state
                .store
                .move_source_task_here(
                    &id,
                    &reference.host,
                    &reference.worker_id,
                    &start.move_id,
                    here,
                    revoked,
                )
                .await;
            if swapped.is_err() {
                state.store.end_source_move(&id, &start.move_id).await?;
            } else if !revoked {
                spawn_revoke(&state, old_copy(reference));
            }
            swapped?
        }
        Some(reference) => {
            let request = remote_request(&state, &dto, goal.as_ref(), assignments, &start).await?;
            let draft = send(
                &state,
                &id,
                &to,
                &repo,
                request,
                Some(&reference.worker_id),
                &start,
            )
            .await?;
            let revoked = match hand_off(&state, reference, &dto, &start.move_id).await {
                Ok(revoked) => revoked,
                Err(error) => {
                    abandon(&state, &draft.copy).await;
                    return Err(error);
                }
            };
            let target = SourceTaskReference {
                host: to.clone(),
                worker_id: draft.copy.worker_id.clone(),
                request: None,
                cache: draft.cache.clone(),
                move_id: start.move_id.clone(),
                start_step: start.step.clone(),
                moving: None,
                ..reference.clone()
            };
            match state
                .store
                .move_source_task(&id, &reference.host, &reference.worker_id, &target, revoked)
                .await
            {
                Ok(task) => {
                    if !revoked {
                        spawn_revoke(&state, old_copy(reference));
                    }
                    task
                }
                Err(error) => {
                    state.store.end_source_move(&id, &start.move_id).await?;
                    abandon(&state, &draft.copy).await;
                    return Err(error.into());
                }
            }
        }
    };
    state.notify_scheduler(&id);
    Ok(Json(task_dto_of(&state.store, moved).await?))
}

/// What a move gives the task's start on its new host.
struct Start {
    /// The move, unique for each one.
    move_id: String,
    /// The column the task starts on.
    step: Option<String>,
    /// The branch it keeps.
    branch: String,
}

/// The column the task starts on: the one it is in, else the column a
/// moved task still waits to start on.
async fn start_step(
    state: &AppState,
    dto: &TaskDto,
    reference: Option<&SourceTaskReference>,
) -> ApiResult<Option<String>> {
    if dto.step.is_some() {
        return Ok(dto.step.clone());
    }
    Ok(match reference {
        Some(reference) => reference.start_step.clone(),
        None => state
            .store
            .task_move(&dto.id)
            .await?
            .and_then(|moved| moved.step),
    })
}

/// Refuse a task that cannot move (037): one of another daemon, a legacy
/// far task, the task of a request operation or of a linked goal's origin,
/// one being cancelled or moved, one that is not pending, ready or failed,
/// one with a running agent, and one whose goal takes no work.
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
    dto: &TaskDto,
    goal: Option<&Goal>,
    agents: Vec<AgentAssignment>,
    start: &Start,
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
        repo_id: dto.repo_id.clone(),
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
            id: start.move_id.clone(),
            step: start.step.clone(),
            branch: start.branch.clone(),
        }),
    })
}

/// The draft a move sent, and the copy record that names it.
struct Draft {
    copy: RevokedTaskCopy,
    /// The draft as its worker answered it.
    cache: String,
}

/// Send the draft of the move to the worker of `host`. The worker must be
/// another one than `current`, the worker the task is on. A copy of the task
/// that the worker holds from an earlier move is revoked first. The draft
/// is recorded before it is sent; it stays recorded, for its cancel, where
/// the move does not finish.
async fn send(
    state: &AppState,
    id: &str,
    host: &str,
    repo: &Repository,
    mut request: CreateRemoteTaskRequest,
    current: Option<&str>,
    start: &Start,
) -> ApiResult<Draft> {
    let client = far_client(state, host)?;
    let protocol =
        super::source_tasks::worker_protocol(state, host, &client, request.source_goal.is_none())
            .await?;
    if !takes_moves(&protocol) {
        return Err(ApiError::conflict(format!(
            "upgrade Ariadne on host {host}: {} is required",
            ariadne_api::tasks::TASK_MOVES
        )));
    }
    if current == Some(protocol.daemon_id.as_str()) {
        return Err(ApiError::conflict(format!(
            "host {host} is the worker the task is on already"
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
    for copy in state.store.revoked_task_copies(host).await? {
        if copy.task_id == id && copy.worker_id == protocol.daemon_id {
            revoke_copy(&client, true, &copy, true)
                .await
                .map_err(|e| far_error(host, e))?;
            state.store.remove_revoked_task_copy(&copy).await?;
        }
    }
    let copy = RevokedTaskCopy::new(id, host, &protocol.daemon_id, &start.move_id);
    state.store.record_move_draft(&copy).await?;
    let answer: Result<TaskDto, _> = client
        .put_json(&format!("/v1/remote-tasks/{id}"), &request)
        .await;
    match answer {
        Ok(answer) => Ok(Draft {
            copy,
            cache: serde_json::to_string(&answer).expect("a task serializes"),
        }),
        Err(error) => {
            abandon(state, &copy).await;
            Err(far_error(host, error))
        }
    }
}

/// Hand reference `reference` off its worker for move `move_id`: mark it as
/// moving, then revoke its copy. Answers whether the worker revoked the copy;
/// false where the worker does not answer and the copy, with no
/// authorization, cannot start. Refused, with the mark gone, where the copy
/// started or finished, or may hold authorization and its worker does not
/// answer.
async fn hand_off(
    state: &AppState,
    reference: &SourceTaskReference,
    dto: &TaskDto,
    move_id: &str,
) -> ApiResult<bool> {
    state
        .store
        .begin_source_move(
            &reference.id,
            &reference.host,
            &reference.worker_id,
            &reference.cache,
            move_id,
        )
        .await?;
    let revoked = revoke_old(state, reference, dto).await;
    if revoked.is_err() {
        state.store.end_source_move(&reference.id, move_id).await?;
    }
    revoked
}

async fn revoke_old(
    state: &AppState,
    reference: &SourceTaskReference,
    dto: &TaskDto,
) -> ApiResult<bool> {
    let host = &reference.host;
    let authorized = reference.authorization_revision.is_some()
        || dto.execution_context.as_ref().is_some_and(|c| c.authorized);
    let unanswered = || {
        if authorized {
            Err(ApiError::conflict(format!(
                "host {host} does not answer, and its copy of the task can start; move the \
                 task when the host answers"
            )))
        } else {
            Ok(false)
        }
    };
    let Ok(client) = far_client(state, host) else {
        return unanswered();
    };
    let protocol: ariadne_api::tasks::RemoteTaskProtocol =
        match client.get_json("/v1/remote-tasks/protocol").await {
            Ok(protocol) => protocol,
            Err(_) => return unanswered(),
        };
    // The host names another worker now: the old one does not answer.
    if protocol.daemon_id != reference.worker_id {
        return unanswered();
    }
    let moves = takes_moves(&protocol);
    if authorized && !moves {
        return Err(ApiError::conflict(format!(
            "upgrade Ariadne on host {host}: {} is required to move a task that can start there",
            ariadne_api::tasks::TASK_MOVES
        )));
    }
    match revoke_copy(&client, moves, &old_copy(reference), false).await {
        Ok(RevokeOutcome::Revoked | RevokeOutcome::Newer | RevokeOutcome::Missing) => Ok(true),
        Ok(RevokeOutcome::Ended) => Err(ApiError::conflict(format!(
            "the task was cancelled on host {host}; read it again"
        ))),
        Ok(RevokeOutcome::Finished) => Err(ApiError::conflict(format!(
            "the task finished on host {host}; read it again"
        ))),
        Ok(RevokeOutcome::Running) => Err(ApiError::conflict(format!(
            "the task started on host {host}; a task with a running agent cannot move"
        ))),
        Err(ariadne_client::ClientError::Api {
            status, message, ..
        }) if status.is_client_error() => Err(ApiError::conflict(format!(
            "host {host} refused to revoke its copy: {message}"
        ))),
        Err(_) => unanswered(),
    }
}

/// The copy that `reference` names on its worker.
fn old_copy(reference: &SourceTaskReference) -> RevokedTaskCopy {
    RevokedTaskCopy::new(
        &reference.id,
        &reference.host,
        &reference.worker_id,
        &reference.move_id,
    )
}

/// The source reference of local task `task`, moved to the worker of `draft`.
fn new_reference(task: &Task, draft: &Draft, start: &Start) -> SourceTaskReference {
    let ts = chrono::Utc::now().to_rfc3339();
    SourceTaskReference {
        id: task.id.clone(),
        goal_id: task.goal_id.clone().unwrap_or_default(),
        repo_id: task.repo_id.clone(),
        host: draft.copy.host.clone(),
        worker_id: draft.copy.worker_id.clone(),
        request: None,
        cache: draft.cache.clone(),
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
        move_id: start.move_id.clone(),
        start_step: start.step.clone(),
        moving: None,
    }
}

/// Give up the draft of a move that did not finish: its record makes the
/// host's follower cancel it, and the cancel is tried at once as well.
async fn abandon(state: &AppState, copy: &RevokedTaskCopy) {
    if let Err(error) = state.store.abandon_move_draft(copy).await {
        tracing::warn!(task = %copy.task_id, %error, "cannot give up the draft of a move");
    }
    spawn_revoke(state, copy.clone());
}

/// Revoke `copy` on its worker now, where the host is ready and still names
/// that worker, and forget it. Otherwise the host's follower revokes it when
/// the host answers again. The revoke names the copy's move, so it never
/// reaches a later copy of the task.
fn spawn_revoke(state: &AppState, copy: RevokedTaskCopy) {
    let state = state.clone();
    tokio::spawn(async move {
        let Ok(client) = far_client(&state, &copy.host) else {
            return;
        };
        let Ok(protocol) = client
            .get_json::<ariadne_api::tasks::RemoteTaskProtocol>("/v1/remote-tasks/protocol")
            .await
        else {
            return;
        };
        if protocol.daemon_id != copy.worker_id {
            return;
        }
        if let Err(error) = revoke_now(&state, &client, takes_moves(&protocol), &copy).await {
            tracing::warn!(host = %copy.host, task = %copy.task_id, %error, "cannot revoke the copy of a moved task yet");
        }
    });
}

async fn revoke_now(
    state: &AppState,
    client: &Client,
    moves: bool,
    copy: &RevokedTaskCopy,
) -> anyhow::Result<()> {
    revoke_copy(client, moves, copy, true).await?;
    state.store.remove_revoked_task_copy(copy).await?;
    Ok(())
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
