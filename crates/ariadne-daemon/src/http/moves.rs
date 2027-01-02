//! `POST /v1/tasks/{id}/move`: a task with no running agent moves to
//! another host (hosts). It keeps its id, ticket, branch, agents, dependencies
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
    RemoteTaskParent, RemoteTaskProtocol, RevokeOutcome, SourceGoalReference, TaskDto,
    TaskWorkflowContext,
};
use ariadne_api::workflows::WorkflowStepDto;
use ariadne_client::Client;
use ariadne_core::id::new_id;
use ariadne_core::{Actor, GoalStatus, TaskStatus};
use ariadne_store::{
    Goal, MoveHere, MoveSnapshot, Repository, RevokedTaskCopy, SourceTaskReference, Task,
};

use super::AppState;
use super::caller::{ensure_task_scope, task_ctx};
use super::convert::{saved_steps, task_dto_of};
use super::error::{ApiError, ApiResult, Json};
use super::placement::{Needs, fans_out, named_base, place_task};
use super::tasks::{check_host, far_client, far_error, resolve_agents};
use crate::far::{CopyRevoke, revoke_copy, takes_moves};

/// Move a task that has no running agent to another host.
#[utoipa::path(post, path = "/v1/tasks/{id}/move", tag = "tasks",
    request_body = MoveTaskRequest,
    params(("id" = String, Path, description = "task id")),
    responses((status = 200, body = TaskDto),
        (status = 400, description = "an unknown host, or a model the host does not list"),
        (status = 403), (status = 404),
        (status = 409, description = "the task cannot move, or the host is not eligible; code \
            `move_pending` instead where the move waits for the old host's answer"),
        (status = 502, description = "a host did not answer")))]
pub(super) async fn move_task(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<MoveTaskRequest>,
) -> ApiResult<Json<TaskDto>> {
    // The move runs to its end in a task of its own: a caller that hangs up
    // cannot stop it between its writes and leave the task marked.
    tokio::spawn(run(state, id, headers, req))
        .await
        .map_err(|error| ariadne_store::StoreError::Invalid(error.to_string()))?
}

async fn run(
    state: AppState,
    id: String,
    headers: HeaderMap,
    req: MoveTaskRequest,
) -> ApiResult<Json<TaskDto>> {
    let ctx = task_ctx(&state.store, &headers, &id).await?;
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
    if reference.is_none() && task.host.is_some() {
        return Err(ApiError::conflict(
            "a far task of a linked goal cannot move; cancel it and create it again",
        ));
    }
    let dto = task_dto_of(&state.store, task.clone()).await?;
    let goal = match &task.goal_id {
        Some(goal) => Some(state.store.get_goal(goal).await?),
        None => None,
    };
    check_movable(&state, &task, &dto, reference.as_ref(), goal.as_ref()).await?;
    let assignments = assignments(&dto, reference.as_ref())?;
    let base_branch = named_base(&state.store, &task).await?;
    let base_branch = base_branch.as_deref();
    let repo = state.store.get_repository(&task.repo_id).await?;
    let models: Vec<String> = assignments.iter().map(|a| a.model.clone()).collect();
    let needs = Needs {
        repo: &repo,
        models: &models,
        goal_less: goal.is_none(),
        title_source: dto.title_source.as_deref(),
        named_base: base_branch,
        local_only: fans_out(&state.store, &task).await?,
        issue: dto.issue_url.is_some(),
    };
    // A task with no host yet is on none, so any host can take it.
    let from = (!dto.host_pending).then_some(dto.host.as_str());
    let to = match req.host.as_deref() {
        Some(host) if Some(host) == from => {
            return Err(ApiError::conflict(format!(
                "the task is already on host {host}"
            )));
        }
        Some(LOCAL_HOST) => LOCAL_HOST.to_string(),
        Some(host) => {
            check_host(&state, host, &repo, &assignments, ctx.actor != Actor::User).await?;
            host.to_string()
        }
        None => {
            let worker = reference.as_ref().map(|r| r.worker_id.as_str());
            placed(&state, needs, from, worker).await?
        }
    };
    // A create that its worker has not acknowledged has no branch in the
    // cache yet: the worker names it as every create does.
    let branch = if dto.branch.is_empty() {
        ariadne_store::branch_name(&dto.title, &id)
    } else {
        dto.branch.clone()
    };
    let start = Start {
        move_id: new_id(),
        step: start_step(&state, &dto, reference.as_ref()).await?,
        branch,
    };
    let moved = match &reference {
        None if to == LOCAL_HOST => {
            resolve_agents(&state, &assignments, ctx.actor == Actor::User).await?;
            let snapshot = MoveSnapshot::of(&task);
            let task = state.store.place_task_here(&id, &snapshot).await?;
            state.store.set_task_wait(&id, None).await?;
            task
        }
        None => {
            let request = remote_request(
                &state,
                &dto,
                goal.as_ref(),
                base_branch,
                assignments,
                &start,
            )
            .await?;
            send_local(&state, &task, &to, &repo, request, &start).await?
        }
        Some(reference) => {
            let (target, draft) = if to == LOCAL_HOST {
                let agents = resolve_agents(&state, &assignments, ctx.actor == Actor::User).await?;
                let target = PlanTarget::Local {
                    title: dto.title.clone(),
                    title_source: dto.title_source.clone(),
                    title_session_id: dto.title_session_id.clone(),
                    description: dto.description.clone(),
                    issue_url: dto.issue_url.clone(),
                    branch: start.branch.clone(),
                    agents: agents.iter().map(PlanAgent::of).collect(),
                    workflow: dto.workflow.clone(),
                    steps: dto.steps.clone(),
                };
                (target, None)
            } else {
                let request = remote_request(
                    &state,
                    &dto,
                    goal.as_ref(),
                    base_branch,
                    assignments,
                    &start,
                )
                .await?;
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
                let target = PlanTarget::Remote {
                    host: to.clone(),
                    worker_id: draft.copy.worker_id.clone(),
                    cache: draft.cache.clone(),
                };
                (target, Some(draft))
            };
            let plan = Plan {
                target,
                start_step: start.step.clone(),
            };
            let marked = match state
                .store
                .begin_source_move(
                    &id,
                    &reference.host,
                    &reference.worker_id,
                    &reference.cache,
                    &start.move_id,
                    &serde_json::to_string(&plan).expect("a plan serializes"),
                )
                .await
            {
                Ok(marked) => marked,
                Err(error) => {
                    if let Some(draft) = &draft {
                        abandon(&state, &draft.copy).await;
                    }
                    return Err(error.into());
                }
            };
            let revoke = revoke_old(&state, &marked).await;
            match settle(&state.store, &marked, revoke).await? {
                Settled::Moved { task, revoked } => {
                    if !revoked {
                        spawn_revoke(&state, old_copy(&marked));
                    }
                    *task
                }
                Settled::Ended(reason) => {
                    if let Some(draft) = &draft {
                        spawn_revoke(&state, draft.copy.clone());
                    }
                    return Err(ApiError::conflict(reason));
                }
                Settled::Pending => {
                    // The follower of the old host finishes or ends the move
                    // when the host answers.
                    state.store.leave_move_to_host(&id, &start.move_id).await?;
                    // Not a refusal: the move goes on, and its own code
                    // tells the caller so.
                    return Err(ApiError::new(
                        axum::http::StatusCode::CONFLICT,
                        MOVE_PENDING,
                        format!(
                            "host {} did not answer the revoke of its copy; the move finishes \
                             or ends when the host answers, and the task takes no change \
                             meanwhile",
                            reference.host
                        ),
                    ));
                }
            }
        }
    };
    state.notify_scheduler(&id);
    Ok(Json(task_dto_of(&state.store, moved).await?))
}

/// Send local task `task` to far host `to` with `request`, and record its
/// worker as the owner.
async fn send_local(
    state: &AppState,
    task: &Task,
    to: &str,
    repo: &Repository,
    request: CreateRemoteTaskRequest,
    start: &Start,
) -> ApiResult<Task> {
    let base_branch = request.base_branch.clone();
    let draft = send(state, &task.id, to, repo, request, None, start).await?;
    let reference = new_reference(task, &draft, start, base_branch);
    match state
        .store
        .move_local_task_to_source(&task.id, &MoveSnapshot::of(task), reference)
        .await
    {
        Ok(moved) => {
            state.launcher.branches.unwatch(&task.id);
            // A wait for this daemon's hold is not the task's now.
            state.store.set_task_wait(&task.id, None).await?;
            Ok(moved)
        }
        Err(error) => {
            abandon(state, &draft.copy).await;
            Err(error.into())
        }
    }
}

/// Send `task`, which has no host yet, to far host `to`, by the handoff of a
/// move. The caller holds [`AppState::placement`].
pub(super) async fn send_unplaced(state: &AppState, task: &Task, to: &str) -> ApiResult<()> {
    let dto = task_dto_of(&state.store, task.clone()).await?;
    let goal = match &task.goal_id {
        Some(goal) => Some(state.store.get_goal(goal).await?),
        None => None,
    };
    check_movable(state, task, &dto, None, goal.as_ref()).await?;
    let repo = state.store.get_repository(&task.repo_id).await?;
    let start = Start {
        move_id: new_id(),
        step: start_step(state, &dto, None).await?,
        branch: task.branch.clone(),
    };
    let agents = assignments(&dto, None)?;
    let base_branch = named_base(&state.store, task).await?;
    let base_branch = base_branch.as_deref();
    let request = remote_request(state, &dto, goal.as_ref(), base_branch, agents, &start).await?;
    send_local(state, task, to, &repo, request, &start).await?;
    Ok(())
}

/// Send legacy far task `task`, which its host never got, to that host as a
/// worker draft (goal-and-task-lifecycle, "Unsent linked task at the upgrade").
/// The host authorizes nothing yet: its follower does, when the task can start.
pub(crate) async fn send_legacy(state: &AppState, task: &Task) -> ApiResult<()> {
    let _placing = state.placement.clone().lock_owned().await;
    let host = task.host.clone().unwrap_or_default();
    send_unplaced(state, task, &host).await
}

/// The error code of a `409` that is no refusal: the old worker may have
/// revoked its copy, and the move waits for the host's answer (hosts).
pub(crate) const MOVE_PENDING: &str = "move_pending";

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

/// Refuse a task that cannot move (hosts): one of another daemon, a legacy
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
    if super::tasks::sent_here(state, &task.id).await? {
        return Err(ApiError::conflict(
            "another daemon owns this task; move it from that daemon",
        ));
    }
    if let Some(parent) = state.store.parent_of(task).await? {
        if let Some(far) = state.store.source_task_reference(&parent.id).await? {
            return Err(ApiError::conflict(format!(
                "host {} made this subtask for a task that runs there; it cannot move",
                far.host
            )));
        }
        if parent.status().is_terminal() {
            return Err(ApiError::conflict(format!(
                "the parent of this subtask is {}; the subtask cannot move",
                parent.status
            )));
        }
    }
    // A tree stays on the daemon of its top task (hosts, "Other refused
    // moves").
    if let Some(subtask) = state.store.subtasks(&task.id).await?.first() {
        return Err(ApiError::conflict(format!(
            "the task has a subtask, \"{}\"; a task with a subtask cannot move",
            subtask.title
        )));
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
    // A second draft would replace the one that the waiting move swaps to.
    if reference.is_some_and(|r| r.moving.is_some()) {
        return Err(ApiError::conflict(
            "the task is moving already; the move finishes or ends when its old host answers",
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

/// The best eligible host other than `from`, the host the task has, that can take the move from
/// `current`, the worker the task is on (hosts).
async fn placed(
    state: &AppState,
    needs: Needs<'_>,
    from: Option<&str>,
    current: Option<&str>,
) -> ApiResult<String> {
    let mut exclude: Vec<String> = from.into_iter().map(str::to_string).collect();
    let mut reasons = Vec::new();
    loop {
        match place_task(state, needs, &exclude).await? {
            Ok(host) if host == LOCAL_HOST => return Ok(host),
            Ok(host) => match target(state, &host, needs.goal_less, current).await {
                Ok(_) => return Ok(host),
                Err(error) => {
                    reasons.push(format!("{host}: {}", error.body.error.message));
                    exclude.push(host);
                }
            },
            Err(refusals) => {
                reasons.extend(
                    refusals
                        .into_iter()
                        .map(|r| format!("{}: {}", r.host, r.reason)),
                );
                return Err(ApiError::conflict(format!(
                    "no other host is eligible for this task. {}",
                    reasons.join(". ")
                )));
            }
        }
    }
}

/// The client and the protocol of the far `host` that a move sends a draft
/// to. Refused where it does not take moved tasks, or where its worker is
/// `current`, the worker the task is on.
async fn target(
    state: &AppState,
    host: &str,
    goal_less: bool,
    current: Option<&str>,
) -> ApiResult<(Client, RemoteTaskProtocol)> {
    let client = far_client(state, host)?;
    let protocol = super::source_tasks::worker_protocol(state, host, &client, goal_less).await?;
    check_takes_moves(host, &protocol)?;
    if current == Some(protocol.daemon_id.as_str()) {
        return Err(ApiError::conflict(format!(
            "host {host} is the worker the task is on already"
        )));
    }
    Ok((client, protocol))
}

/// Refuse a far `host` that does not take moved tasks. The daemon also sends
/// a task that it places by a move.
pub(super) fn check_takes_moves(host: &str, protocol: &RemoteTaskProtocol) -> ApiResult<()> {
    if takes_moves(protocol) {
        return Ok(());
    }
    Err(ApiError::conflict(format!(
        "upgrade Ariadne on host {host}: {} is required",
        ariadne_api::tasks::TASK_MOVES
    )))
}

/// The worker draft of the task, as a move sends it.
async fn remote_request(
    state: &AppState,
    dto: &TaskDto,
    goal: Option<&Goal>,
    base_branch: Option<&str>,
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
    let task = state.store.get_task(&dto.id).await?;
    let parent = match (state.store.parent_of(&task).await?, task.parent_step) {
        (Some(parent), Some(step)) => Some(RemoteTaskParent {
            id: parent.id,
            title: parent.title,
            step,
        }),
        _ => None,
    };
    Ok(CreateRemoteTaskRequest {
        // The host's id of the repository replaces this in `send`.
        repo_id: dto.repo_id.clone(),
        base_branch: base_branch.map(str::to_owned),
        landing: Some(dto.landing),
        title: dto.title.clone(),
        title_source: dto.title_source.clone(),
        title_session_id: dto.title_session_id.clone(),
        description: dto.description.clone(),
        issue_url: dto.issue_url.clone(),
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
            // `send` names the worker it reads at the endpoint.
            worker_id: None,
        }),
        parent,
        worker_id: None,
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
    let (client, protocol) = target(state, host, request.source_goal.is_none(), current).await?;
    super::source_tasks::check_named_base_support(host, &protocol, request.base_branch.is_some())?;
    super::source_tasks::check_title_support(host, &protocol, request.title_source.as_deref())?;
    super::source_tasks::check_issue_support(host, &protocol, request.issue_url.is_some())?;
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
    // Each copy that this worker still holds from an earlier move goes
    // first, under whatever host name it went there: a late create of it
    // then makes no copy, and cannot displace the new draft.
    for copy in state.store.revoked_copies_of_task(id).await? {
        if copy.worker_id == protocol.daemon_id {
            match revoke_copy(&client, true, &copy, true)
                .await
                .map_err(|e| far_error(host, e))?
            {
                CopyRevoke::Done(_) => state.store.remove_revoked_task_copy(&copy).await?,
                CopyRevoke::Keep => {
                    return Err(ApiError::conflict(format!(
                        "host {host} did not revoke an earlier copy of the task; try again"
                    )));
                }
            }
        }
    }
    if let Some(moved) = &mut request.moved {
        moved.worker_id = Some(protocol.daemon_id.clone());
    }
    let copy = RevokedTaskCopy::new(id, host, &protocol.daemon_id, &start.move_id);
    state.store.record_move_draft(&copy).await?;
    let answer: Result<TaskDto, _> = client
        .put_json(&format!("/v1/remote-tasks/{id}"), &request)
        .await;
    match answer {
        // The draft is the named worker's: it refuses a draft for another
        // one, and its answer names it as the owner.
        Ok(answer)
            if answer
                .execution_context
                .as_ref()
                .is_some_and(|c| c.execution_owner == protocol.daemon_id) =>
        {
            Ok(Draft {
                copy,
                cache: serde_json::to_string(&answer).expect("a task serializes"),
            })
        }
        Ok(_) => {
            abandon(state, &copy).await;
            Err(ApiError::conflict(format!(
                "another worker than {} answered for host {host}; move the task again",
                protocol.daemon_id
            )))
        }
        Err(error) => {
            abandon(state, &copy).await;
            Err(far_error(host, error))
        }
    }
}

/// The plan of a move of a source reference, kept on the reference while
/// the move runs: what the swap writes once the old copy is revoked.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct Plan {
    target: PlanTarget,
    /// The column the task starts on.
    start_step: Option<String>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum PlanTarget {
    /// The task becomes a task of this daemon.
    Local {
        title: String,
        #[serde(default)]
        title_source: Option<String>,
        #[serde(default)]
        title_session_id: Option<String>,
        description: String,
        #[serde(default)]
        issue_url: Option<String>,
        branch: String,
        agents: Vec<PlanAgent>,
        workflow: Option<String>,
        steps: Vec<WorkflowStepDto>,
    },
    /// The draft that the move sent to the worker of `host`.
    Remote {
        host: String,
        worker_id: String,
        cache: String,
    },
}

/// An agent of a task that moves here, as the move resolved it.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct PlanAgent {
    step: String,
    skills: Vec<String>,
    model: String,
    effort: Option<String>,
    brief: Option<String>,
}

impl PlanAgent {
    fn of(agent: &ariadne_store::NewTaskAgent) -> Self {
        Self {
            step: agent.step.clone(),
            skills: agent.skills.clone(),
            model: agent.pin.model.clone(),
            effort: agent.pin.effort.clone(),
            brief: agent.brief.clone(),
        }
    }

    fn agent(&self) -> ariadne_store::NewTaskAgent {
        ariadne_store::NewTaskAgent {
            step: self.step.clone(),
            skills: self.skills.clone(),
            pin: ariadne_store::AgentPin {
                model: self.model.clone(),
                effort: self.effort.clone(),
            },
            brief: self.brief.clone(),
        }
    }
}

/// What a revoke of the old copy came to.
pub(crate) enum Revoke {
    /// The revoke never went out: the host is not ready, or names another
    /// worker now.
    Unsent,
    /// The worker answered.
    Answered(RevokeOutcome),
    /// The revoke went out and no answer came back: the worker may have
    /// revoked the copy.
    Unknown,
    /// The worker refused the revoke.
    Refused(String),
    /// Another worker behind the endpoint answered, not the named one.
    OtherWorker(String),
}

/// How a move of a source reference ended.
pub(crate) enum Settled {
    /// The new owner is recorded. `revoked` is false where the old copy is
    /// recorded as revoked, for the follower of its host.
    Moved { task: Box<Task>, revoked: bool },
    /// The move did not happen; the task stays with its worker.
    Ended(String),
    /// The old copy may have been revoked: the move waits for its host.
    Pending,
}

/// Finish or end the move that marks `reference`, by what the revoke of its
/// old copy came to (hosts). The authorization state is the reference's as the
/// mark found it, and no claim crosses the mark.
pub(crate) async fn settle(
    store: &ariadne_store::Store,
    reference: &SourceTaskReference,
    revoke: Revoke,
) -> ApiResult<Settled> {
    let Some(move_id) = reference.moving.clone() else {
        return Ok(Settled::Ended("the move no longer holds the task".into()));
    };
    let plan: Plan = serde_json::from_str(reference.move_plan.as_deref().unwrap_or("null"))
        .map_err(|e| ariadne_store::StoreError::Invalid(e.to_string()))?;
    let host = &reference.host;
    let cached: Option<TaskDto> = serde_json::from_str(&reference.cache).ok();
    let authorized = reference.authorization_revision.is_some()
        || cached
            .as_ref()
            .and_then(|task| task.execution_context.as_ref())
            .is_some_and(|c| c.authorized);
    let ended = match revoke {
        Revoke::Answered(
            RevokeOutcome::Revoked | RevokeOutcome::Newer | RevokeOutcome::Missing,
        ) => {
            return finish_or_end(store, reference, &move_id, plan, true).await;
        }
        // The revoke never went out, and the copy cannot start: the
        // host's follower revokes it when the host answers.
        Revoke::Unsent if !authorized => {
            return finish_or_end(store, reference, &move_id, plan, false).await;
        }
        // The worker may have revoked the copy, or kept a changed one: only
        // its answer decides.
        Revoke::Unknown => return Ok(Settled::Pending),
        // The first revoke of the move can have revoked the copy, so only
        // the named worker ends a move that waits.
        Revoke::OtherWorker(_) if reference.move_waits != 0 => return Ok(Settled::Pending),
        Revoke::Unsent => format!(
            "host {host} does not answer, and its copy of the task can start; move the task \
             when the host answers"
        ),
        Revoke::Answered(RevokeOutcome::Ended) => {
            format!("the task was cancelled on host {host}; read it again")
        }
        Revoke::Answered(RevokeOutcome::Finished) => {
            format!("the task finished on host {host}; read it again")
        }
        Revoke::Answered(RevokeOutcome::Running) => {
            format!("the task started on host {host}; a task with a running agent cannot move")
        }
        Revoke::Answered(RevokeOutcome::Changed) => {
            format!("the task changed on host {host} during the move; read it again")
        }
        Revoke::Refused(reason) | Revoke::OtherWorker(reason) => reason,
    };
    end(store, reference, &move_id, &plan).await?;
    Ok(Settled::Ended(ended))
}

/// End move `move_id` of `reference`: the mark goes, and its draft is due
/// for cancel.
async fn end(
    store: &ariadne_store::Store,
    reference: &SourceTaskReference,
    move_id: &str,
    plan: &Plan,
) -> ApiResult<()> {
    store.end_source_move(&reference.id, move_id).await?;
    if let PlanTarget::Remote {
        host, worker_id, ..
    } = &plan.target
    {
        store
            .abandon_move_draft(&RevokedTaskCopy::new(
                &reference.id,
                host,
                worker_id,
                move_id,
            ))
            .await?;
    }
    Ok(())
}

/// [`finish`], or [`end`] where the swap refuses the task: a cancel, a
/// deleted goal or another change came first. That refusal holds, so the
/// move ends rather than waits.
async fn finish_or_end(
    store: &ariadne_store::Store,
    reference: &SourceTaskReference,
    move_id: &str,
    plan: Plan,
    revoked: bool,
) -> ApiResult<Settled> {
    let draft = match &plan.target {
        PlanTarget::Remote {
            host, worker_id, ..
        } => Some(RevokedTaskCopy::new(
            &reference.id,
            host,
            worker_id,
            move_id,
        )),
        PlanTarget::Local { .. } => None,
    };
    match finish(store, reference, move_id, plan, revoked).await {
        Err(error) if error.status == axum::http::StatusCode::CONFLICT => {
            store.end_source_move(&reference.id, move_id).await?;
            if let Some(draft) = &draft {
                store.abandon_move_draft(draft).await?;
            }
            Ok(Settled::Ended(error.body.error.message))
        }
        settled => settled,
    }
}

async fn finish(
    store: &ariadne_store::Store,
    reference: &SourceTaskReference,
    move_id: &str,
    plan: Plan,
    revoked: bool,
) -> ApiResult<Settled> {
    let task = match plan.target {
        PlanTarget::Local {
            title,
            title_source,
            title_session_id,
            description,
            issue_url,
            branch,
            agents,
            workflow,
            steps,
        } => {
            let here = MoveHere {
                title,
                title_source,
                title_session_id,
                description,
                issue_url,
                branch,
                agents: agents.iter().map(PlanAgent::agent).collect(),
                workflow,
                steps: saved_steps("", &steps)?,
                step: plan.start_step,
            };
            store
                .move_source_task_here(
                    &reference.id,
                    &reference.host,
                    &reference.worker_id,
                    move_id,
                    here,
                    revoked,
                )
                .await?
        }
        PlanTarget::Remote {
            host,
            worker_id,
            cache,
        } => {
            let target = SourceTaskReference {
                host,
                worker_id,
                request: None,
                cache,
                move_id: move_id.into(),
                start_step: plan.start_step,
                moving: None,
                move_plan: None,
                move_waits: 0,
                ..reference.clone()
            };
            store
                .move_source_task(
                    &reference.id,
                    &reference.host,
                    &reference.worker_id,
                    &target,
                    revoked,
                )
                .await?
        }
    };
    Ok(Settled::Moved {
        task: Box::new(task),
        revoked,
    })
}

/// Revoke the old copy that marked `reference` names, through the daemon of
/// its host.
async fn revoke_old(state: &AppState, reference: &SourceTaskReference) -> Revoke {
    let Ok(client) = far_client(state, &reference.host) else {
        return Revoke::Unsent;
    };
    let Ok(protocol) = client
        .get_json::<ariadne_api::tasks::RemoteTaskProtocol>("/v1/remote-tasks/protocol")
        .await
    else {
        return Revoke::Unsent;
    };
    if protocol.daemon_id != reference.worker_id {
        return Revoke::Unsent;
    }
    revoke_for_move(&client, &protocol, reference).await
}

/// Revoke the old copy that marked `reference` names, through `client` to
/// its worker, which `protocol` describes. The revoke names the move, so the
/// same revoke after a lost answer answers the same.
pub(crate) async fn revoke_for_move(
    client: &Client,
    protocol: &ariadne_api::tasks::RemoteTaskProtocol,
    reference: &SourceTaskReference,
) -> Revoke {
    let cached: Option<TaskDto> = serde_json::from_str(&reference.cache).ok();
    let moves = takes_moves(protocol);
    // An older worker cannot record a revoke of a copy it does not hold, so
    // a create of the copy that arrives late would make one.
    if !moves {
        return Revoke::Refused(format!(
            "upgrade Ariadne on host {}: {} is required to move a task off it",
            reference.host,
            ariadne_api::tasks::TASK_MOVES
        ));
    }
    let answer = client
        .post_json::<ariadne_api::tasks::RevokeRemoteTaskResponse, _>(
            &format!("/v1/remote-tasks/{}/revoke", reference.id),
            &ariadne_api::tasks::RevokeRemoteTaskRequest {
                move_id: reference.move_id.clone(),
                by: reference.moving.clone().unwrap_or_default(),
                updated_at: cached.map(|task| task.updated_at),
                force: false,
                worker_id: Some(reference.worker_id.clone()),
            },
        )
        .await;
    match answer {
        // Only the worker that holds the copy answers for it.
        Ok(answer) if answer.worker_id == reference.worker_id => Revoke::Answered(answer.outcome),
        Ok(answer) => Revoke::OtherWorker(format!(
            "host {} answered as worker {}, not as the worker of the task; move the task when \
             its worker answers",
            reference.host, answer.worker_id
        )),
        Err(ariadne_client::ClientError::Api {
            status, message, ..
        }) if status.is_client_error() => {
            let reason = format!(
                "host {} refused to revoke its copy: {message}",
                reference.host
            );
            // A worker answers `409` to a revoke that names another worker.
            if status == axum::http::StatusCode::CONFLICT {
                Revoke::OtherWorker(reason)
            } else {
                Revoke::Refused(reason)
            }
        }
        Err(_) => Revoke::Unknown,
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
fn new_reference(
    task: &Task,
    draft: &Draft,
    start: &Start,
    base_branch: Option<String>,
) -> SourceTaskReference {
    let ts = chrono::Utc::now().to_rfc3339();
    SourceTaskReference {
        id: task.id.clone(),
        goal_id: task.goal_id.clone().unwrap_or_default(),
        repo_id: task.repo_id.clone(),
        base_branch,
        landing: task.landing.clone(),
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
        move_plan: None,
        move_waits: 0,
        ..Default::default()
    }
}

/// Give up the draft of a move or of an approval of a plan (plan-documents)
/// that did not finish: its record makes the host's follower cancel it, and the
/// cancel is tried at once as well.
pub(super) async fn abandon(state: &AppState, copy: &RevokedTaskCopy) {
    if let Err(error) = state.store.abandon_move_draft(copy).await {
        tracing::warn!(task = %copy.task_id, %error, "cannot give up the draft of a task");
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
    if let CopyRevoke::Done(_) = revoke_copy(client, moves, copy, true).await? {
        state.store.remove_revoked_task_copy(copy).await?;
    }
    Ok(())
}
