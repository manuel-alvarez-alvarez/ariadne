//! Explanations of a change (explanations): the start of one, the read of the
//! one asked last, and the submission that ends it.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::LazyLock;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use tokio::sync::OwnedMutexGuard;

use ariadne_api::browse::DiffQuery;
use ariadne_api::explanations::{
    AnchorDto, ExplanationDto, StartExplanationRequest, StepDto, SubmitExplanationRequest,
};
use ariadne_core::Seat;
use ariadne_store::{AgentPin, Explanation, ExplanationSubject, NewExplanation, StoreError, Task};

use super::AppState;
use super::browse::{Subject, task_subject};
use super::caller::call_ctx;
use super::channel::unresolved;
use super::convert::explanation_dto;
use super::error::{ApiError, ApiResult, Json};
use super::pins;
use super::pull_requests::{change_base, held_base, proven_base, read_held, readable_head};
use crate::agents::prompts;
use crate::gitwt::{EMPTY_TREE, path_bytes};
use crate::keyed_lock::KeyedLocks;
use crate::launcher::PinRefused;

/// Held over a start, from the read of what is kept to the row of the new
/// session.
static STARTS: LazyLock<KeyedLocks<ExplanationSubject>> = LazyLock::new(KeyedLocks::default);

/// Start an explanation of the task's change: a fresh explainer session in
/// the task's worktree, or in one cut at the head of the change, on the model
/// of the body. A kept explanation of the same change, model and effort is
/// answered instead, with no session.
#[utoipa::path(post, path = "/v1/tasks/{id}/explanations", tag = "explanations",
    params(("id" = String, Path, description = "task id")),
    request_body = StartExplanationRequest,
    responses((status = 200, body = ExplanationDto, description = "a kept explanation of the same change, model and effort"),
        (status = 202, body = ExplanationDto, description = "the explainer started"),
        (status = 400, description = "an empty model, or a model or an effort the host or its agent cannot run"),
        (status = 422, description = "a body with no model"),
        (status = 403), (status = 404),
        (status = 409, description = "one runs already, there is no change, its range is not known, no worktree can be cut, or the agent does not start")))]
pub(super) async fn start_of_task(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<StartExplanationRequest>,
) -> ApiResult<(StatusCode, Json<ExplanationDto>)> {
    only_the_user(&state, &headers).await?;
    let task = state.store.get_task(&id).await?;
    let pin = picked(&state, &req).await?;
    let change = task_subject(&state, &id, true)
        .await
        .map_err(|e| match e.status {
            StatusCode::BAD_GATEWAY => refused(e),
            _ => e,
        })?;
    // The task of an operation on a request takes its title and its
    // description from the forge.
    let (title, about) = match state.store.task_pull_request(&id).await? {
        Some(_) => (
            prompts::fence(&task.title),
            prompts::fence(&task.description),
        ),
        None => (prompts::task_title(&task), prompts::task_description(&task)),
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
/// cut at the head of the request, on the model of the body. A kept
/// explanation of the same change, model and effort is answered instead, with
/// no session.
#[utoipa::path(post, path = "/v1/pull-requests/{id}/explanations", tag = "explanations",
    params(("id" = String, Path, description = "pull request id")),
    request_body = StartExplanationRequest,
    responses((status = 200, body = ExplanationDto, description = "a kept explanation of the same change, model and effort"),
        (status = 202, body = ExplanationDto, description = "the explainer started"),
        (status = 400, description = "an empty model, or a model or an effort the host or its agent cannot run"),
        (status = 422, description = "a body with no model"),
        (status = 403), (status = 404),
        (status = 409, description = "one runs already, no worktree can be cut, or the agent does not start"), (status = 502)))]
pub(super) async fn start_of_pull_request(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<StartExplanationRequest>,
) -> ApiResult<(StatusCode, Json<ExplanationDto>)> {
    only_the_user(&state, &headers).await?;
    let row = state.store.get_pull_request(&id).await?;
    let pin = picked(&state, &req).await?;
    let pull = read_held(&state, row.clone()).await?;
    let origin = match &pull.origin_task_id {
        Some(task_id) => match state.store.get_task(task_id).await {
            Ok(task) => Some(task),
            Err(StoreError::NotFound { .. }) => None,
            Err(e) => return Err(e.into()),
        },
        None => None,
    };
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

/// The explanation of the task's change that the user asked for last.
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

/// The explanation of the request's change that the user asked for last.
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
/// is checked on its source, since the worker sees no caller (explanations).
pub(super) async fn only_the_user(state: &AppState, headers: &HeaderMap) -> ApiResult<()> {
    match call_ctx(&state.store, headers).await?.session {
        Some(_) => Err(ApiError::forbidden("only the user starts an explanation")),
        None => Ok(()),
    }
}

/// The pin the user picked, refused where this host cannot run it.
async fn picked(state: &AppState, req: &StartExplanationRequest) -> ApiResult<AgentPin> {
    pins::chosen(
        &state.store,
        &state.agent_registry,
        Some(&req.model),
        req.effort.as_deref(),
    )
    .await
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

/// Answer the kept explanation of the change on `pin`, else start the
/// explainer in `worktree`, or, with none, in one cut at the head
/// of the change: the explanation's own, which no task or request row names.
/// A start that fails leaves no cut.
///
/// Starts of one subject take turns, so where the first of two starts an
/// explainer, the second finds it running and cuts nothing.
///
/// The start runs to its end in a task of its own: a caller that hangs up
/// cannot stop the wait for the agent, nor what ends an agent that is not
/// ready and removes its cut.
async fn start(
    state: &AppState,
    subject: ExplanationSubject,
    change: Subject,
    worktree: Option<PathBuf>,
    pin: AgentPin,
    title: &str,
    about: &str,
) -> ApiResult<(StatusCode, Json<ExplanationDto>)> {
    let (state, title, about) = (state.clone(), title.to_string(), about.to_string());
    let run =
        async move { start_or_keep(&state, subject, change, worktree, pin, &title, &about).await };
    tokio::spawn(run)
        .await
        .map_err(|error| StoreError::Invalid(error.to_string()))?
}

async fn start_or_keep(
    state: &AppState,
    subject: ExplanationSubject,
    change: Subject,
    worktree: Option<PathBuf>,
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
    let turn = STARTS.lock(subject.clone()).await;
    if let Some(kept) = state
        .store
        .ask_kept_explanation(&subject, &pin, &base_sha, &change.head)
        .await?
    {
        return Ok((StatusCode::OK, Json(explanation_dto(kept))));
    }
    let new = |worktree: &std::path::Path| NewExplanation {
        subject,
        base_sha,
        head_sha: change.head.clone(),
        pin,
        worktree_path: worktree.display().to_string(),
    };
    let Some(worktree) = worktree else {
        let cut = state
            .launcher
            .cut_explanation_worktree(&change.dir, &change.head)
            .await
            .map_err(no_cut)?;
        let started = start_in(state, new(&cut), title, about, turn).await;
        if started.is_err() {
            state.launcher.remove_explanation_cut(&cut).await;
        }
        return started;
    };
    start_in(state, new(&worktree), title, about, turn).await
}

async fn start_in(
    state: &AppState,
    new: NewExplanation,
    title: &str,
    about: &str,
    turn: OwnedMutexGuard<()>,
) -> ApiResult<(StatusCode, Json<ExplanationDto>)> {
    let briefing = prompts::explainer_briefing(
        title,
        about,
        &new.worktree_path,
        &new.base_sha,
        &new.head_sha,
    );
    let not_started = |e: anyhow::Error| match e.downcast::<StoreError>() {
        Ok(store) => store.into(),
        Err(other) if other.is::<PinRefused>() => ApiError::bad_request(other.to_string()),
        Err(other) => ApiError::conflict(format!("{other:#}")),
    };
    let started = state
        .launcher
        .spawn_explainer(new, briefing)
        .await
        .map_err(not_started)?;
    // The explanation is stored as running: another start is refused by that,
    // and need not wait for this agent.
    drop(turn);
    let explanation = state
        .launcher
        .explainer_ready(started)
        .await
        .map_err(not_started)?;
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
