//! The current workflow agent hands work to an adjacent column.

use super::caller::{CallCtx, call_ctx};
use super::convert::task_dto_of;
use super::error::{ApiError, ApiResult, Json};
use super::{AppState, channel};
use ariadne_api::tasks::{
    ApproveStepRequest, CompleteStepRequest, FailStepRequest, SendBackRequest, TaskDto,
};
use ariadne_core::workflow::StepGate;
use ariadne_core::{Actor, Seat, TaskStatus};
use ariadne_store::{GoalStep, PassedCompletion, Task, failure_target};
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};

use super::tasks::{invalid_merge_commit, valid_merge_commit};

pub(super) async fn current_agent(state: &AppState, ctx: &CallCtx, task: &Task) -> ApiResult<()> {
    let refused = || ApiError::forbidden("only the current column's agent can make this call");
    let session = ctx.session.as_ref().ok_or_else(refused)?;
    if session.seat() != Some(Seat::Agent) || session.task_id.as_deref() != Some(&task.id) {
        return Err(refused());
    }
    let agent_id = session.task_agent_id.as_deref().ok_or_else(refused)?;
    // The agent of the current column, or of the column it runs in the
    // session of (workflows). A task with no workflow has no column, and its
    // one agent works it whole.
    match state.store.current_column_agent(task).await? {
        Some(current) if current.id == agent_id => Ok(()),
        _ => Err(refused()),
    }
}

fn gate_failed(message: impl Into<String>) -> ApiError {
    ApiError::new(StatusCode::CONFLICT, "step_gate_failed", message)
}

/// Check the gate of `step` that comes before an approval, as a completion with
/// `merge_commit` and `no_change` passes it (workflows, "Second gate of a step
/// with the approved gate").
///
/// The answer is the merge commit that a `merged` or `request-merged` gate
/// verified, carried to wherever the task finishes rather than only to the step
/// that verified it: a merge or a request column before the last would otherwise
/// drop it on the way there, and the finished task's diff route has no branch
/// left for cleanup to leave it to read instead.
async fn check_gate(
    state: &AppState,
    task: &Task,
    step: &GoalStep,
    merge_commit: Option<&str>,
    no_change: bool,
) -> ApiResult<Option<String>> {
    step.gates()
        .map_err(|_| gate_failed("the stored column has an invalid gate"))?;
    let gate = task.gate_of(step);
    let repo = state.store.get_repository(&task.repo_id).await?;
    let path = std::path::Path::new(&repo.path);
    let git = &state.launcher.git;
    let mut verified_merge_commit = None;
    match gate {
        // A task whose work is on the base already has nothing to commit,
        // push or merge: every gate then asks that the branch hold nothing
        // past the base, which a later column judges again.
        Some(_) if no_change => {
            let worktree = task
                .worktree_path
                .as_deref()
                .ok_or_else(|| gate_failed("the task has no worktree"))?;
            let base = channel::task_base(state, &repo, task).await?;
            if !git
                .nothing_past_base(path, std::path::Path::new(worktree), &base, &task.branch)
                .await
                .map_err(|_| gate_failed("the gate could not inspect the task branch"))?
            {
                return Err(gate_failed(
                    "`no_change` needs a clean worktree and no commit past the base; \
                     complete without it to land the commits",
                ));
            }
        }
        Some(StepGate::Committed) => {
            let worktree = task
                .worktree_path
                .as_deref()
                .ok_or_else(|| gate_failed("the task has no worktree"))?;
            let base = channel::task_base(state, &repo, task).await?;
            if !git
                .committed_clean(path, std::path::Path::new(worktree), &base, &task.branch)
                .await
                .map_err(|_| gate_failed("the commit gate could not inspect the task branch"))?
            {
                return Err(gate_failed(
                    "commit the task change and leave the worktree clean, \
                     or complete with `no_change` where the work is on the base already",
                ));
            }
        }
        Some(StepGate::Pushed) => {
            let remote = repo.forge.as_ref().map_or("origin", |f| f.remote.as_str());
            if !git
                .remote_has_branch_tip(path, remote, &task.branch)
                .await
                .map_err(|_| gate_failed("the push gate could not read the remote branch"))?
            {
                return Err(gate_failed("push the task branch tip to the remote"));
            }
        }
        Some(StepGate::Merged) => {
            let sha = merge_commit
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| gate_failed("provide the merge commit on the base branch"))?;
            let branch = state.store.task_base_branch(task).await?;
            let goal = state.store.task_goal(task).await?;
            let remote = match repo.forge.as_ref() {
                Some(forge) => Some(forge.remote.as_str()),
                None if goal.base_branch.is_some()
                    && state.launcher.uses_worker_base(task, &goal).await? =>
                {
                    Some("origin")
                }
                None => None,
            };
            let base = match remote {
                Some(remote) => {
                    if let Err(error) = git.fetch_branch(path, remote, &branch).await {
                        tracing::warn!(
                            task = %task.id,
                            %remote,
                            base = %branch,
                            %error,
                            "merge gate could not fetch the remote base; checking its current ref"
                        );
                    }
                    format!("refs/remotes/{remote}/{branch}")
                }
                None => branch.clone(),
            };
            if !git.is_ancestor(path, sha, &base).await.unwrap_or(false)
                || !git
                    .is_ancestor(path, &task.branch, &base)
                    .await
                    .unwrap_or(false)
            {
                let fix = remote.map_or_else(
                    || format!("push HEAD:{branch} to the base branch and try again"),
                    |remote| format!("push HEAD:{branch} to {remote} and try again"),
                );
                return Err(gate_failed(fix));
            }
            verified_merge_commit = Some(sha.to_string());
        }
        Some(StepGate::RequestMerged) => {
            let url = task
                .pr_url
                .as_deref()
                .ok_or_else(|| gate_failed("open the task request before completing this step"))?;
            let pull = channel::request(state, task, url)
                .await
                .map_err(|_| gate_failed("the request gate could not read the forge"))?;
            if pull.state != "merged" {
                return Err(gate_failed("the task request must be merged"));
            }
            verified_merge_commit = Some(pull.merge_sha.unwrap_or(pull.head_sha));
        }
        Some(StepGate::Landed) => unreachable!("the landing of the task named the gate"),
        Some(StepGate::Approved) => unreachable!("the approval is no gate of the completion"),
        None => {}
    }
    Ok(verified_merge_commit)
}

#[utoipa::path(post, path = "/v1/tasks/{id}/step/complete", tag = "tasks",
    request_body = CompleteStepRequest,
    params(("id" = String, Path, description = "task id")),
    responses((status = 200, body = TaskDto), (status = 403), (status = 409, description = "step_gate_failed")))]
pub(super) async fn complete(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<CompleteStepRequest>,
) -> ApiResult<Json<TaskDto>> {
    let ctx = call_ctx(&state.store, &headers).await?;
    let task = state.store.get_task(&id).await?;
    current_agent(&state, &ctx, &task).await?;
    working(&task, &req.reason)?;
    if let Some(sha) = req.merge_commit.as_deref()
        && !valid_merge_commit(sha)
    {
        return Err(invalid_merge_commit(sha));
    }
    let steps = state.store.task_steps(&task).await?;
    // With no workflow there is no column and no gate: the call ends the task.
    if steps.is_empty() {
        let task = state
            .store
            .end_step(
                &id,
                None,
                TaskStatus::Finished,
                &req.reason,
                req.merge_commit.as_deref(),
            )
            .await?;
        state.notify_scheduler(&id);
        return Ok(Json(task_dto_of(&state.store, task).await?));
    }
    let at = steps
        .iter()
        .position(|s| Some(&s.id) == task.step.as_ref())
        .ok_or_else(|| ApiError::conflict("the task has no current column"))?;
    let step = &steps[at];
    let merge_commit = req.merge_commit.as_deref();
    let verified_merge_commit =
        check_gate(&state, &task, step, merge_commit, req.no_change).await?;
    if step.needs_approval() {
        let passed = PassedCompletion {
            no_change: req.no_change,
            merge_commit: req.merge_commit,
        };
        let task = state
            .store
            .wait_for_approval(&id, &step.id, &req.reason, &passed)
            .await?;
        state.notify_scheduler(&id);
        return Ok(Json(task_dto_of(&state.store, task).await?));
    }
    let task = if let Some(next) = steps.get(at + 1) {
        state
            .store
            .move_step(
                &id,
                &next.id,
                Actor::Agent,
                &req.reason,
                verified_merge_commit.as_deref(),
            )
            .await?
    } else {
        state
            .store
            .end_step(
                &id,
                Some(&steps[at].id),
                TaskStatus::Finished,
                &req.reason,
                verified_merge_commit
                    .as_deref()
                    .or(req.merge_commit.as_deref()),
            )
            .await?
    };
    state.notify_scheduler(&id);
    Ok(Json(task_dto_of(&state.store, task).await?))
}

#[utoipa::path(post, path = "/v1/tasks/{id}/step/fail", tag = "tasks",
    request_body = FailStepRequest,
    params(("id" = String, Path, description = "task id")),
    responses((status = 200, body = TaskDto), (status = 403), (status = 409)))]
pub(super) async fn fail(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<FailStepRequest>,
) -> ApiResult<Json<TaskDto>> {
    let ctx = call_ctx(&state.store, &headers).await?;
    let task = state.store.get_task(&id).await?;
    current_agent(&state, &ctx, &task).await?;
    working(&task, &req.reason)?;
    let steps = state.store.task_steps(&task).await?;
    if steps.is_empty() {
        let task = state
            .store
            .end_step(&id, None, TaskStatus::Failed, &req.reason, None)
            .await?;
        state.notify_scheduler(&id);
        return Ok(Json(task_dto_of(&state.store, task).await?));
    }
    let at = steps
        .iter()
        .position(|s| Some(&s.id) == task.step.as_ref())
        .ok_or_else(|| ApiError::conflict("the task has no current column"))?;
    let task = match failure_target(&steps, at) {
        None => {
            state
                .store
                .end_step(
                    &id,
                    Some(&steps[at].id),
                    TaskStatus::Failed,
                    &req.reason,
                    None,
                )
                .await?
        }
        Some(target) => {
            state
                .store
                .move_step(&id, &target.id, Actor::Agent, &req.reason, None)
                .await?
        }
    };
    state.notify_scheduler(&id);
    Ok(Json(task_dto_of(&state.store, task).await?))
}

/// The user approves the step that the task waits on. Its second gate is
/// checked again first, and a refusal leaves the task waiting.
#[utoipa::path(post, path = "/v1/tasks/{id}/approve", tag = "tasks",
    operation_id = "approve_step",
    request_body = Option<ApproveStepRequest>,
    params(("id" = String, Path, description = "task id")),
    responses((status = 200, body = TaskDto), (status = 403),
        (status = 409, description = "the task waits for no approval, or step_gate_failed")))]
pub(super) async fn approve(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    req: Option<Json<ApproveStepRequest>>,
) -> ApiResult<Json<TaskDto>> {
    only_the_user(&headers)?;
    let note = req.and_then(|Json(req)| req.note);
    let note = note.as_deref().map(str::trim).filter(|n| !n.is_empty());
    let task = state.store.get_task(&id).await?;
    let (completion, passed) = state.store.passed_completion(&id).await?;
    let steps = state.store.task_steps(&task).await?;
    let step = steps
        .iter()
        .find(|s| Some(&s.id) == task.step.as_ref())
        .ok_or_else(|| ApiError::conflict("the task has no current column"))?;
    let merge_commit = passed.merge_commit.as_deref();
    check_gate(&state, &task, step, merge_commit, passed.no_change).await?;
    let task = state
        .store
        .approve_step(&id, &completion.id, merge_commit, note)
        .await?;
    state.notify_scheduler(&id);
    Ok(Json(task_dto_of(&state.store, task).await?))
}

/// The user sends back the step that the task waits on, with a note for the
/// agent that gets the work.
#[utoipa::path(post, path = "/v1/tasks/{id}/send-back", tag = "tasks",
    operation_id = "send_step_back",
    request_body = SendBackRequest,
    params(("id" = String, Path, description = "task id")),
    responses((status = 200, body = TaskDto), (status = 400), (status = 403), (status = 409)))]
pub(super) async fn send_back(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    req: Option<Json<SendBackRequest>>,
) -> ApiResult<Json<TaskDto>> {
    only_the_user(&headers)?;
    let note = req.map(|Json(req)| req.note).unwrap_or_default();
    let note = note.trim();
    if note.is_empty() {
        return Err(ApiError::bad_request("a send back needs a `note`"));
    }
    let task = state.store.send_step_back(&id, note).await?;
    state.notify_scheduler(&id);
    Ok(Json(task_dto_of(&state.store, task).await?))
}

/// Refuse an agent session, whatever its seat (workflows, "Caller of an
/// approval").
pub(super) fn only_the_user(headers: &HeaderMap) -> ApiResult<()> {
    if headers.contains_key(ariadne_api::SESSION_HEADER) {
        return Err(ApiError::forbidden(
            "only the user approves a step or sends it back",
        ));
    }
    Ok(())
}

/// Why an agent's call is refused while its task waits for the user.
pub(super) const WAITS: &str = "the task waits for the approval of the user";

fn working(task: &Task, reason: &str) -> ApiResult<()> {
    if task.status() != TaskStatus::InProgress {
        return Err(ApiError::conflict("the task must be in progress"));
    }
    if task.waits_for_approval() {
        return Err(ApiError::conflict(WAITS));
    }
    if reason.trim().is_empty() {
        return Err(ApiError::bad_request("a step call needs a reason"));
    }
    Ok(())
}
