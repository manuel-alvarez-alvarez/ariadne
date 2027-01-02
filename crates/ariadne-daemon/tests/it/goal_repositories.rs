//! Goals work in registered repositories, by reference.
//!
//! What a goal is created with is a repository id; what its tasks branch from
//! is whatever that repository says at the time. So the checks here run the
//! whole way through: register a repository over HTTP, create a goal on it,
//! create a task, and see the worktree the daemon cuts for the task's first
//! column from the path and base branch the repository holds — including
//! after that base branch moves.
//!
//! No coding-agent CLI: every agent is pinned to the harness's stub ACP agent,
//! so nothing here looks for one on `PATH`. `git` is real.

use crate::common;

use std::path::{Path, PathBuf};

use axum::http::StatusCode;

use ariadne_api::goals::GoalDto;
use ariadne_api::repositories::RepositoryDto;
use ariadne_api::tasks::TaskDto;
use ariadne_core::TaskStatus;
use ariadne_store::{AgentSession, NewWorkflow, Repository, RepositoryUpdate, Task};
use serde_json::json;

use common::{
    Harness, TIMEOUT, as_session, delete, eventually, harness, post_json, put_json, sh, test_pin,
};

/// The pin every goal and every agent here is created with: the harness's
/// own stub agent. What is under test here is the worktree a start cuts, not
/// the agent it starts.
fn pinned() -> String {
    common::test_pin().model
}

/// A daemon with a scheduler: a column's agent is started by nothing else.
async fn pinned_harness() -> Harness {
    harness().scheduler().await
}

async fn register(h: &Harness, path: &Path, base_branch: &str) -> RepositoryDto {
    h.json(
        post_json(
            "/v1/repositories",
            serde_json::json!({"default_workflow": "develop-review-land", "path": path.display().to_string(),
                               "base_branch": base_branch}),
        ),
        StatusCode::CREATED,
    )
    .await
}

async fn goal_on(h: &Harness, repository_id: &str) -> GoalDto {
    h.create_goal(
        serde_json::json!({"title": "Ship it", "repository_id": repository_id,
                               "model": pinned()}),
    )
    .await
}

/// A task on `goal`, one agent per column of its workflow.
async fn task_in(h: &Harness, goal: &GoalDto) -> TaskDto {
    let agents: Vec<_> = goal
        .steps
        .iter()
        .filter(|step| step.session.is_none())
        .map(|step| serde_json::json!({"step": step.id, "model": pinned()}))
        .collect();
    h.takes_tasks(&goal.id).await;
    h.json(
        post_json(
            &format!("/v1/goals/{}/tasks", goal.id),
            serde_json::json!({"title": "Do the thing", "host": "local", "agents": agents}),
        ),
        StatusCode::CREATED,
    )
    .await
}

/// Start the task: the goal leaves planning, the daemon puts the task in its
/// first column, and the scheduler starts that column's agent in the
/// worktree it cuts for the task.
async fn started(h: &Harness, task: &TaskDto) -> AgentSession {
    let stored = h.store.get_task(&task.id).await.unwrap();
    let goal = h
        .store
        .get_goal(task.goal_id.as_deref().unwrap())
        .await
        .unwrap();
    h.activate(&goal).await;
    h.advance(&stored, TaskStatus::InProgress).await;
    h.notify(&task.id);
    h.step_session(&stored, "develop").await
}

/// Register a repository, create a goal on it, create a task: the task's
/// worktree is cut from that repository's checkout and base branch.
#[tokio::test]
async fn a_new_task_works_in_the_repository_of_its_goal() {
    let h = pinned_harness().await;
    let repo = h.git_repo("repo");
    let registered = register(&h, &repo, "next").await;
    let goal = goal_on(&h, &registered.id).await;
    assert_eq!(goal.repository.id, registered.id);

    let task = task_in(&h, &goal).await;
    assert_eq!(task.repo_id, registered.id, "the goal has one repository");

    let other = register(&h, &h.git_repo("z-repo"), "main").await;
    let err = h
        .error(
            post_json(
                &format!("/v1/goals/{}/tasks", goal.id),
                serde_json::json!({"title": "Other repository", "repo_id": other.id, "agents": []}),
            ),
            StatusCode::BAD_REQUEST,
        )
        .await;
    assert!(err.error.message.contains("is not the repository of goal"));

    let session = started(&h, &task).await;
    let worktree = PathBuf::from(session.worktree_path.unwrap());
    assert!(worktree.is_dir(), "the worktree was created");
    assert_eq!(
        sh(&worktree, "git rev-parse --abbrev-ref HEAD"),
        task.branch
    );
    assert_eq!(
        sh(&worktree, "git rev-parse HEAD"),
        sh(&repo, "git rev-parse next"),
        "the branch starts at the repository's base branch"
    );
}

/// The goal reads its repository live: moving the base branch moves what the
/// next task branches from, with nothing to update on the goal.
#[tokio::test]
async fn editing_the_base_branch_moves_what_new_tasks_branch_from() {
    let h = pinned_harness().await;
    let repo = h.git_repo("repo");
    let registered = register(&h, &repo, "next").await;
    let goal = goal_on(&h, &registered.id).await;

    let edited: RepositoryDto = h
        .json(
            put_json(
                &format!("/v1/repositories/{}", registered.id),
                serde_json::json!({"base_branch": "main"}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(edited.base_branch, "main");
    let goal: GoalDto = h.get(&format!("/v1/goals/{}", goal.id)).await;
    assert_eq!(
        goal.repository.base_branch, "main",
        "the goal moved with it"
    );

    let task = task_in(&h, &goal).await;
    let session = started(&h, &task).await;
    let worktree = PathBuf::from(session.worktree_path.unwrap());
    assert_eq!(
        sh(&worktree, "git rev-parse HEAD"),
        sh(&repo, "git rev-parse main"),
        "the new base branch is what the worktree starts from"
    );
}

/// Deleting a repository a goal works in would leave the goal pointing at
/// nothing, so it is refused — and the refusal says who is holding it.
#[tokio::test]
async fn a_repository_in_use_cannot_be_deleted() {
    let h = pinned_harness().await;
    let registered = register(&h, &h.git_repo("repo"), "main").await;
    let goal = goal_on(&h, &registered.id).await;
    task_in(&h, &goal).await;

    let err = h
        .error(
            delete(&format!("/v1/repositories/{}", registered.id)),
            StatusCode::CONFLICT,
        )
        .await;
    assert!(
        err.error.message.contains("1 goal"),
        "{}",
        err.error.message
    );
    assert!(
        err.error.message.contains("1 task"),
        "{}",
        err.error.message
    );

    // An unheld one still goes.
    let spare = register(&h, &h.git_repo("spare"), "main").await;
    let (status, _) = h
        .send(delete(&format!("/v1/repositories/{}", spare.id)))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

/// A goal is created on repositories that are registered, and nothing else:
/// an id nobody registered is a 404, not a repository invented on the spot.
#[tokio::test]
async fn a_goal_cannot_be_created_on_an_unknown_repository() {
    let h = pinned_harness().await;
    let err = h
        .error(
            post_json(
                "/v1/goals",
                serde_json::json!({"linked": {"origin_goal_id": "01arz3ndektsv4rrffq69g5fav"}, "title": "Ship it", "model": pinned(),
                                   "repository_id": "01nosuchrepository"}),
            ),
            StatusCode::NOT_FOUND,
        )
        .await;
    assert!(
        err.error.message.contains("01nosuchrepository"),
        "the refusal names the id: {}",
        err.error.message
    );

    let goals: Vec<GoalDto> = h.get("/v1/goals").await;
    assert!(goals.is_empty(), "neither attempt left a goal behind");
}

/// The response carries the live repository in the create, detail and list.
#[tokio::test]
async fn a_goal_carries_its_repository_as_registered() {
    let h = harness().await;
    let path = h.git_repo("a");
    let later_path = register(&h, &h.git_repo("z"), "main").await;
    register(&h, &path, "next").await;
    let earlier_path = register(&h, &path, "main").await;
    let goal = goal_on(&h, &later_path.id).await;
    assert_eq!(goal.repository.id, later_path.id);
    let other = goal_on(&h, &earlier_path.id).await;
    let read: serde_json::Value = h.get(&format!("/v1/goals/{}", goal.id)).await;
    let list: Vec<serde_json::Value> = h.get("/v1/goals").await;
    let listed = |id: &str| list.iter().find(|answer| answer["id"] == id).unwrap();
    assert_eq!(
        listed(&other.id)["repository"],
        serde_json::to_value(&earlier_path).unwrap()
    );
    for answer in [&read, listed(&goal.id)] {
        assert_eq!(
            answer["repository"],
            serde_json::to_value(&later_path).unwrap()
        );
        assert!(answer.get("repos").is_none());
        assert!(answer.get("repositories").is_none());
    }
}

/// A pending task that kept a different repository through an upgrade.
async fn old_task(h: &Harness, gate: Option<&str>) -> (Task, Repository) {
    let home = h.repository(&h.git_repo("goal")).await;
    let other = h.repository(&h.git_repo("old-task")).await;
    let other = h
        .store
        .update_repository(
            &other.id,
            RepositoryUpdate {
                base_branch: Some("next".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let mut document = String::from("name: old-task\nsteps:\n  - id: build\n    title: Build\n");
    if let Some(gate) = gate {
        document.push_str(&format!("    gate: {gate}\n"));
    }
    h.store
        .create_workflow(NewWorkflow {
            name: "old-task".into(),
            document,
        })
        .await
        .unwrap();
    let goal = h.goal_running(&home, test_pin(), Some("old-task")).await;
    let task = h.task_on(&goal, &home, "Old task", test_pin()).await;
    let task = h.legacy_task_repository(&task.id, &other.id).await;
    h.activate(&goal).await;
    (task, other)
}

#[tokio::test]
async fn an_old_task_in_another_repository_lands_there_under_the_merged_gate() {
    let h = pinned_harness().await;
    let (task, repo) = old_task(&h, Some("merged")).await;
    let session = h.step_session(&task, "build").await;
    let tree = Path::new(session.worktree_path.as_deref().unwrap());
    let checkout = Path::new(&repo.path);
    assert_eq!(
        sh(tree, "git rev-parse HEAD"),
        sh(checkout, "git rev-parse next")
    );
    sh(
        tree,
        "echo old > old.txt && git add old.txt && git -c user.name=Test -c user.email=test@test commit -qm 'Implement old task'",
    );
    let commit = sh(tree, "git rev-parse HEAD");
    let uri = format!("/v1/tasks/{}/step/complete", task.id);
    let report = json!({"reason": "The change is on the base.", "merge_commit": commit});
    let refused = h
        .error(
            as_session(&uri, &session.id, report.clone()),
            StatusCode::CONFLICT,
        )
        .await;
    assert_eq!(refused.error.code, "step_gate_failed");

    sh(
        checkout,
        &format!(
            "git checkout -q next && git merge --ff-only {}",
            task.branch
        ),
    );
    let finished: TaskDto = h
        .json(as_session(&uri, &session.id, report), StatusCode::OK)
        .await;
    assert_eq!(finished.status, TaskStatus::Finished);
    assert_eq!(finished.repo_id, repo.id);
    assert_eq!(finished.merge_commit.as_deref(), Some(commit.as_str()));
}

#[tokio::test]
async fn an_old_task_in_another_repository_finishes_with_no_gate() {
    let h = pinned_harness().await;
    let (task, repo) = old_task(&h, None).await;
    let session = h.step_session(&task, "build").await;
    let finished = h.complete_step(&task, &session, "The work is done.").await;
    assert_eq!(finished["status"], "finished");
    assert_eq!(finished["repo_id"], repo.id);
    assert!(finished["merge_commit"].is_null());
}

#[tokio::test]
async fn a_failed_old_task_retries_in_its_own_repository() {
    let h = pinned_harness().await;
    let (task, repo) = old_task(&h, None).await;
    let session = h.step_session(&task, "build").await;
    let failed: TaskDto = h
        .json(
            as_session(
                &format!("/v1/tasks/{}/step/fail", task.id),
                &session.id,
                json!({"reason": "An input is missing."}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(failed.status, TaskStatus::Failed);
    eventually(TIMEOUT, "the failed agent to stop", || async {
        !h.launcher.acp.is_running(&session.id)
    })
    .await;

    let retried: TaskDto = h
        .json(
            post_json(&format!("/v1/tasks/{}/retry", task.id), json!({})),
            StatusCode::OK,
        )
        .await;
    assert_eq!(retried.repo_id, repo.id);
    eventually(TIMEOUT, "the old task to start again", || async {
        h.status(&task.id).await == TaskStatus::InProgress
            && h.prompted(&session).contains("retried the task")
    })
    .await;
    let tree = Path::new(session.worktree_path.as_deref().unwrap());
    assert_eq!(
        sh(tree, "git rev-parse HEAD"),
        sh(Path::new(&repo.path), "git rev-parse next")
    );
}

#[tokio::test]
async fn a_goal_create_takes_one_repository_id_and_refuses_a_list() {
    let h = harness().await;
    let registered = register(&h, &h.git_repo("repo"), "main").await;
    let mut body = serde_json::json!({
        "title": "Ship it", "model": pinned(), "repository_id": registered.id,
        "linked": {"origin_goal_id": "01arz3ndektsv4rrffq69g5fav"},
    });
    let goal: serde_json::Value = h.create_goal(body.clone()).await;
    assert_eq!(goal["repository"]["id"], registered.id);

    body.as_object_mut().unwrap().remove("repository_id");
    body["repository_ids"] = serde_json::json!([registered.id]);
    let err = h
        .error(
            post_json("/v1/goals", body),
            StatusCode::UNPROCESSABLE_ENTITY,
        )
        .await;
    assert!(err.error.message.contains("repository_ids"));
}

#[tokio::test]
async fn a_goal_create_with_no_repository_names_the_field() {
    let h = harness().await;
    let err = h
        .error(
            post_json(
                "/v1/goals",
                serde_json::json!({"linked": {"origin_goal_id": "01arz3ndektsv4rrffq69g5fav"}, "title": "Ship it", "model": pinned()}),
            ),
            StatusCode::UNPROCESSABLE_ENTITY,
        )
        .await;
    assert!(err.error.message.contains("missing field `repository_id`"));
}

#[tokio::test]
async fn the_openapi_schema_requires_the_repository_of_a_goal() {
    let h = harness().await;
    let doc: serde_json::Value = h.get("/api-docs/openapi.json").await;
    let schemas = &doc["components"]["schemas"];
    for (name, field, old) in [
        ("CreateGoalRequest", "repository_id", "repository_ids"),
        ("GoalDto", "repository", "repos"),
    ] {
        assert!(
            schemas[name]["required"]
                .as_array()
                .unwrap()
                .iter()
                .any(|key| key == field)
        );
        assert!(schemas[name]["properties"].get(old).is_none());
    }
    assert_eq!(
        schemas["CreateGoalRequest"]["properties"]["repository_id"]["type"],
        "string"
    );
    assert_eq!(
        schemas["GoalDto"]["properties"]["repository"]["$ref"],
        "#/components/schemas/RepositoryDto"
    );
}
