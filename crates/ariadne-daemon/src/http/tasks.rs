//! Task endpoints: CRUD and transitions. What a task's agents say to each
//! other and the request its landing step opens are in [`super::channel`];
//! the two step calls that move it through its columns are in
//! [`super::steps`].

use std::collections::HashSet;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};

use ariadne_api::tasks::{
    AgentAssignment, CreateTaskRequest, TaskDto, TaskListQuery, TaskPageDto, TaskRowDto,
    TaskTransitionDto, TransitionRequest, UpdateTaskRequest,
};
use ariadne_core::{Actor, GoalStatus, TaskStatus};
use ariadne_store::{Goal, NewStandaloneTask, NewTask, NewTaskAgent, Task, TaskFilter, TaskUpdate};

use super::AppState;
use super::caller::{CallCtx, call_ctx, ensure_task_scope, task_ctx};
use super::convert::{task_dto_of, task_dtos_of, transition_dto};
use super::error::{ApiError, ApiResult, Json};
use super::pins;
use super::placement;

fn check_dependencies(goal: &Goal, depends_on: &[String]) -> ApiResult<()> {
    if goal.origin_goal_id.is_some() && !depends_on.is_empty() {
        return Err(ApiError::bad_request(
            "a linked goal receives tasks after their dependencies merge",
        ));
    }
    Ok(())
}

/// The models an assignment list names.
pub(super) fn models_of(agents: &[AgentAssignment]) -> Vec<String> {
    agents.iter().map(|agent| agent.model.clone()).collect()
}

/// A far host that a task can run on (hosts): it is `ready` and it holds the
/// repository of the task.
pub(super) struct FarHost {
    name: String,
    pub(super) client: ariadne_client::Client,
    /// The models the host lists.
    models: Vec<ariadne_api::models::ModelDto>,
}

/// The host that a far task of `repo` names. Refused where it is unknown or
/// not `ready`, or where it lacks the repository.
pub(super) async fn far_host(
    state: &AppState,
    host: &str,
    repo: &ariadne_store::Repository,
) -> ApiResult<FarHost> {
    let Some(dto) = state.hosts.list().into_iter().find(|h| h.name == host) else {
        return Err(ApiError::bad_request(format!(
            "unknown host {host}; `GET /v1/hosts` lists the hosts"
        )));
    };
    let endpoint = match (dto.status, crate::hosts::ready_endpoint(&dto)) {
        (ariadne_api::hosts::HostStatus::Ready, Some(endpoint)) => endpoint,
        (status, _) => {
            return Err(ApiError::conflict(format!(
                "host {host} is {}; a far task needs a ready host",
                format!("{status:?}").to_lowercase()
            )));
        }
    };
    let client = state.hosts.client(host, &endpoint);
    let unanswered = |error: ariadne_client::ClientError| {
        ApiError::new(
            StatusCode::BAD_GATEWAY,
            "host_unreachable",
            format!("host {host} did not answer: {error}"),
        )
    };
    let local = state
        .store
        .list_repositories()
        .await?
        .into_iter()
        .map(super::convert::repository_dto)
        .collect();
    let paired = crate::hosts::host_repositories(local, &client)
        .await
        .map_err(unanswered)?;
    if !paired.contains_key(&repo.id) {
        return Err(ApiError::conflict(crate::far::lacks_repository(host, repo)));
    }
    let models = client.get_json("/v1/models").await.map_err(unanswered)?;
    Ok(FarHost {
        name: host.to_string(),
        client,
        models,
    })
}

impl FarHost {
    /// The entry of `asked` in the `GET /v1/models` of the host. Refused where
    /// the host does not list it. Where `staffed`, a model that the host
    /// turned off is refused too: the orchestrator staffs the task, or the
    /// daemon places it.
    pub(super) fn model(
        &self,
        asked: &str,
        staffed: bool,
    ) -> ApiResult<&ariadne_api::models::ModelDto> {
        let host = &self.name;
        match self.models.iter().find(|model| model.id == asked) {
            None => Err(ApiError::bad_request(format!(
                "host {host} does not list the model {asked}; staff the task on a model of \
                 `GET /v1/models` on that host"
            ))),
            // A model the host turned off is the user's choice alone
            // (models-effort-and-pins, "Turned-off model left out of
            // automation"): automatic staffing applies the host's switch.
            Some(model) if staffed && !model.enabled => Err(ApiError::bad_request(format!(
                "host {host} has the model {asked} turned off; staff the task on a model that \
                 is on there, or turn it back on first"
            ))),
            Some(model) => Ok(model),
        }
    }
}

/// Refuse a far task that its host cannot run (hosts): what [`far_host`]
/// refuses, or a model of `wanted` that [`FarHost::model`] refuses.
pub(super) async fn check_host_models(
    state: &AppState,
    host: &str,
    repo: &ariadne_store::Repository,
    wanted: &[String],
    staffed: bool,
) -> ApiResult<()> {
    let far = far_host(state, host, repo).await?;
    for asked in wanted {
        far.model(asked, staffed)?;
    }
    Ok(())
}

/// Refuse a far task that its named host cannot run (hosts, "Host check before
/// a far task"): what [`check_host_models`] refuses, an effort that the model
/// of an agent does not have there, or a skill that an agent names and the host
/// lacks.
pub(super) async fn check_host(
    state: &AppState,
    host: &str,
    repo: &ariadne_store::Repository,
    agents: &[AgentAssignment],
    staffed: bool,
) -> ApiResult<()> {
    let far = far_host(state, host, repo).await?;
    for agent in agents {
        let model = far.model(&agent.model, staffed)?;
        let Some(effort) = named_effort(agent.effort.as_deref()) else {
            continue;
        };
        let efforts: Vec<String> = model.efforts.iter().map(|e| e.id.clone()).collect();
        if let Some(why) = ariadne_core::models::effort_error(Some(&efforts), effort) {
            return Err(ApiError::bad_request(format!(
                "host {host} cannot run the model {} with the effort {effort}: {why}",
                agent.model
            )));
        }
    }
    let named: Vec<String> = agents
        .iter()
        .flat_map(|agent| agent.skills.iter().cloned())
        .collect();
    check_host_skills(host, &far.client, &named).await
}

/// The effort that an assignment names: none where it leaves the choice to
/// the agent.
fn named_effort(effort: Option<&str>) -> Option<&str> {
    effort.filter(|effort| !["", "default"].contains(effort))
}

/// An entry of the `GET /v1/skills` of a host, as far as a check reads it.
#[derive(Deserialize)]
struct NamedSkill {
    name: String,
}

/// The names of the skills that the catalog of `host` has.
pub(super) async fn host_skills(
    host: &str,
    client: &ariadne_client::Client,
) -> ApiResult<HashSet<String>> {
    let skills: Vec<NamedSkill> = client
        .get_json("/v1/skills")
        .await
        .map_err(|error| far_error(host, error))?;
    Ok(skills.into_iter().map(|skill| skill.name).collect())
}

/// Refuse the first of `skills` that the catalog of `host` does not have
/// (hosts, "Skill that the far host lacks"). The local catalog does not decide.
pub(super) async fn check_host_skills(
    host: &str,
    client: &ariadne_client::Client,
    skills: &[String],
) -> ApiResult<()> {
    if skills.is_empty() {
        return Ok(());
    }
    let catalog = host_skills(host, client).await?;
    match skills.iter().find(|skill| !catalog.contains(*skill)) {
        Some(skill) => Err(ApiError::bad_request(format!(
            "host {host} has no skill called {skill}; add it there, or name a skill of \
             `GET /v1/skills` on that host"
        ))),
        None => Ok(()),
    }
}

/// The agents of a far task, pinned as the request names them. The host's
/// catalog, not this daemon's, decides which models a far task can run on
/// ([`check_host`]), and the host checks each pin again when it gets the task.
fn far_agents(assignments: &[AgentAssignment]) -> ApiResult<Vec<NewTaskAgent>> {
    assignments
        .iter()
        .map(|assignment| {
            let model: ariadne_core::models::ModelRef =
                assignment.model.parse().map_err(ApiError::bad_request)?;
            Ok(NewTaskAgent {
                step: assignment.step.clone().unwrap_or_default(),
                skills: assignment.skills.clone(),
                pin: ariadne_store::AgentPin {
                    model: model.to_string(),
                    effort: named_effort(assignment.effort.as_deref()).map(str::to_string),
                },
                brief: assignment.brief.clone(),
            })
        })
        .collect()
}

/// What a task that names no host needs of the one that takes it, beside its
/// models (see [`placement::Needs`]).
struct UnplacedNeeds<'a> {
    repo_id: &'a str,
    goal_less: bool,
    title_source: Option<&'a str>,
    named_base: Option<&'a str>,
    local_only: bool,
    issue: bool,
}

/// The agents of a task that names no host, pinned as the request names them
/// (hosts). Refused where no host could run the task, with the reason for each
/// one: a held host still could, once its hold lifts. The daemon chooses the
/// host when the task can start.
async fn unplaced_agents(
    state: &AppState,
    agents: &[AgentAssignment],
    needs: UnplacedNeeds<'_>,
    manual: bool,
) -> ApiResult<Vec<NewTaskAgent>> {
    // A model written wrong is refused as such, not as one that no host has.
    for agent in agents {
        pins::spelled(&agent.model)?;
    }
    let repo = state.store.get_repository(needs.repo_id).await?;
    let needs = placement::Needs {
        repo: &repo,
        models: &models_of(agents),
        goal_less: needs.goal_less,
        title_source: needs.title_source,
        named_base: needs.named_base,
        local_only: needs.local_only,
        issue: needs.issue,
    };
    match placement::runnable(state, needs).await? {
        Ok(true) => resolve_agents(state, agents, manual).await,
        Ok(false) => far_agents(agents),
        Err(refusals) => Err(ApiError::conflict(format!(
            "no host is eligible for this task. {}",
            placement::reasons(refusals)
        ))),
    }
}

/// Refuse a staffing whose shape does not fit the task: an agent per column
/// for a task with a workflow, exactly one agent with no `step` for a task
/// with none.
fn check_staffing_shape(assignments: &[AgentAssignment], workflow: bool) -> ApiResult<()> {
    if workflow {
        if let Some(agent) = assignments.iter().find(|agent| agent.step.is_none()) {
            return Err(ApiError::bad_request(format!(
                "the agent on {} names no step; name the column it works",
                agent.model
            )));
        }
    } else if assignments.len() != 1 || assignments[0].step.is_some() {
        return Err(ApiError::bad_request(
            "a task with no workflow takes exactly one agent, with no step",
        ));
    }
    Ok(())
}

/// The agents an assignment list asks for, in the order it names them.
///
/// An agent has nothing behind it to fall back to: every assignment names its
/// CLI and its model, and one that names no model is refused.
pub(super) async fn resolve_agents(
    state: &AppState,
    assignments: &[AgentAssignment],
    manual: bool,
) -> ApiResult<Vec<NewTaskAgent>> {
    let mut agents = Vec::with_capacity(assignments.len());
    for assignment in assignments {
        agents.push(NewTaskAgent {
            step: assignment.step.clone().unwrap_or_default(),
            skills: assignment.skills.clone(),
            pin: if manual {
                pins::chosen(
                    &state.store,
                    &state.agent_registry,
                    Some(&assignment.model),
                    assignment.effort.as_deref(),
                )
                .await?
            } else {
                pins::staffed(
                    &state.store,
                    &state.agent_registry,
                    Some(&assignment.model),
                    assignment.effort.as_deref(),
                )
                .await?
            },
            brief: assignment.brief.clone(),
        });
    }
    Ok(agents)
}

/// Create a task in a goal that left planning (orchestrator via MCP, or the
/// user). The tasks of a goal in planning come from its plan document.
#[utoipa::path(post, path = "/v1/goals/{goal_id}/tasks", tag = "tasks",
    request_body = CreateTaskRequest,
    params(("goal_id" = String, Path, description = "goal id")),
    responses((status = 201, body = TaskDto),
        (status = 200, body = TaskDto,
            description = "the task the linked goal already holds for `origin_task_id`"),
        (status = 400), (status = 409, description = "the goal is in planning, or no host can run the task"),
        (status = 502, description = "the host of a far task did not answer")))]
pub(super) async fn create(
    State(state): State<AppState>,
    Path(goal_id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<CreateTaskRequest>,
) -> ApiResult<(StatusCode, Json<TaskDto>)> {
    let ctx = call_ctx(&state.store, &headers).await?;
    if !matches!(ctx.actor, Actor::Orchestrator | Actor::User) {
        return Err(ApiError::forbidden(
            "only the orchestrator or the user may create tasks",
        ));
    }
    if let Some(session) = &ctx.session
        && session.goal_id.as_deref() != Some(goal_id.as_str())
    {
        return Err(ApiError::forbidden("session belongs to a different goal"));
    }

    let goal = state.store.get_goal(&goal_id).await?;
    // The approval of the plan document creates the tasks of a plan
    // (plan-documents).
    if goal.status() == GoalStatus::Planning {
        return Err(ApiError::conflict(
            "the goal is in planning and takes no task; write the task in its plan document, \
             and the user's approval of that creates it",
        ));
    }
    check_dependencies(&goal, &req.depends_on)?;
    if req.origin_task_id.is_some() && goal.origin_goal_id.is_none() {
        return Err(ApiError::bad_request(
            "origin_task_id names the task of a linked goal; this goal is not linked",
        ));
    }
    // A far task of a linked goal would lose its replay key (hosts).
    if req.origin_task_id.is_some()
        && req
            .host
            .as_deref()
            .is_some_and(|host| host != ariadne_api::tasks::LOCAL_HOST)
    {
        return Err(ApiError::bad_request(
            "origin_task_id and a host other than local cannot go together: the task of a \
             linked goal runs on this daemon",
        ));
    }
    if req.origin_task_id.is_none()
        && let Some(id) = &req.repo_id
        && id != &goal.repository_id
    {
        return Err(ApiError::bad_request(format!(
            "repo {id} is not the repository of goal {}",
            goal.id
        )));
    }
    let manual = ctx.actor == Actor::User;
    let origin = req.origin_task_id.clone();
    let (new, unplaced) = match prepare(&state, &goal, req, manual).await? {
        PreparedTask::Worker(draft) => {
            return super::source_tasks::create_draft(&state, *draft).await;
        }
        PreparedTask::Here { task, unplaced } => (task, unplaced),
    };
    let (task, created) = match &origin {
        // The task the goal holds for the origin task answers a repeated
        // create, so a lost answer makes no second task (hosts).
        Some(origin) => state.store.create_linked_task(new, origin).await?,
        None if unplaced => (state.store.create_unplaced_task(new).await?, true),
        None => (state.store.create_task(new).await?, true),
    };
    // The answer is the task as it was made: the wake can give it a host.
    let dto = task_dto_of(&state.store, task).await?;
    if created && (unplaced || goal.origin_goal_id.is_some()) {
        state.notify_scheduler(&dto.id);
    }
    let status = if created {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((status, Json(dto)))
}

/// A task of a goal that passed every check of its creation, before it is
/// written.
pub(super) enum PreparedTask {
    /// This daemon holds it. Where `unplaced`, the daemon chooses its host
    /// when it can start.
    Here { task: NewTask, unplaced: bool },
    /// The worker of its host holds it.
    Worker(Box<super::source_tasks::Draft>),
}

/// Check a task creation in `goal`, and make what it writes. `manual` where
/// the user staffs the task, not the orchestrator.
pub(super) async fn prepare(
    state: &AppState,
    goal: &Goal,
    req: CreateTaskRequest,
    manual: bool,
) -> ApiResult<PreparedTask> {
    check_staffing_shape(&req.agents, true)?;
    // A linked task can keep a different repository through an upgrade.
    let repo_id = match (&req.origin_task_id, &req.repo_id) {
        (Some(_), Some(id)) if id != &goal.repository_id => {
            state.store.get_repository(id).await?;
            id.clone()
        }
        _ => goal.repository_id.clone(),
    };

    // The task that runs the far task of another daemon stays here: only this
    // daemon holds its replay key (hosts).
    let unplaced = req.host.is_none() && req.origin_task_id.is_none();
    let host = match req.host.as_deref() {
        // `local` names the goal's own daemon.
        Some(ariadne_api::tasks::LOCAL_HOST) => None,
        Some(host) => {
            let repo = state.store.get_repository(&repo_id).await?;
            check_host(state, host, &repo, &req.agents, !manual).await?;
            Some(host.to_string())
        }
        None => None,
    };
    let agents = match &host {
        Some(_) => far_agents(&req.agents)?,
        None if unplaced => {
            let needs = UnplacedNeeds {
                repo_id: &repo_id,
                goal_less: false,
                title_source: None,
                named_base: goal.base_branch.as_deref(),
                local_only: false,
                issue: false,
            };
            unplaced_agents(state, &req.agents, needs, manual).await?
        }
        None => resolve_agents(state, &req.agents, manual).await?,
    };

    if let Some(host) = &host {
        let workflow = ariadne_api::tasks::TaskWorkflowContext {
            name: goal.workflow.clone(),
            steps: state
                .store
                .goal_steps(&goal.id)
                .await?
                .into_iter()
                .map(super::convert::step_dto)
                .collect::<Result<Vec<_>, _>>()?,
        };
        let draft = super::source_tasks::draft(
            state,
            super::source_tasks::Work {
                goal: Some(goal),
                base_branch: goal.base_branch.as_deref(),
                workflow: Some(workflow),
                ..Default::default()
            },
            &repo_id,
            host,
            req,
        )
        .await?;
        return Ok(PreparedTask::Worker(Box::new(draft)));
    }
    Ok(PreparedTask::Here {
        task: NewTask {
            goal_id: goal.id.clone(),
            repo_id,
            title: req.title,
            description: req.description,
            agents,
            depends_on: req.depends_on,
        },
        unplaced,
    })
}

/// Set a provisional standalone task's title as its own agent.
#[utoipa::path(put, path = "/v1/tasks/{id}/title", tag = "tasks",
    params(("id" = String, Path, description = "task id")),
    request_body = ariadne_api::goals::SetTitleRequest,
    responses((status = 200, body = TaskDto), (status = 400), (status = 403), (status = 404), (status = 409)))]
pub(super) async fn set_title(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<ariadne_api::goals::SetTitleRequest>,
) -> ApiResult<Json<TaskDto>> {
    let ctx = call_ctx(&state.store, &headers).await?;
    let task = state.store.get_task(&id).await?;
    if task.goal_id.is_some() {
        return Err(ApiError::forbidden("a task of a goal takes no agent title"));
    }
    if !ctx.session.is_some_and(|session| {
        session.is_step_agent()
            && session.task_id.as_deref() == Some(&id)
            && session.status().is_live()
    }) {
        return Err(ApiError::forbidden(
            "only this task's live agent on its execution host may set its title",
        ));
    }
    let title = super::caller::nonblank_title(&req.title)?;
    let task = state.store.set_task_title(&id, title).await?;
    Ok(Json(task_dto_of(&state.store, task).await?))
}

/// List tasks as short rows, one page at a time, newest first.
#[utoipa::path(get, path = "/v1/tasks", tag = "tasks",
    params(TaskListQuery),
    responses((status = 200, body = TaskPageDto), (status = 400)))]
pub(super) async fn list(
    State(state): State<AppState>,
    Query(q): Query<TaskListQuery>,
) -> ApiResult<Json<TaskPageDto>> {
    let after = match q.cursor.as_deref() {
        Some(cursor) => Some(ListCursor::decode(cursor).ok_or_else(|| {
            ApiError::new(
                StatusCode::BAD_REQUEST,
                "invalid_cursor",
                "the cursor is not one this list sent",
            )
        })?),
        None => None,
    };
    let tree: Option<HashSet<String>> = match &q.tree {
        Some(id) => Some(state.store.tree_task_ids(id).await?.into_iter().collect()),
        None => None,
    };
    let mut tasks = match &q.origin_task_id {
        Some(origin) => state
            .store
            .linked_task_of(origin)
            .await?
            .into_iter()
            .collect(),
        None => {
            state
                .store
                .list_tasks(TaskFilter {
                    goal_id: q.goal.clone(),
                    status: q.status,
                })
                .await?
        }
    };
    let live_goals: Option<HashSet<String>> = match q.live {
        true => Some(
            state
                .store
                .list_goals(&[GoalStatus::Planning, GoalStatus::Active])
                .await?
                .into_iter()
                .map(|goal| goal.id)
                .collect(),
        ),
        false => None,
    };
    // A tree is live while its task with no parent is: each subtask of it
    // stays in the list, ended ones too.
    let live_tops: HashSet<String> = match q.live {
        true => {
            let all = state.store.list_tasks(TaskFilter::default()).await?;
            let parents: std::collections::HashMap<&str, &str> = all
                .iter()
                .filter_map(|task| Some((task.id.as_str(), task.parent_id.as_deref()?)))
                .collect();
            let open: HashSet<&str> = all
                .iter()
                .filter(|task| {
                    task.parent_id.is_none()
                        && matches!(
                            task.status(),
                            TaskStatus::Pending | TaskStatus::Ready | TaskStatus::InProgress
                        )
                })
                .map(|task| task.id.as_str())
                .collect();
            all.iter()
                .filter(|task| {
                    let mut top = task.id.as_str();
                    while let Some(parent) = parents.get(top) {
                        top = parent;
                    }
                    open.contains(top)
                })
                .map(|task| task.id.clone())
                .collect()
        }
        false => HashSet::new(),
    };
    // A remote subtask has its parent on its source, and no parent in its row.
    let remote_parents = match q.top || q.parent.is_some() {
        true => state.store.remote_parents().await?,
        false => Default::default(),
    };
    let parent_of = |task: &Task| {
        let here = task.parent_id.as_ref();
        here.or_else(|| remote_parents.get(&task.id)).cloned()
    };
    tasks.retain(|task| {
        q.goal
            .as_ref()
            .is_none_or(|goal| task.goal_id.as_ref() == Some(goal))
            && (!q.no_goal || task.goal_id.is_none())
            && (!q.top || parent_of(task).is_none())
            && (q.parent.is_none() || parent_of(task) == q.parent)
            && tree.as_ref().is_none_or(|tree| tree.contains(&task.id))
            && q.status.is_none_or(|status| task.status() == status)
            && live_goals.as_ref().is_none_or(|live| match &task.goal_id {
                Some(goal) => live.contains(goal),
                None => live_tops.contains(&task.id),
            })
    });
    let total = tasks.len();
    // The store lists by id, and an id sorts by its time.
    tasks.reverse();
    if let Some(after) = after {
        tasks.retain(|task| task.id < after.id);
    }
    let more = tasks.len() > q.limit();
    tasks.truncate(q.limit());
    let next_cursor = tasks
        .last()
        .filter(|_| more)
        .map(|task| ListCursor::of(task).encode());
    let daemon_id = state.store.daemon_id().await?;
    let mut activity = state.store.task_session_activity(&tasks).await?;
    Ok(Json(TaskPageDto {
        tasks: task_dtos_of(&state.store, tasks)
            .await?
            .into_iter()
            .map(|task| {
                let mut row = TaskRowDto::of(task, &daemon_id);
                row.last_activity_at = activity.remove(&row.id);
                row
            })
            .collect(),
        daemon_id,
        next_cursor,
        total,
    }))
}

/// The last task of a page, as the client carries it back. A page continues
/// from that task rather than from an offset, so a task made or deleted
/// between two reads moves no other task out of the next page.
#[derive(Serialize, Deserialize)]
struct ListCursor {
    id: String,
}

impl ListCursor {
    fn of(task: &Task) -> Self {
        Self {
            id: task.id.clone(),
        }
    }

    fn encode(&self) -> String {
        URL_SAFE_NO_PAD.encode(serde_json::to_vec(self).expect("a cursor serializes"))
    }

    fn decode(cursor: &str) -> Option<Self> {
        let bytes = URL_SAFE_NO_PAD.decode(cursor).ok()?;
        serde_json::from_slice(&bytes).ok()
    }
}

/// Inspect a task.
#[utoipa::path(get, path = "/v1/tasks/{id}", tag = "tasks",
    params(("id" = String, Path, description = "task id")),
    responses((status = 200, body = TaskDto), (status = 404)))]
pub(super) async fn get(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Json<TaskDto>> {
    let task = state.store.get_task(&id).await?;
    if state.store.source_task_reference(&id).await?.is_some() {
        return Ok(Json(task_dto_of(&state.store, task).await?));
    }
    let mut dto = task_dto_of(&state.store, task.clone()).await?;
    if let (Some(host), Some(far_id)) = (&task.host, &task.far_task_id)
        && let Ok(client) = far_client(&state, host)
        && let Ok(far) = client
            .get_json::<TaskDto>(&format!("/v1/tasks/{far_id}"))
            .await
    {
        for agent in &mut dto.agents {
            if let Some(other) = far.agents.iter().find(|other| other.step == agent.step) {
                agent.model.clone_from(&other.model);
                agent.effort.clone_from(&other.effort);
                agent.session_id = other
                    .session_id
                    .as_ref()
                    .map(|session| format!("far~{id}~{session}"));
            }
        }
    }
    Ok(Json(dto))
}

/// Edit a task that is not running (orchestrator or user): pending, ready,
/// or failed and waiting for a retry.
#[utoipa::path(patch, path = "/v1/tasks/{id}", tag = "tasks",
    request_body = UpdateTaskRequest,
    params(("id" = String, Path, description = "task id")),
    responses((status = 200, body = TaskDto), (status = 404), (status = 409)))]
pub(super) async fn update(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<UpdateTaskRequest>,
) -> ApiResult<Json<TaskDto>> {
    let ctx = task_ctx(&state.store, &headers, &id).await?;
    if !matches!(ctx.actor, Actor::Orchestrator | Actor::User) {
        return Err(ApiError::forbidden(
            "only the orchestrator or the user may edit tasks",
        ));
    }
    if let Some(deps) = &req.depends_on
        && !deps.is_empty()
    {
        let task = state.store.get_task(&id).await?;
        let goal = state.store.task_goal(&task).await?;
        check_dependencies(&goal, deps)?;
    }
    // A task gets its host for what it holds: an edit and a placement never
    // cross.
    let placing = match state.store.task_unplaced(&id).await? {
        true => Some(state.placement.clone().lock_owned().await),
        false => None,
    };
    // `source_tasks::forward` sends the edit of a far task to its worker. A
    // task that has a reference here left this daemon after that look.
    if let Some(reference) = state.store.source_task_reference(&id).await? {
        return Err(ApiError::conflict(format!(
            "the task went to host {} during the edit; send the edit again",
            reference.host
        )));
    }
    let current = state.store.get_task(&id).await?;
    check_unsent_host(&state, &current).await?;
    // A subtask depends on the subtasks of its parent (goal-and-task-lifecycle,
    // "Dependencies of a subtask").
    if current.goal_id.is_none()
        && current.parent_id.is_none()
        && req.depends_on.as_ref().is_some_and(|d| !d.is_empty())
    {
        return Err(ApiError::bad_request(
            "a goal-less task takes no dependencies",
        ));
    }
    if let Some(a) = &req.agents {
        let workflowless = state.store.task_has_no_workflow(&current).await?;
        check_staffing_shape(a, !workflowless)?;
    }
    let agents = match &req.agents {
        Some(a) if current.host.is_some() => Some(far_agents(a)?),
        Some(a) if state.store.task_unplaced(&id).await? => {
            let goal_less = current.goal_id.is_none();
            let manual = ctx.actor == Actor::User;
            // A title in the same edit is the user's.
            let titled = match req.title {
                Some(_) => None,
                None => current.title_source.as_deref(),
            };
            let base = placement::named_base(&state.store, &current).await?;
            let fans_out = placement::fans_out(&state.store, &current).await?;
            let needs = UnplacedNeeds {
                repo_id: &current.repo_id,
                goal_less,
                title_source: titled,
                named_base: base.as_deref(),
                local_only: fans_out,
                issue: current.issue_url.is_some(),
            };
            Some(unplaced_agents(&state, a, needs, manual).await?)
        }
        Some(a) => Some(resolve_agents(&state, a, ctx.actor == Actor::User).await?),
        None => None,
    };
    if let (Some(host), Some(far_id)) = (&current.host, &current.far_task_id) {
        if let Some(assignments) = &req.agents {
            let repo = state.store.get_repository(&current.repo_id).await?;
            check_host(&state, host, &repo, assignments, ctx.actor != Actor::User).await?;
        }
        let client = far_client(&state, host)?;
        let mut remote = req.clone();
        remote.depends_on = None;
        let _: TaskDto = client
            .patch_json(&format!("/v1/tasks/{far_id}"), &remote)
            .await
            .map_err(|error| far_error(host, error))?;
    }
    let edits_dependencies = req.depends_on.is_some();
    let task = state
        .store
        .update_task(
            &id,
            TaskUpdate {
                agents,
                title: req.title,
                description: req.description,
                depends_on: req.depends_on,
            },
        )
        .await?;
    // The edit can name what a free host runs, and a changed dependency set
    // can free the task: look at it again.
    if placing.is_some() || edits_dependencies {
        state.notify_scheduler(&id);
    }
    let task = state.store.get_task(&task.id).await?;
    Ok(Json(task_dto_of(&state.store, task).await?))
}

pub(super) fn far_client(state: &AppState, host: &str) -> ApiResult<ariadne_client::Client> {
    let dto = state
        .hosts
        .list()
        .into_iter()
        .find(|item| item.name == host)
        .ok_or_else(|| ApiError::conflict(format!("host {host} is unknown")))?;
    let endpoint = crate::hosts::ready_endpoint(&dto).ok_or_else(|| {
        ApiError::conflict(format!(
            "host {host} is {}",
            format!("{:?}", dto.status).to_lowercase()
        ))
    })?;
    Ok(state.hosts.client(host, &endpoint))
}

async fn check_unsent_host(state: &AppState, task: &Task) -> ApiResult<()> {
    if let Some(host) = &task.host
        && task.far_task_id.is_none()
        && state.store.task_dependencies_merged(&task.id).await?
    {
        far_client(state, host)?;
    }
    Ok(())
}

pub(super) fn far_error(host: &str, error: ariadne_client::ClientError) -> ApiError {
    match error {
        ariadne_client::ClientError::Api {
            status,
            code,
            message,
            ..
        } => ApiError::new(status, &code, message),
        error => ApiError::new(
            StatusCode::BAD_GATEWAY,
            "host_unreachable",
            format!("host {host} did not answer: {error}"),
        ),
    }
}

async fn far_transition(state: &AppState, task: &Task, action: &str) -> ApiResult<Task> {
    let host = task.host.as_deref().expect("far task has a host");
    let far_id = task.far_task_id.as_deref().expect("sent task has an id");
    let far: TaskDto = far_client(state, host)?
        .post_empty(&format!("/v1/tasks/{far_id}/{action}"))
        .await
        .map_err(|error| far_error(host, error))?;
    // An answer older than a snapshot the far task worker wrote meanwhile
    // writes nothing, and the wait goes with the snapshot (daemon-link, "Older
    // snapshot after the batched read").
    state
        .store
        .mirror_far_task(
            &task.id,
            &ariadne_store::FarTaskState {
                status: far.status,
                step: far.step,
                branch: far.branch,
                pr_url: far.pr_url,
                merge_commit: far.merge_commit,
                reason: far.reason.clone(),
            },
            true,
            Some(&far.updated_at),
        )
        .await?;
    state.notify_scheduler(&task.id);
    Ok(state.store.get_task(&task.id).await?)
}

/// Request a status transition. The actor is derived from the call context.
#[utoipa::path(post, path = "/v1/tasks/{id}/transitions", tag = "tasks",
    request_body = TransitionRequest,
    params(("id" = String, Path, description = "task id")),
    responses((status = 200, body = TaskDto), (status = 404), (status = 409)))]
pub(super) async fn transition(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<TransitionRequest>,
) -> ApiResult<Json<TaskDto>> {
    let ctx = task_ctx(&state.store, &headers, &id).await?;
    ensure_task_scope(&ctx, &id)?;
    let task = apply_transition(&state, &ctx, &id, req).await?;
    Ok(Json(task_dto_of(&state.store, task).await?))
}

/// Whether `sha` could name a commit: hex digits only, 7 to 64 characters —
/// a short sha up through a full one. Checked before a `merge_commit` ever
/// reaches a git command as data: a value git could read as an option, or
/// anything that is not a sha, is refused here instead.
pub(super) fn valid_merge_commit(sha: &str) -> bool {
    (7..=64).contains(&sha.len()) && sha.bytes().all(|b| b.is_ascii_hexdigit())
}

pub(super) fn invalid_merge_commit(sha: &str) -> ApiError {
    ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        "invalid_request",
        format!("merge_commit must be a hex sha of 7 to 64 characters (got `{sha}`)"),
    )
}

/// The one status move an agent makes through this route is to give its task
/// up; every other move of a task is a step call, or the daemon's.
pub(crate) async fn apply_transition(
    state: &AppState,
    ctx: &CallCtx,
    task_id: &str,
    req: TransitionRequest,
) -> ApiResult<Task> {
    if ctx.actor == Actor::Agent && req.to != TaskStatus::Failed {
        return Err(ApiError::forbidden(
            "use the step route to complete a column",
        ));
    }
    // The agent passed its step: what comes next is the user's.
    if ctx.actor == Actor::Agent && state.store.get_task(task_id).await?.waits_for_approval() {
        return Err(ApiError::conflict(super::steps::WAITS));
    }
    if let Some(sha) = req.merge_commit.as_deref()
        && !valid_merge_commit(sha)
    {
        return Err(invalid_merge_commit(sha));
    }
    // A retry starts the task on its first column again, and runs it through
    // every column: one with nobody on it is named now, not met later with
    // the task stuck in it.
    if req.to == TaskStatus::Ready {
        let task = state.store.get_task(task_id).await?;
        let unstaffed = state.store.unstaffed_columns(&task).await?;
        if !unstaffed.is_empty() {
            return Err(ApiError::conflict(format!(
                "task {task_id} has no agent on column {}; staff it with update_task before \
                 the retry",
                unstaffed.join(", ")
            )));
        }
    }
    let task = state
        .store
        .transition_task(
            task_id,
            req.to,
            ctx.actor,
            req.reason.as_deref(),
            req.merge_commit.as_deref(),
        )
        .await?;
    // A task going back to `ready` is a task starting over, and the only way
    // there is a retry of a failed one. Whatever it was published as is not
    // its request any more — a request closed unmerged is what fails a
    // published task in the first place — so the record goes with the retry
    // rather than pointing the user at something nobody will merge. A no-op
    // for the tasks that were never published, which is most of them.
    let task = match req.to == TaskStatus::Ready {
        true => {
            state.store.clear_task_pull_request(task_id).await?;
            state.store.get_task(task_id).await?
        }
        false => task,
    };
    state.notify_scheduler(task_id);
    Ok(task)
}

/// Cancel a task: the user's, or the orchestrator's, which holds the plan
/// the task belongs to.
///
/// Who called it is read from the session header rather than assumed, so the
/// transition log says which of the two it was — and so the state machine
/// refuses a column's agent reaching for it.
#[utoipa::path(post, path = "/v1/tasks/{id}/cancel", tag = "tasks",
    params(("id" = String, Path, description = "task id")),
    responses((status = 200, body = TaskDto), (status = 403), (status = 409)))]
pub(super) async fn cancel(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<TaskDto>> {
    let ctx = task_ctx(&state.store, &headers, &id).await?;
    if matches!(ctx.actor, Actor::Orchestrator | Actor::User) {
        let task = state.store.get_task(&id).await?;
        check_unsent_host(&state, &task).await?;
        if task.far_task_id.is_some() {
            let task = far_transition(&state, &task, "cancel").await?;
            return Ok(Json(task_dto_of(&state.store, task).await?));
        }
    }
    // The task of a pull request operation is stopped as its own control
    // stops it: the ask on the request goes before the task, or the next
    // pass would start a session for an ask nobody owns (reviewing-a-request,
    // babysitting-a-request-by-hand).
    if let Some(link) = state.store.task_pull_request(&id).await?
        && let Some(operation) = link.operation()
    {
        // The stop is the user's alone: no orchestrator plans the task, and
        // its own agent ends its work through its request, never by
        // cancelling the operation.
        if ctx.actor != Actor::User {
            return Err(ApiError::forbidden(format!(
                "{} may not cancel a pull request operation's task",
                ctx.actor.as_str()
            )));
        }
        let _operation = state
            .store
            .pr_operation_lock(&link.repository_id, link.number)
            .await;
        // Read again under the lock: a stop and a start may have replaced
        // this task as the request's open one since.
        let open = state
            .store
            .task_pull_request(&id)
            .await?
            .is_some_and(|link| link.open);
        let task = state.store.get_task(&id).await?;
        if !open || task.status().is_terminal() {
            return Err(ApiError::conflict(format!(
                "task is already {}",
                task.status
            )));
        }
        let stopped = state
            .store
            .stop_pr_operation(
                &link.repository_id,
                link.number,
                operation,
                &format!("cancelled by {}", ctx.actor.as_str()),
            )
            .await?
            .ok_or_else(|| ApiError::conflict("task is already ended"))?;
        if let Some(row) = state
            .store
            .pull_request_by_number(&link.repository_id, link.number)
            .await?
        {
            state.notify_scheduler_pull_request(&row.id);
        }
        state.notify_scheduler(&stopped.id);
        return Ok(Json(task_dto_of(&state.store, stopped).await?));
    }
    let reason = format!("cancelled by {}", ctx.actor.as_str());
    let task = apply_transition(
        &state,
        &ctx,
        &id,
        TransitionRequest {
            to: TaskStatus::Cancelled,
            reason: Some(reason),
            merge_commit: None,
        },
    )
    .await?;
    Ok(Json(task_dto_of(&state.store, task).await?))
}

/// Retry a failed task: failed -> ready, which starts it on its first column
/// again. The user's call, and the orchestrator's — the daemon wakes it when
/// a task fails, and retrying is one of the three answers it has. A task
/// with a column nobody staffs is refused by that column's name.
#[utoipa::path(post, path = "/v1/tasks/{id}/retry", tag = "tasks",
    params(("id" = String, Path, description = "task id")),
    responses((status = 200, body = TaskDto), (status = 403), (status = 409)))]
pub(super) async fn retry(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<TaskDto>> {
    let ctx = task_ctx(&state.store, &headers, &id).await?;
    if matches!(ctx.actor, Actor::Orchestrator | Actor::User) {
        let task = state.store.get_task(&id).await?;
        check_unsent_host(&state, &task).await?;
        if task.far_task_id.is_some() {
            let task = far_transition(&state, &task, "retry").await?;
            return Ok(Json(task_dto_of(&state.store, task).await?));
        }
    }
    let reason = format!("retried by {}", ctx.actor.as_str());
    let task = apply_transition(
        &state,
        &ctx,
        &id,
        TransitionRequest {
            to: TaskStatus::Ready,
            reason: Some(reason),
            merge_commit: None,
        },
    )
    .await?;
    Ok(Json(task_dto_of(&state.store, task).await?))
}

/// Delete a task that ended, with its sessions, events and usage. Only the
/// user deletes one. The branch and the worktree stay on disk
/// (goal-and-task-lifecycle, "Branch and worktree of a deleted task").
#[utoipa::path(delete, path = "/v1/tasks/{id}", tag = "tasks",
    params(("id" = String, Path, description = "task id")),
    responses(
        (status = 204),
        (status = 403),
        (status = 404),
        (status = 409, description = "the task has not ended, a task that can still run depends on it, or its host cannot delete it")
    ))]
pub(super) async fn delete(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    let ctx = call_ctx(&state.store, &headers).await?;
    if ctx.actor != Actor::User {
        return Err(ApiError::forbidden("only the user may delete a task"));
    }
    let task = state.store.get_task(&id).await?;
    if sent_here(&state, &id).await? {
        return Err(ApiError::conflict(
            "another daemon owns this task; delete it there",
        ));
    }
    state.store.check_task_deletable(&task).await?;
    delete_far_subtasks(&state, &id).await?;
    // The legacy far tasks of the tree: the task itself, and each linked
    // subtask of a task from a goal.
    for id in state.store.tree_task_ids(&id).await? {
        let task = state.store.get_task(&id).await?;
        if state.store.source_task_reference(&id).await?.is_none()
            && let (Some(host), Some(far_id)) = (&task.host, &task.far_task_id)
        {
            delete_far(&state, host, &format!("/v1/tasks/{far_id}")).await?;
        }
    }
    delete_here(&state, &id).await
}

/// Whether another daemon sent task `id` here, or the task above it that this
/// daemon made it for (hosts, "Subtasks of a far task").
pub(super) async fn sent_here(state: &AppState, id: &str) -> ApiResult<bool> {
    let top = state.store.top_task_id(id).await?;
    Ok(state.store.remote_task_context(&top).await?.is_some())
}

/// Delete the copy of each far subtask below task `id` on its worker (hosts,
/// "Deletion of a parent with far subtasks"). Each worker is asked who it is
/// before the first copy goes, so a host that is away changes nothing. A far
/// subtask that its worker made goes with its parent there.
async fn delete_far_subtasks(state: &AppState, id: &str) -> ApiResult<()> {
    let mut copies = Vec::new();
    for subtask in state.store.tree_task_ids(id).await? {
        let Some(reference) = state.store.source_task_reference(&subtask).await? else {
            continue;
        };
        let of_far_parent = match &reference.parent_id {
            Some(parent) => state.store.source_task_reference(parent).await?.is_some(),
            None => false,
        };
        if !of_far_parent {
            super::source_tasks::check_owner_answers(state, &reference).await?;
            copies.push(reference);
        }
    }
    for copy in copies {
        delete_far(state, &copy.host, &format!("/v1/remote-tasks/{}", copy.id)).await?;
    }
    Ok(())
}

/// Take down what still runs for task `id`, then delete its record. The rows
/// of its sessions go with it, and an agent that outlived them is one the
/// daemon can no longer name.
pub(super) async fn delete_here(state: &AppState, id: &str) -> ApiResult<StatusCode> {
    // The subtasks go with the task (goal-and-task-lifecycle, "Deletion of a
    // task with subtasks"), so what runs for each of them ends too.
    let tree = state.store.tree_task_ids(id).await?;
    for task_id in &tree {
        for session in state
            .store
            .list_sessions(ariadne_store::SessionFilter {
                task_id: Some(task_id.clone()),
                live_only: true,
                ..Default::default()
            })
            .await?
        {
            let ended = if session.seat() == Some(ariadne_core::Seat::Explainer) {
                state
                    .launcher
                    .end_explainer(&session, "the task was deleted")
                    .await
            } else {
                state.launcher.kill_session(&session.id).await
            };
            ended.map_err(|e| ApiError::conflict(e.to_string()))?;
        }
    }
    for task_id in &tree {
        state.launcher.branches.unwatch(task_id);
    }
    state.store.delete_task(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Delete the copy of a task at `path` on `host`. A copy that is gone is
/// deleted already, and a host that is no longer configured keeps its copy.
pub(super) async fn delete_far(state: &AppState, host: &str, path: &str) -> ApiResult<()> {
    if !state.hosts.list().iter().any(|item| item.name == host) {
        return Ok(());
    }
    match far_client(state, host)?
        .send_no_content::<()>(axum::http::Method::DELETE, path, None)
        .await
    {
        Ok(()) => Ok(()),
        Err(ariadne_client::ClientError::Api { status, .. }) if status == StatusCode::NOT_FOUND => {
            Ok(())
        }
        Err(ariadne_client::ClientError::Api { status, .. })
            if status == StatusCode::METHOD_NOT_ALLOWED =>
        {
            Err(ApiError::conflict(format!(
                "the Ariadne of host {host} cannot delete a task; upgrade Ariadne on host {host}"
            )))
        }
        Err(error) => Err(far_error(host, error)),
    }
}

/// Transition audit log of a task.
#[utoipa::path(get, path = "/v1/tasks/{id}/transitions", tag = "tasks",
    params(("id" = String, Path, description = "task id")),
    responses((status = 200, body = [TaskTransitionDto])))]
pub(super) async fn list_transitions(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Json<Vec<TaskTransitionDto>>> {
    state.store.get_task(&id).await?;
    let rows = state.store.list_task_transitions(&id).await?;
    Ok(Json(rows.into_iter().map(transition_dto).collect()))
}

/// Create a task. The user creates one with no parent, which runs the
/// workflow that the request names, else the default of its repository. The
/// agent of a fan-out step creates a subtask.
#[utoipa::path(post, path = "/v1/tasks", tag = "tasks",
    request_body = ariadne_api::tasks::CreateStandaloneTaskRequest,
    responses((status = 201, body = TaskDto),
        (status = 400, description = "invalid request, such as a base that is no branch name"),
        (status = 403), (status = 404),
        (status = 409,
            description = "the named base branch cannot be looked up, made or pushed")))]
pub(super) async fn create_standalone(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ariadne_api::tasks::CreateStandaloneTaskRequest>,
) -> ApiResult<(StatusCode, Json<TaskDto>)> {
    // The create runs to its end in a task of its own: a caller that hangs up
    // during a slow push cannot leave a base branch with no task.
    tokio::spawn(run_create_standalone(state, headers, req))
        .await
        .map_err(|error| ariadne_store::StoreError::Invalid(error.to_string()))?
}

async fn run_create_standalone(
    state: AppState,
    headers: HeaderMap,
    req: ariadne_api::tasks::CreateStandaloneTaskRequest,
) -> ApiResult<(StatusCode, Json<TaskDto>)> {
    let ctx = call_ctx(&state.store, &headers).await?;
    if req.parent_id.is_some() {
        return create_subtask(&state, &ctx, req).await;
    }
    if ctx.actor != Actor::User {
        return Err(ApiError::forbidden(
            "only the user may create a task with no parent",
        ));
    }
    if req.parent_step.is_some() || !req.depends_on.is_empty() {
        return Err(ApiError::bad_request(
            "`parent_step` and `depends_on` are of a subtask; name its `parent_id`",
        ));
    }
    let repo_id = req
        .repo_id
        .clone()
        .ok_or_else(|| ApiError::bad_request("a task with no parent needs a `repo_id`"))?;
    let title = req.title.unwrap_or_default();
    let (_, title_source) = ariadne_store::creation_title(&title, &req.description)?;
    // Each task runs a workflow (workflows, "Workflow of a task").
    let workflow = match req.workflow {
        Some(workflow) => workflow,
        None => state.store.get_repository(&repo_id).await?.default_workflow,
    };
    check_staffing_shape(&req.agents, true)?;
    // A task with a fan-out step that names no host stays here, so that each
    // of its subtasks can go to each host (hosts, "Task with a fan-out step
    // and no host").
    let fans_out = state.store.workflow_fans_out(&workflow).await?;
    let host = match req.host.as_deref() {
        None | Some(ariadne_api::tasks::LOCAL_HOST) => None,
        Some(host) => {
            let repo = state.store.get_repository(&repo_id).await?;
            check_host(&state, host, &repo, &req.agents, false).await?;
            Some(host.to_string())
        }
    };
    if let Some(host) = &host {
        let mut agents = far_agents(&req.agents)?;
        let landing = state.store.get_repository(&repo_id).await?.landing();
        let steps = state
            .store
            .standalone_task_steps(Some(&workflow), landing, &mut agents)
            .await?
            .into_iter()
            .map(super::convert::step_dto)
            .collect::<Result<Vec<_>, _>>()?;
        let workflow = ariadne_api::tasks::TaskWorkflowContext {
            name: workflow,
            steps,
        };
        let request = CreateTaskRequest {
            title,
            description: req.description,
            repo_id: Some(repo_id.clone()),
            agents: req.agents,
            depends_on: Vec::new(),
            host: Some(host.clone()),
            origin_task_id: None,
        };
        let draft = super::source_tasks::draft(
            &state,
            super::source_tasks::Work {
                base_branch: req.base_branch.as_deref(),
                workflow: Some(workflow),
                issue_url: req.issue_url,
                ..Default::default()
            },
            &repo_id,
            host,
            request,
        )
        .await?;
        let named_base = if let Some(base) = &req.base_branch {
            let repo = state.store.get_repository(&repo_id).await?;
            super::repositories::valid_base(&state, &repo, base).await?;
            Some(super::repositories::take_base(&state, &repo, base).await?)
        } else {
            None
        };
        let made = super::source_tasks::create_draft(&state, draft).await;
        if let (Err(_), Some(named_base)) = (&made, named_base) {
            state.launcher.git.drop_base(named_base).await;
        }
        return made;
    }
    let unplaced = req.host.is_none();
    let agents = match unplaced {
        true => {
            let needs = UnplacedNeeds {
                repo_id: &repo_id,
                goal_less: true,
                title_source,
                named_base: req.base_branch.as_deref(),
                local_only: fans_out,
                issue: req.issue_url.is_some(),
            };
            unplaced_agents(&state, &req.agents, needs, true).await?
        }
        false => resolve_agents(&state, &req.agents, true).await?,
    };
    let mut named_base = None;
    if let Some(base) = &req.base_branch {
        let repo = state.store.get_repository(&repo_id).await?;
        super::repositories::valid_base(&state, &repo, base).await?;
        // The store refuses a bad workflow or skill, but only after the push.
        state
            .store
            .check_standalone_staffing(Some(&workflow), repo.landing(), &agents)
            .await?;
        named_base = Some(super::repositories::take_base(&state, &repo, base).await?);
    }
    let new = NewStandaloneTask {
        repo_id,
        title,
        description: req.description,
        workflow: Some(workflow),
        agents,
        base_branch: req.base_branch,
        issue_url: req.issue_url,
    };
    let made = match unplaced {
        true => state.store.create_unplaced_standalone_task(new).await,
        false => state.store.create_standalone_task(new).await,
    };
    if let (Err(_), Some(named_base)) = (&made, named_base) {
        state.launcher.git.drop_base(named_base).await;
    }
    let task = made?;
    // The answer is the task as it was made: the wake can give it a host.
    let dto = task_dto_of(&state.store, task).await?;
    state.notify_scheduler(&dto.id);
    Ok((StatusCode::CREATED, Json(dto)))
}

/// Create a subtask of the task that `req` names as its parent
/// (goal-and-task-lifecycle, "Creation of a subtask"). The user creates one,
/// and the agent of the fan-out step that the subtask belongs to.
async fn create_subtask(
    state: &AppState,
    ctx: &CallCtx,
    req: ariadne_api::tasks::CreateStandaloneTaskRequest,
) -> ApiResult<(StatusCode, Json<TaskDto>)> {
    let parent_id = req.parent_id.clone().unwrap_or_default();
    // The parent gives each of these, so a create that names one is wrong.
    let given = [
        ("repo_id", req.repo_id.is_some()),
        ("workflow", req.workflow.is_some()),
        ("base_branch", req.base_branch.is_some()),
    ];
    if req.issue_url.is_some() {
        return Err(ApiError::bad_request(
            "a subtask takes no `issue_url`: the issue belongs to the task at the top of its tree",
        ));
    }
    if let Some((field, _)) = given.iter().find(|(_, named)| *named) {
        return Err(ApiError::bad_request(format!(
            "a subtask takes no `{field}`: its parent gives it"
        )));
    }
    // The worker of a far parent makes its subtasks (hosts, "Create of a
    // subtask of a far task at the source").
    if let Some(parent) = state.store.source_task_reference(&parent_id).await? {
        if ctx.session.is_some() {
            return Err(ApiError::forbidden(format!(
                "task {parent_id} runs on host {}; its agent there creates its subtasks",
                parent.host
            )));
        }
        return super::source_tasks::create_far_subtask(state, &parent, req).await;
    }
    let far_host = req
        .host
        .as_deref()
        .filter(|host| *host != ariadne_api::tasks::LOCAL_HOST);
    // A task of another daemon keeps its tree here (hosts, "Named host under
    // a far task").
    let in_far_tree = sent_here(state, &parent_id).await?;
    if let Some(host) = far_host
        && in_far_tree
    {
        return Err(ApiError::bad_request(format!(
            "task {parent_id} runs here, on the host {}, and its subtasks run on the same \
             host; leave out the host {host}",
            ariadne_api::tasks::LOCAL_HOST
        )));
    }
    let (parent, step) = state
        .store
        .subtask_place(&parent_id, req.parent_step.as_deref())
        .await?;
    orchestrator_of(state, ctx, &parent, &step.id).await?;
    let title = req.title.unwrap_or_default();
    if title.trim().is_empty() {
        return Err(ApiError::bad_request("a subtask needs a `title`"));
    }
    if let Some(agent) = req.agents.iter().find(|agent| agent.step.is_none()) {
        return Err(ApiError::bad_request(format!(
            "the agent on {} names no step; name the step of the subflow it works",
            agent.model
        )));
    }
    let manual = ctx.actor == Actor::User;
    let base = placement::subtask_base(&parent);
    if let Some(host) = far_host {
        let repo = state.store.get_repository(&parent.repo_id).await?;
        check_host(state, host, &repo, &req.agents, !manual).await?;
        let mut staffed = far_agents(&req.agents)?;
        let (name, steps) = state
            .store
            .subtask_steps(&parent, &step, &mut staffed)
            .await?;
        let steps = steps
            .into_iter()
            .map(super::convert::step_dto)
            .collect::<Result<Vec<_>, _>>()?;
        let work = super::source_tasks::Work {
            parent: Some(ariadne_api::tasks::RemoteTaskParent {
                id: parent.id.clone(),
                title: parent.title.clone(),
                step: step.id,
            }),
            base_branch: base.as_deref(),
            workflow: Some(ariadne_api::tasks::TaskWorkflowContext { name, steps }),
            ..Default::default()
        };
        let request = CreateTaskRequest {
            title: title.trim().to_string(),
            description: req.description,
            repo_id: None,
            agents: req.agents,
            depends_on: req.depends_on,
            host: None,
            origin_task_id: None,
        };
        let draft = super::source_tasks::draft(state, work, &parent.repo_id, host, request).await?;
        return super::source_tasks::create_draft(state, draft).await;
    }
    let unplaced = req.host.is_none() && !in_far_tree;
    let agents = match unplaced {
        true => {
            let fans_out = step
                .subflow
                .iter()
                .flatten()
                .any(ariadne_store::GoalStep::fans_out);
            let needs = UnplacedNeeds {
                repo_id: &parent.repo_id,
                goal_less: true,
                title_source: None,
                named_base: base.as_deref(),
                local_only: fans_out,
                issue: false,
            };
            unplaced_agents(state, &req.agents, needs, manual).await?
        }
        false => resolve_agents(state, &req.agents, manual).await?,
    };
    let task = state
        .store
        .create_subtask(ariadne_store::NewSubtask {
            parent_id,
            parent_step: Some(step.id),
            title,
            description: req.description,
            agents,
            depends_on: req.depends_on,
            unplaced,
        })
        .await?;
    let dto = task_dto_of(&state.store, task).await?;
    state.notify_scheduler(&dto.id);
    Ok((StatusCode::CREATED, Json(dto)))
}

/// Let the user through, and the agent of fan-out step `step` of `parent`:
/// the orchestrator of each subtask of that step (goal-and-task-lifecycle,
/// "Orchestrator of a subtask"). Each other agent is refused.
pub(super) async fn orchestrator_of(
    state: &AppState,
    ctx: &CallCtx,
    parent: &Task,
    step: &str,
) -> ApiResult<()> {
    let Some(session) = &ctx.session else {
        return Ok(());
    };
    let refused = || {
        ApiError::forbidden(format!(
            "only the agent of the step {step} of task {} acts on its subtasks",
            parent.id
        ))
    };
    if !session.orchestrates_task() || session.task_id.as_deref() != Some(&parent.id) {
        return Err(refused());
    }
    let steps = state.store.task_steps(parent).await?;
    let column = ariadne_store::agent_column(&steps, step);
    let agent = state
        .store
        .list_task_agents(&parent.id)
        .await?
        .into_iter()
        .find(|agent| agent.step == column);
    match agent {
        Some(agent) if session.task_agent_id.as_deref() == Some(&agent.id) => Ok(()),
        _ => Err(refused()),
    }
}
