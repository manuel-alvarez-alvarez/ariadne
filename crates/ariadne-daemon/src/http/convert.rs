//! Store entity -> API DTO conversions.
//!
//! Every one of them is the same shape: most fields come across unchanged,
//! and a few do not — a column the store keeps as text and the API as an
//! enum, a derived flag, a name the caller loaded. Only the second kind is
//! worth reading, so [`dto!`] is what writes the first.

use std::collections::HashMap;

use ariadne_api::dashboards::DashboardDto;
use ariadne_api::events::AgentEventDto;
use ariadne_api::explanations::{
    AnchorSide, ExplanationDto, ExplanationStatus, ExplanationSubjectKind,
};
use ariadne_api::goals::{GoalDto, GoalUsageDto, LinkedGoalDto};
use ariadne_api::permissions::{
    LearnedPermissionDto, LearnedPermissionLevel, LearnedPermissionScope, LearnedPermissionTarget,
};
use ariadne_api::plan_documents::{PlanDocumentDto, PlanReviewDto};
use ariadne_api::repositories::{ForgeDto, RepositoryDto};
use ariadne_api::sessions::{SessionDto, SessionEntryDto};
use ariadne_api::skills::{SkillDto, SkillSeat};
use ariadne_api::tasks::{AgentUsageDto, TaskAgentDto, TaskDto, TaskTransitionDto, TaskUsageDto};
use ariadne_api::usage::TokenUsageDto;
use ariadne_api::workflows::{
    IncludeForm, InvalidWorkflowDto, ParsedWorkflowDto, StepForm, WorkflowDto, WorkflowEntryDto,
    WorkflowIncludeDto, WorkflowMemberDto, WorkflowStepDto,
};
use ariadne_core::models::agent_of;
use ariadne_core::workflow::{StepGate, Workflow, WorkflowEntry, WorkflowStep};
use ariadne_core::{Seat, TokenUsage};
use ariadne_store::{self as store, AgentUsage, SessionFilter, Store, StoreError};

/// One conversion per entity: the fields that are not a straight move, then
/// `..` and the ones that are.
///
/// The computed fields are written out first in the struct literal as well as
/// in the macro, because several of them borrow the row (`row.status()`) and
/// a field moved out of it first would have left it partially moved.
macro_rules! dto {
    ($(
        $(#[$doc:meta])*
        $vis:vis fn $name:ident($row:ident: $src:ty $(, $arg:ident: $arg_ty:ty)* $(,)?) -> $dst:ident {
            $($computed:ident: $expr:expr,)*
            .. $($moved:ident),* $(,)?
        }
    )*) => { $(
        $(#[$doc])*
        $vis fn $name($row: $src $(, $arg: $arg_ty)*) -> $dst {
            $dst {
                $($computed: $expr,)*
                $($moved: $row.$moved,)*
            }
        }
    )* };
}

dto! {
    pub(crate) fn explanation_dto(e: store::Explanation) -> ExplanationDto {
        subject_kind: match e.subject() {
            store::ExplanationSubject::Task(_) => ExplanationSubjectKind::Task,
            store::ExplanationSubject::PullRequest(_) => ExplanationSubjectKind::PullRequest,
        },
        subject_id: match e.subject() {
            store::ExplanationSubject::Task(id) | store::ExplanationSubject::PullRequest(id) => id,
        },
        status: match e.status.as_str() {
            "running" => ExplanationStatus::Running,
            "done" => ExplanationStatus::Done,
            _ => ExplanationStatus::Failed,
        },
        steps: serde_json::from_str(&e.steps).unwrap_or_default(),
        .. id, head_sha, session_id, model, effort, error, created_at, ended_at
    }

    pub(crate) fn plan_document_dto(
        d: store::PlanDocument,
        review: Option<PlanReviewDto>,
    ) -> PlanDocumentDto {
        author: Some(d.author),
        review: review,
        .. goal_id, revision, text, problems, approved_revision, other_author_revision
    }

    pub(crate) fn dashboard_dto(d: store::Dashboard) -> DashboardDto {
        builtin: d.is_builtin(),
        document_is_default: d.document_is_default(),
        document: serde_json::from_str(d.document_text()).unwrap_or(serde_json::Value::Null),
        .. name, created_at, updated_at
    }
    pub(crate) fn skill_dto(s: store::Skill) -> SkillDto {
        seat: match s.seat() {
            store::SkillSeat::Orchestrator => SkillSeat::Orchestrator,
            store::SkillSeat::Task => SkillSeat::Task,
            store::SkillSeat::PullRequest => SkillSeat::PullRequest,
            store::SkillSeat::Explainer => SkillSeat::Explainer,
        },
        scope: s.scope(),
        summary: s.summary().to_string(),
        document: s.document_text().to_string(),
        document_is_default: s.document_is_default(),
        builtin: s.is_builtin(),
        .. name, created_at, updated_at
    }

    pub(crate) fn repository_dto(r: store::Repository) -> RepositoryDto {
        permission_mode: r.permission_mode(),
        landing: r.landing(),
        specification: r.specification(),

        forge: r.forge.map(forge_dto),
        .. id, path, base_branch, description, default_workflow, auto_merge, created_at, updated_at
    }

    fn forge_dto(f: store::ForgeIntegration) -> ForgeDto {
        kind: f.kind(),
        webhook: ariadne_api::repositories::WebhookDto {
            state: f.webhook_state,
            url: f.webhook_url,
            error: f.webhook_error,
            last_delivery_at: f.webhook_last_delivery_at,
            fetch_error: f.fetch_error,
            rights_refused: f.webhook_rights_refused,
        },
        webhook_enabled: f.webhook_enabled,
        poll_interval_minutes: f.poll_interval_minutes.and_then(|m| u32::try_from(m).ok()),
        .. host, owner, name, remote, enabled, login
    }

    /// `repository` is the goal's repository, `usage` its rollup and `steps`
    /// the columns it snapshotted, all of which the caller loads.
    fn goal_dto(
        g: store::Goal,
        repository: RepositoryDto,
        usage: GoalUsageDto,
        steps: Vec<WorkflowStepDto>,
        base_branch: String,
    ) -> GoalDto {
        status: g.status(),
        linked: g.origin_goal_id.map(|origin_goal_id| LinkedGoalDto { origin_goal_id }),
        steps: steps,
        repository: repository,
        base_branch: base_branch,
        usage: usage,
        .. id, title, title_source, description, issue_url, orchestrated, model, effort, workflow,
           created_at, updated_at
    }

    /// `skills` is the agent's skill names in load order, which the caller
    /// loads beside the row; `session_id` is this agent's live session, which
    /// the caller finds among the task's.
    fn task_agent_dto(
        a: store::TaskAgent,
        skills: Vec<String>,
        session_id: Option<String>,
    ) -> TaskAgentDto {
        skills: skills,
        session_id: session_id,
        .. id, model, effort, brief, step
    }

    /// The agents come from the caller, which loads them with their skills,
    /// in the order the orchestrator listed them. So does `reason`, which only
    /// an ended or held task has. `sessions` holds the task's live ones, which
    /// each agent's is found among.
    fn task_dto(
        t: store::Task,
        agents: Vec<(store::TaskAgent, Vec<String>)>,
        sessions: &[(String, String)],
        depends_on: Vec<String>,
        usage: TaskUsageDto,
        reason: Option<String>,
        operation: Option<ariadne_core::workflow::PrOperation>,
    ) -> TaskDto {
        execution_context: None,
        workflow: None,
        steps: Vec::new(),
        subtasks: Vec::new(),
        members: Vec::new(),
        tree_usage: usage.total,
        base_branch: String::new(),
        status: t.status(),
        operation: operation,
        stalled: t.is_stalled(),
        host_unreachable: t.is_host_unreachable(),
        host: t.host.clone().unwrap_or_else(|| ariadne_api::tasks::LOCAL_HOST.into()),
        host_daemon_id: String::new(),
        host_pending: false,
        agents: agents
            .into_iter()
            .map(|(a, skills)| {
                let session_id = live_session_id(&a.id, sessions);
                task_agent_dto(a, skills, session_id)
            })
            .collect(),
        depends_on: depends_on,
        stacked_on: Vec::new(),
        usage: usage,
        reason: reason,
        landing: t.landing(),
        wait: t.wait(),
        .. id, goal_id, parent_id, parent_step, repo_id, title, title_source, title_session_id, description, issue_url, branch, worktree_path, step,
           merge_commit, pr_url, created_at, updated_at
    }

    pub(crate) fn transition_dto(t: store::TaskTransition) -> TaskTransitionDto {
        .. id, from_status, to_status, actor, reason, created_at, from_step, to_step
    }

    /// `usage` is what this session has spent and `step` is the workflow
    /// column its `task_agent_id` works, both loaded by the caller.
    fn session_dto(s: store::AgentSession, usage: TokenUsageDto, step: Option<String>) -> SessionDto {
        seat: s.seat(),
        status: s.status(),
        attention_reason: s.attention_reason(),
        usage: usage,
        step: step,
        host: ariadne_api::tasks::LOCAL_HOST.into(),
        host_daemon_id: String::new(),
        context_used: s.context_used.and_then(|value| u64::try_from(value).ok()),
        context_size: s.context_size.and_then(|value| u64::try_from(value).ok()),
        .. id, goal_id, task_id, task_agent_id, model, effort, internal_session_id,
           worktree_path, attention_since,
           last_activity_at, created_at, ended_at, switched_from, pull_request_id
    }
}

pub(crate) fn learned_permission_dto(row: store::LearnedPermission) -> LearnedPermissionDto {
    let json = |text: &str| serde_json::from_str(text).unwrap_or(serde_json::Value::Null);
    LearnedPermissionDto {
        tool_call: json(&row.tool_call),
        options: json(&row.options),
        target: match row.target.as_str() {
            "auto" => LearnedPermissionTarget::Auto,
            "learn" => LearnedPermissionTarget::Learn,
            "ai" => LearnedPermissionTarget::Ai,
            _ => LearnedPermissionTarget::Ask,
        },
        output: row.output.as_deref().map(json),
        level: match row.level.as_str() {
            "once" => LearnedPermissionLevel::Once,
            "family" => LearnedPermissionLevel::Family,
            _ => LearnedPermissionLevel::Command,
        },
        scope: match row.scope.as_str() {
            "all" => LearnedPermissionScope::All,
            _ => LearnedPermissionScope::Repository,
        },
        risk_tags: serde_json::from_str(&row.risk_tags).unwrap_or_default(),
        key: row.key,
        family: row.family,
        id: row.id,
        repository_id: row.repository_id,
        tool_name: row.tool_name,
        selected_option: row.selected_option,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }
}

/// Not in the [`dto!`] block above: `summary` is built from both `kind` and
/// `payload` together, which the macro's one-expression-per-field shape has
/// no room for.
pub(crate) fn event_dto(e: store::AgentEvent) -> AgentEventDto {
    let payload: serde_json::Value =
        serde_json::from_str(&e.payload).unwrap_or(serde_json::Value::Null);
    let summary = super::classify::summarize(&e.kind, &payload);
    AgentEventDto {
        id: e.id,
        session_id: e.session_id,
        task_id: e.task_id,
        kind: e.kind,
        payload,
        summary,
        created_at: e.created_at,
    }
}

/// This agent's live session, so the orchestrator finds a session
/// `switch_session` can act on. An agent between runs carries none.
/// `sessions` holds the live ones of the task, each as agent and session id.
fn live_session_id(agent_id: &str, sessions: &[(String, String)]) -> Option<String> {
    sessions
        .iter()
        .find(|(agent, _)| agent == agent_id)
        .map(|(_, session)| session.clone())
}

/// [`task_dto`] with everything it needs loaded from the store: the agents
/// staffed on the task with the skills each one loads, the dependencies, and
/// what has been spent.
///
/// The skills beside every agent are what a task is read for: an agent is its
/// skills, and no prompt can teach a reader to read an id.
pub(crate) async fn task_dto_of(store: &Store, task: store::Task) -> Result<TaskDto, StoreError> {
    let mut dtos = task_dtos_of(store, vec![task]).await?;
    Ok(dtos.pop().expect("one task in, one task out"))
}

/// [`task_dto_of`] for many tasks, in the order given. The store reads what
/// they all need at once ([`Store::task_list_parts`]), so the number of
/// queries stays the same whatever the number of tasks and agents.
pub(crate) async fn task_dtos_of(
    store: &Store,
    mut tasks: Vec<store::Task>,
) -> Result<Vec<TaskDto>, StoreError> {
    if tasks.is_empty() {
        return Ok(Vec::new());
    }
    let parts = store.task_list_parts(&tasks).await?;
    // A host wait is set after the scheduler made the task ready. A task
    // read before that is stale: read it again, and look the wait up again
    // only then, so the status and the wait come from one moment. A wait
    // seen once is never paired with the first, older status.
    let mut waits: Vec<Option<String>> = tasks.iter().map(|t| store.task_wait(t)).collect();
    let stale: Vec<&str> = tasks
        .iter()
        .zip(&waits)
        .filter(|(task, wait)| wait.is_some() && task.status() == ariadne_core::TaskStatus::Pending)
        .map(|(task, _)| task.id.as_str())
        .collect();
    if !stale.is_empty() {
        let fresh: HashMap<String, store::Task> = store
            .tasks_by_id(&stale)
            .await?
            .into_iter()
            .map(|task| (task.id.clone(), task))
            .collect();
        for (task, wait) in tasks.iter_mut().zip(&mut waits) {
            if let Some(row) = fresh.get(&task.id) {
                *wait = store.task_wait(row);
                *task = row.clone();
            }
        }
    }
    let ended = store.ended_reasons(&tasks).await?;
    let reports = store.approval_reports(&tasks).await?;
    let daemon_id = store.daemon_id().await?;

    tasks
        .into_iter()
        .zip(waits)
        .map(|(task, wait)| {
            let id = task.id.clone();
            let depends_on = parts.depends_on.get(&id).cloned().unwrap_or_default();
            let stacked_on = parts.stacked_on.get(&id).cloned().unwrap_or_default();
            let base_branch = parts.base_branches.get(&id).cloned().unwrap_or_default();
            if let Some(reference) = parts.references.get(&id) {
                let mut dto = super::source_tasks::reference_dto(
                    &id,
                    reference.clone(),
                    depends_on,
                    stacked_on,
                )?;
                // The cache of a worker that has not answered, or of one of an
                // older release, holds no base.
                if dto.base_branch.is_empty() {
                    dto.base_branch = base_branch;
                }
                // Each subtask of the tree has its own record here (hosts,
                // "Usage of far subtasks").
                if let Some(usage) = parts.tree_usage.get(&id) {
                    dto.tree_usage = (*usage).into();
                }
                // What this daemon waits for comes before the wait that the
                // worker last said.
                if let Some(wait) = wait {
                    dto.reason = Some(wait);
                }
                return Ok(dto);
            }
            let staffing = parts.staffing.get(&id).cloned().unwrap_or_default();
            let usage =
                arranged_usage(staffing.usage, &staffing.agents, &staffing.unstaffed_skills);
            let link = parts.pull_requests.get(&id);
            let operation = link.and_then(|link| link.operation());
            // A review or babysit task works on a request without opening one,
            // so the response names that request; the stored `pr_url` stays as
            // it is.
            let mut task = task;
            if let Some(link) = link
                && task.pr_url.is_none()
            {
                task.pr_url = Some(link.url.clone());
            }
            let workflow = parts.workflows.get(&id).cloned();
            let steps = parts
                .steps
                .get(&id)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(step_dto)
                .collect::<Result<Vec<_>, _>>()?;
            let reason = reports
                .get(&id)
                .cloned()
                .or(wait)
                .or_else(|| ended.get(&id).cloned());
            let sessions = parts.live_sessions.get(&id).map_or(&[][..], Vec::as_slice);
            let mut dto = task_dto(
                task,
                staffing.agents,
                sessions,
                depends_on,
                usage,
                reason,
                operation,
            );
            dto.host_daemon_id = daemon_id.clone();
            dto.host_pending = parts.unplaced.contains(&id);
            dto.stacked_on = stacked_on;
            dto.base_branch = base_branch;
            dto.workflow = workflow;
            dto.steps = steps;
            dto.members = parts
                .members
                .get(&id)
                .map(|members| members.iter().map(task_member_dto).collect())
                .unwrap_or_default();
            dto.subtasks = parts
                .subtasks
                .get(&id)
                .map(|counts| counts.iter().map(subtask_count_dto).collect())
                .unwrap_or_default();
            if let Some(usage) = parts.tree_usage.get(&id) {
                dto.tree_usage = (*usage).into();
            }
            if let Some(remote) = parts.remote_contexts.get(&id).cloned() {
                add_execution_context(&mut dto, remote, &daemon_id)?;
            }
            Ok(dto)
        })
        .collect()
}

/// Name the source of a task this daemon runs for another one.
fn add_execution_context(
    dto: &mut TaskDto,
    remote: store::RemoteTaskContext,
    daemon_id: &str,
) -> Result<(), StoreError> {
    // The parent is a task of the source, and this daemon has no record of it
    // (goal-and-task-lifecycle, "Source parent on a worker").
    if let Some(parent) = remote.parent() {
        dto.parent_id = Some(parent.id);
        dto.parent_step = Some(parent.step);
    }
    let request: ariadne_api::tasks::CreateRemoteTaskRequest =
        serde_json::from_str(&remote.request).map_err(|e| StoreError::Invalid(e.to_string()))?;
    dto.workflow = (!remote.workflow.is_empty()).then(|| remote.workflow.clone());
    dto.steps = request.workflow.steps.clone();
    dto.execution_context = Some(ariadne_api::tasks::TaskExecutionContext {
        source_daemon_id: remote
            .source_goal_id
            .is_empty()
            .then(|| remote.source_daemon_id.clone()),
        source_goal: (!remote.source_goal_id.is_empty()).then_some(
            ariadne_api::tasks::SourceGoalReference {
                daemon_id: remote.source_daemon_id,
                goal_id: remote.source_goal_id,
                title: remote.source_title,
                description: remote.source_description,
            },
        ),
        execution_owner: daemon_id.to_string(),
        workflow: ariadne_api::tasks::TaskWorkflowContext {
            name: remote.workflow,
            steps: request.workflow.steps,
        },
        revision: remote.revision,
        authorized: remote.authorized_revision.is_some(),
        authorized_revision: remote.authorized_revision,
        move_id: remote.move_id,
    });
    Ok(())
}

/// [`session_dto`] with what the session has spent, and the column its
/// staffed agent works, loaded from the store.
pub(crate) async fn session_dto_of(
    store: &Store,
    session: store::AgentSession,
) -> Result<SessionDto, StoreError> {
    let usage = store.session_usage(&session.id).await?;
    let step = match &session.task_agent_id {
        Some(id) => store.get_task_agent(id).await.ok().map(|agent| agent.step),
        None => None,
    };
    let mut dto = session_dto(session, usage.into(), step);
    dto.host_daemon_id = store.daemon_id().await?;
    Ok(dto)
}

/// Rows of the session listing, in the order given. `parts` holds what the
/// store read for all of them at once ([`Store::session_page`]), and
/// `pull_title` gives the title of a request by its id.
pub(crate) fn session_entries(
    sessions: Vec<store::AgentSession>,
    parts: &store::SessionPageParts,
    daemon_id: &str,
    pull_title: impl Fn(&str) -> Option<String>,
) -> Vec<SessionEntryDto> {
    let of = |titles: &HashMap<String, String>, id: &Option<String>| {
        id.as_ref().and_then(|id| titles.get(id)).cloned()
    };
    sessions
        .into_iter()
        .map(|session| {
            // The task's own title, the goal's for an orchestrator, or the
            // title of the request.
            let title = of(&parts.task_titles, &session.task_id)
                .or_else(|| of(&parts.goal_titles, &session.goal_id))
                .or_else(|| pull_title(session.pull_request_id.as_ref()?));
            let usage = parts.usage.get(&session.id).copied().unwrap_or_default();
            let step = of(&parts.steps, &session.task_agent_id);
            let mut dto = session_dto(session, usage.into(), step);
            dto.host_daemon_id = daemon_id.to_string();
            session_entry(dto, title)
        })
        .collect()
}

/// One row of the session listing: the session as its own endpoint answers
/// it, under the title of the work behind it, which the row does not hold.
fn session_entry(session: SessionDto, title: Option<String>) -> SessionEntryDto {
    SessionEntryDto {
        agent_id: agent_of(&session.model).to_string(),
        title,
        working_directory: session.worktree_path,
        status: Some(session.status),
        usage: Some(session.usage),
        created_at: Some(session.created_at),
        id: session.id,
        goal_id: session.goal_id,
        task_id: session.task_id,
        seat: session.seat,
        task_agent_id: session.task_agent_id,
        step: session.step,
        model: Some(session.model),
        effort: session.effort,
        internal_session_id: session.internal_session_id,
        attention_reason: session.attention_reason,
        attention_since: session.attention_since,
        last_activity_at: session.last_activity_at,
        context_used: session.context_used,
        context_size: session.context_size,
        ended_at: session.ended_at,
        pull_request_id: session.pull_request_id,
        host: ariadne_api::tasks::LOCAL_HOST.into(),
        host_daemon_id: session.host_daemon_id,
    }
}

/// [`goal_dto`] with everything it needs loaded: the repository the goal
/// references, and what every session under it has spent.
pub(crate) async fn goal_dto_of(store: &Store, goal: store::Goal) -> Result<GoalDto, StoreError> {
    let mut dtos = goal_dtos_of(store, vec![goal]).await?;
    Ok(dtos.pop().expect("one goal in, one goal out"))
}

/// [`goal_dto_of`] for many goals, in the order given. The store reads what
/// they all need at once ([`Store::goal_parts`]), so the number of queries
/// stays the same whatever the number of goals, tasks and agents.
pub(crate) async fn goal_dtos_of(
    store: &Store,
    goals: Vec<store::Goal>,
) -> Result<Vec<GoalDto>, StoreError> {
    if goals.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<String> = goals.iter().map(|g| g.id.clone()).collect();
    let mut parts = store.goal_parts(&ids).await?;
    let repositories = store.list_repositories().await?;
    goals
        .into_iter()
        .map(|goal| {
            let repository = repositories
                .iter()
                .find(|repo| repo.id == goal.repository_id)
                .ok_or_else(|| {
                    StoreError::Invalid(format!("goal {} has no repository", goal.id))
                })?;
            let base_branch = goal.base_in_effect(repository).to_string();
            let repository = repository_dto(repository.clone());
            let usage = goal_usage(
                parts.seats.remove(&goal.id).unwrap_or_default(),
                parts.tasks.remove(&goal.id).unwrap_or_default(),
            );
            let steps = parts
                .steps
                .remove(&goal.id)
                .unwrap_or_default()
                .into_iter()
                .map(step_dto)
                .collect::<Result<Vec<_>, StoreError>>()?;
            Ok(goal_dto(goal, repository, usage, steps, base_branch))
        })
        .collect()
}

pub(crate) fn workflow_dto(w: store::Workflow) -> WorkflowDto {
    let (description, steps, invalid) = match w.parsed() {
        Ok(parsed) => (parsed.description, entry_dtos(parsed.steps), None),
        Err(e) => {
            let invalid = InvalidWorkflowDto {
                line: e.line,
                message: e.message,
            };
            (None, Vec::new(), Some(invalid))
        }
    };
    WorkflowDto {
        description,
        document: w.document_text().to_string(),
        builtin: w.is_builtin(),
        steps,
        invalid,
        name: w.name,
        created_at: w.created_at,
        updated_at: w.updated_at,
    }
}

pub(super) fn parsed_workflow_dto(parsed: Workflow) -> ParsedWorkflowDto {
    ParsedWorkflowDto {
        name: parsed.name,
        description: parsed.description,
        steps: entry_dtos(parsed.steps),
    }
}

fn entry_dtos(entries: Vec<WorkflowEntry>) -> Vec<WorkflowEntryDto> {
    entries
        .into_iter()
        .map(|entry| match entry {
            WorkflowEntry::Step(step) => WorkflowEntryDto::Step(Box::new(workflow_step_dto(*step))),
            WorkflowEntry::Include(include) => WorkflowEntryDto::Include(WorkflowIncludeDto {
                form: IncludeForm::Include,
                workflow: include.workflow,
            }),
        })
        .collect()
}

fn workflow_step_dto(s: WorkflowStep) -> WorkflowStepDto {
    let parallel = !s.members.is_empty();
    let members = s.members.into_iter().map(|m| WorkflowMemberDto {
        id: m.id,
        title: m.title,
        description: m.description,
        skills: m.skills,
        ranks: m.ranks,
    });
    WorkflowStepDto {
        form: if parallel {
            StepForm::Parallel
        } else {
            StepForm::Agent
        },
        id: s.id,
        title: s.title,
        description: s.description,
        skills: s.skills,
        ranks: s.ranks,
        session: s.session,
        gates: s.gates,
        subflow: s.subflow.map(entry_dtos),
        members: parallel.then(|| members.collect()),
    }
}

/// The steps of a task that another daemon sends, as the store keeps them.
/// Refused where a step has a part that no engine runs yet.
pub(super) fn saved_steps(
    goal_id: &str,
    steps: &[WorkflowStepDto],
) -> Result<Vec<store::GoalStep>, StoreError> {
    steps
        .iter()
        .enumerate()
        .map(|(ordinal, step)| {
            let members = step.members.as_deref().unwrap_or_default();
            let subflow = match &step.subflow {
                Some(entries) => Some(subflow_steps(goal_id, &step.id, entries)?),
                None => None,
            };
            let runs = (step.form == StepForm::Parallel) == (members.len() > 1)
                && (subflow.is_none() || members.is_empty())
                && matches!(
                    &step.gates[..],
                    [] | [_]
                        | [StepGate::Approved, StepGate::Committed | StepGate::Pushed]
                        | [StepGate::Committed | StepGate::Pushed, StepGate::Approved]
                );
            if !runs {
                return Err(StoreError::Invalid(format!(
                    "the step {} has a part that this release does not run",
                    step.id
                )));
            }
            Ok(store::GoalStep {
                goal_id: goal_id.to_string(),
                ordinal: ordinal as i64,
                id: step.id.clone(),
                title: step.title.clone(),
                description: step.description.clone(),
                skills: serde_json::to_string(&step.skills).expect("skill names serialize"),
                ranks: serde_json::to_string(&step.ranks).expect("ranks serialize"),
                session: step.session.clone(),
                gates: serde_json::to_string(&step.gates).expect("gates serialize"),
                subflow,
                members: members
                    .iter()
                    .enumerate()
                    .map(|(ordinal, member)| saved_member(goal_id, ordinal, member))
                    .collect(),
            })
        })
        .collect()
}

/// The subflow of fan-out step `step`, which the source saved with each
/// inclusion replaced.
fn subflow_steps(
    goal_id: &str,
    step: &str,
    entries: &[WorkflowEntryDto],
) -> Result<Vec<store::GoalStep>, StoreError> {
    let steps: Vec<WorkflowStepDto> = entries
        .iter()
        .map(|entry| match entry {
            WorkflowEntryDto::Step(step) => Ok((**step).clone()),
            WorkflowEntryDto::Include(include) => Err(StoreError::Invalid(format!(
                "the subflow of the step {step} names the workflow {}; a saved subflow holds \
                 steps alone",
                include.workflow
            ))),
        })
        .collect::<Result<_, _>>()?;
    let mut seen = std::collections::HashSet::new();
    if steps.is_empty() || !steps.iter().all(|s| !s.id.is_empty() && seen.insert(&s.id)) {
        return Err(StoreError::Invalid(format!(
            "the subflow of the step {step} needs steps with unique nonempty ids"
        )));
    }
    saved_steps(goal_id, &steps)
}

/// A member of a parallel step that another daemon sends, as the store keeps
/// it.
fn saved_member(goal_id: &str, ordinal: usize, member: &WorkflowMemberDto) -> store::GoalStep {
    store::GoalStep {
        goal_id: goal_id.to_string(),
        ordinal: ordinal as i64,
        id: member.id.clone(),
        title: member.title.clone(),
        description: member.description.clone(),
        skills: serde_json::to_string(&member.skills).expect("skill names serialize"),
        ranks: serde_json::to_string(&member.ranks).expect("ranks serialize"),
        session: None,
        gates: "[]".into(),
        subflow: None,
        members: Vec::new(),
    }
}

/// A step that a goal or a task saved, as the API answers it.
pub(super) fn step_dto(s: store::GoalStep) -> Result<WorkflowStepDto, StoreError> {
    let invalid = |field| StoreError::Invalid(format!("column {} has invalid {field}", s.id));
    let subflow = match s.subflow.clone() {
        Some(subflow) => Some(
            subflow
                .into_iter()
                .map(|step| Ok(WorkflowEntryDto::Step(Box::new(step_dto(step)?))))
                .collect::<Result<Vec<_>, StoreError>>()?,
        ),
        None => None,
    };
    let member_dto = |member: &store::GoalStep| {
        Ok(WorkflowMemberDto {
            id: member.id.clone(),
            title: member.title.clone(),
            description: member.description.clone(),
            skills: serde_json::from_str(&member.skills).map_err(|_| invalid("skills"))?,
            ranks: serde_json::from_str(&member.ranks).map_err(|_| invalid("ranks"))?,
        })
    };
    let (form, members) = match s.is_parallel() {
        true => (
            StepForm::Parallel,
            Some(
                s.members
                    .iter()
                    .map(member_dto)
                    .collect::<Result<Vec<_>, StoreError>>()?,
            ),
        ),
        false => (StepForm::Agent, None),
    };
    Ok(WorkflowStepDto {
        form,
        members,
        skills: serde_json::from_str(&s.skills).map_err(|_| invalid("skills"))?,
        ranks: serde_json::from_str(&s.ranks).map_err(|_| invalid("ranks"))?,
        gates: s.gates()?,
        subflow,
        session: s.session,
        id: s.id,
        title: s.title,
        description: s.description,
    })
}

fn task_member_dto(member: &store::TaskMember) -> ariadne_api::tasks::TaskMemberDto {
    ariadne_api::tasks::TaskMemberDto {
        status: member.status(),
        id: member.id.clone(),
        title: member.title.clone(),
        report: member.report.clone(),
    }
}

fn subtask_count_dto(count: &store::SubtaskCount) -> ariadne_api::tasks::SubtaskCountDto {
    let number = |value: i64| u64::try_from(value).unwrap_or_default();
    ariadne_api::tasks::SubtaskCountDto {
        step: count.step.clone(),
        all: number(count.all),
        done: number(count.done),
        failed: number(count.failed),
    }
}

/// What a task has spent, arranged the way it is read: one entry per agent
/// in column order, and the total of every session on the task. `unstaffed`
/// holds the skills of each agent in `spent` that is not in `agents`.
///
/// The total is every session of the task, not only those of the agents the
/// task is staffed with today — a task re-staffed keeps what the first
/// staffing spent, and a total that did not count it would not add up. An
/// agent no longer staffed is listed after those that are, for the same
/// reason, with no column of its own.
fn arranged_usage(
    spent: Vec<AgentUsage>,
    agents: &[(store::TaskAgent, Vec<String>)],
    unstaffed: &HashMap<String, Vec<String>>,
) -> TaskUsageDto {
    let total: TokenUsage = spent.iter().map(|p| p.usage).sum();
    let mut left = spent;

    let mut listed = Vec::new();
    for (agent, skills) in agents {
        if let Some(at) = left.iter().position(|p| p.agent_id == agent.id) {
            let spent = left.remove(at);
            listed.push(AgentUsageDto {
                step: Some(agent.step.clone()),
                agent_id: spent.agent_id,
                skills: skills.clone(),
                usage: spent.usage.into(),
            });
        }
    }
    for spent in left {
        listed.push(AgentUsageDto {
            step: None,
            skills: unstaffed.get(&spent.agent_id).cloned().unwrap_or_default(),
            agent_id: spent.agent_id,
            usage: spent.usage.into(),
        });
    }
    TaskUsageDto {
        total: total.into(),
        agents: listed,
    }
}

/// What a goal has spent: its orchestrator, the agents of every column of
/// every task, and the total of every session under it.
fn goal_usage(seats: Vec<store::SeatUsage>, tasks: Vec<store::TaskParts>) -> GoalUsageDto {
    let of = |seat: Seat| -> TokenUsageDto {
        seats
            .iter()
            .filter(|r| r.seat == seat)
            .map(|r| r.usage)
            .sum::<TokenUsage>()
            .into()
    };
    let agents = tasks
        .into_iter()
        .flat_map(|task| arranged_usage(task.usage, &task.agents, &task.unstaffed_skills).agents)
        .collect();
    GoalUsageDto {
        total: seats.iter().map(|r| r.usage).sum::<TokenUsage>().into(),
        orchestrator: of(Seat::Orchestrator),
        agents,
    }
}

/// The complete ledger row, shared by REST and events.
/// A ledger row as the API answers it, with the newest session the daemon
/// started on it.
pub(crate) async fn pull_request_dto_of(
    store: &Store,
    row: ariadne_store::PullRequest,
) -> Result<ariadne_api::pull_requests::PullRequestDto, StoreError> {
    // A request a task opened is kept by the agent of the task's current
    // column (workflows); any other has a session of its own
    // (reviewing-a-request).
    let filter = match &row.origin_task_id {
        Some(task_id) if row.role == "author" => SessionFilter {
            task_id: Some(task_id.clone()),
            ..Default::default()
        },
        _ => SessionFilter {
            pull_request_id: Some(row.id.clone()),
            ..Default::default()
        },
    };
    let current_agent = match row.origin_task_id.as_deref() {
        Some(task_id) if row.role == "author" => {
            let task = store.get_task(task_id).await?;
            match task.step {
                Some(_) => store
                    .current_column_agent(&task)
                    .await?
                    .map(|agent| agent.id),
                None => None,
            }
        }
        _ => None,
    };
    let session_id = store
        .list_sessions(filter)
        .await?
        .into_iter()
        .rev()
        .find(|session| match row.origin_task_id {
            // A task keeps its own request through the agent of its
            // current column alone; any other session that happens to
            // share the task is not it.
            Some(_) if row.role == "author" => {
                session.seat() == Some(Seat::Agent)
                    && session.task_agent_id.is_some()
                    && session.task_agent_id.as_deref() == current_agent.as_deref()
            }
            // No task: the filter above already scoped the list to this
            // row's own sessions alone, review's or keeper's. An explainer
            // works on no request (explanations).
            _ => session.seat() != Some(Seat::Explainer),
        })
        .map(|session| session.id);
    let mut operations = Vec::new();
    for operation in ariadne_core::workflow::PrOperation::ALL {
        if let Some(task) = store
            .active_pr_task(&row.repository_id, row.number, operation)
            .await?
        {
            operations.push(ariadne_api::pull_requests::PullRequestOperationRefDto {
                operation,
                task_id: task.id,
            });
        }
    }
    // The review and keeper sessions are the row's own, whoever keeps the
    // request. Each is named only while its ask stands, and only as the
    // session of the operation that runs now: a session belongs to the
    // operation that started it (reviewing-a-request,
    // babysitting-a-request-by-hand), so one of a stopped operation is never
    // the one a new ask runs.
    let (review_session_id, babysit_session_id) = if row.review_asked || row.babysit_asked {
        let seated = store
            .list_sessions(SessionFilter {
                pull_request_id: Some(row.id.clone()),
                ..Default::default()
            })
            .await?;
        use ariadne_core::workflow::PrOperation;
        let current = |asked: bool, seat: Seat, operation: PrOperation| {
            let task = operations
                .iter()
                .find(|each| each.operation == operation)
                .map(|each| each.task_id.as_str());
            asked
                .then(|| {
                    seated.iter().rfind(|session| {
                        session.seat() == Some(seat) && session.task_id.as_deref() == task
                    })
                })
                .flatten()
                .map(|session| session.id.clone())
        };
        (
            current(row.review_asked, Seat::Reviewer, PrOperation::Review),
            current(row.babysit_asked, Seat::Keeper, PrOperation::Babysit),
        )
    } else {
        (None, None)
    };
    let result = store
        .pull_request_review_result(&row.id, &row.head_sha)
        .await?;
    let mut dto = pull_request_dto(row, session_id);
    dto.ariadne_review_result = result;
    dto.review_session_id = review_session_id;
    dto.babysit_session_id = babysit_session_id;
    dto.operations = operations;
    Ok(dto)
}

/// A request Ariadne works on as the API answers it: its live read and
/// its row, with the session already looked up.
pub(crate) fn pull_request_dto(
    pull: ariadne_store::PullRequest,
    session_id: Option<String>,
) -> ariadne_api::pull_requests::PullRequestDto {
    ariadne_api::pull_requests::PullRequestDto {
        failed_checks: serde_json::from_str(&pull.failed_checks).unwrap_or_default(),
        behind_base: pull.behind_base,
        review_asked: pull.review_asked,
        review_model: pull.review_model,
        review_effort: pull.review_effort.clone(),
        review_skills: serde_json::from_str(&pull.review_skills_json).unwrap_or_default(),
        babysit_asked: pull.babysit_asked,
        babysit_model: pull.babysit_model,
        babysit_effort: pull.babysit_effort.clone(),
        babysit_skills: serde_json::from_str(&pull.babysit_skills_json).unwrap_or_default(),
        review_requested: pull.review_requested,
        body: pull.body,
        session_id,
        review_session_id: None,
        babysit_session_id: None,
        id: Some(pull.id),
        repository_id: pull.repository_id,
        number: pull.number,
        url: pull.url,
        title: pull.title,
        author_login: pull.author_login,
        state: pull.state,
        draft: pull.draft,
        head_branch: pull.head_branch,
        head_sha: pull.head_sha,
        head_repo: pull.head_repo,
        base_branch: pull.base_branch,
        checks: pull.checks,
        review_decision: pull.review_decision,
        ariadne_review_result: None,
        mergeable: pull.mergeable,
        unanswered_comments: pull.unanswered_comments,
        origin_task_id: pull.origin_task_id,
        opened_at: pull.opened_at,
        updated_at: pull.forge_updated_at,
        role: pull.role,

        operations: Vec::new(),
    }
}

/// A request nobody works on as the API answers it: the forge's read alone.
pub(crate) fn forge_pull_dto(
    repository_id: &str,
    pull: crate::forge::pulls::ForgePullRequest,
    role: &str,
    review_requested: bool,
) -> ariadne_api::pull_requests::PullRequestDto {
    ariadne_api::pull_requests::PullRequestDto {
        id: None,
        repository_id: repository_id.to_string(),
        number: pull.number,
        url: pull.url,
        title: pull.title,
        body: pull.body,
        author_login: pull.author_login,
        state: pull.state,
        draft: pull.draft,
        head_branch: pull.head_branch,
        head_sha: pull.head_sha,
        head_repo: pull.head_repo,
        base_branch: pull.base_branch,
        checks: pull.checks,
        review_decision: pull.review_decision,
        ariadne_review_result: None,
        mergeable: pull.mergeable,
        opened_at: pull.opened_at,
        updated_at: pull.updated_at,
        role: role.to_string(),
        review_requested,
        unanswered_comments: 0,
        failed_checks: Vec::new(),
        behind_base: false,
        origin_task_id: None,

        review_asked: false,
        review_model: None,
        review_effort: None,
        review_skills: Vec::new(),
        babysit_asked: false,
        babysit_model: None,
        babysit_effort: None,
        babysit_skills: Vec::new(),
        session_id: None,
        review_session_id: None,
        babysit_session_id: None,

        operations: Vec::new(),
    }
}

pub(crate) fn pull_request_comment_dto(
    comment: ariadne_store::PullRequestComment,
) -> ariadne_api::pull_requests::PullRequestCommentDto {
    ariadne_api::pull_requests::PullRequestCommentDto {
        id: comment.id,
        pull_request_id: comment.pull_request_id,
        thread_id: comment.thread_id,
        kind: comment.kind,
        author_login: comment.author_login,
        author_is_bot: comment.author_is_bot,
        body: comment.body,
        path: comment.path,
        line: comment.line,
        side: comment.side.map(|side| match side {
            store::CommentSide::Old => AnchorSide::Old,
            store::CommentSide::New => AnchorSide::New,
        }),
        outdated: comment.outdated,
        in_reply_to: comment.in_reply_to,
        created_at: comment.created_at,
        answered: comment.answered,
        resolved: comment.resolved,
        told_at: comment.told_at,
        from_review: comment.from_review,
    }
}
