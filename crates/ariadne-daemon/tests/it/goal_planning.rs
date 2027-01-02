//! Integration tests for a goal in planning: it takes no task but the ones of
//! its plan document (plan-documents), nothing of it runs, and its orchestrator
//! stays up after the user approved the plan.
//!
//! Mostly no agent is started — the rows are seeded through the store and
//! the endpoints are exercised — except for the tests about what the
//! scheduler makes of the goal, which want a real scheduler and the stub ACP
//! agent.

use crate::common;

use std::time::Duration;

use axum::http::StatusCode;
use serde_json::{Value, json};

use ariadne_api::tasks::TaskDto;
use ariadne_core::{AttentionReason, GoalStatus, PermissionMode, Seat, SessionStatus, TaskStatus};
use ariadne_daemon::attention::work_is_active;

use crate::plan_documents::{approve_a_plan, by};
use common::{
    Cast, Harness, QUIET, as_session, eventually, harness, patch_json, post_json, put_json,
    test_pin,
};

/// How long a test waits for the scheduler to come round to what it was told.
const TIMEOUT: Duration = Duration::from_secs(30);

/// A live orchestrator session on the goal, which is what an orchestrator's
/// calls come in as.
async fn orchestrator_session(h: &Harness, cast: &Cast) -> ariadne_store::AgentSession {
    h.orchestrator_session(&cast.goal).await
}

/// The ids of a goal's columns, as its DTO lists them.
fn step_ids(goal: &Value) -> Vec<&str> {
    goal["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap())
        .collect()
}

/// No caller creates a goal: each piece of work is a task. The one create left
/// is the one of a daemon that sends a far task of a goal that exists.
#[tokio::test]
async fn no_goal_can_be_created() {
    let h = harness().await;
    let goal = h.planning_goal().await;
    let orchestrator = h.orchestrator_session(&goal).await;
    let body = json!({"title": "Ship it", "description": "All of it.",
        "repository_id": goal.repository_id, "model": test_pin().model});
    let goals: Vec<Value> = h.get("/v1/goals").await;
    for request in [
        post_json("/v1/goals", body.clone()),
        as_session("/v1/goals", &orchestrator.id, body),
    ] {
        let refused = h.error(request, StatusCode::UNPROCESSABLE_ENTITY).await;
        assert!(
            refused.error.message.contains("missing field `linked`"),
            "{}",
            refused.error.message
        );
    }
    assert_eq!(h.get::<Vec<Value>>("/v1/goals").await, goals);
}

/// A goal in planning takes no task from the user, whose call is the one of
/// the app and of the CLI, and none from its orchestrator. The refusal names
/// the plan document. Once the user approved that, both can create a task,
/// and the orchestrator edits and cancels one.
#[tokio::test]
async fn a_goal_takes_a_task_only_after_the_approval_of_its_plan() {
    let h = harness().await;
    let goal = h.planning_goal().await;
    let orchestrator = h.orchestrator_session(&goal).await;
    let uri = format!("/v1/goals/{}/tasks", goal.id);
    let body = json!({"title": "By hand", "host": "local", "agents": [
        {"step": "develop", "model": test_pin().model},
        {"step": "review", "model": test_pin().model},
    ]});

    for request in [
        post_json(&uri, body.clone()),
        as_session(&uri, &orchestrator.id, body.clone()),
    ] {
        let refused = h.error(request, StatusCode::CONFLICT).await.error.message;
        assert!(refused.contains("in planning"), "{refused}");
        assert!(refused.contains("plan document"), "{refused}");
    }
    let tasks = format!("/v1/tasks?goal={}", goal.id);
    assert!(h.tasks(&tasks).await.is_empty());

    approve_a_plan(&h, &goal.id).await;
    let _: TaskDto = h
        .json(post_json(&uri, body.clone()), StatusCode::CREATED)
        .await;
    let task: TaskDto = h
        .json(
            as_session(&uri, &orchestrator.id, body),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(h.tasks(&tasks).await.len(), 3);
    let edited: TaskDto = h
        .json(
            by(
                &orchestrator,
                patch_json(&format!("/v1/tasks/{}", task.id), json!({"title": "Again"})),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(edited.title, "Again");
    let cancelled: TaskDto = h
        .json(
            as_session(
                &format!("/v1/tasks/{}/cancel", task.id),
                &orchestrator.id,
                json!({}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(cancelled.status, TaskStatus::Cancelled);
}

/// A task that a goal in planning holds, such as one of an older daemon,
/// waits for the approval of the plan, however often the scheduler is woken
/// about it.
///
/// So the wait here is on the scheduler *having reconciled this goal* — the
/// orchestrator it keeps up is the proof of that — and on the task not having
/// moved with it.
#[tokio::test]
async fn a_task_of_a_goal_in_planning_waits_for_the_approval() {
    let h = harness().scheduler().await;
    let cast = h.cast().await;

    // A pass over the goal, and as many over the task: every one of them finds a goal still in planning. Flushed
    // rather than timed, so each pass is proven reconciled before the next
    // notify, not merely guessed to have had enough time.
    for _ in 0..3 {
        h.notify_goal(&cast.goal.id);
        h.notify(&cast.task.id);
        h.flush_scheduler().await;
    }
    eventually(TIMEOUT, "the goal's orchestrator to be up", async || {
        !h.sessions_of_goal(&cast.goal.id).await.is_empty()
    })
    .await;

    assert_eq!(
        h.status(&cast.task.id).await,
        TaskStatus::Pending,
        "a task of a plan nobody has agreed to was started"
    );
    assert!(
        h.sessions_of(&cast.task.id).await.is_empty(),
        "an agent was started on a task the user has not seen"
    );

    // And the same task, on the same passes, once the plan is approved.
    approve_a_plan(&h, &cast.goal.id).await;

    eventually(TIMEOUT, "the agreed plan's task to start", async || {
        h.status(&cast.task.id).await != TaskStatus::Pending
    })
    .await;
}

/// A goal created with no workflow of its own runs its repository's
/// default, and its columns are that workflow's: the workflow is settled at
/// the goal before planning starts, so the orchestrator never has to ask.
#[tokio::test]
async fn a_goal_created_without_a_workflow_runs_its_repositorys_default() {
    let h = harness().await;
    let repo = h.repository(&h.at("repo")).await;
    let _: Value = h
        .json(
            post_json(
                "/v1/workflows",
                json!({"name": "by-request", "document": "name: by-request\nsteps:\n  - id: build\n    title: Build\n  - id: request\n    title: Request\n    session: build\n    gate: request-merged\n"}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let updated: Value = h
        .json(
            put_json(
                &format!("/v1/repositories/{}", repo.id),
                json!({"default_workflow": "by-request"}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(updated["default_workflow"], "by-request");

    let goal: Value = h
        .create_goal(json!({
            "title": "Ship the board", "description": "Land it through a request.",
            "repository_id": repo.id, "model": "stub:test-model"
        }))
        .await;

    assert_eq!(goal["workflow"], "by-request");
    assert_eq!(step_ids(&goal), ["build", "request"]);
    // Snapshotted at creation: a later read says the same, and so does the
    // row behind it.
    let read: Value = h
        .get(&format!("/v1/goals/{}", goal["id"].as_str().unwrap()))
        .await;
    assert_eq!(step_ids(&read), ["build", "request"]);
    assert_eq!(
        h.store
            .get_goal(goal["id"].as_str().unwrap())
            .await
            .unwrap()
            .workflow,
        "by-request"
    );
}

#[tokio::test]
async fn an_orchestrator_runs_in_the_checkout_and_the_mode_of_its_repository() {
    use common::acp::{registry_home, script, stub_acp_agent};

    let dir = tempfile::tempdir().unwrap();
    let mut scripted = script();
    scripted["prompts"][0]["permission"] = json!({
        "toolCall": {"toolCallId": "ask", "title": "Write", "kind": "write"},
        "options": [{"optionId": "yes", "name": "Allow", "kind": "allow_once"}],
    });
    let stub = stub_acp_agent(dir.path(), scripted);
    let h = harness().home(registry_home(&stub)).await;
    let (goal, repo) = h.goal().await;
    let other = h.repository(&h.at("a-other")).await;
    h.set_permission_mode(&repo, PermissionMode::Ask).await;
    h.set_permission_mode(&other, PermissionMode::Auto).await;

    let session = h.launcher.spawn_orchestrator(&goal.id).await.unwrap();
    eventually(
        TIMEOUT,
        "the orchestrator waiting for permission",
        || async { h.attention(&session).await == Some(AttentionReason::WaitingPermission) },
    )
    .await;
    assert!(
        stub.calls_of("session/new")
            .iter()
            .any(|call| call["cwd"] == repo.path)
    );
    let briefing = h.launch_file(&session.id).unwrap().initial_prompt.unwrap();
    assert!(briefing.contains(&repo.path));
    assert!(!briefing.contains(&repo.id));
    assert!(!briefing.contains(&other.path));
}

/// The orchestrator is the agent work waits on for the whole goal, not only
/// while the plan is being written: it is what the user talks to about work
/// already running, and what the daemon tells when a task needs a decision.
/// The goal ending is what ends that.
#[tokio::test]
async fn an_orchestrator_is_the_agent_work_waits_on_until_the_goal_is_over() {
    let h = harness().await;
    let cast = h.cast().await;
    let orchestrator = orchestrator_session(&h, &cast).await;

    assert!(work_is_active(&h.store, &orchestrator).await);

    h.activate(&cast.goal).await;
    assert!(
        work_is_active(&h.store, &orchestrator).await,
        "the plan is a hand-off, not an ending"
    );

    h.store
        .set_goal_status(&cast.goal.id, GoalStatus::Completed)
        .await
        .unwrap();
    assert!(!work_is_active(&h.store, &orchestrator).await);
}

/// What a reconciliation pass makes of a goal under way: the orchestrator is
/// left up, because the goal is not over — and left alone, because a goal
/// under way has nothing to say to it.
///
/// The hand-off used to be a message: the daemon asked the orchestrator to
/// compact the conversation that wrote the plan. It asks nothing now, and an
/// idle agent that nothing has happened on is sent nothing.
///
/// The plan's task really starts, in a git repository of its own, and the
/// passes below run over a goal whose work is under way: what the daemon says
/// to an orchestrator is what its tasks need, and a task nothing could start
/// needs it very much. Without the repository the first column's agent cannot
/// be launched, so every pass over that task spends an attempt, and after
/// three of them the task fails and the daemon rightly says so — which is a
/// prompt this assertion reads as the defect it is watching for.
#[tokio::test]
async fn a_scheduler_pass_keeps_the_orchestrator_of_an_active_goal_and_types_nothing() {
    let h = harness().scheduler().await;
    // The first pass of the scheduler is a full one. A late one retires the
    // orchestrator that the test seeds and has not started yet. The first
    // flush can be handled before that pass, and the second cannot.
    h.flush_scheduler().await;
    h.flush_scheduler().await;
    h.git_repo("repo");
    let cast = h.cast().await;
    let orchestrator = orchestrator_session(&h, &cast).await;
    h.agent_runs(&orchestrator).await;
    h.set_status(&orchestrator, SessionStatus::Idle).await;
    h.activate(&cast.goal).await;
    eventually(TIMEOUT, "the plan's task to be under way", async || {
        h.status(&cast.task.id).await == TaskStatus::InProgress
            && h.running_session(&cast.task.id, Seat::Agent)
                .await
                .is_some()
    })
    .await;

    // Flushed rather than timed, so each pass is proven reconciled before
    // the next notify, not merely guessed to have had enough time. The
    // flush proves only the scheduler's own decision; a decision to prompt
    // still drains through the ACP queue behind it, so the prompts_to
    // assertion below keeps its own quiet listen on top of the loop.
    for _ in 0..3 {
        h.notify_goal(&cast.goal.id);
        h.flush_scheduler().await;
    }
    // A prompt still in the ACP queue publishes no event to wait for: only
    // its continued absence proves the scheduler decided against one.
    tokio::time::sleep(QUIET).await;

    assert!(
        h.agent_is_running(&orchestrator),
        "the orchestrator was let go once its plan was under way"
    );
    assert_eq!(
        h.prompts_to(&orchestrator),
        Vec::<String>::new(),
        "the daemon prompted an agent that had nothing waiting for it"
    );
}
