//! The plan document of a goal (plan-documents): its revisions, the check of
//! each save, and the approval that creates its tasks.
//!
//! The text alone answers the grammar ([`ariadne_core::plan_document`]). The
//! check here asks what a task creation asks ([`super::tasks`]): the
//! repositories and the columns of the goal, the skills, and the models of
//! the host that a task names or of the ones that could run it. Each refusal
//! becomes a problem on the line that causes it, and the revision keeps them.

use std::collections::{HashMap, HashSet};
use std::path::Path as FilePath;
use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use serde::Deserialize;

use ariadne_api::plan_documents::{
    ApprovePlanDocumentRequest, PlanApprovalDto, PlanDocumentDto, PlanDocumentQuery, PlanReviewDto,
    ReviewPlanDocumentRequest, SavePlanDocumentRequest,
};
use ariadne_api::tasks::{AgentAssignment, CreateTaskRequest, LOCAL_HOST, TaskDto};
use ariadne_core::id::new_id;
use ariadne_core::models::effort_error;
use ariadne_core::plan_document::{
    ApprovedPlanTask, Located, PlanAgent, PlanDocument, PlanDocumentAuthor, PlanProblem, PlanTask,
    parse,
};
use ariadne_core::{Actor, GoalStatus, Seat};
use ariadne_store::{
    Goal, GoalStep, NewPlanRevision, NewPlanTask, PlanApproval, PlanTaskWork, Repository,
    RevokedTaskCopy, SessionFilter, StoreError, TaskFilter, no_skill, skill_seat_refusal,
    staffable_column, staffed_skills, unstaffed_columns,
};

use super::AppState;
use super::caller::call_ctx;
use super::convert::plan_document_dto;
use super::error::{ApiError, ApiResult, Json};
use super::source_tasks::Draft;
use super::tasks::{FarHost, PreparedTask, far_error, far_host, prepare};
use super::{goals, moves, pins, placement, source_tasks};
use crate::acp::PlanReviewStartError;
use crate::agents::prompts;
use crate::keyed_lock::KeyedLocks;

/// One async lock per goal, held around the review-state check and write of
/// `save`, `approve`, and `review` so a review cannot start between a check
/// and its commit (plan-documents, "User save during a review", "User approval
/// during a review").
#[derive(Clone, Default)]
pub struct PlanLocks(Arc<KeyedLocks<String>>);

impl PlanLocks {
    async fn lock(&self, goal_id: &str) -> tokio::sync::OwnedMutexGuard<()> {
        self.0.lock(goal_id.to_string()).await
    }
}

/// Read the plan document of a goal: its last revision, or the one the query
/// names.
#[utoipa::path(get, path = "/v1/goals/{id}/plan", tag = "goals",
    params(("id" = String, Path, description = "goal id"), PlanDocumentQuery),
    responses((status = 200, body = PlanDocumentDto), (status = 404)))]
pub(super) async fn get(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(query): Query<PlanDocumentQuery>,
) -> ApiResult<Json<PlanDocumentDto>> {
    let goal = state.store.get_goal(&id).await?;
    let document = match query.revision {
        Some(revision) => Some(
            state
                .store
                .plan_document_revision(&goal.id, revision)
                .await?,
        ),
        None => state.store.plan_document(&goal.id).await?,
    };
    let review = state.launcher.acp.plan_review(&goal.id);
    Ok(Json(match document {
        Some(document) => plan_document_dto(document, review),
        None => PlanDocumentDto {
            goal_id: goal.id,
            revision: 0,
            author: None,
            text: String::new(),
            problems: Vec::new(),
            approved_revision: None,
            other_author_revision: None,
            review,
        },
    }))
}

/// Save the next revision of the plan document of a goal in planning, with
/// the problems its check finds. A text that has problems is saved too.
#[utoipa::path(put, path = "/v1/goals/{id}/plan", tag = "goals",
    request_body = SavePlanDocumentRequest,
    params(("id" = String, Path, description = "goal id")),
    responses((status = 200, body = PlanDocumentDto), (status = 400), (status = 403), (status = 404),
        (status = 409, description = "the goal is not in planning, or the base is not the last revision")))]
pub(super) async fn save(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<SavePlanDocumentRequest>,
) -> ApiResult<Json<PlanDocumentDto>> {
    let ctx = call_ctx(&state.store, &headers).await?;
    let author = match ctx.actor {
        Actor::User => PlanDocumentAuthor::User,
        Actor::Orchestrator => PlanDocumentAuthor::Orchestrator,
        _ => {
            return Err(ApiError::forbidden(
                "only the orchestrator or the user may save the plan document",
            ));
        }
    };
    if let Some(session) = &ctx.session
        && session.goal_id.as_deref() != Some(id.as_str())
    {
        return Err(ApiError::forbidden("session belongs to a different goal"));
    }
    let goal = state.store.get_goal(&id).await?;
    if author == PlanDocumentAuthor::User && state.launcher.acp.plan_review(&goal.id).is_some() {
        return Err(ApiError::conflict(
            "the orchestrator is reviewing the plan document; wait for its review to end before saving",
        ));
    }
    // One line break, so a line has one number for the check and an editor.
    let text = req.text.replace("\r\n", "\n").replace('\r', "\n");
    let problems = check(&state, &goal.id, &text, author).await?;
    let _plan_lock = state.plan_locks.lock(&goal.id).await;
    if author == PlanDocumentAuthor::User && state.launcher.acp.plan_review(&goal.id).is_some() {
        return Err(ApiError::conflict(
            "the orchestrator is reviewing the plan document; wait for its review to end before saving",
        ));
    }
    let document = state
        .store
        .save_plan_document(NewPlanRevision {
            goal_id: goal.id.clone(),
            base_revision: req.base_revision,
            author,
            text,
            problems,
        })
        .await?;
    let review = state.launcher.acp.plan_review(&goal.id);
    drop(_plan_lock);
    Ok(Json(plan_document_dto(document, review)))
}

/// Send the last revision of a goal's plan document back to its live
/// orchestrator for review (plan-documents). The call is the user's alone.
///
/// The daemon hands the orchestrator the last revision and its difference from
/// the orchestrator's own last revision. While the review turn runs, the user
/// cannot save or approve; the state ends when the turn ends, fails, or the
/// session stops.
#[utoipa::path(post, path = "/v1/goals/{id}/plan/review", tag = "goals",
    request_body = ReviewPlanDocumentRequest,
    params(("id" = String, Path, description = "goal id")),
    responses((status = 200, body = PlanReviewDto), (status = 400), (status = 403), (status = 404),
        (status = 409, description = "the goal is not in planning, has no live orchestrator, \
            a review already runs, or the revision is not the last one")))]
pub(super) async fn review(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<ReviewPlanDocumentRequest>,
) -> ApiResult<Json<PlanReviewDto>> {
    let ctx = call_ctx(&state.store, &headers).await?;
    if ctx.actor != Actor::User {
        return Err(ApiError::forbidden(
            "only the user may send the plan document back for review",
        ));
    }
    let _plan_lock = state.plan_locks.lock(&id).await;
    let goal = state.store.get_goal(&id).await?;
    if goal.status() != GoalStatus::Planning {
        return Err(ApiError::conflict(format!(
            "goal is {}, expected planning",
            goal.status
        )));
    }
    let Some(last) = state.store.plan_document(&goal.id).await? else {
        return Err(ApiError::conflict("the goal has no plan document yet"));
    };
    if last.revision != req.revision {
        return Err(ApiError::conflict(format!(
            "the plan document is at revision {}, not {}; read it again and send that back",
            last.revision, req.revision
        )));
    }
    let sessions = state
        .store
        .list_sessions(SessionFilter {
            goal_id: Some(goal.id.clone()),
            live_only: true,
            ..Default::default()
        })
        .await?;
    let Some(orchestrator) = sessions
        .into_iter()
        .find(|s| s.seat() == Some(Seat::Orchestrator) && state.launcher.acp.is_running(&s.id))
    else {
        return Err(ApiError::conflict(
            "the goal has no live orchestrator session",
        ));
    };
    let previous = state
        .store
        .plan_document_by(&goal.id, PlanDocumentAuthor::Orchestrator)
        .await?;
    let prompt = prompts::plan_review_request(&last, previous.as_ref());
    let review = state
        .launcher
        .acp
        .start_plan_review(&orchestrator.id, &goal.id, last.revision, prompt)
        .map_err(|error| match error {
            PlanReviewStartError::AlreadyRunning => {
                ApiError::conflict("a review of the plan document is already running")
            }
            PlanReviewStartError::NoLiveSession => {
                ApiError::conflict("the goal has no live orchestrator session")
            }
        })?;
    drop(_plan_lock);
    state
        .store
        .clear_session_attention(&orchestrator.id)
        .await?;
    state.notify_scheduler_session(&orchestrator.id);
    // Announce the started review on the event stream after draining any
    // pending save events; `EventBus::publish` stamps the live review state
    // under the broadcast lock so a fast finish cannot be overtaken.
    state.events.drained().await;
    if let Some(current) = state.store.plan_document(&goal.id).await? {
        state
            .events
            .plan_document_updated(plan_document_dto(current, None));
    }
    Ok(Json(review))
}

/// Approve the last revision of the plan document of a goal in planning. The
/// daemon creates every task of the document, or none, and the goal becomes
/// active. The call is the user's alone.
#[utoipa::path(post, path = "/v1/goals/{id}/plan/approve", tag = "goals",
    request_body = ApprovePlanDocumentRequest,
    params(("id" = String, Path, description = "goal id")),
    responses((status = 200, body = PlanApprovalDto), (status = 400), (status = 403), (status = 404),
        (status = 409, description = "the goal is not in planning, or the revision is not the last \
            one, has a problem or has no task"),
        (status = 502, description = "the host of a far task did not answer")))]
pub(super) async fn approve(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<ApprovePlanDocumentRequest>,
) -> ApiResult<Json<PlanApprovalDto>> {
    let ctx = call_ctx(&state.store, &headers).await?;
    if ctx.actor != Actor::User {
        return Err(ApiError::forbidden("only the user may approve the plan"));
    }
    // It runs to its end in a task of its own: a caller that hangs up cannot
    // stop it between a draft and the write that takes it.
    tokio::spawn(run_approval(state, id, req.revision))
        .await
        .map_err(|error| StoreError::Invalid(error.to_string()))?
}

async fn run_approval(
    state: AppState,
    id: String,
    revision: i64,
) -> ApiResult<Json<PlanApprovalDto>> {
    let goal = state.store.get_goal(&id).await?;
    let (document, author) = approvable(&state, &goal, revision).await?;
    // A task that is in the goal already starts with it.
    let tasks = state
        .store
        .list_tasks(TaskFilter {
            goal_id: Some(goal.id.clone()),
            status: None,
        })
        .await?;
    goals::check_staffed(&state, &tasks).await?;

    let mut plan = prepared(&state, &goal, &document, author).await?;
    let answers = send_drafts(&state, &plan).await?;
    let approved = {
        let _plan_lock = state.plan_locks.lock(&goal.id).await;
        if state.launcher.acp.plan_review(&goal.id).is_some() {
            Err(ApiError::conflict(
                "the orchestrator is reviewing the plan document; wait for its review to end before approving",
            ))
        } else {
            let approval = PlanApproval {
                goal_id: goal.id,
                revision,
                tasks: plan.iter().map(PlannedTask::row).collect(),
            };
            state
                .store
                .approve_plan_document(approval)
                .await
                .map_err(Into::into)
        }
    };
    let goal = match approved {
        Ok(goal) => goal,
        Err(error) => {
            give_up_drafts(&state, &plan).await;
            return Err(error);
        }
    };
    for (task, answer) in plan.iter_mut().zip(answers) {
        // The plan started: what is not recorded here, the follower of the
        // host asks for again.
        if let (PreparedTask::Worker(draft), Some(answer)) = (&mut task.work, answer)
            && let Err(error) = draft.acknowledged(&state, answer).await
        {
            tracing::warn!(task = %task.id, error = %error.body.error.message, "cannot record the answer of a worker yet");
        }
    }

    // Planning is over, and so is the plan mode the orchestrator planned in
    // (acp-runtime, "Mode after the approval"). The scheduler gives it the
    // news.
    let sessions = state
        .store
        .list_sessions(SessionFilter {
            goal_id: Some(goal.id.clone()),
            live_only: true,
            ..Default::default()
        })
        .await?;
    for session in sessions {
        if session.seat() == Some(Seat::Orchestrator) {
            state.launcher.acp.end_plan_mode(&session.id);
        }
    }
    state.notify_scheduler_goal(&goal.id);
    let created = plan.into_iter().map(|task| ApprovedPlanTask {
        key: task.key,
        id: task.id,
    });
    let created: Vec<ApprovedPlanTask> = created.collect();
    let started = tasks.iter().map(|task| &task.id);
    for id in started.chain(created.iter().map(|task| &task.id)) {
        state.notify_scheduler(id);
    }
    Ok(Json(PlanApprovalDto {
        status: goal.status(),
        tasks: created,
    }))
}

/// Revision `revision` of the plan document of `goal` with its author, where
/// the user can approve it now. The check runs again, as the author of the
/// save: a model, a host or a skill can change after it.
async fn approvable(
    state: &AppState,
    goal: &Goal,
    revision: i64,
) -> ApiResult<(PlanDocument, PlanDocumentAuthor)> {
    if goal.status() != GoalStatus::Planning {
        return Err(ApiError::conflict(format!(
            "goal is {}, expected planning",
            goal.status
        )));
    }
    if state.launcher.acp.plan_review(&goal.id).is_some() {
        return Err(ApiError::conflict(
            "the orchestrator is reviewing the plan document; wait for its review to end before approving",
        ));
    }
    let last = state.store.plan_document(&goal.id).await?;
    let Some(last) = last else {
        return Err(ApiError::conflict("the goal has no plan document yet"));
    };
    if last.revision != revision {
        return Err(ApiError::conflict(format!(
            "the plan document is at revision {}, not {revision}; read it again and approve that",
            last.revision
        )));
    }
    let (document, _) = parse(&last.text);
    if document.tasks.is_empty() {
        return Err(ApiError::conflict("the plan document has no task"));
    }
    let mut problems = last.problems;
    if problems.is_empty() {
        problems = check(state, &goal.id, &last.text, last.author).await?;
    }
    if !problems.is_empty() {
        let lines: Vec<String> = problems
            .iter()
            .map(|problem| format!("line {}: {}", problem.line, problem.message))
            .collect();
        return Err(ApiError::conflict(format!(
            "revision {revision} of the plan document has problems: {}",
            lines.join("; ")
        )));
    }
    Ok((document, last.author))
}

/// A task of the document that is ready to be written.
struct PlannedTask {
    key: String,
    id: String,
    work: PreparedTask,
    /// The ids of the tasks it depends on.
    depends_on: Vec<String>,
}

impl PlannedTask {
    fn row(&self) -> NewPlanTask {
        NewPlanTask {
            key: self.key.clone(),
            id: self.id.clone(),
            work: match &self.work {
                PreparedTask::Here { task, unplaced } => PlanTaskWork::Here {
                    task: task.clone(),
                    unplaced: *unplaced,
                },
                PreparedTask::Worker(draft) => {
                    PlanTaskWork::Worker(Box::new(draft.reference.clone()))
                }
            },
            depends_on: self.depends_on.clone(),
        }
    }

    fn draft(&self) -> Option<&Draft> {
        match &self.work {
            PreparedTask::Worker(draft) => Some(draft),
            PreparedTask::Here { .. } => None,
        }
    }
}

/// Each task of `document` as a task creation of its `author` makes it.
async fn prepared(
    state: &AppState,
    goal: &Goal,
    document: &PlanDocument,
    author: PlanDocumentAuthor,
) -> ApiResult<Vec<PlannedTask>> {
    let repositories = state.store.list_goal_repositories(&goal.id).await?;
    let mut plan = Vec::with_capacity(document.tasks.len());
    for task in &document.tasks {
        let repository = resolve_repository(&repositories, task)
            .map_err(|problem| ApiError::conflict(problem.message))?;
        let request = creation(task, repository.id);
        let manual = author == PlanDocumentAuthor::User;
        let work = prepare(state, goal, request, manual)
            .await
            .map_err(|mut error| {
                let message = &mut error.body.error.message;
                *message = format!("task {}: {message}", task.key);
                error
            })?;
        plan.push(PlannedTask {
            key: task.key.clone(),
            id: match &work {
                PreparedTask::Worker(draft) => draft.reference.id.clone(),
                PreparedTask::Here { .. } => new_id(),
            },
            work,
            depends_on: Vec::new(),
        });
    }
    let ids: HashMap<String, String> = plan
        .iter()
        .map(|task| (task.key.clone(), task.id.clone()))
        .collect();
    for (planned, task) in plan.iter_mut().zip(&document.tasks) {
        planned.depends_on = task.depends_on.iter().map(|key| ids[key].clone()).collect();
    }
    Ok(plan)
}

/// The task creation that `task` of a document states. The tasks it depends
/// on have no id yet.
fn creation(task: &PlanTask, repo_id: String) -> CreateTaskRequest {
    let agents = task.agents.iter().map(|agent| AgentAssignment {
        step: Some(agent.column.clone()),
        skills: agent
            .skills
            .as_ref()
            .map(|skills| skills.value.clone())
            .unwrap_or_default(),
        model: agent
            .model
            .as_ref()
            .map(|model| model.value.clone())
            .unwrap_or_default(),
        effort: agent.effort.as_ref().map(|effort| effort.value.clone()),
        brief: agent.brief.clone(),
    });
    CreateTaskRequest {
        title: task.title.clone(),
        description: task.ticket(),
        repo_id: Some(repo_id),
        agents: agents.collect(),
        depends_on: Vec::new(),
        host: task.host.as_ref().map(|host| host.value.clone()),
        origin_task_id: None,
    }
}

/// Send each worker its draft, before anything of the plan is written here,
/// and answer what each one made of it: a worker that refuses one refuses the
/// whole plan. A draft cannot start with no authorization, and it is on record
/// before it goes out, so one that the plan does not take is revoked, also
/// after a stop of the daemon (hosts). A lost answer is no refusal, as in a
/// task creation: the follower of the host sends the draft again.
async fn send_drafts(state: &AppState, plan: &[PlannedTask]) -> ApiResult<Vec<Option<TaskDto>>> {
    let mut answers = Vec::with_capacity(plan.len());
    for task in plan {
        let Some(draft) = task.draft() else {
            answers.push(None);
            continue;
        };
        let answer = match state.store.record_move_draft(&copy_of(draft)).await {
            Ok(()) => sent(state, draft).await,
            Err(error) => Err(error.into()),
        };
        match answer {
            Ok(answer) => answers.push(answer),
            Err(error) => {
                give_up_drafts(state, &plan[..=answers.len()]).await;
                return Err(error);
            }
        }
    }
    Ok(answers)
}

/// The task that its worker made of `draft`, or none where the answer was
/// lost.
async fn sent(state: &AppState, draft: &Draft) -> ApiResult<Option<TaskDto>> {
    let (host, worker) = (&draft.reference.host, &draft.reference.worker_id);
    match draft.send().await {
        Ok(task) => {
            let owner = task.execution_context.as_ref().map(|c| &c.execution_owner);
            if owner == Some(worker) {
                return Ok(Some(task));
            }
            if let Some(owner) = owner {
                give_up_misplaced(state, draft, owner).await?;
            }
            Err(ApiError::conflict(format!(
                "another worker than {worker} answered for host {host}; approve the plan again"
            )))
        }
        Err(error) if source_tasks::refused(&error) => Err(far_error(host, error)),
        Err(_) => Ok(None),
    }
}

/// The plan did not start: each draft of it is revoked on its worker.
async fn give_up_drafts(state: &AppState, plan: &[PlannedTask]) {
    for draft in plan.iter().filter_map(PlannedTask::draft) {
        moves::abandon(state, &copy_of(draft)).await;
    }
}

/// Worker `owner` took `draft` in the place of the worker that the draft
/// names. A revoke reaches only the worker that its record names, so the
/// record goes over to `owner`.
async fn give_up_misplaced(state: &AppState, draft: &Draft, owner: &str) -> ApiResult<()> {
    let named = copy_of(draft);
    let held = RevokedTaskCopy::new(&named.task_id, &named.host, owner, &named.move_id);
    state.store.record_move_draft(&held).await?;
    moves::abandon(state, &held).await;
    state.store.remove_revoked_task_copy(&named).await?;
    Ok(())
}

fn copy_of(draft: &Draft) -> RevokedTaskCopy {
    let reference = &draft.reference;
    RevokedTaskCopy::new(
        &reference.id,
        &reference.host,
        &reference.worker_id,
        &reference.move_id,
    )
}

/// Every problem of `text` as the plan document of goal `goal_id` that
/// `author` saves, in the order of the lines.
async fn check(
    state: &AppState,
    goal_id: &str,
    text: &str,
    author: PlanDocumentAuthor,
) -> ApiResult<Vec<PlanProblem>> {
    let (document, problems) = parse(text);
    let mut check = Check {
        state,
        author,
        repositories: state.store.list_goal_repositories(goal_id).await?,
        steps: state.store.goal_steps(goal_id).await?,
        skills: state
            .store
            .list_skills()
            .await?
            .into_iter()
            .map(|skill| skill.name)
            .collect(),
        hosts: HashMap::new(),
        runnable: HashMap::new(),
        problems,
    };
    for task in &document.tasks {
        check.task(task).await?;
    }
    let mut problems = check.problems;
    problems.sort_by_key(|problem| problem.line);
    Ok(problems)
}

/// What a refusal of a task creation says as a problem. A failure of the
/// daemon itself is no fact about the document: it stays an error.
fn refusal<T>(result: ApiResult<T>) -> ApiResult<Result<T, String>> {
    match result {
        Ok(value) => Ok(Ok(value)),
        Err(error) if error.status == StatusCode::INTERNAL_SERVER_ERROR => Err(error),
        Err(error) => Ok(Err(error.body.error.message)),
    }
}

/// A far host that a task names, with the skills it holds.
struct Far {
    host: FarHost,
    skills: HashSet<String>,
}

/// An entry of the `GET /v1/skills` of a host, as far as the check reads it.
#[derive(Deserialize)]
struct NamedSkill {
    name: String,
}

/// The check of one save. It asks each host once for each repository, and
/// for each set of models once where they can run.
struct Check<'a> {
    state: &'a AppState,
    author: PlanDocumentAuthor,
    repositories: Vec<Repository>,
    steps: Vec<GoalStep>,
    /// The skills of this daemon.
    skills: HashSet<String>,
    /// By host and repository id.
    hosts: HashMap<(String, String), Result<Far, String>>,
    /// By repository id and models.
    runnable: HashMap<(String, Vec<String>), Result<bool, String>>,
    problems: Vec<PlanProblem>,
}

impl Check<'_> {
    fn problem(&mut self, line: usize, message: impl Into<String>) {
        self.problems.push(PlanProblem::new(line, message));
    }

    async fn task(&mut self, task: &PlanTask) -> ApiResult<()> {
        let repositories = match resolve_repository(&self.repositories, task) {
            Ok(repository) => vec![repository],
            Err(problem) => {
                self.problems.push(problem);
                // The rest of the task holds where one of them can run it.
                self.repositories.clone()
            }
        };
        self.columns(task);
        if let Some(host) = &task.host
            && host.value != LOCAL_HOST
        {
            return self.far_task(task, host, &repositories).await;
        }
        let skills = self.skills.clone();
        self.staffed_skills(task, &skills)?;
        if task.host.is_none() {
            return self.unplaced_task(task, &repositories).await;
        }
        for agent in &task.agents {
            self.local_pin(agent).await?;
        }
        Ok(())
    }

    /// Each agent is on a column that takes one, and each such column has one.
    fn columns(&mut self, task: &PlanTask) {
        for agent in &task.agents {
            if let Err(why) = staffable_column(&self.steps, &agent.column) {
                self.problems.push(PlanProblem::new(agent.line, why));
            }
        }
        let staffed: Vec<String> = task.agents.iter().map(|a| a.column.clone()).collect();
        for column in unstaffed_columns(&self.steps, &staffed) {
            self.problems.push(PlanProblem::new(
                task.line,
                format!("no agent is on column {column}; add `#### {column}` to the task"),
            ));
        }
    }

    /// Each skill an agent loads is one of `catalog` that a task agent can
    /// load. A named one is a problem of its `Skills:` line, one that comes
    /// from a column is a problem of the agent.
    fn staffed_skills(&mut self, task: &PlanTask, catalog: &HashSet<String>) -> ApiResult<()> {
        for agent in &task.agents {
            let named = agent.skills.as_ref();
            let names = named.map(|skills| skills.value.clone()).unwrap_or_default();
            let loaded = match staffable_column(&self.steps, &agent.column) {
                Ok(step) => staffed_skills(&self.steps, step, names.clone())?,
                Err(_) => names.clone(),
            };
            for skill in loaded {
                let line = match named {
                    Some(skills) if names.contains(&skill) => skills.line,
                    _ => agent.line,
                };
                if let Some(why) = skill_seat_refusal(&skill) {
                    self.problem(line, why);
                } else if !catalog.contains(&skill) {
                    self.problem(line, no_skill(&skill));
                }
            }
        }
        Ok(())
    }

    /// The model and the effort of an agent that this daemon runs, as the
    /// author of the save may staff it.
    async fn local_pin(&mut self, agent: &PlanAgent) -> ApiResult<()> {
        let Some(model) = &agent.model else {
            return Ok(());
        };
        if let Err(why) = self.pin(&model.value, None).await? {
            self.problem(model.line, why);
        } else if let Some(effort) = &agent.effort
            && let Err(why) = self.pin(&model.value, Some(&effort.value)).await?
        {
            self.problem(effort.line, why);
        }
        Ok(())
    }

    async fn pin(&self, model: &str, effort: Option<&str>) -> ApiResult<Result<(), String>> {
        let (store, registry) = (&self.state.store, &self.state.agent_registry);
        let pin = match self.author {
            PlanDocumentAuthor::User => pins::chosen(store, registry, Some(model), effort).await,
            PlanDocumentAuthor::Orchestrator => {
                pins::staffed(store, registry, Some(model), effort).await
            }
        };
        refusal(pin.map(|_| ()))
    }

    /// A task that names a far host: the host is ready and takes far tasks,
    /// it holds the repository, and it has the skills, the models and the
    /// efforts. A far host turns down a model that is off there, whoever
    /// staffs it.
    async fn far_task(
        &mut self,
        task: &PlanTask,
        host: &Located<String>,
        repositories: &[Repository],
    ) -> ApiResult<()> {
        let mut found = Err(String::new());
        for repository in repositories {
            let key = (host.value.clone(), repository.id.clone());
            if !self.hosts.contains_key(&key) {
                let far = refusal(far(self.state, &host.value, repository).await)?;
                self.hosts.insert(key.clone(), far);
            }
            match &self.hosts[&key] {
                Ok(_) => {
                    found = Ok(key);
                    break;
                }
                Err(why) => found = Err(why.clone()),
            }
        }
        let key = match found {
            Ok(key) => key,
            Err(why) => {
                self.problem(host.line, why);
                return Ok(());
            }
        };
        let far = self.hosts.remove(&key).expect("the host was found");
        if let Ok(far) = &far {
            self.staffed_skills(task, &far.skills)?;
            for agent in &task.agents {
                let Some(model) = &agent.model else { continue };
                let entry = match refusal(far.host.model(&model.value, true))? {
                    Ok(entry) => entry,
                    Err(why) => {
                        self.problem(model.line, why);
                        continue;
                    }
                };
                let efforts: Vec<String> = entry.efforts.iter().map(|e| e.id.clone()).collect();
                if let Some(effort) = &agent.effort
                    && effort.value != "default"
                    && let Some(why) = effort_error(Some(&efforts), &effort.value)
                {
                    self.problem(effort.line, why);
                }
            }
        }
        self.hosts.insert(key, far);
        Ok(())
    }

    /// A task that names no host: one host must be able to run all its
    /// models. Where none can, each model that no host runs is a problem; if
    /// each one alone has a host, the task is.
    async fn unplaced_task(
        &mut self,
        task: &PlanTask,
        repositories: &[Repository],
    ) -> ApiResult<()> {
        let mut agents = Vec::new();
        for agent in &task.agents {
            let Some(model) = &agent.model else { continue };
            match refusal(pins::spelled(&model.value))? {
                Ok(()) => agents.push((agent, model)),
                Err(why) => self.problem(model.line, why),
            }
        }
        let models: Vec<String> = agents.iter().map(|(_, m)| m.value.clone()).collect();
        if models.is_empty() || repositories.is_empty() {
            return Ok(());
        }
        let together = self.runs(repositories, models).await?;
        let mut alone = true;
        for (agent, model) in agents {
            let here = match &together {
                Ok(here) => *here,
                Err(_) => match self.runs(repositories, vec![model.value.clone()]).await? {
                    Ok(here) => here,
                    Err(why) => {
                        alone = false;
                        self.problem(model.line, why);
                        continue;
                    }
                },
            };
            if here {
                self.local_pin(agent).await?;
            }
        }
        if let Err(why) = together
            && alone
        {
            self.problem(task.line, why);
        }
        Ok(())
    }

    /// Whether a host can run `models` on one of `repositories`: true where
    /// this daemon can, false where only a far host can, else why none can.
    async fn runs(
        &mut self,
        repositories: &[Repository],
        models: Vec<String>,
    ) -> ApiResult<Result<bool, String>> {
        let mut verdict = Err(String::new());
        for repository in repositories {
            let key = (repository.id.clone(), models.clone());
            if !self.runnable.contains_key(&key) {
                let runs =
                    placement::runnable(self.state, repository, &models, false, None).await?;
                let runs = runs.map_err(|refusals| {
                    format!(
                        "no host is eligible for this task. {}",
                        placement::reasons(refusals)
                    )
                });
                self.runnable.insert(key.clone(), runs);
            }
            verdict = self.runnable[&key].clone();
            if verdict.is_ok() {
                break;
            }
        }
        Ok(verdict)
    }
}

/// Far host `name`, as a far task of `repository` needs it.
async fn far(state: &AppState, name: &str, repository: &Repository) -> ApiResult<Far> {
    let host = far_host(state, name, repository).await?;
    source_tasks::worker_protocol(state, name, &host.client, false).await?;
    let skills: Vec<NamedSkill> = host
        .client
        .get_json("/v1/skills")
        .await
        .map_err(|error| super::tasks::far_error(name, error))?;
    Ok(Far {
        host,
        skills: skills.into_iter().map(|skill| skill.name).collect(),
    })
}

/// The repository of `task` among the `repositories` of the goal, or the
/// problem. A task names one by its id, its path, its folder, or its name on
/// the forge, alone or after its owner; a goal with one needs no name.
fn resolve_repository(
    repositories: &[Repository],
    task: &PlanTask,
) -> Result<Repository, PlanProblem> {
    let known = || {
        let paths: Vec<&str> = repositories.iter().map(|r| r.path.as_str()).collect();
        paths.join(", ")
    };
    let Some(named) = &task.repository else {
        return match repositories {
            [only] => Ok(only.clone()),
            _ => Err(PlanProblem::new(
                task.line,
                format!(
                    "the goal has {} repositories; name one with `Repository:`: {}",
                    repositories.len(),
                    known()
                ),
            )),
        };
    };
    let name = named.value.as_str();
    let exact = repositories.iter().find(|r| r.id == name || r.path == name);
    let matches: Vec<&Repository> = match exact {
        Some(repository) => vec![repository],
        None => repositories.iter().filter(|r| goes_by(r, name)).collect(),
    };
    match matches[..] {
        [only] => Ok(only.clone()),
        [] => Err(PlanProblem::new(
            named.line,
            format!(
                "repository {name} does not belong to the goal; it has {}",
                known()
            ),
        )),
        _ => Err(PlanProblem::new(
            named.line,
            format!("more than one repository of the goal is called {name}; name its path"),
        )),
    }
}

/// Whether `name` is the folder of `repository` or its name on the forge.
fn goes_by(repository: &Repository, name: &str) -> bool {
    FilePath::new(&repository.path)
        .file_name()
        .is_some_and(|folder| folder == name)
        || repository.forge.as_ref().is_some_and(|forge| {
            forge.name == name || format!("{}/{}", forge.owner, forge.name) == name
        })
}
