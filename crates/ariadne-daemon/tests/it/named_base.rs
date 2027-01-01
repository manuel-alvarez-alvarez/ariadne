//! A goal and a goal-less task that name a base branch work on that base and
//! not on the base branch of their repository (goal-and-task-lifecycle,
//! repositories-branches-and-worktrees, workflows). The toy repository is on
//! `main`, and its branch `next` is one commit ahead.

use std::path::{Path, PathBuf};

use ariadne_api::goals::GoalDto;
use ariadne_api::repositories::RepositoryDto;
use ariadne_api::tasks::{LOCAL_HOST, TaskDto};
use ariadne_core::TaskStatus;
use ariadne_store::{AgentSession, NewWorkflow, Repository, RepositoryUpdate, Task};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::{Value, json};

use crate::agent_starts::full_pass;
use crate::common::{
    Harness, TIMEOUT, as_session, eventually, eventually_some, get, harness, patch_json, post_json,
    put_json, sh, test_pin, with_forge_enabled,
};
use crate::ended_tasks::{branch_exists, ended_task, idle_daemon};
use crate::far_tasks::{self, Pair, forge_repository, pair, pair_on};

/// The body of a goal create in `repo`, with `base` where it is no `Null`.
fn goal_body(repo: &Repository, base: Value) -> Value {
    let mut body = json!({"title": "Ship it", "repository_id": repo.id,
                          "model": test_pin().model, "workflow": "develop-review-merge"});
    if !base.is_null() {
        body["base_branch"] = base;
    }
    body
}

/// The body of a create of a task with no goal and no workflow.
fn task_body(repo: &Repository, base: Value) -> Value {
    let mut body = json!({"title": "Alone", "repo_id": repo.id, "host": "local",
                          "agents": [{"model": test_pin().model}]});
    if !base.is_null() {
        body["base_branch"] = base;
    }
    body
}

/// Both creates that take a base.
fn creates(repo: &Repository, base: &str) -> [Request<Body>; 2] {
    [
        post_json("/v1/goals", goal_body(repo, json!(base))),
        post_json("/v1/tasks", task_body(repo, json!(base))),
    ]
}

async fn create_goal(h: &Harness, repo: &Repository, base: Value) -> Value {
    let create = post_json("/v1/goals", goal_body(repo, base));
    h.json(create, StatusCode::CREATED).await
}

async fn create_task(h: &Harness, repo: &Repository, base: Value) -> Value {
    let create = post_json("/v1/tasks", task_body(repo, base));
    h.json(create, StatusCode::CREATED).await
}

/// A pending task of `goal`.
async fn task_of(h: &Harness, goal: &Value, title: &str) -> Task {
    let goal = h
        .store
        .get_goal(goal["id"].as_str().unwrap())
        .await
        .unwrap();
    let repo = h.store.get_goal_repository(&goal.id).await.unwrap();
    h.task_on(&goal, &repo, title, test_pin()).await
}

async fn activate(h: &Harness, goal: &Value) {
    let goal = h
        .store
        .get_goal(goal["id"].as_str().unwrap())
        .await
        .unwrap();
    h.activate(&goal).await;
}

async fn base_of_goal(h: &Harness, goal: &Value) -> Value {
    let uri = format!("/v1/goals/{}", goal["id"].as_str().unwrap());
    h.get::<Value>(&uri).await["base_branch"].clone()
}

async fn base_of_task(h: &Harness, id: &str) -> Value {
    h.get::<Value>(&format!("/v1/tasks/{id}")).await["base_branch"].clone()
}

async fn move_repository_base(h: &Harness, repo: &Repository, base: &str) {
    let uri = format!("/v1/repositories/{}", repo.id);
    let _: Value = h
        .json(put_json(&uri, json!({"base_branch": base})), StatusCode::OK)
        .await;
}

async fn nothing_was_made(h: &Harness) {
    assert!(h.store.list_goals(&[]).await.unwrap().is_empty());
    let tasks = h.store.list_tasks(Default::default()).await.unwrap();
    assert!(tasks.is_empty());
}

/// A daemon with no scheduler and the toy repository.
async fn toy() -> (Harness, Repository, PathBuf) {
    toy_of(harness().await).await
}

async fn toy_of(h: Harness) -> (Harness, Repository, PathBuf) {
    let path = h.git_repo("repo");
    let repo = h.repository(&path).await;
    (h, repo, path)
}

// -- the create ---------------------------------------------------------------

#[tokio::test]
async fn a_goal_and_a_standalone_task_take_a_named_base() {
    // A create with no host needs a host that lists the model.
    let (h, repo, _) = toy_of(harness().discover_agents().await).await;

    let goal = create_goal(&h, &repo, json!("next")).await;
    assert_eq!(goal["base_branch"], "next");
    let plain = create_task(&h, &repo, json!("next")).await;
    assert_eq!(plain["base_branch"], "next");

    let mut body = task_body(&repo, json!("next"));
    body["workflow"] = json!("develop-review-merge");
    let model = "stub:old-model";
    body["agents"] = json!([{"step": "develop", "model": model},
                            {"step": "review", "model": model}]);
    // No host: the daemon chooses it later.
    body.as_object_mut().unwrap().remove("host");
    let stepped: Value = h
        .json(post_json("/v1/tasks", body), StatusCode::CREATED)
        .await;
    assert_eq!(stepped["base_branch"], "next");
}

#[tokio::test]
async fn a_null_base_is_no_named_base() {
    let (h, repo, _) = toy().await;
    let mut body = goal_body(&repo, Value::Null);
    body["base_branch"] = Value::Null;
    let goal: Value = h
        .json(post_json("/v1/goals", body), StatusCode::CREATED)
        .await;
    let mut body = task_body(&repo, Value::Null);
    body["base_branch"] = Value::Null;
    let task: Value = h
        .json(post_json("/v1/tasks", body), StatusCode::CREATED)
        .await;
    assert_eq!(goal["base_branch"], "main");
    assert_eq!(task["base_branch"], "main");

    // Only work with no named base follows the repository.
    move_repository_base(&h, &repo, "next").await;
    assert_eq!(base_of_goal(&h, &goal).await, "next");
    assert_eq!(base_of_task(&h, task["id"].as_str().unwrap()).await, "next");
}

#[tokio::test]
async fn a_goal_task_and_a_task_edit_take_no_base() {
    let (h, repo, _) = toy().await;
    let goal = create_goal(&h, &repo, json!("next")).await;
    activate(&h, &goal).await;
    let tasks = format!("/v1/goals/{}/tasks", goal["id"].as_str().unwrap());
    let create = json!({"title": "Its own base", "base_branch": "main", "host": "local",
        "agents": [{"step": "develop", "model": test_pin().model},
                   {"step": "review", "model": test_pin().model}]});
    let refused = h
        .error(post_json(&tasks, create), StatusCode::UNPROCESSABLE_ENTITY)
        .await;
    assert!(
        refused.error.message.contains("base_branch"),
        "{}",
        refused.error.message
    );
    let none = h.store.list_tasks(Default::default()).await.unwrap();
    assert!(none.is_empty());

    let task = create_task(&h, &repo, json!("next")).await;
    let id = task["id"].as_str().unwrap();
    h.error(
        patch_json(&format!("/v1/tasks/{id}"), json!({"base_branch": "main"})),
        StatusCode::UNPROCESSABLE_ENTITY,
    )
    .await;
    assert_eq!(base_of_task(&h, id).await, "next");
}

#[tokio::test]
async fn a_base_that_is_no_branch_name_is_refused() {
    let (h, repo, _) = toy().await;
    for name in ["main~1", "HEAD", ""] {
        for create in creates(&repo, name) {
            let refused = h.error(create, StatusCode::BAD_REQUEST).await;
            let message = refused.error.message;
            assert!(message.contains(&format!("\"{name}\"")), "{message}");
        }
    }
    nothing_was_made(&h).await;
}

#[tokio::test]
async fn a_base_that_the_checkout_lacks_is_refused() {
    let (h, repo, path) = toy().await;
    for create in creates(&repo, "feature/search") {
        let refused = h.error(create, StatusCode::CONFLICT).await;
        let message = refused.error.message;
        assert!(message.contains("feature/search"), "{message}");
    }
    nothing_was_made(&h).await;
    assert!(!branch_exists(&path, "feature/search"));
}

/// A host other than `local` takes no named base yet, and a create that names
/// one says so and does not drop the base.
#[tokio::test]
async fn a_named_base_on_another_host_is_refused() {
    let p = pair().await;
    let repo = forge_repository(&p.local, "source", "owner/solo").await;
    forge_repository(&p.far, "worker", "owner/solo").await;
    let mut body = json!({"title": "Alone", "repo_id": repo.id, "host": "far",
                          "agents": [{"model": p.model}], "base_branch": "next"});
    let refused = p
        .local
        .error(post_json("/v1/tasks", body.clone()), StatusCode::CONFLICT)
        .await;
    let message = refused.error.message;
    assert!(
        message.contains("far") && message.contains("next"),
        "{message}"
    );
    nothing_was_made(&p.local).await;

    // The base alone is why: the same task with none goes to the host.
    body.as_object_mut().unwrap().remove("base_branch");
    let _: Value = p
        .local
        .json(post_json("/v1/tasks", body), StatusCode::CREATED)
        .await;
}

/// `p` with one repository on both hosts, and an active goal on its `next`.
/// The models of the far host are on `local` too where `shared`.
async fn on_next(p: &Pair, shared: bool) -> (RepositoryDto, GoalDto) {
    if shared {
        p.local.state.agent_registry.seed_default_stub().await;
    }
    let repo = forge_repository(&p.local, "source", "owner/solo").await;
    forge_repository(&p.far, "worker", "owner/solo").await;
    let create = json!({"title": "Ship it", "repository_id": repo.id,
                        "model": test_pin().model, "base_branch": "next"});
    let goal: GoalDto = p
        .local
        .json(post_json("/v1/goals", create), StatusCode::CREATED)
        .await;
    p.local.takes_tasks(&goal.id).await;
    (repo, goal)
}

/// The creates of a task of `goal` and of one without a goal, both on `next`
/// and on the model of the pair. `host` is the host they name, if any.
fn creates_on_next(
    p: &Pair,
    repo: &RepositoryDto,
    goal: &GoalDto,
    host: Option<&str>,
) -> [Request<Body>; 2] {
    let mut of_goal = far_tasks::task_body(goal, "Of a goal", &p.model, json!({}));
    let mut alone = json!({"title": "Alone", "repo_id": repo.id, "base_branch": "next",
                           "agents": [{"model": p.model}]});
    if let Some(host) = host {
        of_goal["host"] = json!(host);
        alone["host"] = json!(host);
    }
    [
        post_json(&format!("/v1/goals/{}/tasks", goal.id), of_goal),
        post_json("/v1/tasks", alone),
    ]
}

async fn refused_for_far(h: &Harness, request: Request<Body>) {
    let message = h.error(request, StatusCode::CONFLICT).await.error.message;
    assert!(
        message.contains("host far does not support a named base branch")
            && message.contains("next"),
        "{message}"
    );
}

async fn the_far_host_has_no_task(p: &Pair) {
    let tasks = p.far.store.list_tasks(Default::default()).await.unwrap();
    assert!(tasks.is_empty());
}

/// A task has the base of its goal, so a create of it on another host is
/// refused as one of a task without a goal.
#[tokio::test]
async fn a_goal_task_with_a_named_base_on_another_host_is_refused() {
    let p = pair().await;
    let (repo, goal) = on_next(&p, true).await;
    let [of_goal, _] = creates_on_next(&p, &repo, &goal, Some("far"));
    refused_for_far(&p.local, of_goal).await;
    nothing_but_the_goal(&p.local).await;
    the_far_host_has_no_task(&p).await;
}

async fn nothing_but_the_goal(h: &Harness) {
    let tasks = h.store.list_tasks(Default::default()).await.unwrap();
    assert!(tasks.is_empty());
}

/// A move that names the other host is refused, and so is one that names none
/// where that host is the only other one. The task keeps its host and base.
#[tokio::test]
async fn a_move_of_a_named_base_to_another_host_is_refused() {
    let p = pair().await;
    let (repo, goal) = on_next(&p, true).await;
    for create in creates_on_next(&p, &repo, &goal, Some(LOCAL_HOST)) {
        let task: TaskDto = p.local.json(create, StatusCode::CREATED).await;
        for body in [json!({"host": "far"}), json!({})] {
            let uri = format!("/v1/tasks/{}/move", task.id);
            refused_for_far(&p.local, post_json(&uri, body)).await;
        }
        let kept: TaskDto = p.local.get(&format!("/v1/tasks/{}", task.id)).await;
        assert_eq!(
            (kept.host.as_str(), kept.base_branch.as_str()),
            (LOCAL_HOST, "next")
        );
    }
    the_far_host_has_no_task(&p).await;
}

/// `far` is the first host by name, so it gets a task with no named base.
#[tokio::test]
async fn a_task_with_a_named_base_and_no_host_is_placed_on_local() {
    let p = pair_on(true).await;
    let (repo, goal) = on_next(&p, true).await;
    for create in creates_on_next(&p, &repo, &goal, None) {
        let task: TaskDto = p.local.json(create, StatusCode::CREATED).await;
        let uri = format!("/v1/tasks/{}", task.id);
        let placed = eventually_some(TIMEOUT, "the task has its host", async || {
            let now: TaskDto = p.local.get(&uri).await;
            (!now.host_pending).then_some(now)
        })
        .await;
        assert_eq!(
            (placed.host.as_str(), placed.base_branch.as_str()),
            (LOCAL_HOST, "next")
        );
    }
    the_far_host_has_no_task(&p).await;
}

/// No host can run the task, so the create says why and no task waits forever.
#[tokio::test]
async fn a_named_base_on_a_model_that_only_another_host_has_is_refused() {
    let p = pair().await;
    let (repo, goal) = on_next(&p, false).await;
    for create in creates_on_next(&p, &repo, &goal, None) {
        refused_for_far(&p.local, create).await;
    }
    nothing_but_the_goal(&p.local).await;
}

/// The edit of a task that waits for its host is checked as its create is.
#[tokio::test]
async fn an_edit_of_a_named_base_task_to_a_model_of_another_host_is_refused() {
    let p = pair().await;
    let (repo, goal) = on_next(&p, true).await;
    for create in creates_on_next(&p, &repo, &goal, None) {
        p.local
            .store
            .set_model_enabled(&p.model, true)
            .await
            .unwrap();
        let task: Value = p.local.json(create, StatusCode::CREATED).await;
        assert_eq!(task["host_pending"], true);
        p.local
            .store
            .set_model_enabled(&p.model, false)
            .await
            .unwrap();
        let uri = format!("/v1/tasks/{}", task["id"].as_str().unwrap());
        let agents: Vec<Value> = task["agents"]
            .as_array()
            .unwrap()
            .iter()
            .map(|agent| match task["goal_id"].is_null() {
                true => json!({"model": p.model}),
                false => json!({"step": agent["step"], "model": p.model}),
            })
            .collect();
        refused_for_far(&p.local, patch_json(&uri, json!({"agents": agents}))).await;
    }
}

#[tokio::test]
async fn the_unborn_base_of_the_repository_can_be_named() {
    let h = harness().await;
    let path = h.at("unborn");
    std::fs::create_dir(&path).unwrap();
    sh(&path, "git init -q -b main");
    let repo = h.repository(&path).await;
    for create in creates(&repo, "main") {
        let made: Value = h.json(create, StatusCode::CREATED).await;
        assert_eq!(made["base_branch"], "main");
    }
    for create in creates(&repo, "feature/search") {
        h.error(create, StatusCode::CONFLICT).await;
    }
}

#[tokio::test]
async fn an_existing_base_keeps_its_tip_and_is_not_pushed() {
    let (h, repo, path) = toy().await;
    with_forge_enabled(&h, &repo, true).await;
    // `next` is behind its copy on the remote, which lacks `feature/search`.
    sh(
        &path,
        "git push -q origin next && git branch -f next main && git branch feature/search main",
    );
    let refs = "git for-each-ref refs/heads && git ls-remote --heads origin";
    let before = sh(&path, refs);

    for base in ["next", "feature/search"] {
        for create in creates(&repo, base) {
            let _: Value = h.json(create, StatusCode::CREATED).await;
        }
    }

    assert_eq!(sh(&path, refs), before);
}

// -- the base in effect -------------------------------------------------------

#[tokio::test]
async fn each_task_of_a_goal_has_the_base_of_its_goal() {
    let (h, repo, _) = toy().await;
    for (named, base) in [(json!("next"), "next"), (Value::Null, "main")] {
        let goal = create_goal(&h, &repo, named).await;
        for title in ["First", "Second"] {
            let task = task_of(&h, &goal, title).await;
            assert_eq!(base_of_task(&h, &task.id).await, base);
        }
    }
}

#[tokio::test]
async fn an_old_task_in_another_repository_keeps_that_base() {
    let (h, repo, _) = toy().await;
    let other = h.repository(&h.git_repo("other")).await;
    let edit = RepositoryUpdate {
        base_branch: Some("next".into()),
        ..Default::default()
    };
    h.store.update_repository(&other.id, edit).await.unwrap();
    let goal = create_goal(&h, &repo, Value::Null).await;
    let task = task_of(&h, &goal, "Old").await;
    h.legacy_task_repository(&task.id, &other.id).await;

    assert_eq!(base_of_task(&h, &task.id).await, "next");
    assert_eq!(base_of_goal(&h, &goal).await, "main");
}

/// The named base stays, also where it has the name of the repository base, and
/// also through a retry.
#[tokio::test]
async fn a_repository_edit_leaves_a_named_base() {
    let (h, repo, _) = toy().await;
    let goal = create_goal(&h, &repo, json!("main")).await;
    let of_goal = task_of(&h, &goal, "Of the goal").await;
    let alone = create_task(&h, &repo, json!("main")).await;
    let alone = alone["id"].as_str().unwrap();

    move_repository_base(&h, &repo, "next").await;
    h.store
        .transition_task(
            alone,
            TaskStatus::Failed,
            ariadne_core::Actor::Daemon,
            Some("Test the retry."),
            None,
        )
        .await
        .unwrap();
    let retried: Value = h
        .json(
            post_json(&format!("/v1/tasks/{alone}/retry"), json!({})),
            StatusCode::OK,
        )
        .await;

    assert_eq!(retried["base_branch"], "main");
    assert_eq!(base_of_goal(&h, &goal).await, "main");
    assert_eq!(base_of_task(&h, &of_goal.id).await, "main");
}

/// A task under way with no named base keeps its branch through the edit, and
/// its gate reads the new base.
#[tokio::test]
async fn work_with_no_named_base_follows_the_repository() {
    let (h, repo, path) = toy().await;
    let (task, session) = gated(&h, &repo, "merged", Value::Null).await;
    let tree = worktree(&session);
    assert_eq!(
        sh(tree, "git rev-parse HEAD"),
        sh(&path, "git rev-parse main")
    );
    commit(tree, "feature");
    let tip = sh(tree, "git rev-parse HEAD");

    move_repository_base(&h, &repo, "next").await;

    assert_eq!(base_of_task(&h, &task.id).await, "next");
    assert_eq!(sh(tree, "git rev-parse HEAD"), tip);
    sh(&path, &format!("git merge -q --ff-only {}", task.branch));
    let landed = json!({"reason": "Landed.", "merge_commit": tip});
    let refused = h
        .error(
            completes(&task, &session, landed.clone()),
            StatusCode::CONFLICT,
        )
        .await;
    assert!(
        refused.error.message.contains("HEAD:next"),
        "{}",
        refused.error.message
    );
}

// -- the answers --------------------------------------------------------------

#[tokio::test]
async fn a_goal_and_a_task_read_give_the_base_in_effect() {
    let (h, repo, _) = toy().await;
    let goal = create_goal(&h, &repo, json!("next")).await;
    let listed: Vec<Value> = h.get("/v1/goals").await;
    let uri = format!("/v1/goals/{}", goal["id"].as_str().unwrap());
    for answer in [&goal, &listed[0], &h.get::<Value>(&uri).await] {
        assert_eq!(answer["base_branch"], "next");
        assert_eq!(answer["repository"]["base_branch"], "main");
    }
    let task = task_of(&h, &goal, "Of the goal").await;
    assert_eq!(base_of_task(&h, &task.id).await, "next");
}

#[tokio::test]
async fn a_task_list_row_has_no_base() {
    let (h, repo, _) = toy().await;
    create_task(&h, &repo, json!("next")).await;
    let page: Value = h.get("/v1/tasks").await;
    let rows = page["tasks"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].get("base_branch").is_none(), "{}", rows[0]);
}

#[tokio::test]
async fn the_openapi_schema_requires_the_base_of_an_answer() {
    let h = harness().await;
    let doc: Value = h.get("/api-docs/openapi.json").await;
    for (schema, required) in [
        ("GoalDto", true),
        ("TaskDto", true),
        ("CreateGoalRequest", false),
        ("CreateStandaloneTaskRequest", false),
    ] {
        let schema_of = &doc["components"]["schemas"][schema];
        assert!(
            schema_of["properties"]["base_branch"].is_object(),
            "{schema}"
        );
        let listed = schema_of["required"].as_array().unwrap();
        let listed = listed.contains(&json!("base_branch"));
        assert_eq!(listed, required, "{schema}");
    }
}

// -- the start ----------------------------------------------------------------

#[tokio::test]
async fn a_task_starts_from_the_named_base() {
    let (h, repo, path) = toy_of(harness().scheduler().await).await;
    let goal = create_goal(&h, &repo, json!("next")).await;
    let task = task_of(&h, &goal, "Of the goal").await;
    activate(&h, &goal).await;
    h.notify(&task.id);
    let develop = h.step_session(&task, "develop").await;
    let alone = create_task(&h, &repo, json!("next")).await;
    let alone = h
        .store
        .get_task(alone["id"].as_str().unwrap())
        .await
        .unwrap();
    let plain = h.step_session(&alone, "").await;

    let next = sh(&path, "git rev-parse next");
    for session in [&develop, &plain] {
        assert_eq!(sh(worktree(session), "git rev-parse HEAD"), next);
        let briefing = h.prompted(session);
        assert!(briefing.lines().any(|l| l == "Base: next"), "{briefing}");
    }
}

/// The start fails with the name of the branch, and cuts no branch. Once the
/// branch is back, a retry starts the task.
#[tokio::test]
async fn a_deleted_base_fails_the_start_and_names_the_branch() {
    let (h, repo, path) = toy_of(harness().scheduler().await).await;
    sh(&path, "git branch feature/search next");
    let goal = create_goal(&h, &repo, json!("feature/search")).await;
    let task = task_of(&h, &goal, "Of the goal").await;
    sh(&path, "git branch -D feature/search");
    activate(&h, &goal).await;
    eventually(TIMEOUT, "the start to fail", async || {
        full_pass(&h).await;
        h.status(&task.id).await == TaskStatus::Failed
    })
    .await;
    let failed: Value = h.get(&format!("/v1/tasks/{}", task.id)).await;
    let reason = failed["reason"].as_str().unwrap();
    assert!(reason.contains("feature/search"), "{reason}");
    assert!(!branch_exists(&path, &task.branch));

    sh(&path, "git branch feature/search next");
    let _: Value = h
        .json(
            post_json(&format!("/v1/tasks/{}/retry", task.id), json!({})),
            StatusCode::OK,
        )
        .await;
    let develop = h.step_session(&task, "develop").await;
    assert_eq!(
        sh(worktree(&develop), "git rev-parse HEAD"),
        sh(&path, "git rev-parse next")
    );
}

// -- the diff and the gates ---------------------------------------------------

fn worktree(session: &AgentSession) -> &Path {
    Path::new(session.worktree_path.as_deref().unwrap())
}

fn commit(dir: &Path, file: &str) {
    sh(
        dir,
        &format!(
            "echo {file} > {file} && git add {file} && \
             git -c user.name=Test -c user.email=test@test commit -qm 'feat: {file}'"
        ),
    );
}

/// The task of a goal on `base`, in the one column of its workflow, whose gate
/// is `gate`, with its agent up in the worktree that the daemon cut.
async fn gated(h: &Harness, repo: &Repository, gate: &str, base: Value) -> (Task, AgentSession) {
    h.store
        .create_workflow(NewWorkflow {
            name: "gated".into(),
            document: format!("workflow gated\n build[Build]\n gate: {gate}\n"),
        })
        .await
        .unwrap();
    let mut body = goal_body(repo, base);
    body["workflow"] = json!("gated");
    let goal: Value = h
        .json(post_json("/v1/goals", body), StatusCode::CREATED)
        .await;
    let task = task_of(h, &goal, "Gated").await;
    activate(h, &goal).await;
    let session = h.start_agent(&task, "build").await;
    (task, session)
}

fn completes(task: &Task, session: &AgentSession, report: Value) -> Request<Body> {
    let uri = format!("/v1/tasks/{}/step/complete", task.id);
    as_session(&uri, &session.id, report)
}

async fn finishes(h: &Harness, task: &Task, session: &AgentSession, report: Value) {
    let done: Value = h
        .json(completes(task, session, report), StatusCode::OK)
        .await;
    assert_eq!(done["status"], "finished");
}

#[tokio::test]
async fn the_diff_of_a_task_leaves_out_the_commits_of_its_named_base() {
    let (h, repo, path) = toy().await;
    let (task, session) = gated(&h, &repo, "committed", json!("next")).await;
    commit(worktree(&session), "feature");

    let (status, diff) = h.send(get(&format!("/v1/tasks/{}/diff", task.id))).await;
    assert_eq!(status, StatusCode::OK);
    let diff = String::from_utf8(diff).unwrap();
    assert!(diff.contains("+++ b/feature"), "{diff}");
    assert!(!diff.contains("file.txt"), "the commit of `next`: {diff}");
    let tree: Value = h.get(&format!("/v1/tasks/{}/tree", task.id)).await;
    assert_eq!(tree["base_sha"], sh(&path, "git rev-parse next"));
}

#[tokio::test]
async fn the_committed_gate_reads_the_named_base() {
    let (h, repo, _) = toy().await;
    let (task, session) = gated(&h, &repo, "committed", json!("next")).await;
    let report = json!({"reason": "Done."});
    let refused = h
        .error(
            completes(&task, &session, report.clone()),
            StatusCode::CONFLICT,
        )
        .await;
    assert_eq!(refused.error.code, "step_gate_failed");

    commit(worktree(&session), "feature");
    finishes(&h, &task, &session, report).await;
}

#[tokio::test]
async fn the_merged_gate_reads_the_named_base() {
    let (h, repo, _) = toy().await;
    with_forge_enabled(&h, &repo, false).await;
    let (task, session) = gated(&h, &repo, "merged", json!("next")).await;
    let tree = worktree(&session);
    commit(tree, "feature");
    let report = json!({"reason": "Landed.", "merge_commit": sh(tree, "git rev-parse HEAD")});

    sh(tree, "git push -q origin HEAD:main");
    let refused = h
        .error(
            completes(&task, &session, report.clone()),
            StatusCode::CONFLICT,
        )
        .await;
    assert_eq!(
        refused.error.message,
        "push HEAD:next to origin and try again"
    );

    sh(tree, "git push -q origin HEAD:next");
    finishes(&h, &task, &session, report).await;
}

#[tokio::test]
async fn no_change_passes_on_the_named_base() {
    let (h, repo, _) = toy().await;
    let (task, session) = gated(&h, &repo, "merged", json!("next")).await;
    let report = json!({"reason": "It is there already.", "no_change": true});
    finishes(&h, &task, &session, report).await;
}

/// The remote lacks the base until the push of the landing makes it there.
#[tokio::test]
async fn the_merged_gate_passes_after_the_first_push_of_the_base() {
    let (h, repo, path) = toy().await;
    with_forge_enabled(&h, &repo, false).await;
    sh(&path, "git branch feature/search main");
    let (task, session) = gated(&h, &repo, "merged", json!("feature/search")).await;
    let tree = worktree(&session);
    commit(tree, "feature");
    let report = json!({"reason": "Landed.", "merge_commit": sh(tree, "git rev-parse HEAD")});
    h.error(
        completes(&task, &session, report.clone()),
        StatusCode::CONFLICT,
    )
    .await;

    sh(tree, "git push -q origin HEAD:refs/heads/feature/search");
    finishes(&h, &task, &session, report).await;
}

// -- the cleanup --------------------------------------------------------------

/// The branch of a finished task stays while a goal or a task that has not
/// ended names it, also through another registration of the checkout. A branch
/// of the same name in another checkout keeps nothing.
#[tokio::test]
async fn the_cleanup_keeps_a_branch_that_is_a_base_of_unfinished_work() {
    let (h, repo, path) = idle_daemon().await;
    let second: Value = h
        .json(
            post_json(
                "/v1/repositories",
                json!({"path": path, "base_branch": "next"}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let second = h
        .store
        .get_repository(second["id"].as_str().unwrap())
        .await
        .unwrap();
    let elsewhere_path = h.git_repo("elsewhere");
    let elsewhere = h.repository(&elsewhere_path).await;
    let (of_goal, _) = ended_task(&h, &repo, &path, "goal-base", TaskStatus::Finished).await;
    let (of_task, _) = ended_task(&h, &repo, &path, "task-base", TaskStatus::Finished).await;
    let (of_none, _) = ended_task(&h, &repo, &path, "no-base", TaskStatus::Finished).await;
    create_goal(&h, &second, json!(of_goal.branch)).await;
    create_task(&h, &repo, json!(of_task.branch)).await;
    sh(
        &elsewhere_path,
        &format!("git branch {} main", of_none.branch),
    );
    create_goal(&h, &elsewhere, json!(of_none.branch)).await;

    full_pass(&h).await;

    assert!(branch_exists(&path, &of_goal.branch));
    assert!(branch_exists(&path, &of_task.branch));
    assert!(!branch_exists(&path, &of_none.branch));
}

#[tokio::test]
async fn the_cleanup_deletes_a_branch_that_only_ended_work_names() {
    let (h, repo, path) = idle_daemon().await;
    let (task, _) = ended_task(&h, &repo, &path, "old-base", TaskStatus::Finished).await;
    let goal = create_goal(&h, &repo, json!(task.branch)).await;
    let alone = create_task(&h, &repo, json!(task.branch)).await;
    for uri in [
        format!("/v1/goals/{}/cancel", goal["id"].as_str().unwrap()),
        format!("/v1/tasks/{}/cancel", alone["id"].as_str().unwrap()),
    ] {
        let _: Value = h.json(post_json(&uri, json!({})), StatusCode::OK).await;
    }

    full_pass(&h).await;

    assert!(!branch_exists(&path, &task.branch));
}
