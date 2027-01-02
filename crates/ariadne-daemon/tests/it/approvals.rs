//! The `approved` gate (workflows, "Wait for the approval"): a task waits for
//! the user after the agent passed the step, and the user approves the step or
//! sends it back.

use std::path::{Path, PathBuf};

use ariadne_api::tasks::TaskDto;
use ariadne_core::TaskStatus;
use ariadne_store::{AgentSession, Store, Task};
use axum::http::StatusCode;
use serde_json::{Value, json};

use ariadne_daemon::timeouts::Timeouts;

use crate::common::{Harness, TIMEOUT, acp, as_session, eventually, harness, post, post_json, sh};
use crate::workflow_steps::{gated_task, session_at};

/// Three steps with the `approved` gate on the second. The shipped
/// `specification` has the name, so this one has a name of its own.
const APPROVAL: &str = "name: approval
steps:
  - id: specify
    title: Specify
  - id: review-spec
    title: Review the specification
    gate: approved
  - id: plan
    title: Plan
";

/// A task of its own on the three steps of [`APPROVAL`].
pub(crate) async fn specified(h: &Harness) -> Task {
    let repo = h.repository(&h.git_repo("approval-repo")).await;
    let _: Value = h
        .json(
            post_json(
                "/v1/workflows",
                json!({"name": "approval", "document": APPROVAL}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let agents: Vec<Value> = ["specify", "review-spec", "plan"]
        .iter()
        .map(|step| json!({"step": step, "model": "stub:test-model"}))
        .collect();
    let task: TaskDto = h
        .json(
            post_json(
                "/v1/tasks",
                json!({"title": "Add host notes", "repo_id": repo.id, "host": "local",
                       "workflow": "approval", "agents": agents}),
            ),
            StatusCode::CREATED,
        )
        .await;
    h.store.get_task(&task.id).await.unwrap()
}

/// [`specified`], once the agent of `review-spec` passed its step.
pub(crate) async fn waiting(h: &Harness) -> (Task, AgentSession) {
    let task = specified(h).await;
    let specify = session_at(h, &task, "specify").await;
    h.complete_step(&task, &specify, "The specification is written.")
        .await;
    let review = session_at(h, &task, "review-spec").await;
    let answer = h
        .complete_step(
            &task,
            &review,
            "The specification holds.\n\nEach claim has a test.",
        )
        .await;
    assert_eq!(answer["wait"], "approval");
    assert_eq!(answer["step"], "review-spec");
    (task, review)
}

pub(crate) async fn approve(h: &Harness, task: &Task, body: Value) -> TaskDto {
    h.json(
        post_json(&format!("/v1/tasks/{}/approve", task.id), body),
        StatusCode::OK,
    )
    .await
}

pub(crate) async fn send_back(h: &Harness, task: &Task, note: &str) -> TaskDto {
    h.json(
        post_json(
            &format!("/v1/tasks/{}/send-back", task.id),
            json!({"note": note}),
        ),
        StatusCode::OK,
    )
    .await
}

async fn read(h: &Harness, task: &Task) -> TaskDto {
    h.get(&format!("/v1/tasks/{}", task.id)).await
}

fn commit(worktree: &Path, file: &str) {
    sh(
        worktree,
        &format!(
            "echo {file} > {file} && git add {file} && git -c user.name=Test -c user.email=test@test commit -qm 'feat: add {file}'"
        ),
    );
}

#[tokio::test]
async fn a_passed_step_waits_for_the_user() {
    let h = harness().scheduler().await;
    let (task, review) = waiting(&h).await;
    h.flush_scheduler().await;
    let read = read(&h, &task).await;
    assert_eq!(read.status, TaskStatus::InProgress);
    assert_eq!(read.step.as_deref(), Some("review-spec"));
    assert!(read.wait.is_some());
    assert_eq!(
        read.reason.as_deref(),
        Some("The specification holds.\n\nEach claim has a test."),
        "the report is beside the wait"
    );
    let rows: Value = h.get("/v1/tasks").await;
    assert_eq!(rows["tasks"][0]["wait"], "approval");
    eventually(
        TIMEOUT,
        "the agent that nobody waits for to end",
        || async { !h.launcher.acp.is_running(&review.id) },
    )
    .await;
    let history = h.store.list_task_transitions(&task.id).await.unwrap();
    let last = history.last().unwrap();
    assert_eq!(last.actor, "agent");
    assert_eq!(last.from_step, last.to_step);

    // The agent passed its step: it has no other word on the task.
    for action in ["complete", "fail"] {
        h.error(
            as_session(
                &format!("/v1/tasks/{}/step/{action}", task.id),
                &review.id,
                json!({"reason": "Again."}),
            ),
            StatusCode::CONFLICT,
        )
        .await;
    }
}

#[tokio::test]
async fn a_wait_survives_a_restart() {
    let h = harness().scheduler().await;
    let (task, _) = waiting(&h).await;
    let reopened = Store::open(h.at("test.db")).await.unwrap();
    let again = reopened.get_task(&task.id).await.unwrap();
    assert!(again.waits_for_approval());
    let (completion, _) = reopened.passed_completion(&task.id).await.unwrap();
    assert!(
        completion
            .reason
            .unwrap()
            .starts_with("The specification holds.")
    );
}

#[tokio::test]
async fn an_approval_moves_the_task_on() {
    let h = harness().scheduler().await;
    let (task, _) = waiting(&h).await;
    let moved = approve(&h, &task, json!({"note": "Keep the plan small."})).await;
    assert_eq!(moved.step.as_deref(), Some("plan"));
    assert!(moved.wait.is_none());
    let history = h.store.list_task_transitions(&task.id).await.unwrap();
    let last = history.last().unwrap();
    assert_eq!(last.actor, "user");
    assert_eq!(last.from_step.as_deref(), Some("review-spec"));
    let plan = session_at(&h, &task, "plan").await;
    let briefing = h.prompted(&plan);
    assert!(briefing.contains("Each claim has a test."), "{briefing}");
    assert!(briefing.contains("Keep the plan small."), "{briefing}");
}

#[tokio::test]
async fn an_approval_of_the_last_step_finishes_the_task() {
    let h = harness().await;
    let (task, agent) = gated_task(&h, "approved").await;
    h.complete_step(&task, &agent, "The result is ready.").await;
    // The body is optional.
    let done: TaskDto = h
        .json(
            post(&format!("/v1/tasks/{}/approve", task.id)),
            StatusCode::OK,
        )
        .await;
    assert_eq!(done.status, TaskStatus::Finished);
    assert!(done.wait.is_none());
}

#[tokio::test]
async fn an_approval_reads_the_second_gate_again() {
    let h = harness().await;
    let (task, agent) = gated_task(&h, "[approved, committed]").await;
    let worktree = Path::new(agent.worktree_path.as_deref().unwrap());
    let complete = || {
        as_session(
            &format!("/v1/tasks/{}/step/complete", task.id),
            &agent.id,
            json!({"reason": "The result is ready."}),
        )
    };
    let refused = h.error(complete(), StatusCode::CONFLICT).await;
    assert_eq!(refused.error.code, "step_gate_failed");
    assert!(read(&h, &task).await.wait.is_none());

    commit(worktree, "feature");
    let _: Value = h.json(complete(), StatusCode::OK).await;
    std::fs::write(worktree.join("late"), "x").unwrap();
    let uri = format!("/v1/tasks/{}/approve", task.id);
    let refused = h.error(post(&uri), StatusCode::CONFLICT).await;
    assert_eq!(refused.error.code, "step_gate_failed");
    assert!(
        read(&h, &task).await.wait.is_some(),
        "the task still waits after a refused approval"
    );

    std::fs::remove_file(worktree.join("late")).unwrap();
    let done = approve(&h, &task, json!({})).await;
    assert_eq!(done.status, TaskStatus::Finished);
}

/// A completion with no change is checked as one at the approval too.
#[tokio::test]
async fn an_approval_keeps_the_no_change_of_the_completion() {
    let h = harness().await;
    let (task, agent) = gated_task(&h, "[committed, approved]").await;
    let _: Value = h
        .json(
            as_session(
                &format!("/v1/tasks/{}/step/complete", task.id),
                &agent.id,
                json!({"reason": "The work is on main.", "no_change": true}),
            ),
            StatusCode::OK,
        )
        .await;
    let done = approve(&h, &task, json!({"note": "  "})).await;
    assert_eq!(done.status, TaskStatus::Finished);
    let history = h.store.list_task_transitions(&task.id).await.unwrap();
    assert_eq!(
        history.last().unwrap().reason.as_deref(),
        Some("The work is on main.")
    );
}

#[tokio::test]
async fn a_send_back_gives_the_note_to_the_step_above() {
    let h = harness().scheduler().await;
    let (task, review) = waiting(&h).await;
    let moved = send_back(&h, &task, "Name the limit of a note.").await;
    assert_eq!(moved.step.as_deref(), Some("specify"));
    assert!(moved.wait.is_none());
    let specify = session_at(&h, &task, "specify").await;
    eventually(TIMEOUT, "the note to reach the agent above", || async {
        h.prompts_to(&specify)
            .last()
            .is_some_and(|prompt| prompt.contains("Name the limit of a note."))
    })
    .await;

    // The next pass of the step above briefs the reviewer as a new visit.
    let seen = h.prompts_to(&review).len();
    h.complete_step(&task, &specify, "The limit is named.")
        .await;
    eventually(TIMEOUT, "the review to start again", || async {
        h.prompts_to(&review).len() > seen
    })
    .await;
    assert!(h.prompted(&review).contains("The limit is named."));
}

/// A task on one step with the `approved` gate, and its agent at work.
async fn first(h: &Harness) -> (Task, AgentSession) {
    let repo = h.repository(&h.git_repo("first-repo")).await;
    let _: Value = h
        .json(
            post_json(
                "/v1/workflows",
                json!({"name": "first", "document":
                       "name: first\nsteps:\n  - id: build\n    title: Build\n    gate: approved\n"}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let task: TaskDto = h
        .json(
            post_json(
                "/v1/tasks",
                json!({"title": "Build it", "repo_id": repo.id, "host": "local",
                       "workflow": "first",
                       "agents": [{"step": "build", "model": "stub:test-model"}]}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let task = h.store.get_task(&task.id).await.unwrap();
    let build = session_at(h, &task, "build").await;
    (task, build)
}

#[tokio::test]
async fn a_first_step_gets_its_own_note() {
    let h = harness().scheduler().await;
    let (task, build) = first(&h).await;
    h.complete_step(&task, &build, "Built.").await;
    let moved = send_back(&h, &task, "Cover the empty list.").await;
    assert_eq!(moved.step.as_deref(), Some("build"));
    assert!(moved.wait.is_none());
    eventually(TIMEOUT, "the note to reach the same agent", || async {
        h.prompts_to(&build)
            .last()
            .is_some_and(|prompt| prompt.contains("Cover the empty list."))
    })
    .await;
    // The step runs again, and waits again.
    h.complete_step(&task, &build, "Covered.").await;
    assert!(read(&h, &task).await.wait.is_some());
}

/// A daemon whose agents hold their first turn open until the file this answers
/// with is there. The end of such an agent waits for that turn.
async fn turns_held() -> (Harness, PathBuf) {
    let h = harness()
        .timeouts(Timeouts {
            turn_end_grace: TIMEOUT * 4,
            ..Timeouts::default()
        })
        .scheduler()
        .await;
    let release = h.at("release-turn");
    let mut held = acp::script();
    held["stored_sessions"] = json!(["stub-session"]);
    held["prompts"][0]["wait_for"] = json!(release.display().to_string());
    h.agent.reprogram(held);
    (h, release)
}

/// Send the task back while the turn of `agent` is open and its end waits for
/// that turn. The note waits for the next process of the agent.
async fn note_during_the_turn(h: &Harness, task: &Task, agent: &AgentSession, release: &Path) {
    // This pass starts the end of each agent of the task.
    h.flush_scheduler().await;
    let launches = h.agent.launches_for(&agent.id).len();
    send_back(h, task, "Cover the empty list.").await;
    h.flush_scheduler().await;
    assert!(h.launcher.acp.is_running(&agent.id));
    assert!(
        !h.launcher.acp.has_queued_delivery_for_test(&agent.id),
        "the note is not for the process that ends"
    );
    let entry = h.store.list_task_transitions(&task.id).await.unwrap();
    std::fs::write(release, "go").unwrap();
    eventually(TIMEOUT, "the note to reach the agent", || async {
        h.prompted(agent).contains("Cover the empty list.")
    })
    .await;
    assert_eq!(
        h.agent.launches_for(&agent.id).len(),
        launches + 1,
        "the note is for the process that follows the one that ends"
    );
    assert!(
        h.store
            .step_briefed(&entry.last().unwrap().id)
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn a_send_back_during_the_turn_of_a_first_step_keeps_the_note() {
    let (h, release) = turns_held().await;
    let (task, build) = first(&h).await;
    h.complete_step(&task, &build, "Built.").await;
    note_during_the_turn(&h, &task, &build, &release).await;
}

#[tokio::test]
async fn a_send_back_during_the_turn_of_the_step_above_keeps_the_note() {
    let (h, release) = turns_held().await;
    let (task, _) = waiting(&h).await;
    let specify = session_at(&h, &task, "specify").await;
    note_during_the_turn(&h, &task, &specify, &release).await;
}

/// A post to an agent that ends with its turn is refused, because it would end
/// with the agent and nobody would read it.
#[tokio::test]
async fn a_post_to_an_agent_that_ends_is_refused() {
    let (h, _release) = turns_held().await;
    let (task, review) = waiting(&h).await;
    h.flush_scheduler().await;
    send_back(&h, &task, "Name the limit of a note.").await;
    let refused = h
        .error(
            as_session(
                &format!("/v1/tasks/{}/posts", task.id),
                &review.id,
                json!({"to": "specify", "body": "The limit is in the brief."}),
            ),
            StatusCode::BAD_REQUEST,
        )
        .await;
    assert!(
        refused.error.message.contains("has no live session"),
        "{}",
        refused.error.message
    );
}

#[tokio::test]
async fn no_agent_can_approve() {
    let h = harness().await;
    let (task, agent) = gated_task(&h, "approved").await;
    h.complete_step(&task, &agent, "Ready.").await;
    let parent = h.store.parent_of(&task).await.unwrap().unwrap();
    let orchestrator = h.orchestrator_session(&parent).await;
    for session in [&agent, &orchestrator] {
        for (route, body) in [
            ("approve", json!({})),
            ("send-back", json!({"note": "Again."})),
        ] {
            h.error(
                as_session(&format!("/v1/tasks/{}/{route}", task.id), &session.id, body),
                StatusCode::FORBIDDEN,
            )
            .await;
        }
    }
    assert!(read(&h, &task).await.wait.is_some());
}

#[tokio::test]
async fn a_task_that_does_not_wait_is_refused() {
    let h = harness().await;
    let (task, _) = gated_task(&h, "approved").await;
    for (route, body) in [
        ("approve", json!({})),
        ("send-back", json!({"note": "Again."})),
    ] {
        let refused = h
            .error(
                post_json(&format!("/v1/tasks/{}/{route}", task.id), body),
                StatusCode::CONFLICT,
            )
            .await;
        assert!(
            refused.error.message.contains("waits for no approval"),
            "{}",
            refused.error.message
        );
    }
}

#[tokio::test]
async fn a_send_back_needs_a_note() {
    let h = harness().await;
    let (task, agent) = gated_task(&h, "approved").await;
    h.complete_step(&task, &agent, "Ready.").await;
    let uri = format!("/v1/tasks/{}/send-back", task.id);
    for request in [
        post(&uri),
        post_json(&uri, json!({})),
        post_json(&uri, json!({"note": " \n "})),
    ] {
        let refused = h.error(request, StatusCode::BAD_REQUEST).await;
        assert!(
            refused.error.message.contains("note"),
            "{}",
            refused.error.message
        );
    }
    assert!(read(&h, &task).await.wait.is_some());
}

/// The agent of a waiting task has no work, so nothing starts one on another
/// model before the answer.
#[tokio::test]
async fn the_agent_of_a_waiting_task_is_not_switched() {
    let h = harness().await;
    let (task, agent) = gated_task(&h, "approved").await;
    h.complete_step(&task, &agent, "Ready.").await;
    let refused = h
        .error(
            post_json(
                &format!("/v1/sessions/{}/switch", agent.id),
                json!({"model": "stub:test-model"}),
            ),
            StatusCode::CONFLICT,
        )
        .await;
    assert!(
        refused.error.message.contains("waits for the approval"),
        "{}",
        refused.error.message
    );
}
