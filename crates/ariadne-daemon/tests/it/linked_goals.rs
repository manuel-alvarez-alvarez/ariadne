//! The linked tasks of the release before: the running ones end after the
//! upgrade, and no new one is made.

use std::path::Path;

use axum::http::StatusCode;
use serde_json::json;

use ariadne_api::error::ErrorBody;
use ariadne_api::tasks::TaskDto;
use ariadne_core::TaskStatus;

use crate::common::release::Release;
use crate::common::{
    Harness, TIMEOUT, as_session, delete, eventually, eventually_some, get, harness, post,
    post_json, sh, test_pin, with_forge_enabled,
};
use crate::far_tasks::pair_upgraded;

const ORIGIN: &str = "01arz3ndektsv4rrffq69g5fav";

async fn running_task(h: &Harness, task: &TaskDto) -> TaskDto {
    eventually_some(
        TIMEOUT,
        "the first column's session and worktree",
        async || {
            let task: TaskDto = h.get(&format!("/v1/tasks/{}", task.id)).await;
            (task.status == TaskStatus::InProgress
                && task.worktree_path.is_some()
                && task.agents.iter().any(|a| a.session_id.is_some()))
            .then_some(task)
        },
    )
    .await
}

/// No path makes a linked goal: a source of the release before gets no answer
/// that it can use, and this daemon makes nothing (hosts, "No legacy
/// fallback").
#[tokio::test]
async fn no_new_linked_goal_is_made() {
    let h = harness().await;
    let repo = h.repository(&h.at("repo")).await;
    let body = json!({
        "title": "Ship it", "repository_id": repo.id, "model": test_pin().model,
        "linked": {"origin_goal_id": ORIGIN},
    });
    let (status, _) = h.send(post_json("/v1/goals", body)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // A task in such a goal has no route either, and the create of a task
    // names no source.
    let task = json!({"title": "Implement it", "host": "local", "agents": []});
    let uri = format!("/v1/goals/{ORIGIN}/tasks");
    let (status, _) = h.send(post_json(&uri, task.clone())).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let mut named = task;
    named["repo_id"] = json!(repo.id);
    named["origin_task_id"] = json!(ORIGIN);
    let refused: ErrorBody = h
        .json(
            post_json("/v1/tasks", named),
            StatusCode::UNPROCESSABLE_ENTITY,
        )
        .await;
    assert!(
        refused.error.message.contains("origin_task_id"),
        "{refused:?}"
    );
    assert!(h.tasks("/v1/tasks").await.is_empty());
}

/// A task of this daemon alone: it is no linked task.
async fn post_task(h: &Harness, repo_id: &str) -> TaskDto {
    let model = test_pin().model;
    h.json(
        post_json(
            "/v1/tasks",
            json!({
                "title": "Implement it", "host": "local", "repo_id": repo_id,
                "workflow": "develop-review-land",
                "agents": [{"step": "develop", "model": model}, {"step": "review", "model": model}],
            }),
        ),
        StatusCode::CREATED,
    )
    .await
}

/// The diff of `task` names exactly `files`.
async fn assert_diff_files(h: &Harness, task: &TaskDto, files: &[&str]) {
    let (status, body) = h.send(get(&format!("/v1/tasks/{}/diff", task.id))).await;
    assert_eq!(status, StatusCode::OK);
    let diff = String::from_utf8(body).unwrap();
    for file in files {
        assert!(diff.contains(&format!("+++ b/{file}")), "{diff}");
    }
    assert_eq!(diff.matches("+++ b/").count(), files.len(), "{diff}");
}

#[tokio::test]
async fn a_task_that_merged_the_remote_base_compares_against_it() {
    let h = harness().scheduler().await;
    let checkout = h.git_repo("repo");
    let repo = h.repository(&checkout).await;
    with_forge_enabled(&h, &repo, false).await;
    let task = running_task(&h, &post_task(&h, &repo.id).await).await;
    let worktree = Path::new(task.worktree_path.as_deref().unwrap());

    // Another change lands on the remote base, and the agent merges it. The
    // local base branch stays where the task started.
    let other_host = h.git_repo("other");
    sh(
        &other_host,
        &format!("git push '{}' next:main", h.at("remote.git").display()),
    );
    let local_base = sh(&checkout, "git rev-parse main");
    sh(
        worktree,
        "git fetch -q origin && git merge -q --ff-only origin/main",
    );
    assert_eq!(sh(&checkout, "git rev-parse main"), local_base);

    // What the merge brought in is not the task's change.
    assert_diff_files(&h, &task, &[]).await;
    sh(
        worktree,
        "echo mine > mine.txt && git add . && git -c user.email=t@t -c user.name=t commit -qm mine",
    );
    assert_diff_files(&h, &task, &["mine.txt"]).await;
}

#[tokio::test]
async fn a_task_compares_against_a_local_base_that_is_ahead_of_the_remote() {
    let h = harness().scheduler().await;
    let checkout = h.git_repo("repo");
    let repo = h.repository(&checkout).await;
    with_forge_enabled(&h, &repo, false).await;
    // The tracking ref exists, and the local base holds a commit it lacks.
    sh(
        &checkout,
        "git fetch -q origin && echo local > local.txt && git add . && \
         git -c user.email=t@t -c user.name=t commit -qm local",
    );
    let task = running_task(&h, &post_task(&h, &repo.id).await).await;
    let worktree = Path::new(task.worktree_path.as_deref().unwrap());

    assert_diff_files(&h, &task, &[]).await;
    sh(
        worktree,
        "echo mine > mine.txt && git add . && git -c user.email=t@t -c user.name=t commit -qm mine",
    );
    assert_diff_files(&h, &task, &["mine.txt"]).await;
}

/// A goal of the release before with the one step `develop`, and no
/// orchestrator where it is the linked goal of `origin`.
async fn old_goal(release: &Release, id: &str, origin: Option<&str>) {
    let model = test_pin().model;
    let (orchestrated, origin) = match origin {
        Some(origin) => (0, format!("'{origin}'")),
        None => (1, "NULL".into()),
    };
    release
        .run(&format!(
            "INSERT INTO goals (id, title, description, status, model, workflow, orchestrated,
                                origin_goal_id, repository_id, created_at, updated_at)
             VALUES ('{id}', 'Ship the widgets', '', 'active', '{model}', 'develop-review-merge',
                     {orchestrated}, {origin}, 'widgets', '2026-12-01T09:00:00.000Z', 'then');
             INSERT INTO goal_steps (goal_id, ordinal, id, title, description, skills, ranks)
             VALUES ('{id}', 0, 'develop', 'Develop', '', '[]', '[]');"
        ))
        .await;
}

/// A task of `goal` of the release before. `link` has the columns of a linked
/// task and their values.
async fn old_task(release: &Release, goal: &str, id: &str, status: &str, link: (&str, &str)) {
    let (columns, values) = link;
    let step = match status {
        "in_progress" => "'develop'",
        _ => "NULL",
    };
    release
        .run(&format!(
            "INSERT INTO tasks (id, goal_id, repo_id, title, description, status, step, branch,
                                created_at, updated_at, {columns})
             VALUES ('{id}', '{goal}', 'widgets', 'Write {id}', 'The ticket of {id}.', '{status}',
                     {step}, 'work-{id}', '2026-12-01T10:00:00.000Z', '2026-12-01T10:00:00.000Z',
                     {values});
             INSERT INTO task_agents (id, task_id, step, ordinal, model)
             VALUES ('{id}-agent', '{id}', 'develop', 0, '{}');
             INSERT INTO task_transitions
                 (id, task_id, from_status, to_status, actor, created_at, to_step)
             VALUES ('01a-{id}', '{id}', 'ready', '{status}', 'daemon', '2026-12-01T10:00:00.000Z',
                     {step});",
            test_pin().model
        ))
        .await;
}

async fn until(h: &Harness, id: &str, status: TaskStatus) {
    eventually(TIMEOUT, "the task to reach its status", || async {
        let task = h.store.get_task(id).await;
        task.is_ok_and(|task| task.status() == status)
    })
    .await;
}

/// Let the agent of `task` on `h` finish its one step.
async fn finish(h: &Harness, task: &str) {
    let task = h.store.get_task(task).await.unwrap();
    let session = h.step_session(&task, "develop").await;
    h.complete_step(&task, &session, "It is built.").await;
}

/// Both daemons of a linked goal are upgraded with its work under way
/// (goal-and-task-lifecycle, "Linked task after the upgrade", "Unsent linked
/// task at the upgrade", "Linked goal after the upgrade").
#[tokio::test]
async fn a_running_linked_task_ends_after_the_upgrade() {
    let (source, host) = (Release::new().await, Release::new().await);
    for release in [&source, &host] {
        release.forge_repository("widgets", "main").await;
    }
    old_goal(&source, "ship", None).await;
    old_goal(&host, "linked", Some("ship")).await;
    let sent = "host, far_goal_id, far_task_id";
    for (here, there) in [("store", "far-store"), ("page", "far-page")] {
        let link = format!("'far', 'linked', '{there}'");
        old_task(&source, "ship", here, "in_progress", (sent, &link)).await;
        let link = ("origin_task_id", &*format!("'{here}'"));
        old_task(&host, "linked", there, "in_progress", link).await;
    }
    // The host never got this one: it waits for the first.
    old_task(&source, "ship", "route", "pending", ("host", "'far'")).await;
    source
        .run(
            "INSERT INTO task_dependencies (task_id, depends_on_task_id) VALUES ('route', 'store')",
        )
        .await;

    let p = pair_upgraded(&source, &host).await;
    let (local, far) = (&p.local, &p.far);
    for id in ["store", "page", "route"] {
        let task: TaskDto = local.get(&format!("/v1/tasks/{id}")).await;
        assert_eq!(task.parent_id.as_deref(), Some("ship"));
        assert_eq!(task.host, "far");
    }
    assert_eq!(
        local.store.get_task("route").await.unwrap().status(),
        TaskStatus::Pending
    );

    // A cancel here cancels on the host, and the report of an end arrives.
    let _: TaskDto = local
        .json(post("/v1/tasks/page/cancel"), StatusCode::OK)
        .await;
    until(far, "far-page", TaskStatus::Cancelled).await;
    let mirror = far.store.get_task("far-store").await.unwrap();
    let session = far.step_session(&mirror, "develop").await;
    let refused: ErrorBody = far
        .json(
            as_session(
                "/v1/tasks/far-store/posts",
                &session.id,
                json!({"to": "orchestrator", "body": "Hello."}),
            ),
            StatusCode::BAD_REQUEST,
        )
        .await;
    assert!(
        refused.error.message.contains("legacy mirror"),
        "{refused:?}"
    );
    finish(far, "far-store").await;
    until(local, "store", TaskStatus::Finished).await;

    // The linked goal is a task of the host, which ends with its subtasks.
    until(far, "linked", TaskStatus::Finished).await;

    // The unsent one goes to the host under its own id, in no linked goal.
    until(far, "route", TaskStatus::InProgress).await;
    let route: TaskDto = far.get("/v1/tasks/route").await;
    assert_eq!(route.description, "The ticket of route.");
    assert_eq!(route.parent_id.as_deref(), Some("ship"));
    let (status, _) = far.send(get("/v1/tasks/ship")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        local.store.get_task("ship").await.unwrap().status(),
        TaskStatus::InProgress
    );
    finish(far, "route").await;
    until(local, "route", TaskStatus::Finished).await;
    until(local, "ship", TaskStatus::Finished).await;

    // The deletion of the tree takes each copy on the host.
    let (status, body) = local.send(delete("/v1/tasks/ship")).await;
    assert!(status.is_success(), "{}", String::from_utf8_lossy(&body));
    for id in ["far-store", "far-page", "route"] {
        assert!(far.store.get_task(id).await.is_err(), "{id} is deleted");
    }
}
