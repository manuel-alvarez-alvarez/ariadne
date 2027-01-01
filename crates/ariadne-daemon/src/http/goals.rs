//! Goal endpoints.

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use serde::Deserialize;
use utoipa::IntoParams;

use ariadne_api::goals::{CompleteGoalRequest, CreateGoalRequest, GoalDto, SetTitleRequest};
use ariadne_core::GoalStatus;
use ariadne_store::{Goal, NewGoal, SessionFilter, Task};

use super::AppState;
use super::caller::call_ctx;
use super::convert::{goal_dto_of, goal_dtos_of};
use super::error::{ApiError, ApiResult, Json};
use super::pins;
use super::repositories::{take_base, valid_base};

#[derive(Debug, Default, Deserialize, IntoParams)]
pub(super) struct GoalListQuery {
    /// Filter by status: one status, or several comma-separated
    /// (`status=active,completed`), matching goals in any of them.
    #[param(value_type = Option<String>, example = "active,completed")]
    pub status: Option<String>,
}

/// A goal with the repository it references and what its agents have
/// spent, which is how every one of these endpoints answers.
async fn to_dto(state: &AppState, goal: Goal) -> ApiResult<Json<GoalDto>> {
    Ok(Json(goal_dto_of(&state.store, goal).await?))
}

impl GoalListQuery {
    /// The requested statuses; empty means "every goal". An unknown value is
    /// a 400, the same as a single unparseable status was.
    fn statuses(&self) -> Result<Vec<GoalStatus>, ApiError> {
        let Some(raw) = &self.status else {
            return Ok(Vec::new());
        };
        raw.split(',')
            .map(|s| s.parse::<GoalStatus>().map_err(ApiError::bad_request))
            .collect()
    }
}

/// Create a goal in a registered repository. The scheduler starts its
/// orchestrator unless the goal is linked. The workflow is the one the
/// request names, or the repository's default.
#[utoipa::path(post, path = "/v1/goals", tag = "goals",
    request_body = CreateGoalRequest,
    responses(
        (status = 201, body = GoalDto),
        (status = 200, body = GoalDto,
            description = "the oldest active goal linked to the same origin goal"),
        (status = 400, description = "invalid request, such as a base that is no branch name"),
        (status = 422, description = "invalid request fields"),
        (status = 404, description = "no such repository or workflow"),
        (status = 409, description = "the named base branch cannot be looked up, made or \
                                       pushed, or every goal linked to the same origin goal \
                                       has ended")
    ))]
pub(super) async fn create(
    State(state): State<AppState>,
    Json(req): Json<CreateGoalRequest>,
) -> ApiResult<(StatusCode, Json<GoalDto>)> {
    // The create runs to its end in a task of its own: a caller that hangs up
    // during a slow push cannot leave a base branch with no goal.
    tokio::spawn(run_create(state, req))
        .await
        .map_err(|error| ariadne_store::StoreError::Invalid(error.to_string()))?
}

async fn run_create(
    state: AppState,
    req: CreateGoalRequest,
) -> ApiResult<(StatusCode, Json<GoalDto>)> {
    let title = req.title.unwrap_or_default();
    ariadne_store::creation_title(&title, &req.description)?;
    // Refused before anything is looked up: a missing model, or one that
    // names no registry agent, is a fact about the request rather than about
    // anything it refers to.
    pins::readable(Some(&req.model), &state.agent_registry)?;

    // Resolved here as well as in the store, so an unknown id is a 404 about
    // the repository rather than a goal that half-exists.
    let repo = state.store.get_repository(&req.repository_id).await?;
    let pin = pins::chosen(
        &state.store,
        &state.agent_registry,
        Some(&req.model),
        req.effort.as_deref(),
    )
    .await?;

    let mut named_base = None;
    if let Some(base) = &req.base_branch {
        valid_base(&state, &repo, base).await?;
        // The daemon of the origin goal owns the base of a linked one, and each
        // start fetches it: the checkout here can lack it.
        if req.linked.is_none() {
            // The store refuses an unknown workflow, but only after the push.
            let workflow = req.workflow.as_ref().unwrap_or(&repo.default_workflow);
            state.store.get_workflow(workflow).await?;
            named_base = Some(take_base(&state, &repo, base).await?);
        }
    }

    let new = NewGoal {
        workflow: req.workflow,
        title,
        description: req.description,
        issue_url: req.issue_url,
        repository_id: req.repository_id,
        base_branch: req.base_branch,
        pin,
    };
    // A repeated create answers the oldest active linked goal of its origin
    // goal (hosts). Where every linked goal has ended, the create is a conflict.
    let (goal, created) = match req.linked {
        Some(link) => {
            state
                .store
                .create_linked_goal(new, &link.origin_goal_id)
                .await?
        }
        None => {
            let made = state.store.create_goal(new).await;
            if let (Err(_), Some(named_base)) = (&made, named_base) {
                state.launcher.git.drop_base(named_base).await;
            }
            let goal = made?;
            state.notify_scheduler_goal(&goal.id);
            (goal, true)
        }
    };
    let status = if created {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((status, to_dto(&state, goal).await?))
}

/// List goals.
#[utoipa::path(get, path = "/v1/goals", tag = "goals",
    params(GoalListQuery),
    responses((status = 200, body = [GoalDto])))]
pub(super) async fn list(
    State(state): State<AppState>,
    Query(q): Query<GoalListQuery>,
) -> ApiResult<Json<Vec<GoalDto>>> {
    let goals = state.store.list_goals(&q.statuses()?).await?;
    Ok(Json(goal_dtos_of(&state.store, goals).await?))
}

/// Inspect a goal.
#[utoipa::path(get, path = "/v1/goals/{id}", tag = "goals",
    params(("id" = String, Path, description = "goal id")),
    responses((status = 200, body = GoalDto), (status = 404)))]
pub(super) async fn get(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Json<GoalDto>> {
    to_dto(&state, state.store.get_goal(&id).await?).await
}

/// Set a provisional goal's title as its own orchestrator.
#[utoipa::path(put, path = "/v1/goals/{id}/title", tag = "goals",
    params(("id" = String, Path, description = "goal id")),
    request_body = SetTitleRequest,
    responses((status = 200, body = GoalDto), (status = 400), (status = 403), (status = 404), (status = 409)))]
pub(super) async fn set_title(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<SetTitleRequest>,
) -> ApiResult<Json<GoalDto>> {
    let ctx = call_ctx(&state.store, &headers).await?;
    if !ctx.session.is_some_and(|session| {
        session.seat() == Some(ariadne_core::Seat::Orchestrator)
            && session.goal_id.as_deref() == Some(&id)
            && session.status().is_live()
    }) {
        return Err(ApiError::forbidden(
            "only this goal's live orchestrator may set its title",
        ));
    }
    let title = super::caller::nonblank_title(&req.title)?;
    to_dto(&state, state.store.set_goal_title(&id, title).await?).await
}

/// Cancel a goal.
#[utoipa::path(post, path = "/v1/goals/{id}/cancel", tag = "goals",
    params(("id" = String, Path, description = "goal id")),
    responses((status = 200, body = GoalDto), (status = 404), (status = 409)))]
pub(super) async fn cancel(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Json<GoalDto>> {
    let goal = state.store.get_goal(&id).await?;
    if matches!(goal.status(), GoalStatus::Completed | GoalStatus::Cancelled) {
        return Err(ApiError::conflict(format!(
            "goal is already {}",
            goal.status
        )));
    }
    let goal = state.store.end_goal(&id, GoalStatus::Cancelled).await?;
    // Only the ending that landed gets here: a racing one is a conflict.
    crate::metrics::record_goal_ended(&state.store, &goal).await;
    // The scheduler tears down sessions/worktrees of cancelled goals.
    state.notify_scheduler_goal(&goal.id);
    to_dto(&state, goal).await
}

/// Delete a finished goal and everything under it.
#[utoipa::path(delete, path = "/v1/goals/{id}", tag = "goals",
    params(("id" = String, Path, description = "goal id")),
    responses(
        (status = 204),
        (status = 404),
        (status = 409, description = "the goal is not finished yet; cancel it first")
    ))]
pub(super) async fn delete(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let goal = state.store.get_goal(&id).await?;
    // Terminal goals only: an active one still owns agent sessions and git
    // worktrees that only the cancel path tears down, and a hard delete here
    // would orphan them.
    if !goal.status().is_terminal() {
        return Err(ApiError::conflict(format!(
            "goal is {}, cancel it before deleting it",
            goal.status
        )));
    }
    // A terminal goal is *supposed* to own nothing live, but the delete is
    // what makes a mistake permanent: the rows cascade away and an agent that
    // outlived them is no longer anything the daemon can name, let alone
    // reap. So whatever is still standing is taken down first, and only a
    // clean teardown gets to delete.
    for session in state
        .store
        .list_sessions(SessionFilter {
            goal_id: Some(goal.id.clone()),
            live_only: true,
            ..Default::default()
        })
        .await?
    {
        tracing::info!(goal = %goal.id, session = %session.id, "deleting goal: killing a session that outlived it");
        state
            .launcher
            .kill_session(&session.id)
            .await
            .map_err(|e| ApiError::conflict(e.to_string()))?;
    }
    // An explainer names its task and no goal (explanations).
    for session in state.store.unsettled_explainers().await? {
        let Some(task_id) = &session.task_id else {
            continue;
        };
        if state.store.get_task(task_id).await?.goal_id.as_ref() == Some(&goal.id) {
            state
                .launcher
                .end_explainer(&session, "the goal of the task was deleted")
                .await
                .map_err(|e| ApiError::conflict(e.to_string()))?;
        }
    }
    state.store.delete_goal(&id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Refuse the start of a goal where a column of one of its `tasks` has no
/// agent.
pub(super) async fn check_staffed(state: &AppState, tasks: &[Task]) -> ApiResult<()> {
    for task in tasks {
        let unstaffed = state.store.unstaffed_columns(task).await?;
        if !unstaffed.is_empty() {
            return Err(ApiError::conflict(format!(
                "cannot start the plan: task {} \"{}\" has no agent on column {}; staff it \
                 with update_task",
                task.id,
                task.title,
                unstaffed.join(", ")
            )));
        }
    }
    Ok(())
}

/// Complete the goal: it moves active -> completed and every session of it
/// is torn down.
///
/// The orchestrator's call, because it is the only agent that knows whether
/// the plan did what the goal asked for — the daemon can see that every task
/// ended, and not whether the goal is met. The user's too: it is their goal,
/// and a goal whose orchestrator will not start is otherwise one nothing can
/// close.
///
/// What the daemon checks is the part it can see. A goal with a task still
/// going is not one anybody may declare finished, however sure they are.
#[utoipa::path(post, path = "/v1/goals/{id}/complete", tag = "goals",
    request_body = CompleteGoalRequest,
    params(("id" = String, Path, description = "goal id")),
    responses((status = 200, body = GoalDto), (status = 403), (status = 409)))]
pub(super) async fn complete(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(_req): Json<CompleteGoalRequest>,
) -> ApiResult<Json<GoalDto>> {
    let ctx = call_ctx(&state.store, &headers).await?;
    if !matches!(
        ctx.actor,
        ariadne_core::Actor::Orchestrator | ariadne_core::Actor::User
    ) {
        return Err(ApiError::forbidden(
            "only the orchestrator or the user may complete the goal",
        ));
    }
    let goal = state.store.get_goal(&id).await?;
    if goal.status() != GoalStatus::Active {
        return Err(ApiError::conflict(format!(
            "goal is {}, expected active",
            goal.status
        )));
    }
    // The tasks are checked in the write that completes the goal, so a task
    // that a linked goal admits at the same time cannot be left behind it.
    let goal = state.store.complete_goal(&id).await?;
    // Only the ending that landed gets here: a racing one is a conflict.
    crate::metrics::record_goal_ended(&state.store, &goal).await;
    state.notify_scheduler_goal(&id);
    to_dto(&state, goal).await
}

#[cfg(test)]
mod tests {
    use super::GoalListQuery;

    use ariadne_core::GoalStatus;
    use axum::http::StatusCode;

    fn statuses(status: Option<&str>) -> Result<Vec<GoalStatus>, super::ApiError> {
        GoalListQuery {
            status: status.map(str::to_string),
        }
        .statuses()
    }

    /// One status or several, in the order they were asked for; no `status`
    /// at all means every goal.
    #[test]
    fn the_status_filter_takes_a_list() {
        use GoalStatus::*;
        for (raw, expected) in [
            (None, vec![]),
            (Some("active"), vec![Active]),
            (Some("active,completed"), vec![Active, Completed]),
        ] {
            assert_eq!(statuses(raw).unwrap(), expected, "{raw:?}");
        }
    }

    /// An unknown value is a 400, alone or in a list — never a filter that
    /// quietly matches something else.
    #[test]
    fn an_unknown_status_is_a_bad_request() {
        for raw in ["nope", "active,nope", ""] {
            assert_eq!(
                statuses(Some(raw)).unwrap_err().status,
                StatusCode::BAD_REQUEST,
                "{raw:?}"
            );
        }
    }
}
