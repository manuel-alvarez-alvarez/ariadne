//! Deleting a task that ended: `DELETE /v1/tasks/{id}`
//! (goal-and-task-lifecycle, "Deletion of a task").

use axum::http::StatusCode;
use serde_json::{Value, json};

use ariadne_api::stream::DomainEvent;
use ariadne_core::{Actor, TaskStatus};
use ariadne_store::{NewTask, NewTaskAgent, Task};

use crate::common::{
    Harness, TIMEOUT, as_session, delete, eventually_some, get, harness, next_event, post,
    post_json, test_pin,
};

async fn fail(h: &Harness, id: &str) {
    for to in [TaskStatus::Ready, TaskStatus::InProgress] {
        h.store
            .transition_task(id, to, Actor::Daemon, None, None)
            .await
            .unwrap();
    }
    h.store
        .transition_task(id, TaskStatus::Failed, Actor::Daemon, Some("broke"), None)
        .await
        .unwrap();
}

async fn remove(h: &Harness, id: &str) {
    let (status, body) = h.send(delete(&format!("/v1/tasks/{id}"))).await;
    assert_eq!(
        status,
        StatusCode::NO_CONTENT,
        "{}",
        String::from_utf8_lossy(&body)
    );
}

/// The task and its session go, its goal and the other task stay, and the
/// stream says so.
#[tokio::test]
async fn a_failed_task_of_a_running_goal_is_deleted() {
    let h = harness().await;
    let repo = h.repository(&h.git_repo("repo")).await;
    let goal = h.goal_on(&repo, test_pin()).await;
    let task = h.task_on(&goal, &repo, "Broken", test_pin()).await;
    let other = h.task_on(&goal, &repo, "Other", test_pin()).await;
    let agent = &h.store.list_task_agents(&task.id).await.unwrap()[0];
    let session = h
        .session(&goal, Some(&task), ariadne_core::Seat::Agent, &agent.id)
        .await;
    h.agent_runs(&session).await;
    fail(&h, &task.id).await;

    let mut rx = h.bus.subscribe();
    remove(&h, &task.id).await;
    let event = next_event(&mut rx, |e| e.event.kind() == "task_deleted").await;
    assert_eq!(event.goal_id.as_deref(), Some(goal.id.as_str()));
    assert_eq!(event.task_id.as_deref(), Some(task.id.as_str()));
    let DomainEvent::TaskDeleted(gone) = event.event else {
        unreachable!("matched on kind above");
    };
    assert_eq!(gone.id, task.id);

    assert!(!h.agent_is_running(&session));
    for path in [
        format!("/v1/tasks/{}", task.id),
        format!("/v1/sessions/{}", session.id),
    ] {
        h.error(get(&path), StatusCode::NOT_FOUND).await;
    }
    let _: Value = h.get(&format!("/v1/goals/{}", goal.id)).await;
    let _: Value = h.get(&format!("/v1/tasks/{}", other.id)).await;
}

#[tokio::test]
async fn a_task_that_has_not_ended_is_refused_until_it_is_cancelled() {
    let h = harness().await;
    let repo = h.repository(&h.git_repo("repo")).await;
    let goal = h.goal_on(&repo, test_pin()).await;
    let task = h.task_on(&goal, &repo, "Waiting", test_pin()).await;
    let path = format!("/v1/tasks/{}", task.id);
    let refused = h.error(delete(&path), StatusCode::CONFLICT).await;
    assert!(refused.error.message.contains("cancel it before"));
    let _: Value = h.get(&path).await;
    let _: Value = h
        .json(post(&format!("{path}/cancel")), StatusCode::OK)
        .await;
    remove(&h, &task.id).await;
}

/// A task that can still run keeps what it waits for; one that is over
/// holds nothing.
#[tokio::test]
async fn a_task_that_another_one_waits_for_is_refused() {
    let h = harness().await;
    let repo = h.repository(&h.git_repo("repo")).await;
    let goal = h.goal_on(&repo, test_pin()).await;
    let task = h.task_on(&goal, &repo, "First", test_pin()).await;
    let waiting: Task = h
        .store
        .create_task(NewTask {
            goal_id: goal.id.clone(),
            repo_id: repo.id.clone(),
            title: "Second".into(),
            description: "then this".into(),
            agents: vec![NewTaskAgent::new("develop", ["coding"], test_pin())],
            depends_on: vec![task.id.clone()],
        })
        .await
        .unwrap();
    fail(&h, &task.id).await;
    let refused = h
        .error(
            delete(&format!("/v1/tasks/{}", task.id)),
            StatusCode::CONFLICT,
        )
        .await;
    assert!(refused.error.message.contains("Second"), "{refused:?}");
    let _: Value = h
        .json(
            post(&format!("/v1/tasks/{}/cancel", waiting.id)),
            StatusCode::OK,
        )
        .await;
    remove(&h, &task.id).await;
    let left: Value = h.get(&format!("/v1/tasks/{}", waiting.id)).await;
    assert_eq!(left["depends_on"], json!([]));
}

/// A task with no goal: no agent deletes it, its worktree and its branch stay,
/// and the `live` list leaves it out once it failed.
#[tokio::test]
async fn a_failed_task_with_no_goal_leaves_the_live_list_and_keeps_its_work() {
    let h = harness().scheduler().await;
    let repo = h.repository(&h.git_repo("repo")).await;
    let created: Value = h
        .json(
            post_json(
                "/v1/tasks",
                json!({"title":"Hard work", "host":"local", "repo_id":repo.id,
                    "agents": crate::common::staffed(&test_pin().model)}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let id = created["id"].as_str().unwrap();
    let path = format!("/v1/tasks/{id}");
    let running = eventually_some(TIMEOUT, "the agent", async || {
        let task: Value = h.get(&path).await;
        (task["agents"][0]["session_id"].is_string() && task["worktree_path"].is_string())
            .then_some(task)
    })
    .await;
    let session = running["agents"][0]["session_id"].as_str().unwrap();
    let live: Value = h.get("/v1/tasks?live=true").await;
    assert_eq!(live["total"], 1);
    let _: Value = h
        .json(
            as_session(
                &format!("{path}/step/fail"),
                session,
                json!({"reason":"Cannot."}),
            ),
            StatusCode::OK,
        )
        .await;
    let live: Value = h.get("/v1/tasks?live=true").await;
    assert_eq!(live["total"], 0);

    let mut by_agent = delete(&path);
    by_agent
        .headers_mut()
        .insert(ariadne_api::SESSION_HEADER, session.parse().unwrap());
    h.error(by_agent, StatusCode::FORBIDDEN).await;

    remove(&h, id).await;
    let worktree = std::path::Path::new(running["worktree_path"].as_str().unwrap());
    assert!(worktree.exists(), "the worktree stays");
    let branch = std::process::Command::new("git")
        .args(["rev-parse", "--verify", running["branch"].as_str().unwrap()])
        .current_dir(&repo.path)
        .output()
        .unwrap();
    assert!(branch.status.success(), "the branch stays");
}

/// The deletion of a task takes its subtasks and their sessions, and the
/// stream says so for each one. It is refused while a subtask has not ended,
/// and the refusal names that subtask (goal-and-task-lifecycle, "Deletion of
/// a task with subtasks").
#[tokio::test]
async fn a_delete_takes_the_whole_tree() {
    use crate::subtasks::{APPROVED_FAN, finish, subtask, task_on};
    use crate::workflow_steps::session_at;

    let h = harness().scheduler().await;
    // The fan-out step is the first one, so its failure fails the task.
    let task = task_on(&h, "approved-fan", APPROVED_FAN, &["plan", "validate"]).await;
    let plan = session_at(&h, &task, "plan").await;
    let first = subtask(&h, &task, &plan, "Write the store").await;
    let second = subtask(&h, &task, &plan, "Write the route").await;
    h.complete_step(&task, &plan, "Two items are planned.")
        .await;
    let _: Value = h
        .json(
            post_json(&format!("/v1/tasks/{}/approve", task.id), json!({})),
            StatusCode::OK,
        )
        .await;
    finish(&h, &first).await;
    session_at(&h, &second, "build").await;
    let failed = h.fail_step(&task, &plan, "The plan is wrong.").await;
    assert_eq!(failed["status"], "failed");

    // A subtask under way keeps the whole tree.
    let refused = h
        .error(
            delete(&format!("/v1/tasks/{}", task.id)),
            StatusCode::CONFLICT,
        )
        .await;
    assert!(
        refused.error.message.contains("Write the route"),
        "{refused:?}"
    );
    assert!(
        !refused.error.message.contains("Write the store"),
        "{refused:?}"
    );
    assert_eq!(h.status(&second.id).await, TaskStatus::InProgress);

    let _: Value = h
        .json(
            post(&format!("/v1/tasks/{}/cancel", second.id)),
            StatusCode::OK,
        )
        .await;
    let mut rx = h.bus.subscribe();
    remove(&h, &task.id).await;
    let mut gone = Vec::new();
    for _ in 0..3 {
        let event = next_event(&mut rx, |e| e.event.kind() == "task_deleted").await;
        let DomainEvent::TaskDeleted(deleted) = event.event else {
            unreachable!("matched on kind above");
        };
        gone.push((deleted.id, deleted.parent_id));
    }
    gone.sort();
    let mut expected = vec![
        (task.id.clone(), None),
        (first.id.clone(), Some(task.id.clone())),
        (second.id.clone(), Some(task.id.clone())),
    ];
    expected.sort();
    assert_eq!(gone, expected);
    for id in [&task.id, &first.id, &second.id] {
        let (status, _) = h.send(get(&format!("/v1/tasks/{id}"))).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(h.sessions_of(id).await.is_empty());
    }
}
