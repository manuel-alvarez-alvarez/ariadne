//! A create that names a base branch the checkout lacks: the daemon makes the
//! branch, from the remote or from the base branch of the repository, and
//! pushes what it made where the forge integration is on
//! (repositories-branches-and-worktrees). The toy repository is on `main`, and
//! its branch `next` is one commit ahead.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use ariadne_store::{NewWorkflow, Repository};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::{Value, json};

use crate::common::{
    Harness, TIMEOUT, eventually, harness, post_json, sh, test_pin, with_forge_enabled,
};
use crate::ended_tasks::branch_exists;

const BASE: &str = "feature/search";

/// A create of a goal in `repo` on the base `base`.
fn goal_create(repo: &Repository, base: &str, workflow: &str) -> Request<Body> {
    let body = json!({"title": "Ship it", "repository_id": repo.id, "model": test_pin().model,
                      "workflow": workflow, "base_branch": base});
    post_json("/v1/goals", body)
}

/// A create of a task with no goal and no workflow in `repo`, on `base`.
fn task_create(repo: &Repository, base: &str) -> Request<Body> {
    let body = json!({"title": "Alone", "repo_id": repo.id, "host": "local",
                      "agents": [{"model": test_pin().model}], "base_branch": base});
    post_json("/v1/tasks", body)
}

/// Both creates that take a base.
fn creates(repo: &Repository, base: &str) -> [Request<Body>; 2] {
    [
        goal_create(repo, base, "develop-review-merge"),
        task_create(repo, base),
    ]
}

async fn create(h: &Harness, request: Request<Body>) -> Value {
    h.json(request, StatusCode::CREATED).await
}

/// The message of a create the daemon refuses with a conflict.
async fn refused(h: &Harness, request: Request<Body>) -> String {
    h.error(request, StatusCode::CONFLICT).await.error.message
}

async fn nothing_was_made(h: &Harness) {
    assert!(h.store.list_goals(&[]).await.unwrap().is_empty());
    let tasks = h.store.list_tasks(Default::default()).await.unwrap();
    assert!(tasks.is_empty());
}

fn tip(dir: &Path, rev: &str) -> String {
    sh(dir, &format!("git rev-parse 'refs/heads/{rev}'"))
}

/// A daemon with no scheduler and the toy repository, which has no remote.
async fn toy() -> (Harness, Repository, PathBuf) {
    let h = harness().await;
    let path = h.git_repo("repo");
    let repo = h.repository(&path).await;
    (h, repo, path)
}

/// [`toy`] with a bare remote `origin` on this machine, and the forge
/// integration on or off.
async fn toy_with_remote(integration: bool) -> (Harness, Repository, PathBuf, PathBuf) {
    let (h, repo, path) = toy().await;
    with_forge_enabled(&h, &repo, integration).await;
    let repo = h.store.get_repository(&repo.id).await.unwrap();
    let remote = h.at("remote.git");
    (h, repo, path, remote)
}

/// Run `script` on each push that the bare repository `remote` takes.
fn on_push(remote: &Path, script: &str) {
    let hook = remote.join("hooks/pre-receive");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    std::fs::write(&hook, format!("#!/bin/sh\n{script}\n")).unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    // A global `core.hooksPath` of the user would hide the hook.
    sh(remote, "git config core.hooksPath hooks");
}

fn refuse_pushes(remote: &Path) {
    on_push(remote, "echo 'pushes are closed' >&2\nexit 1");
}

/// A push that `remote` holds until the test releases it.
struct HeldPush {
    started: PathBuf,
    released: PathBuf,
}

impl HeldPush {
    fn on(h: &Harness, remote: &Path) -> Self {
        let held = Self {
            started: h.at("push-started"),
            released: h.at("push-released"),
        };
        // The hook also ends when the test removes its directory.
        on_push(
            remote,
            &format!(
                "touch '{}'\nwhile [ ! -e '{}' ] && [ -d hooks ]; do sleep 0.05; done",
                held.started.display(),
                held.released.display()
            ),
        );
        held
    }

    async fn started(&self) {
        eventually(TIMEOUT, "the push to start", async || self.started.exists()).await;
    }

    fn release(&self) {
        std::fs::write(&self.released, "").unwrap();
    }
}

#[tokio::test]
async fn an_absent_base_is_made_from_the_repository_base() {
    let (h, repo, path) = toy().await;
    // The local base is what counts, and the checkout is on another branch.
    sh(
        &path,
        "git -c user.name=Test -c user.email=test@test commit -q --allow-empty -m local && \
         git checkout -q next",
    );
    for (request, name) in creates(&repo, BASE).into_iter().zip(["goal", "task"]) {
        let made = create(&h, request).await;
        assert_eq!(made["base_branch"], BASE, "{name}");
        assert_eq!(tip(&path, BASE), tip(&path, "main"), "{name}");
        assert_eq!(sh(&path, "git symbolic-ref --short HEAD"), "next");
        sh(&path, &format!("git branch -q -D {BASE}"));
    }
}

#[tokio::test]
async fn a_checkout_with_no_remote_gets_the_branch() {
    let (h, repo, path) = toy().await;
    assert_eq!(sh(&path, "git remote"), "");
    create(&h, goal_create(&repo, BASE, "develop-review-merge")).await;
    assert_eq!(tip(&path, BASE), tip(&path, "main"));
}

#[tokio::test]
async fn a_base_that_only_the_remote_has_becomes_a_local_branch() {
    let (h, repo, path, remote) = toy_with_remote(true).await;
    sh(&path, &format!("git push -q origin next:refs/heads/{BASE}"));
    let there = tip(&remote, BASE);
    // Any push that changes the remote would now fail the create.
    refuse_pushes(&remote);

    for request in creates(&repo, BASE) {
        create(&h, request).await;
        assert_eq!(tip(&path, BASE), there);
        assert_eq!(tip(&remote, BASE), there);
    }
}

#[tokio::test]
async fn a_new_base_is_on_the_forge_remote_when_the_create_answers() {
    let (h, repo, path, remote) = toy_with_remote(true).await;
    // `git ls-remote` also lists a branch whose ref only ends like that of
    // the base: it is another branch.
    sh(
        &path,
        &format!("git push -q origin next:refs/heads/team/refs/heads/{BASE}"),
    );
    create(&h, task_create(&repo, BASE)).await;
    assert_eq!(tip(&path, BASE), tip(&path, "main"));
    assert_eq!(tip(&remote, BASE), tip(&path, "main"));
}

#[tokio::test]
async fn a_new_base_is_not_pushed_with_the_integration_off() {
    let (h, repo, path, remote) = toy_with_remote(false).await;
    create(&h, goal_create(&repo, BASE, "develop-review-merge")).await;
    assert!(branch_exists(&path, BASE));
    assert!(!branch_exists(&remote, BASE));
}

#[tokio::test]
async fn a_refused_push_refuses_the_create() {
    let (h, repo, _, remote) = toy_with_remote(true).await;
    refuse_pushes(&remote);
    for request in creates(&repo, BASE) {
        let message = refused(&h, request).await;
        assert!(message.contains(BASE), "{message}");
        assert!(message.contains("pushes are closed"), "{message}");
    }
    nothing_was_made(&h).await;
}

#[tokio::test]
async fn a_blocked_branch_name_refuses_the_create() {
    let (h, repo, path) = toy().await;
    sh(&path, "git branch feature main");
    for request in creates(&repo, BASE) {
        let message = refused(&h, request).await;
        assert!(message.contains(BASE), "{message}");
        // The words of git, whose language is the user's.
        assert!(message.contains("'refs/heads/feature'"), "{message}");
    }
    nothing_was_made(&h).await;
}

#[tokio::test]
async fn a_remote_that_does_not_answer_refuses_the_create() {
    let (h, repo, path) = toy().await;
    let gone = h.at("gone.git");
    sh(
        &path,
        &format!("git remote add origin '{}'", gone.display()),
    );
    for request in creates(&repo, BASE) {
        let message = refused(&h, request).await;
        assert!(message.contains(BASE), "{message}");
        assert!(message.contains("gone.git"), "{message}");
    }
    nothing_was_made(&h).await;
    assert!(!branch_exists(&path, BASE));
}

#[tokio::test]
async fn a_repository_with_no_commit_has_no_tip_for_a_new_base() {
    let h = harness().await;
    let path = h.at("unborn");
    std::fs::create_dir(&path).unwrap();
    sh(&path, "git init -q -b main");
    let repo = h.repository(&path).await;
    for request in creates(&repo, BASE) {
        let message = refused(&h, request).await;
        assert!(message.contains(BASE), "{message}");
        assert!(message.contains("main has no commit"), "{message}");
    }
    nothing_was_made(&h).await;
}

#[tokio::test]
async fn a_refused_create_leaves_no_new_branch() {
    let (h, repo, path, remote) = toy_with_remote(true).await;

    // Refused for another reason than the base: nothing is pushed either.
    let unknown_workflow = goal_create(&repo, BASE, "no-such-workflow");
    h.error(unknown_workflow, StatusCode::NOT_FOUND).await;
    let staffed = |workflow: &str, step: Value, skills: Value| {
        let agent = json!({"model": test_pin().model, "step": step, "skills": skills});
        let body = json!({"title": "Alone", "repo_id": repo.id, "host": "local",
                          "workflow": workflow, "agents": [agent], "base_branch": BASE});
        post_json("/v1/tasks", body)
    };
    let unknown_workflow = staffed("no-such-workflow", json!("develop"), json!([]));
    h.error(unknown_workflow, StatusCode::NOT_FOUND).await;
    let body = json!({"title": "Alone", "repo_id": repo.id, "host": "local", "base_branch": BASE,
                      "agents": [{"model": test_pin().model, "skills": ["no-such-skill"]}]});
    h.error(post_json("/v1/tasks", body), StatusCode::CONFLICT)
        .await;
    let body = json!({"title": "Alone", "repo_id": repo.id, "host": "local", "base_branch": BASE,
                      "agents": [{"model": test_pin().model, "skills": ["coding", "coding"]}]});
    h.error(post_json("/v1/tasks", body), StatusCode::BAD_REQUEST)
        .await;
    assert!(!branch_exists(&path, BASE));
    assert!(!branch_exists(&remote, BASE));

    refuse_pushes(&remote);
    for request in creates(&repo, BASE) {
        refused(&h, request).await;
    }
    assert!(!branch_exists(&path, BASE));
    nothing_was_made(&h).await;
}

#[tokio::test]
async fn a_refused_create_leaves_an_existing_branch() {
    let (h, repo, path) = toy().await;
    sh(&path, &format!("git branch {BASE} next"));
    let unknown_workflow = goal_create(&repo, BASE, "no-such-workflow");
    h.error(unknown_workflow, StatusCode::NOT_FOUND).await;
    assert_eq!(tip(&path, BASE), tip(&path, "next"));
}

#[tokio::test]
async fn two_creates_at_once_make_one_base() {
    let (h, repo, path, remote) = toy_with_remote(true).await;
    let [goal, task] = creates(&repo, BASE);
    tokio::join!(create(&h, goal), create(&h, task));
    assert_eq!(tip(&path, BASE), tip(&path, "main"));
    assert_eq!(tip(&remote, BASE), tip(&path, "main"));
}

/// A create that its caller drops during the push goes on to its end: the
/// branch is never left with no push and no work.
#[tokio::test]
async fn a_caller_that_hangs_up_does_not_cut_a_create_short() {
    let (h, repo, _, remote) = toy_with_remote(true).await;
    let push = HeldPush::on(&h, &remote);
    tokio::select! {
        _ = h.send(task_create(&repo, BASE)) => panic!("the create did not wait for its push"),
        _ = push.started() => {}
    }

    push.release();
    eventually(TIMEOUT, "the task of the dropped create", async || {
        !h.store
            .list_tasks(Default::default())
            .await
            .unwrap()
            .is_empty()
    })
    .await;
}

/// What the create checked can change while its push runs: the insert then
/// refuses, and the local branch goes with the create.
#[tokio::test]
async fn a_create_that_fails_after_its_push_leaves_no_local_branch() {
    for kind in ["goal", "task"] {
        let (h, repo, path, remote) = toy_with_remote(true).await;
        let workflow = NewWorkflow {
            name: "gone".into(),
            document: "name: gone\nsteps:\n  - id: build\n    title: Build\n".into(),
        };
        h.store.create_workflow(workflow).await.unwrap();
        let request = match kind {
            "goal" => goal_create(&repo, BASE, "gone"),
            _ => {
                let agent = json!({"model": test_pin().model, "step": "build"});
                let body = json!({"title": "Alone", "repo_id": repo.id, "host": "local",
                                  "workflow": "gone", "agents": [agent], "base_branch": BASE});
                post_json("/v1/tasks", body)
            }
        };
        let push = HeldPush::on(&h, &remote);
        let delete = async {
            push.started().await;
            h.store.delete_workflow("gone").await.unwrap();
            push.release();
        };
        tokio::join!(h.error(request, StatusCode::NOT_FOUND), delete);

        assert!(!branch_exists(&path, BASE), "{kind}");
        nothing_was_made(&h).await;
    }
}

/// `@{-1}` passes `git check-ref-format --branch`, which reads it as the
/// branch checked out before: it names no branch of its own.
#[tokio::test]
async fn the_branch_checked_out_before_is_no_branch_name() {
    let (h, repo, path) = toy().await;
    sh(&path, "git checkout -q next && git checkout -q main");
    for request in creates(&repo, "@{-1}") {
        h.error(request, StatusCode::BAD_REQUEST).await;
    }
    nothing_was_made(&h).await;
}
