//! One plausible row of each DTO, for the unit tests.
//!
//! Every test that renders a goal, a task, a session, a skill or a repository
//! needs a whole DTO to render, and only ever cares about two or three of its
//! fields. These build the rest once; the caller names what it is
//! testing with struct-update syntax:
//!
//! ```ignore
//! let stalled = TaskDto { stalled: true, ..fixtures::task("01T", "01G") };
//! ```

use ariadne_api::goals::GoalDto;
use ariadne_api::repositories::RepositoryDto;
use ariadne_api::sessions::SessionDto;
use ariadne_api::skills::{SkillDto, SkillSeat};
use ariadne_api::tasks::{TaskAgentDto, TaskDto, TaskRowDto};
use ariadne_api::workflows::WorkflowDto;
use ariadne_core::{GoalStatus, PermissionMode, Seat, SessionStatus, TaskStatus};

/// A stamp every fixture is created and updated at, so a rendered row is
/// reproducible.
pub(crate) const NOW: &str = "2026-08-18T10:00:00Z";

/// The workflow every fixture runs on, which is the one Ariadne ships as the
/// default.
pub(crate) const WORKFLOW: &str = "develop-review-land";

/// An active goal on the shipped workflow, with no columns of its own: the
/// caller adds the steps it is testing with struct-update syntax.
pub(crate) fn goal(id: &str, title: &str) -> GoalDto {
    GoalDto {
        title_source: None,
        workflow: WORKFLOW.into(),
        steps: Vec::new(),
        issue_url: None,
        id: id.into(),
        title: title.into(),
        description: String::new(),
        status: GoalStatus::Active,
        orchestrated: true,
        linked: None,
        model: "stub:test-model".into(),
        effort: None,
        repository: repository("01REPO", "/work/repo", "main"),
        base_branch: "main".into(),
        usage: Default::default(),
        created_at: NOW.into(),
        updated_at: NOW.into(),
    }
}

/// [`task`] as `GET /v1/tasks` lists it.
pub(crate) fn task_row(id: &str, goal_id: &str) -> TaskRowDto {
    TaskRowDto::of(task(id, goal_id), "")
}

/// A task in progress, titled after its own id, with one agent staffed on
/// its `develop` column.
pub(crate) fn task(id: &str, goal_id: &str) -> TaskDto {
    TaskDto {
        issue_url: None,
        title_source: None,
        title_session_id: None,
        workflow: None,
        steps: Vec::new(),
        execution_context: None,
        step: None,
        operation: None,
        id: id.into(),
        goal_id: Some(goal_id.into()),
        parent_id: None,
        parent_step: None,
        subtasks: Vec::new(),
        members: Vec::new(),
        repo_id: "01REPO".into(),
        title: format!("task {id}"),
        description: String::new(),
        status: TaskStatus::InProgress,
        agents: vec![agent("01DEVELOP", "develop", &["coding"])],
        depends_on: Vec::new(),
        stacked_on: Vec::new(),
        branch: format!("a-task-{id}"),
        base_branch: "main".into(),
        landing: Default::default(),
        wait: None,
        worktree_path: None,
        stalled: false,
        merge_commit: None,
        pr_url: None,
        reason: None,
        usage: Default::default(),
        tree_usage: Default::default(),
        created_at: NOW.into(),
        updated_at: NOW.into(),
        host: "local".into(),
        host_daemon_id: String::new(),
        host_unreachable: false,
        host_pending: false,
    }
}

/// A running session: a column agent's when it names a task, an
/// orchestrator's when it does not, and one the daemon has raised no
/// attention flag for.
pub(crate) fn session(id: &str, goal_id: &str, task_id: Option<&str>) -> SessionDto {
    SessionDto {
        id: id.into(),
        goal_id: Some(goal_id.into()),
        task_id: task_id.map(Into::into),
        seat: Some(match task_id {
            Some(_) => Seat::Agent,
            None => Seat::Orchestrator,
        }),
        task_agent_id: Some("01DEVELOP".into()),
        step: task_id.map(|_| "develop".into()),
        model: "stub:test-model".into(),
        effort: None,
        internal_session_id: None,
        worktree_path: None,
        status: SessionStatus::Running,
        attention_reason: None,
        attention_since: None,
        last_activity_at: None,
        usage: Default::default(),
        context_used: None,
        context_size: None,
        created_at: NOW.into(),
        ended_at: None,
        switched_from: None,
        pull_request_id: None,
        host: "local".into(),
        host_daemon_id: String::new(),
    }
}

/// One agent staffed on a task: the column it works, the skills it carries,
/// and the model it runs on.
pub(crate) fn agent(id: &str, step: &str, skills: &[&str]) -> TaskAgentDto {
    TaskAgentDto {
        step: step.into(),
        id: id.into(),
        skills: skills.iter().map(|s| s.to_string()).collect(),
        model: "stub:test-model".into(),
        effort: None,
        brief: None,
        session_id: None,
    }
}

/// A skill on the document Ariadne ships.
pub(crate) fn skill(name: &str, summary: &str) -> SkillDto {
    SkillDto {
        name: name.into(),
        seat: SkillSeat::Task,
        scope: None,
        summary: summary.into(),
        document: format!("---\nname: {name}\ndescription: {summary}\n---\n"),
        document_is_default: true,
        builtin: true,
        created_at: "2026-08-17T08:00:00Z".into(),
        updated_at: "2026-08-17T09:00:00Z".into(),
    }
}

/// A workflow on the document Ariadne ships, with no columns of its own: the
/// caller adds the steps it is testing with struct-update syntax.
pub(crate) fn workflow(name: &str) -> WorkflowDto {
    WorkflowDto {
        name: name.into(),
        description: None,
        document: format!("name: {name}\nsteps: []\n"),
        builtin: true,
        steps: Vec::new(),
        invalid: None,
        created_at: "2026-08-17T08:00:00Z".into(),
        updated_at: "2026-08-17T09:00:00Z".into(),
    }
}

pub(crate) fn repository(id: &str, path: &str, base_branch: &str) -> RepositoryDto {
    RepositoryDto {
        auto_merge: false,
        landing: Default::default(),
        specification: Default::default(),
        default_workflow: WORKFLOW.into(),
        id: id.into(),
        path: path.into(),
        base_branch: base_branch.into(),
        description: None,
        permission_mode: PermissionMode::Auto,

        forge: None,
        created_at: NOW.into(),
        updated_at: NOW.into(),
    }
}
