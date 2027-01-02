//! The fan-out step (workflows, "Subflow of a fan-out step"): its agent
//! creates one subtask for each item, each subtask runs the subflow, and the
//! daemon ends the step when each subtask ended.

use ariadne_api::tasks::TaskDto;
use ariadne_core::{Seat, TaskStatus};
use ariadne_store::{AgentSession, Task};
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use serde_json::{Value, json};

use crate::common::{
    Harness, QUIET, TIMEOUT, as_session, eventually, harness, patch_json, post, post_json, sh,
};
use crate::workflow_steps::session_at;

/// A fan-out step `plan` between two agent steps. Each subtask runs `build`.
pub(crate) const FAN: &str = "name: fan
steps:
  - id: specify
    title: Specify
  - id: plan
    title: Plan
    subflow:
      - id: build
        title: Build
  - id: validate
    title: Validate
";

/// The same, where the user approves `plan` before its subtasks start.
pub(crate) const APPROVED_FAN: &str = "name: approved-fan
steps:
  - id: plan
    title: Plan
    gate: approved
    subflow:
      - id: build
        title: Build
  - id: validate
    title: Validate
";

async fn workflow(h: &Harness, name: &str, document: &str) {
    let _: Value = h
        .json(
            post_json("/v1/workflows", json!({"name": name, "document": document})),
            StatusCode::CREATED,
        )
        .await;
}

fn staffing(steps: &[&str]) -> Vec<Value> {
    steps
        .iter()
        .map(|step| json!({"step": step, "model": "stub:test-model"}))
        .collect()
}

/// A task of its own on `workflow`, on this daemon.
pub(crate) async fn task_on(
    h: &Harness,
    workflow_name: &str,
    document: &str,
    steps: &[&str],
) -> Task {
    let repo = h
        .repository(&h.git_repo(&format!("{workflow_name}-repo")))
        .await;
    workflow(h, workflow_name, document).await;
    let task: TaskDto = h
        .json(
            post_json(
                "/v1/tasks",
                json!({"title": "Add host notes", "repo_id": repo.id, "host": "local",
                       "workflow": workflow_name, "agents": staffing(steps)}),
            ),
            StatusCode::CREATED,
        )
        .await;
    h.store.get_task(&task.id).await.unwrap()
}

/// A task on [`FAN`], on its fan-out step `plan`, with the session of the
/// agent of that step.
pub(crate) async fn fanned(h: &Harness) -> (Task, AgentSession) {
    let task = task_on(h, "fan", FAN, &["specify", "plan", "validate"]).await;
    let specify = session_at(h, &task, "specify").await;
    h.complete_step(&task, &specify, "The specification is written.")
        .await;
    let plan = session_at(h, &task, "plan").await;
    (task, plan)
}

fn subtask_body(parent: &Task, title: &str) -> Value {
    json!({"title": title, "parent_id": parent.id, "agents": staffing(&["build"])})
}

/// A subtask of `parent` that the agent of its fan-out step creates.
pub(crate) async fn subtask(h: &Harness, parent: &Task, by: &AgentSession, title: &str) -> Task {
    let made: TaskDto = h
        .json(
            as_session("/v1/tasks", &by.id, subtask_body(parent, title)),
            StatusCode::CREATED,
        )
        .await;
    h.store.get_task(&made.id).await.unwrap()
}

pub(crate) async fn read(h: &Harness, id: &str) -> TaskDto {
    h.get(&format!("/v1/tasks/{id}")).await
}

/// Let the one agent of `subtask` finish it.
pub(crate) async fn finish(h: &Harness, subtask: &Task) {
    let build = session_at(h, subtask, "build").await;
    h.complete_step(subtask, &build, "The item is built.").await;
}

pub(crate) async fn on_step(h: &Harness, task: &Task, step: &str) {
    eventually(TIMEOUT, "the task to reach its step", || async {
        let read = h.store.get_task(&task.id).await.unwrap();
        read.step.as_deref() == Some(step) && read.wait.is_none()
    })
    .await;
}

#[tokio::test]
async fn a_subtask_saves_the_steps_of_the_subflow() {
    let h = harness().scheduler().await;
    let (task, plan) = fanned(&h).await;
    assert_eq!(plan.seat(), Some(Seat::Orchestrator));
    let parent = read(&h, &task.id).await;
    assert_eq!(parent.workflow.as_deref(), Some("fan"));
    let ids: Vec<&str> = parent.steps.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["specify", "plan", "validate"]);
    assert!(
        parent.steps[1].subflow.is_some(),
        "the fan-out step carries its subflow"
    );
    assert_eq!(parent.parent_id, None);

    let first = subtask(&h, &task, &plan, "Write the store").await;
    let second = subtask(&h, &task, &plan, "Write the route").await;
    let made = read(&h, &first.id).await;
    assert_eq!(made.status, TaskStatus::Pending);
    assert_eq!(made.parent_id.as_deref(), Some(task.id.as_str()));
    assert_eq!(made.parent_step.as_deref(), Some("plan"));
    assert_eq!(made.workflow.as_deref(), Some("fan/plan"));
    let ids: Vec<&str> = made.steps.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["build"]);
    assert_eq!(made.repo_id, task.repo_id);
    assert_eq!(made.base_branch, task.branch);
    assert!(first.subtask_ordinal < second.subtask_ordinal);

    // A later edit of the workflow changes no saved step.
    let _: Value = h
        .json(
            crate::common::put_json(
                "/v1/workflows/fan",
                json!({"document": FAN.replace("id: build", "id: assemble")}),
            ),
            StatusCode::OK,
        )
        .await;
    let again = read(&h, &first.id).await;
    assert_eq!(again.steps[0].id, "build");
    let parent = read(&h, &task.id).await;
    let Some(subflow) = &parent.steps[1].subflow else {
        panic!("the fan-out step lost its subflow");
    };
    let ariadne_api::workflows::WorkflowEntryDto::Step(step) = &subflow[0] else {
        panic!("the subflow holds a step");
    };
    assert_eq!(step.id, "build");
}

#[tokio::test]
async fn a_subtask_needs_its_parent_on_the_step() {
    let h = harness().scheduler().await;
    let task = task_on(&h, "fan", FAN, &["specify", "plan", "validate"]).await;
    let specify = session_at(&h, &task, "specify").await;

    // The parent is on `specify`: the create names the step it is on.
    let refused = h
        .error(
            post_json("/v1/tasks", subtask_body(&task, "Too early")),
            StatusCode::CONFLICT,
        )
        .await;
    assert!(refused.error.message.contains("specify"), "{refused:?}");

    h.complete_step(&task, &specify, "The specification is written.")
        .await;
    let plan = session_at(&h, &task, "plan").await;

    // The user creates one with no step named, and the step is `plan`.
    let made: TaskDto = h
        .json(
            post_json("/v1/tasks", subtask_body(&task, "Write the store")),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(made.parent_step.as_deref(), Some("plan"));

    // A step that is no fan-out step, and one that the task does not have.
    for step in ["specify", "unknown"] {
        let mut body = subtask_body(&task, "Wrong step");
        body["parent_step"] = json!(step);
        h.error(post_json("/v1/tasks", body), StatusCode::BAD_REQUEST)
            .await;
    }

    // The parent gives the repository, the workflow and the base.
    for (field, value) in [
        ("repo_id", json!(task.repo_id)),
        ("workflow", json!("fan")),
        ("base_branch", json!("main")),
    ] {
        let mut body = subtask_body(&task, "Its own field");
        body[field] = value;
        let refused = h
            .error(post_json("/v1/tasks", body), StatusCode::BAD_REQUEST)
            .await;
        assert!(refused.error.message.contains(field), "{refused:?}");
    }

    // A title is required, and so is an agent for each step of the subflow.
    let mut body = subtask_body(&task, "");
    h.error(
        post_json("/v1/tasks", body.clone()),
        StatusCode::BAD_REQUEST,
    )
    .await;
    body["title"] = json!("No agent");
    body["agents"] = json!([]);
    let refused = h
        .error(post_json("/v1/tasks", body), StatusCode::BAD_REQUEST)
        .await;
    assert!(refused.error.message.contains("build"), "{refused:?}");

    // No task has the id.
    let mut body = subtask_body(&task, "No parent");
    body["parent_id"] = json!("01UNKNOWN");
    let refused = h
        .error(post_json("/v1/tasks", body), StatusCode::NOT_FOUND)
        .await;
    assert!(refused.error.message.contains("01UNKNOWN"), "{refused:?}");

    // The parent waits for its subtasks: a new one belongs to the step.
    h.complete_step(&task, &plan, "Two items are planned.")
        .await;
    let late = subtask(&h, &task, &plan, "Write the route").await;
    assert_eq!(late.parent_step.as_deref(), Some("plan"));

    // An ended parent takes none.
    let _: TaskDto = h
        .json(
            post(&format!("/v1/tasks/{}/cancel", task.id)),
            StatusCode::OK,
        )
        .await;
    h.error(
        post_json("/v1/tasks", subtask_body(&task, "Too late")),
        StatusCode::CONFLICT,
    )
    .await;
}

#[tokio::test]
async fn another_agent_cannot_create_a_subtask() {
    let h = harness().scheduler().await;
    let (task, plan) = fanned(&h).await;
    let first = subtask(&h, &task, &plan, "Write the store").await;
    h.complete_step(&task, &plan, "One item is planned.").await;
    let build = session_at(&h, &first, "build").await;
    assert_eq!(build.seat(), Some(Seat::Agent));

    // The agent of a subtask, and the agent of another step of the parent.
    let specify = h
        .sessions_of(&task.id)
        .await
        .into_iter()
        .find(|s| s.id != plan.id)
        .unwrap();
    for session in [&build, &specify] {
        h.error(
            as_session(
                "/v1/tasks",
                &session.id,
                subtask_body(&task, "Not mine to plan"),
            ),
            StatusCode::FORBIDDEN,
        )
        .await;
    }
    // Neither of them cancels a subtask: only its orchestrator and the user.
    h.error(
        as_session(
            &format!("/v1/tasks/{}/cancel", first.id),
            &specify.id,
            json!({}),
        ),
        StatusCode::FORBIDDEN,
    )
    .await;
    assert_eq!(h.status(&first.id).await, TaskStatus::InProgress);

    // The agent of the step cancels it, as its orchestrator.
    let cancelled: TaskDto = h
        .json(
            as_session(
                &format!("/v1/tasks/{}/cancel", first.id),
                &plan.id,
                json!({}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(cancelled.status, TaskStatus::Cancelled);
    let history = h.store.list_task_transitions(&first.id).await.unwrap();
    assert_eq!(history.last().unwrap().actor, "orchestrator");
}

#[tokio::test]
async fn a_dependency_stays_in_one_parent() {
    let h = harness().scheduler().await;
    let (task, plan) = fanned(&h).await;
    let first = subtask(&h, &task, &plan, "Write the store").await;
    let mut body = subtask_body(&task, "Write the route");
    body["depends_on"] = json!([first.id]);
    let second: TaskDto = h
        .json(as_session("/v1/tasks", &plan.id, body), StatusCode::CREATED)
        .await;
    assert_eq!(second.depends_on, std::slice::from_ref(&first.id));

    // The parent itself, and a task of another tree, are no dependency.
    let other = h.cast().await;
    for dependency in [&task.id, &other.task.id] {
        let mut body = subtask_body(&task, "Write the page");
        body["depends_on"] = json!([dependency]);
        h.error(
            as_session("/v1/tasks", &plan.id, body),
            StatusCode::BAD_REQUEST,
        )
        .await;
    }

    // The second one starts when the first one is finished.
    h.complete_step(&task, &plan, "Two items are planned.")
        .await;
    finish(&h, &first).await;
    let _ = session_at(&h, &h.store.get_task(&second.id).await.unwrap(), "build").await;
}

/// An edit of `task` by the session `by`, or by the user.
fn edit(task: &str, by: Option<&AgentSession>, body: Value) -> Request<Body> {
    let uri = format!("/v1/tasks/{task}");
    match by {
        Some(session) => {
            let mut request = as_session(&uri, &session.id, body);
            *request.method_mut() = Method::PATCH;
            request
        }
        None => patch_json(&uri, body),
    }
}

#[tokio::test]
async fn an_edit_sets_and_clears_the_dependencies_of_a_subtask() {
    let h = harness().scheduler().await;
    let (task, plan) = fanned(&h).await;
    let first = subtask(&h, &task, &plan, "Write the store").await;
    let second = subtask(&h, &task, &plan, "Write the route").await;

    // The agent of the step sets the dependency.
    let body = json!({"depends_on": [first.id]});
    let edited: TaskDto = h
        .json(edit(&second.id, Some(&plan), body), StatusCode::OK)
        .await;
    assert_eq!(edited.depends_on, std::slice::from_ref(&first.id));

    h.complete_step(&task, &plan, "Two items are planned.")
        .await;
    let _ = session_at(&h, &first, "build").await;
    h.flush_scheduler().await;
    assert_eq!(h.status(&second.id).await, TaskStatus::Pending);
    assert!(h.sessions_of(&second.id).await.is_empty());

    // The user clears it. The edit alone starts the subtask.
    let edited: TaskDto = h
        .json(
            edit(&second.id, None, json!({"depends_on": []})),
            StatusCode::OK,
        )
        .await;
    assert!(edited.depends_on.is_empty(), "{:?}", edited.depends_on);
    let stored = h.store.list_task_dependencies(&second.id).await.unwrap();
    assert!(stored.is_empty(), "{stored:?}");
    let _ = session_at(&h, &second, "build").await;
}

#[tokio::test]
async fn a_refused_dependency_edit_saves_no_field() {
    let h = harness().scheduler().await;
    let (task, plan) = fanned(&h).await;
    let first = subtask(&h, &task, &plan, "Write the store").await;
    let mut body = subtask_body(&task, "Write the route");
    body["depends_on"] = json!([first.id]);
    let second: TaskDto = h
        .json(as_session("/v1/tasks", &plan.id, body), StatusCode::CREATED)
        .await;

    // The parent itself, a task of another tree, and a cycle are refused.
    let other = h.cast().await;
    for (target, dependency) in [
        (&second.id, &task.id),
        (&second.id, &other.task.id),
        (&first.id, &second.id),
    ] {
        let before = read(&h, target).await;
        let body = json!({"title": "Renamed", "description": "Rewritten.",
                          "depends_on": [dependency]});
        h.error(edit(target, Some(&plan), body), StatusCode::BAD_REQUEST)
            .await;
        let after = read(&h, target).await;
        assert_eq!(after.title, before.title);
        assert_eq!(after.description, before.description);
        assert_eq!(after.depends_on, before.depends_on);
    }

    // A failed subtask keeps its dependencies: a new set is refused whole,
    // and the same set lets the rewrite through.
    h.complete_step(&task, &plan, "Two items are planned.")
        .await;
    let build = session_at(&h, &first, "build").await;
    let failed = h.fail_step(&first, &build, "The item is too wide.").await;
    assert_eq!(failed["status"], "failed");
    let third = subtask(&h, &task, &plan, "Write the page").await;
    let body = json!({"title": "Renamed", "depends_on": [third.id]});
    h.error(edit(&first.id, Some(&plan), body), StatusCode::CONFLICT)
        .await;
    assert_eq!(read(&h, &first.id).await.title, "Write the store");
    let body = json!({"title": "Write the rows", "depends_on": []});
    let rewritten: TaskDto = h
        .json(edit(&first.id, Some(&plan), body), StatusCode::OK)
        .await;
    assert_eq!(rewritten.title, "Write the rows");
    assert_eq!(rewritten.status, TaskStatus::Failed);
}

#[tokio::test]
async fn a_tool_call_creates_a_subtask() {
    let h = harness().scheduler().await;
    let (task, plan) = fanned(&h).await;
    // The call of `create_task` names no parent field but the task of the
    // session, and no workflow.
    let made: TaskDto = h
        .json(
            as_session(
                "/v1/tasks",
                &plan.id,
                json!({"title": "Write the store", "description": "The rows of a note.",
                       "parent_id": task.id,
                       "agents": [{"step": "build", "model": "stub:test-model",
                                   "brief": "Keep the migration small."}]}),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(made.parent_id.as_deref(), Some(task.id.as_str()));
    assert_eq!(made.parent_step.as_deref(), Some("plan"));
    assert_eq!(made.agents.len(), 1);
    assert_eq!(made.agents[0].step, "build");
    assert_eq!(
        made.agents[0].brief.as_deref(),
        Some("Keep the migration small.")
    );
    let parent = read(&h, &task.id).await;
    assert_eq!(parent.subtasks.len(), 1);
    assert_eq!(parent.subtasks[0].step, "plan");
    assert_eq!(parent.subtasks[0].all, 1);
    assert_eq!(parent.subtasks[0].done, 0);
}

#[tokio::test]
async fn no_subtask_starts_before_the_pass() {
    let h = harness().scheduler().await;
    let (task, plan) = fanned(&h).await;
    let first = subtask(&h, &task, &plan, "Write the store").await;
    h.notify(&first.id);
    h.flush_scheduler().await;
    assert_eq!(h.status(&first.id).await, TaskStatus::Pending);
    assert!(h.sessions_of(&first.id).await.is_empty());

    let passed = h.complete_step(&task, &plan, "One item is planned.").await;
    assert_eq!(passed["wait"], "subtasks");
    assert_eq!(passed["step"], "plan");
    assert_eq!(passed["status"], "in_progress");
    let history = h.store.list_task_transitions(&task.id).await.unwrap();
    let pass = history.last().unwrap();
    assert_eq!(pass.actor, "agent");
    assert_eq!(pass.from_step.as_deref(), Some("plan"));
    assert_eq!(pass.to_step.as_deref(), Some("plan"));
    assert_eq!(pass.reason.as_deref(), Some("One item is planned."));

    let build = session_at(&h, &first, "build").await;
    assert_eq!(h.status(&first.id).await, TaskStatus::InProgress);
    assert!(h.agent_is_running(&build));

    // The daemon ends the step: the agent has no completion during the wait.
    let refused = h
        .error(
            as_session(
                &format!("/v1/tasks/{}/step/complete", task.id),
                &plan.id,
                json!({"reason": "Again."}),
            ),
            StatusCode::CONFLICT,
        )
        .await;
    assert!(refused.error.message.contains("subtasks"), "{refused:?}");
    // A subtask that its agent creates during the wait starts at once.
    let late = subtask(&h, &task, &plan, "Write the route").await;
    let _ = session_at(&h, &late, "build").await;
}

#[tokio::test]
async fn an_approval_of_a_fan_out_step_starts_its_subtasks() {
    let h = harness().scheduler().await;
    let task = task_on(&h, "approved-fan", APPROVED_FAN, &["plan", "validate"]).await;
    let plan = session_at(&h, &task, "plan").await;
    let first = subtask(&h, &task, &plan, "Write the store").await;
    let waits = h.complete_step(&task, &plan, "One item is planned.").await;
    assert_eq!(waits["wait"], "approval");
    h.notify(&first.id);
    h.flush_scheduler().await;
    assert_eq!(h.status(&first.id).await, TaskStatus::Pending);

    let approved: TaskDto = h
        .json(
            post_json(
                &format!("/v1/tasks/{}/approve", task.id),
                json!({"note": "Start with the store."}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(approved.step.as_deref(), Some("plan"));
    assert_eq!(
        serde_json::to_value(approved.wait).unwrap(),
        json!("subtasks")
    );
    let history = h.store.list_task_transitions(&task.id).await.unwrap();
    let pass = history.last().unwrap();
    assert_eq!(pass.actor, "user");
    assert_eq!(pass.from_step.as_deref(), Some("plan"));
    assert_eq!(pass.to_step.as_deref(), Some("plan"));
    assert_eq!(
        pass.reason.as_deref(),
        Some("One item is planned.\n\nStart with the store.")
    );

    finish(&h, &first).await;
    on_step(&h, &task, "validate").await;
}

#[tokio::test]
async fn a_subtask_starts_from_the_branch_of_its_parent() {
    let h = harness().scheduler().await;
    let (task, plan) = fanned(&h).await;
    let parent = h.store.get_task(&task.id).await.unwrap();
    let tree = std::path::PathBuf::from(parent.worktree_path.clone().unwrap());
    sh(
        &tree,
        "echo plan > plan.md && git add plan.md && git -c user.name=Test -c user.email=test@test commit -qm 'docs: add the plan'",
    );
    let first = subtask(&h, &task, &plan, "Write the store").await;
    h.complete_step(&task, &plan, "One item is planned.").await;
    let _ = session_at(&h, &first, "build").await;
    let started = h.store.get_task(&first.id).await.unwrap();
    let worktree = std::path::PathBuf::from(started.worktree_path.clone().unwrap());
    assert_ne!(worktree, tree, "the subtask has a worktree of its own");
    assert!(
        worktree.join("plan.md").exists(),
        "the worktree of the subtask holds the commit of its parent"
    );
    assert_ne!(started.branch, parent.branch);
    assert_eq!(read(&h, &first.id).await.base_branch, parent.branch);
    assert!(
        tree.join("plan.md").exists(),
        "the parent keeps its worktree"
    );
}

#[tokio::test]
async fn the_last_subtask_ends_the_step_one_time() {
    let h = harness().scheduler().await;
    let (task, plan) = fanned(&h).await;
    let first = subtask(&h, &task, &plan, "Write the store").await;
    let second = subtask(&h, &task, &plan, "Write the route").await;
    h.complete_step(&task, &plan, "Two items are planned.")
        .await;

    finish(&h, &first).await;
    h.flush_scheduler().await;
    let waits = h.store.get_task(&task.id).await.unwrap();
    assert_eq!(waits.step.as_deref(), Some("plan"));
    assert!(waits.waits_for_subtasks());

    let _: TaskDto = h
        .json(
            post(&format!("/v1/tasks/{}/cancel", second.id)),
            StatusCode::OK,
        )
        .await;
    on_step(&h, &task, "validate").await;
    h.flush_scheduler().await;
    let history = h.store.list_task_transitions(&task.id).await.unwrap();
    let ends: Vec<_> = history
        .iter()
        .filter(|t| t.to_step.as_deref() == Some("validate"))
        .collect();
    assert_eq!(ends.len(), 1, "the step ends one time");
    assert_eq!(ends[0].actor, "daemon");
    assert_eq!(ends[0].from_step.as_deref(), Some("plan"));
    assert_eq!(
        ends[0].reason.as_deref(),
        Some("Two items are planned.\n\nWrite the store: finished\nWrite the route: cancelled")
    );
    let parent = read(&h, &task.id).await;
    assert_eq!(parent.subtasks[0].all, 2);
    assert_eq!(parent.subtasks[0].done, 2);
    // The agent of the next step reads that record.
    let validate = session_at(&h, &task, "validate").await;
    assert!(h.prompted(&validate).contains("Write the route: cancelled"));
}

#[tokio::test]
async fn a_step_with_no_subtask_ends_at_its_pass() {
    let h = harness().scheduler().await;
    let (task, plan) = fanned(&h).await;
    let passed = h.complete_step(&task, &plan, "Nothing to build.").await;
    assert_eq!(passed["step"], "validate");
    assert_eq!(passed["wait"], Value::Null);
    let history = h.store.list_task_transitions(&task.id).await.unwrap();
    let [.., pass, end] = history.as_slice() else {
        panic!("the pass and the end are two records");
    };
    assert_eq!(
        (pass.actor.as_str(), end.actor.as_str()),
        ("agent", "daemon")
    );
    assert_eq!(pass.to_step.as_deref(), Some("plan"));
    assert_eq!(end.to_step.as_deref(), Some("validate"));
}

#[tokio::test]
async fn a_failed_step_leaves_its_subtasks() {
    let h = harness().scheduler().await;
    let (task, plan) = fanned(&h).await;
    let first = subtask(&h, &task, &plan, "Write the store").await;
    let second = subtask(&h, &task, &plan, "Write the route").await;
    let mut body = subtask_body(&task, "Write the page");
    body["depends_on"] = json!([second.id]);
    let third: TaskDto = h
        .json(as_session("/v1/tasks", &plan.id, body), StatusCode::CREATED)
        .await;
    h.complete_step(&task, &plan, "Three items are planned.")
        .await;
    let build = session_at(&h, &first, "build").await;
    let _ = session_at(&h, &second, "build").await;

    // The agent of the step sends the work back during the wait.
    let back = h
        .fail_step(&task, &plan, "The specification lacks the route.")
        .await;
    assert_eq!(back["step"], "specify");
    assert_eq!(back["wait"], Value::Null);
    h.flush_scheduler().await;
    assert_eq!(h.status(&first.id).await, TaskStatus::InProgress);
    assert!(h.agent_is_running(&build));
    assert_eq!(h.status(&third.id).await, TaskStatus::Pending);

    // A subtask that runs goes to its end, and one that waits does not start.
    finish(&h, &second).await;
    h.notify(&third.id);
    h.flush_scheduler().await;
    assert_eq!(h.status(&second.id).await, TaskStatus::Finished);
    assert_eq!(h.status(&third.id).await, TaskStatus::Pending);
    assert!(h.sessions_of(&third.id).await.is_empty());
    let parent = h.store.get_task(&task.id).await.unwrap();
    assert_eq!(parent.step.as_deref(), Some("specify"));
}

#[tokio::test]
async fn a_second_round_counts_the_first_one() {
    let h = harness().scheduler().await;
    let (task, plan) = fanned(&h).await;
    let first = subtask(&h, &task, &plan, "Write the store").await;
    h.complete_step(&task, &plan, "One item is planned.").await;
    finish(&h, &first).await;
    on_step(&h, &task, "validate").await;

    // The validation fails: the task comes back to the fan-out step.
    let validate = session_at(&h, &task, "validate").await;
    let back = h.fail_step(&task, &validate, "The route is missing.").await;
    assert_eq!(back["step"], "plan");
    eventually(TIMEOUT, "the briefing of the later entry", || async {
        h.prompted(&plan).contains("The route is missing.")
    })
    .await;

    // The step is not passed until its agent completes it again.
    let second = subtask(&h, &task, &plan, "Write the route").await;
    h.notify(&second.id);
    h.flush_scheduler().await;
    assert_eq!(h.status(&second.id).await, TaskStatus::Pending);
    let counts = read(&h, &task.id).await.subtasks;
    assert_eq!((counts[0].all, counts[0].done), (2, 1));

    h.complete_step(&task, &plan, "One more item is planned.")
        .await;
    finish(&h, &second).await;
    on_step(&h, &task, "validate").await;
    assert_eq!(h.status(&first.id).await, TaskStatus::Finished);
    let history = h.store.list_task_transitions(&task.id).await.unwrap();
    assert_eq!(
        history.last().unwrap().reason.as_deref(),
        Some("One more item is planned.\n\nWrite the store: finished\nWrite the route: finished")
    );
}

#[tokio::test]
async fn a_cancel_reaches_each_open_subtask() {
    let h = harness().scheduler().await;
    let (task, plan) = fanned(&h).await;
    let first = subtask(&h, &task, &plan, "Write the store").await;
    let second = subtask(&h, &task, &plan, "Write the route").await;
    let mut body = subtask_body(&task, "Write the page");
    body["depends_on"] = json!([second.id]);
    let third: TaskDto = h
        .json(as_session("/v1/tasks", &plan.id, body), StatusCode::CREATED)
        .await;
    h.complete_step(&task, &plan, "Three items are planned.")
        .await;
    finish(&h, &first).await;
    let build = session_at(&h, &second, "build").await;

    let cancelled: TaskDto = h
        .json(
            post(&format!("/v1/tasks/{}/cancel", task.id)),
            StatusCode::OK,
        )
        .await;
    assert_eq!(cancelled.status, TaskStatus::Cancelled);
    assert_eq!(h.status(&first.id).await, TaskStatus::Finished);
    for id in [&second.id, &third.id] {
        assert_eq!(h.status(id).await, TaskStatus::Cancelled);
        let history = h.store.list_task_transitions(id).await.unwrap();
        let last = history.last().unwrap();
        assert_eq!(last.actor, "user");
        assert_eq!(last.reason.as_deref(), Some("cancelled by user"));
    }
    eventually(TIMEOUT, "the agents of the tree to end", || async {
        !h.agent_is_running(&build) && !h.agent_is_running(&plan)
    })
    .await;
}

#[tokio::test]
async fn a_failed_parent_holds_its_subtasks() {
    let h = harness().scheduler().await;
    // The fan-out step is the first one, so its failure fails the task.
    let task = task_on(&h, "approved-fan", APPROVED_FAN, &["plan", "validate"]).await;
    let plan = session_at(&h, &task, "plan").await;
    let first = subtask(&h, &task, &plan, "Write the store").await;
    let second = subtask(&h, &task, &plan, "Write the route").await;
    let mut body = subtask_body(&task, "Write the page");
    body["depends_on"] = json!([second.id]);
    let third: TaskDto = h
        .json(as_session("/v1/tasks", &plan.id, body), StatusCode::CREATED)
        .await;
    h.complete_step(&task, &plan, "Three items are planned.")
        .await;
    let _: TaskDto = h
        .json(
            post_json(&format!("/v1/tasks/{}/approve", task.id), json!({})),
            StatusCode::OK,
        )
        .await;
    finish(&h, &first).await;
    let build = session_at(&h, &second, "build").await;

    let failed = h.fail_step(&task, &plan, "The plan is wrong.").await;
    assert_eq!(failed["status"], "failed");
    h.flush_scheduler().await;
    tokio::time::timeout(QUIET, h.bus.subscribe().recv())
        .await
        .ok();
    assert_eq!(h.status(&second.id).await, TaskStatus::InProgress);
    assert!(h.agent_is_running(&build));
    assert_eq!(h.status(&third.id).await, TaskStatus::Pending);

    // A retry starts the parent again and leaves each subtask.
    let retried: TaskDto = h
        .json(
            post(&format!("/v1/tasks/{}/retry", task.id)),
            StatusCode::OK,
        )
        .await;
    assert_eq!(retried.status, TaskStatus::Ready);
    assert_eq!(h.status(&first.id).await, TaskStatus::Finished);
    assert_eq!(h.status(&second.id).await, TaskStatus::InProgress);
}

#[tokio::test]
async fn a_subtask_stays_on_the_daemon_of_its_parent() {
    let h = harness().scheduler().await;
    let repo = h.repository(&h.git_repo("fan-repo")).await;
    workflow(&h, "fan", FAN).await;
    let agents = staffing(&["specify", "plan", "validate"]);

    // A task with a fan-out step names no other host.
    let refused = h
        .error(
            post_json(
                "/v1/tasks",
                json!({"title": "Add host notes", "repo_id": repo.id, "host": "worker",
                       "workflow": "fan", "agents": agents}),
            ),
            StatusCode::BAD_REQUEST,
        )
        .await;
    assert!(refused.error.message.contains("worker"), "{refused:?}");

    // One that names none runs here: no placement takes it.
    let made: TaskDto = h
        .json(
            post_json(
                "/v1/tasks",
                json!({"title": "Add host notes", "repo_id": repo.id,
                       "workflow": "fan", "agents": agents}),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(made.host, "local");
    assert!(!made.host_pending);
    let task = h.store.get_task(&made.id).await.unwrap();
    let specify = session_at(&h, &task, "specify").await;
    h.complete_step(&task, &specify, "The specification is written.")
        .await;
    let plan = session_at(&h, &task, "plan").await;

    // A subtask names no other host, and it is on none.
    let mut body = subtask_body(&task, "Write the store");
    body["host"] = json!("worker");
    let refused = h
        .error(
            as_session("/v1/tasks", &plan.id, body),
            StatusCode::BAD_REQUEST,
        )
        .await;
    assert!(refused.error.message.contains("worker"), "{refused:?}");
    let first = subtask(&h, &task, &plan, "Write the store").await;
    let read = read(&h, &first.id).await;
    assert_eq!(read.host, "local");
    assert!(!read.host_pending);

    // Neither of them moves.
    for id in [&task.id, &first.id] {
        h.error(
            post_json(&format!("/v1/tasks/{id}/move"), json!({"host": "worker"})),
            StatusCode::CONFLICT,
        )
        .await;
    }
}

#[tokio::test]
async fn the_orchestration_skill_is_of_the_agent_of_a_fan_out_step() {
    let h = harness().scheduler().await;
    let repo = h.repository(&h.git_repo("fan-repo")).await;
    workflow(&h, "fan", FAN).await;
    let staffed = |orchestrator: &str| -> Vec<Value> {
        ["specify", "plan", "validate"]
            .iter()
            .map(|step| match *step == orchestrator {
                true => json!({"step": step, "model": "stub:test-model",
                               "skills": ["orchestration"]}),
                false => json!({"step": step, "model": "stub:test-model"}),
            })
            .collect()
    };
    let create = |agents: Vec<Value>| {
        post_json(
            "/v1/tasks",
            json!({"title": "Add host notes", "repo_id": repo.id, "host": "local",
                   "workflow": "fan", "agents": agents}),
        )
    };
    // An agent of a step with no subflow cannot load it.
    let refused = h
        .error(create(staffed("specify")), StatusCode::CONFLICT)
        .await;
    assert!(
        refused.error.message.contains("orchestration"),
        "{refused:?}"
    );
    // The agent of the step with a subflow loads it.
    let made: TaskDto = h.json(create(staffed("plan")), StatusCode::CREATED).await;
    let plan = made.agents.iter().find(|a| a.step == "plan").unwrap();
    assert!(plan.skills.iter().any(|skill| skill == "orchestration"));

    // The agent of a step of a subtask cannot load it.
    let task = h.store.get_task(&made.id).await.unwrap();
    let specify = session_at(&h, &task, "specify").await;
    h.complete_step(&task, &specify, "The specification is written.")
        .await;
    let session = session_at(&h, &task, "plan").await;
    let mut body = subtask_body(&task, "Write the store");
    body["agents"] = json!([{"step": "build", "model": "stub:test-model",
                             "skills": ["orchestration"]}]);
    let refused = h
        .error(
            as_session("/v1/tasks", &session.id, body),
            StatusCode::CONFLICT,
        )
        .await;
    assert!(
        refused.error.message.contains("orchestration"),
        "{refused:?}"
    );
}

/// A subtask whose subflow has a fan-out step of its own.
const DEEP: &str = "name: deep
steps:
  - id: plan
    title: Plan
    subflow:
      - id: split
        title: Split
        subflow:
          - id: build
            title: Build
      - id: check
        title: Check
";

/// A subtask with a fan-out step takes subtasks as a task with no parent does
/// (goal-and-task-lifecycle, "Subtasks of a subtask").
#[tokio::test]
async fn a_subtask_has_subtasks_of_its_own() {
    let h = harness().scheduler().await;
    let task = task_on(&h, "deep", DEEP, &["plan"]).await;
    let plan = session_at(&h, &task, "plan").await;
    let part: TaskDto = h
        .json(
            as_session(
                "/v1/tasks",
                &plan.id,
                json!({"title": "The store", "parent_id": task.id,
                       "agents": staffing(&["split", "check"])}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let part = h.store.get_task(&part.id).await.unwrap();
    h.complete_step(&task, &plan, "One part is planned.").await;

    let split = session_at(&h, &part, "split").await;
    assert_eq!(split.seat(), Some(Seat::Orchestrator));
    let item = subtask(&h, &part, &split, "Write the table").await;
    let made = read(&h, &item.id).await;
    assert_eq!(made.parent_id.as_deref(), Some(part.id.as_str()));
    assert_eq!(made.parent_step.as_deref(), Some("split"));
    assert_eq!(made.workflow.as_deref(), Some("deep/plan/split"));
    assert_eq!(made.base_branch, part.branch);
    let ids: Vec<&str> = made.steps.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["build"]);

    // Each level waits for the one below it.
    h.complete_step(&part, &split, "One item is planned.").await;
    finish(&h, &item).await;
    on_step(&h, &part, "check").await;
    assert_eq!(h.status(&task.id).await, TaskStatus::InProgress);
    let check = session_at(&h, &part, "check").await;
    h.complete_step(&part, &check, "The part holds.").await;
    eventually(TIMEOUT, "the whole tree to end", || async {
        h.status(&task.id).await == TaskStatus::Finished
    })
    .await;
}
