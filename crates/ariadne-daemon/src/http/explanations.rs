//! Explanations of a change (044): the start of one, the read of the
//! newest, and the submission that ends it.

use std::collections::HashSet;
use std::path::PathBuf;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};

use ariadne_api::browse::DiffQuery;
use ariadne_api::explanations::{AnchorDto, ExplanationDto, StepDto, SubmitExplanationRequest};
use ariadne_core::Seat;
use ariadne_store::{
    AgentPin, Explanation, ExplanationSubject, NewExplanation, PullRequest, SessionFilter,
    StoreError, Task,
};

use super::AppState;
use super::browse::{Subject, task_subject};
use super::caller::call_ctx;
use super::channel::unresolved;
use super::convert::explanation_dto;
use super::error::{ApiError, ApiResult, Json};
use super::pull_requests::{change_base, held_base, proven_base, read_held, readable_head};
use crate::agents::prompts;
use crate::gitwt::{EMPTY_TREE, path_bytes};

/// Start an explanation of the task's change: a fresh explainer session in
/// the task's worktree, or in one cut at the head of the change, on the pin
/// of the task's first column.
#[utoipa::path(post, path = "/v1/tasks/{id}/explanations", tag = "explanations",
    params(("id" = String, Path, description = "task id")),
    responses((status = 202, body = ExplanationDto), (status = 403), (status = 404),
        (status = 409, description = "one runs already, there is no change or model, its range is not known, or no worktree can be cut")))]
pub(super) async fn start_of_task(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<(StatusCode, Json<ExplanationDto>)> {
    only_the_user(&state, &headers).await?;
    let task = state.store.get_task(&id).await?;
    let change = task_subject(&state, &id, true)
        .await
        .map_err(|e| match e.status {
            StatusCode::BAD_GATEWAY => refused(e),
            _ => e,
        })?;
    let pin = first_column_pin(&state, &task)
        .await?
        .ok_or_else(|| no_model("the task has no agent on its first column"))?;
    // The task of an operation on a request takes its title and its
    // description from the forge.
    let (title, about) = match state.store.task_pull_request(&id).await? {
        Some(_) => (
            prompts::fence(&task.title),
            prompts::fence(&task.description),
        ),
        None => (task.title.clone(), task.description.clone()),
    };
    start(
        &state,
        ExplanationSubject::Task(task.id.clone()),
        change,
        task_worktree(&task),
        pin,
        &title,
        &about,
    )
    .await
}

/// Start an explanation of the request's change: a fresh explainer session
/// in the worktree of its reviewer, or of the task that opened it, or in one
/// cut at the head of the request.
#[utoipa::path(post, path = "/v1/pull-requests/{id}/explanations", tag = "explanations",
    params(("id" = String, Path, description = "pull request id")),
    responses((status = 202, body = ExplanationDto), (status = 403), (status = 404),
        (status = 409, description = "one runs already, there is no model, or no worktree can be cut"), (status = 502)))]
pub(super) async fn start_of_pull_request(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<(StatusCode, Json<ExplanationDto>)> {
    only_the_user(&state, &headers).await?;
    let row = state.store.get_pull_request(&id).await?;
    let pull = read_held(&state, row.clone()).await?;
    let origin = match &pull.origin_task_id {
        Some(task_id) => match state.store.get_task(task_id).await {
            Ok(task) => Some(task),
            Err(StoreError::NotFound { .. }) => None,
            Err(e) => return Err(e.into()),
        },
        None => None,
    };
    let pin = pull_request_pin(&state, &pull, origin.as_ref()).await?;
    let on_disk = [
        state.launcher.pull_request_worktree(&pull.id),
        origin.as_ref().and_then(task_worktree),
    ];
    let mut found = None;
    for dir in on_disk.into_iter().flatten() {
        if let Some(head) = readable_head(&state, &dir).await {
            found = Some((dir, head));
            break;
        }
    }
    let repo = state.store.get_repository(&pull.repository_id).await?;
    let dir = PathBuf::from(&repo.path);
    let (worktree, base, head) = match found {
        Some((worktree, head)) => {
            let base = change_base(&state, &dir, &pull).await?;
            (Some(worktree), base, head)
        }
        None => {
            state
                .launcher
                .fetch_request_head(&pull, &repo)
                .await
                .map_err(no_cut)?;
            // Bring the base current, and with it the merge of a merged
            // request. A failed fetch leaves what the repository holds.
            change_base(&state, &dir, &pull).await.ok();
            let base = held_base(&state, &dir, &row, Some(&pull)).await;
            (None, base.map_err(refused)?, pull.head_sha.clone())
        }
    };
    let base = proven_base(&state, &dir, &row, &base, &head)
        .await
        .map_err(refused)?;
    let change = Subject { dir, base, head };
    let about = [prompts::fence(&pull.url), prompts::fence(&pull.body)]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");
    start(
        &state,
        ExplanationSubject::PullRequest(pull.id),
        change,
        worktree,
        pin,
        &prompts::fence(&pull.title),
        &about,
    )
    .await
}

/// The newest explanation of the task's change.
#[utoipa::path(get, path = "/v1/tasks/{id}/explanation", tag = "explanations",
    params(("id" = String, Path, description = "task id")),
    responses((status = 200, body = ExplanationDto), (status = 404)))]
pub(super) async fn of_task(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Json<ExplanationDto>> {
    state.store.get_task(&id).await?;
    newest(&state, ExplanationSubject::Task(id)).await
}

/// The newest explanation of the request's change.
#[utoipa::path(get, path = "/v1/pull-requests/{id}/explanation", tag = "explanations",
    params(("id" = String, Path, description = "pull request id")),
    responses((status = 200, body = ExplanationDto), (status = 404)))]
pub(super) async fn of_pull_request(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Json<ExplanationDto>> {
    state.store.get_pull_request(&id).await?;
    newest(&state, ExplanationSubject::PullRequest(id)).await
}

/// Submit the walkthrough, once, from the explanation's own session. The
/// session ends after the turn.
#[utoipa::path(put, path = "/v1/explanations/{id}", tag = "explanations",
    params(("id" = String, Path, description = "explanation id")),
    request_body = SubmitExplanationRequest,
    responses((status = 200, body = ExplanationDto),
        (status = 400, description = "no step, or anchors off the change, each one named"),
        (status = 403), (status = 404), (status = 409, description = "the explanation does not run")))]
pub(super) async fn submit(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<SubmitExplanationRequest>,
) -> ApiResult<Json<ExplanationDto>> {
    let explanation = state.store.get_explanation(&id).await?;
    let caller = call_ctx(&state.store, &headers).await?.session;
    if caller.is_none_or(|session| session.id != explanation.session_id) {
        return Err(ApiError::forbidden(format!(
            "only session {} submits explanation {id}",
            explanation.session_id
        )));
    }
    if !explanation.is_running() {
        return Err(ApiError::conflict(format!(
            "the explanation is {}, and takes no steps",
            explanation.status
        )));
    }
    check_steps(&state, &explanation, &req.steps).await?;
    let steps = serde_json::to_value(&req.steps).map_err(unresolved)?;
    let done = state.store.finish_explanation(&id, &steps).await?;
    state
        .launcher
        .kill_session_after_turn(&done.session_id, None)
        .await;
    Ok(Json(explanation_dto(done)))
}

/// The diff an explainer reads: of the two commits its explanation started
/// on, whatever was committed since. `None` for every other caller.
pub(super) async fn pinned_diff(
    state: &AppState,
    headers: &HeaderMap,
    subject: &ExplanationSubject,
    query: &DiffQuery,
) -> ApiResult<Option<String>> {
    let Some(session) = call_ctx(&state.store, headers).await?.session else {
        return Ok(None);
    };
    if session.seat() != Some(Seat::Explainer) {
        return Ok(None);
    }
    let explanation = state
        .store
        .explanation_of_session(&session.id)
        .await?
        .filter(|explanation| explanation.subject() == *subject)
        .ok_or_else(|| {
            ApiError::forbidden(format!("session {} explains another change", session.id))
        })?;
    let change = Subject {
        dir: checkout_of(state, &explanation).await?,
        base: explanation.base_sha,
        head: explanation.head_sha,
    };
    change.diff(state, query).await.map(Some)
}

/// Refuse the start of an explanation to every session. A task on another host
/// is checked on its source, since the worker sees no caller (044).
pub(super) async fn only_the_user(state: &AppState, headers: &HeaderMap) -> ApiResult<()> {
    match call_ctx(&state.store, headers).await?.session {
        Some(_) => Err(ApiError::forbidden("only the user starts an explanation")),
        None => Ok(()),
    }
}

/// A start with no range to pin is refused as every other one is.
fn refused(e: ApiError) -> ApiError {
    ApiError::conflict(e.body.error.message)
}

fn no_cut(e: anyhow::Error) -> ApiError {
    ApiError::conflict(format!(
        "cannot cut a worktree to read the change in: {e:#}"
    ))
}

/// Start the explainer in `worktree`, or, with none, in one cut at the head
/// of the change: the explanation's own, which no task or request row names.
/// A start that fails leaves no cut.
async fn start(
    state: &AppState,
    subject: ExplanationSubject,
    change: Subject,
    worktree: Option<PathBuf>,
    pin: AgentPin,
    title: &str,
    about: &str,
) -> ApiResult<(StatusCode, Json<ExplanationDto>)> {
    let Some(worktree) = worktree else {
        let cut = state
            .launcher
            .cut_explanation_worktree(&change.dir, &change.head)
            .await
            .map_err(no_cut)?;
        let started = start_in(state, subject, change, cut.clone(), pin, title, about).await;
        if started.is_err() {
            state.launcher.remove_explanation_cut(&cut).await;
        }
        return started;
    };
    start_in(state, subject, change, worktree, pin, title, about).await
}

async fn start_in(
    state: &AppState,
    subject: ExplanationSubject,
    change: Subject,
    worktree: PathBuf,
    pin: AgentPin,
    title: &str,
    about: &str,
) -> ApiResult<(StatusCode, Json<ExplanationDto>)> {
    let base_sha = state
        .launcher
        .git
        .merge_base(&change.dir, &change.base, &change.head)
        .await
        .unwrap_or_else(|| EMPTY_TREE.to_string());
    let worktree = worktree.display().to_string();
    let briefing = prompts::explainer_briefing(title, about, &worktree, &base_sha, &change.head);
    let explanation = state
        .launcher
        .spawn_explainer(
            NewExplanation {
                subject,
                base_sha,
                head_sha: change.head,
                pin,
                worktree_path: worktree,
            },
            briefing,
        )
        .await
        .map_err(|e| match e.downcast::<StoreError>() {
            Ok(store) => store.into(),
            Err(other) => ApiError::conflict(format!("{other:#}")),
        })?;
    Ok((StatusCode::ACCEPTED, Json(explanation_dto(explanation))))
}

async fn newest(state: &AppState, subject: ExplanationSubject) -> ApiResult<Json<ExplanationDto>> {
    match state.store.latest_explanation(&subject).await? {
        Some(explanation) => Ok(Json(explanation_dto(explanation))),
        None => Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "the change has no explanation",
        )),
    }
}

/// The task's worktree, where it is still on disk.
fn task_worktree(task: &Task) -> Option<PathBuf> {
    task.worktree_path
        .as_deref()
        .map(PathBuf::from)
        .filter(|path| path.is_dir())
}

fn no_model(why: &str) -> ApiError {
    ApiError::conflict(format!("{why}, so there is no model to explain with"))
}

/// The pin of the agent on the task's first column. The agents are listed
/// as they were staffed, so the column is read off the workflow.
async fn first_column_pin(state: &AppState, task: &Task) -> ApiResult<Option<AgentPin>> {
    let steps = state.store.task_steps(task).await?;
    let agents = state.store.list_task_agents(&task.id).await?;
    let first = match steps.first() {
        Some(step) => agents.into_iter().find(|agent| agent.step == step.id),
        None => agents.into_iter().next(),
    };
    Ok(first.map(|agent| AgentPin {
        model: agent.model,
        effort: agent.effort,
    }))
}

/// The pin of the task that opened the request, or, with none, the pin of
/// the request's review: the one asked, else the one its last review ran on.
async fn pull_request_pin(
    state: &AppState,
    pull: &PullRequest,
    origin: Option<&Task>,
) -> ApiResult<AgentPin> {
    if let Some(task) = origin {
        return first_column_pin(state, task)
            .await?
            .ok_or_else(|| no_model("the task of the request has no agent on its first column"));
    }
    match pull.review_model.as_deref().filter(|m| !m.is_empty()) {
        Some(model) => Ok(AgentPin {
            model: model.to_string(),
            effort: pull.review_effort.clone(),
        }),
        None => state
            .store
            .list_sessions(SessionFilter {
                pull_request_id: Some(pull.id.clone()),
                ..Default::default()
            })
            .await?
            .into_iter()
            .rfind(|session| session.seat() == Some(Seat::Reviewer))
            .map(|session| AgentPin {
                model: session.model,
                effort: session.effort,
            })
            .ok_or_else(|| no_model("the request has no task and no review")),
    }
}

/// The checkout that holds both commits of the explanation: the
/// repository's own, which outlives every worktree cut from it.
async fn checkout_of(state: &AppState, explanation: &Explanation) -> ApiResult<PathBuf> {
    let repo_id = match explanation.subject() {
        ExplanationSubject::Task(id) => state.store.get_task(&id).await?.repo_id,
        ExplanationSubject::PullRequest(id) => {
            state.store.get_pull_request(&id).await?.repository_id
        }
    };
    Ok(PathBuf::from(
        state.store.get_repository(&repo_id).await?.path,
    ))
}

/// Refuse a walkthrough with no step, and one with anchors off the change,
/// each named with what is wrong with it.
async fn check_steps(
    state: &AppState,
    explanation: &Explanation,
    steps: &[StepDto],
) -> ApiResult<()> {
    if steps.is_empty() {
        return Err(ApiError::bad_request("a walkthrough has at least one step"));
    }
    let checkout = checkout_of(state, explanation).await?;
    let changed: HashSet<Vec<u8>> = state
        .launcher
        .git
        .changed_paths(&checkout, &explanation.base_sha, &explanation.head_sha)
        .await
        .map_err(unresolved)?
        .into_iter()
        .flat_map(|change| [Some(change.path), change.from_path])
        .flatten()
        .map(|path| path_bytes(&path))
        .collect();
    let mut wrong = Vec::new();
    for (index, step) in steps.iter().enumerate() {
        for anchor in &step.anchors {
            // A quoted name is read both ways: as git quotes it, and as it is.
            let known = changed.contains(&path_bytes(&anchor.path))
                || changed.contains(anchor.path.as_bytes());
            let why = match anchor {
                _ if !known => "the path is not in the change",
                AnchorDto {
                    start_line,
                    end_line,
                    ..
                } if *start_line == 0 || end_line < start_line => "the lines are no range from 1",
                _ => continue,
            };
            wrong.push(format!(
                "step {}, {}:{}-{}: {why}",
                index + 1,
                anchor.path,
                anchor.start_line,
                anchor.end_line
            ));
        }
    }
    if wrong.is_empty() {
        return Ok(());
    }
    Err(ApiError::bad_request(format!(
        "correct these anchors, then submit again:\n{}",
        wrong.join("\n")
    )))
}
