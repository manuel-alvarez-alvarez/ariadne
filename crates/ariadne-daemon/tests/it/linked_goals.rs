//! The daemon that receives a linked goal and runs its tasks.

use std::path::Path;

use axum::http::StatusCode;
use serde_json::{Value, json};

use ariadne_api::error::ErrorBody;
use ariadne_api::sessions::SessionPageDto;
use ariadne_api::tasks::TaskDto;
use ariadne_core::{GoalStatus, TaskStatus};
use ariadne_daemon::timeouts::Timeouts;

use crate::common::release::Release;
use crate::common::{
    Harness, TIMEOUT, as_session, delete, eventually, eventually_some, get, harness, patch_json,
    post, post_json, sh, test_pin, with_forge_enabled,
};
use crate::far_tasks::pair_upgraded;

const ORIGIN: &str = "01arz3ndektsv4rrffq69g5fav";

async fn create_goal(h: &Harness, repo_id: &str, linked: bool) -> Value {
    let mut body = json!({
        "title": "Ship it",
        "repository_id": repo_id,
        "model": test_pin().model,
    });
    if !linked {
        return h.create_goal(body).await;
    }
    body["linked"] = json!({"origin_goal_id": ORIGIN});
    h.json(post_json("/v1/goals", body), StatusCode::CREATED)
        .await
}

fn goal_id(goal: &Value) -> &str {
    goal["id"].as_str().unwrap()
}

fn task_body(goal: &Value) -> Value {
    let agents: Vec<_> = goal["steps"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|step| step["session"].is_null())
        .map(|step| json!({"step": step["id"], "model": test_pin().model}))
        .collect();
    json!({"title": "Implement it", "host": "local", "agents": agents})
}

async fn post_task(h: &Harness, goal: &Value) -> TaskDto {
    h.json(
        post_json(
            &format!("/v1/goals/{}/tasks", goal_id(goal)),
            task_body(goal),
        ),
        StatusCode::CREATED,
    )
    .await
}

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

#[tokio::test]
async fn a_linked_goal_keeps_its_origin_id_in_the_goal_api() {
    let h = harness().await;
    let repo = h.repository(&h.at("repo")).await;
    let goal = create_goal(&h, &repo.id, true).await;
    assert_eq!(goal["linked"], json!({"origin_goal_id": ORIGIN}));
    let read: Value = h.get(&format!("/v1/goals/{}", goal_id(&goal))).await;
    assert_eq!(read["linked"], goal["linked"]);

    let ordinary = create_goal(&h, &repo.id, false).await;
    assert_eq!(ordinary.get("linked"), Some(&Value::Null));
}

#[tokio::test]
async fn a_repeated_linked_create_keeps_the_repository_of_the_goal() {
    let h = harness().await;
    let widgets = h.repository(&h.at("widgets")).await;
    let gadgets = h.repository(&h.at("gadgets")).await;
    let goal = create_goal(&h, &widgets.id, true).await;
    let again: Value = h
        .json(
            post_json(
                "/v1/goals",
                json!({
                    "title": "Ship it",
                    "repository_id": gadgets.id,
                    "model": test_pin().model,
                    "linked": {"origin_goal_id": ORIGIN},
                }),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(again["id"], goal["id"]);
    assert_eq!(again["repository"]["id"], widgets.id);
    h.store.delete_repository(&gadgets.id).await.unwrap();
}

fn linked_task_body(goal: &Value, repo_id: &str) -> Value {
    let mut body = task_body(goal);
    body["repo_id"] = json!(repo_id);
    body["origin_task_id"] = json!("01arz3ndektsv4rrffq69g5fa1");
    body
}

#[tokio::test]
async fn a_linked_goal_takes_a_linked_task_in_another_repository() {
    let h = harness().await;
    let widgets = h.repository(&h.at("widgets")).await;
    let gadgets = h.repository(&h.at("gadgets")).await;
    let goal = create_goal(&h, &widgets.id, true).await;
    let task: TaskDto = h
        .json(
            post_json(
                &format!("/v1/goals/{}/tasks", goal_id(&goal)),
                linked_task_body(&goal, &gadgets.id),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(task.repo_id, gadgets.id);
    let read: Value = h.get(&format!("/v1/goals/{}", goal_id(&goal))).await;
    assert_eq!(read["repository"]["id"], widgets.id);
}

#[tokio::test]
async fn an_ended_linked_goal_refuses_a_new_task_in_another_repository() {
    let h = harness().await;
    let widgets = h.repository(&h.at("widgets")).await;
    let gadgets = h.repository(&h.at("gadgets")).await;
    let goal = create_goal(&h, &widgets.id, true).await;
    let id = goal_id(&goal);
    h.store.end_goal(id, GoalStatus::Completed).await.unwrap();

    let refusal: ErrorBody = h
        .json(
            post_json(
                &format!("/v1/goals/{id}/tasks"),
                linked_task_body(&goal, &gadgets.id),
            ),
            StatusCode::CONFLICT,
        )
        .await;
    assert!(refusal.error.message.contains("takes no more tasks"));
    assert!(h.tasks(&format!("/v1/tasks?goal={id}")).await.is_empty());
}

#[tokio::test]
async fn a_repeated_task_create_in_another_repository_answers_the_held_task() {
    let h = harness().await;
    let widgets = h.repository(&h.at("widgets")).await;
    let gadgets = h.repository(&h.at("gadgets")).await;
    let goal = create_goal(&h, &widgets.id, true).await;
    let id = goal_id(&goal);
    let uri = format!("/v1/goals/{id}/tasks");
    let body = linked_task_body(&goal, &gadgets.id);
    let task: TaskDto = h
        .json(post_json(&uri, body.clone()), StatusCode::CREATED)
        .await;
    h.store.end_goal(id, GoalStatus::Cancelled).await.unwrap();

    let again: TaskDto = h.json(post_json(&uri, body), StatusCode::OK).await;
    assert_eq!(again.id, task.id);
    assert_eq!(again.repo_id, gadgets.id);
    assert_eq!(h.tasks(&format!("/v1/tasks?goal={id}")).await.len(), 1);
}

#[tokio::test]
async fn a_linked_goal_starts_active_without_an_orchestrator() {
    let h = harness().scheduler().await;
    let repo = h.repository(&h.git_repo("repo")).await;
    let goal = create_goal(&h, &repo.id, true).await;
    assert_eq!(goal["status"], GoalStatus::Active.as_str());
    assert_eq!(goal["orchestrated"], false);

    h.notify_goal(goal_id(&goal));
    h.flush_scheduler().await;
    let page: SessionPageDto = h
        .get(&format!("/v1/sessions?goal={}&all=true", goal_id(&goal)))
        .await;
    assert_eq!(page.total, 0);
}

#[tokio::test]
async fn a_task_post_without_a_session_starts_on_a_linked_goal() {
    let h = harness()
        .scheduler()
        .timeouts(Timeouts {
            full_reconcile: TIMEOUT * 2,
            ..Timeouts::default()
        })
        .await;
    let repo = h.repository(&h.git_repo("repo")).await;
    with_forge_enabled(&h, &repo, false).await;
    let goal = create_goal(&h, &repo.id, true).await;
    h.flush_scheduler().await;
    let task = post_task(&h, &goal).await;
    h.flush_scheduler().await;

    let started: TaskDto = h.get(&format!("/v1/tasks/{}", task.id)).await;
    assert_eq!(started.status, TaskStatus::InProgress);
    assert_eq!(started.step.as_deref(), Some("develop"));
    assert!(started.agents.iter().any(|a| a.session_id.is_some()));
}

#[tokio::test]
async fn a_linked_goal_refuses_task_dependencies() {
    let h = harness().await;
    let repo = h.repository(&h.at("repo")).await;
    let goal = create_goal(&h, &repo.id, true).await;
    let first = post_task(&h, &goal).await;
    let mut body = task_body(&goal);
    body["depends_on"] = json!([first.id]);
    let err: ErrorBody = h
        .json(
            post_json(&format!("/v1/goals/{}/tasks", goal_id(&goal)), body),
            StatusCode::BAD_REQUEST,
        )
        .await;
    assert!(err.error.message.contains("linked goal"));

    let tasks = h.tasks(&format!("/v1/tasks?goal={}", goal_id(&goal))).await;
    assert_eq!(tasks.len(), 1);
}

#[tokio::test]
async fn a_linked_task_refuses_dependencies_on_edit() {
    let h = harness().await;
    let repo = h.repository(&h.at("repo")).await;
    let goal = create_goal(&h, &repo.id, true).await;
    let first = post_task(&h, &goal).await;
    let task = post_task(&h, &goal).await;
    let uri = format!("/v1/tasks/{}", task.id);
    let err: ErrorBody = h
        .json(
            patch_json(&uri, json!({"title": "Renamed", "depends_on": [first.id]})),
            StatusCode::BAD_REQUEST,
        )
        .await;
    assert!(err.error.message.contains("linked goal"));
    let read: TaskDto = h.get(&uri).await;
    assert_eq!(read.title, task.title);
    assert!(read.depends_on.is_empty());
}

#[tokio::test]
async fn a_linked_task_starts_at_the_fetched_remote_base() {
    let h = harness().scheduler().await;
    let checkout = h.git_repo("repo");
    let repo = h.repository(&checkout).await;
    with_forge_enabled(&h, &repo, false).await;
    // The other host moves the shared base without updating any local base ref.
    let other_host = h.git_repo("other");
    let commit = sh(&other_host, "git rev-parse next");
    sh(
        &other_host,
        &format!("git push '{}' next:main", h.at("remote.git").display()),
    );

    let goal = create_goal(&h, &repo.id, true).await;
    let task = running_task(&h, &post_task(&h, &goal).await).await;
    let worktree = Path::new(task.worktree_path.as_deref().unwrap());
    assert_eq!(sh(worktree, "git rev-parse HEAD"), commit);
}

#[tokio::test]
async fn a_linked_task_compares_its_work_against_the_fetched_remote_base() {
    let h = harness().scheduler().await;
    let checkout = h.git_repo("repo");
    let repo = h.repository(&checkout).await;
    with_forge_enabled(&h, &repo, false).await;
    let other_host = h.git_repo("other");
    sh(
        &other_host,
        &format!("git push '{}' next:main", h.at("remote.git").display()),
    );
    let goal = create_goal(&h, &repo.id, true).await;
    let task = running_task(&h, &post_task(&h, &goal).await).await;
    let worktree = Path::new(task.worktree_path.as_deref().unwrap());

    // No task commit exists: the upstream commit is neither a task commit nor in the diff.
    let (status, body) = h.send(get(&format!("/v1/tasks/{}/diff", task.id))).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.is_empty(), "{}", String::from_utf8_lossy(&body));
    sh(
        worktree,
        "echo mine > mine.txt && git add . && git -c user.email=t@t -c user.name=t commit -qm mine",
    );
    let (_, body) = h.send(get(&format!("/v1/tasks/{}/diff", task.id))).await;
    let diff = String::from_utf8(body).unwrap();
    assert!(diff.contains("+++ b/mine.txt"), "{diff}");
    assert_eq!(diff.matches("+++ b/").count(), 1, "{diff}");
}

/// A task of no goal: its base is never the base of a linked goal.
async fn post_goal_less_task(h: &Harness, repo_id: &str) -> TaskDto {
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
    let task = running_task(&h, &post_goal_less_task(&h, &repo.id).await).await;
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
    let task = running_task(&h, &post_goal_less_task(&h, &repo.id).await).await;
    let worktree = Path::new(task.worktree_path.as_deref().unwrap());

    assert_diff_files(&h, &task, &[]).await;
    sh(
        worktree,
        "echo mine > mine.txt && git add . && git -c user.email=t@t -c user.name=t commit -qm mine",
    );
    assert_diff_files(&h, &task, &["mine.txt"]).await;
}

#[tokio::test]
async fn the_openapi_schema_describes_linked_goals() {
    let h = harness().await;
    let doc: Value = h.get("/api-docs/openapi.json").await;
    let schemas = &doc["components"]["schemas"];
    for name in ["CreateGoalRequest", "GoalDto"] {
        let linked = &schemas[name]["properties"]["linked"];
        assert!(linked.is_object(), "{name} needs a linked property");
        assert!(
            linked
                .to_string()
                .contains("#/components/schemas/LinkedGoalDto")
        );
    }
    assert_eq!(
        schemas["LinkedGoalDto"]["properties"]["origin_goal_id"]["type"],
        "string"
    );
}

#[tokio::test]
async fn a_repeated_linked_create_keeps_the_named_base() {
    let h = harness().await;
    let checkout = h.git_repo("repo");
    let repo = h.repository(&checkout).await;
    let body = |base| {
        json!({
            "title":"Linked", "repository_id":repo.id, "model":test_pin().model,
            "linked":{"origin_goal_id":ORIGIN}, "base_branch":base,
        })
    };
    let goal: Value = h
        .json(
            post_json("/v1/goals", body("release/2.1")),
            StatusCode::CREATED,
        )
        .await;
    let again: Value = h
        .json(post_json("/v1/goals", body("release/2.2")), StatusCode::OK)
        .await;
    assert_eq!(again["id"], goal["id"]);
    assert_eq!(again["base_branch"], "release/2.1");
    assert_eq!(sh(&checkout, "git branch --list 'release/*'"), "");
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
        assert_eq!((task.goal_id, task.host.as_str()), (None, "far"));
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
    assert!(far.store.list_goals(&[]).await.unwrap().is_empty());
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
