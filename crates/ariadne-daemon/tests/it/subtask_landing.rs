//! The landing of a subtask (workflows, "Landing of a subtask in the worktree
//! of its parent"): its agent squashes the subtask and fast-forwards the
//! branch of the parent in the worktree of that parent, and the gate of the
//! landing step reads that local branch.
//!
//! `git` is real. The test does the work of the agent: one squashed commit on
//! the branch of the subtask, then a fast-forward in the worktree of the
//! parent. Each assertion reads a ref, a file, or the words of Ariadne.

use std::path::{Path, PathBuf};
use std::process::Command;

use ariadne_api::error::ErrorBody;
use ariadne_api::tasks::TaskDto;
use ariadne_core::TaskStatus;
use ariadne_store::{AgentSession, Task};
use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::common::forge::{StubForgeCli, stub_forge_cli};
use crate::common::{Harness, as_session, harness, sh, with_forge};
use crate::subtasks::task_on;
use crate::workflow_pull_request::script;
use crate::workflow_steps::session_at;

/// A fan-out step `plan`, whose subtasks run `build` and then `land`, which
/// has the `landed` gate.
const LANDING_FAN: &str = "name: landing-fan
steps:
  - id: plan
    title: Plan
    subflow:
      - id: build
        title: Build
      - id: land
        title: Land
        session: build
        gate: landed
  - id: validate
    title: Validate
";

/// A fan-out step whose subtasks run one step with no gate.
const REQUEST_FAN: &str = "name: request-fan
steps:
  - id: plan
    title: Plan
    subflow:
      - id: build
        title: Build
  - id: validate
    title: Validate
";

const COMMIT: &str = "git add . && git -c user.name=Test -c user.email=test@test commit -qm";

/// The parts of one landing: the parent, its worktree, and a subtask on its
/// `land` step with the session that works it.
struct Landing {
    h: Harness,
    parent: Task,
    parent_worktree: PathBuf,
    subtask: Task,
    worktree: PathBuf,
    session: AgentSession,
    /// The stub of the forge CLI, which lives as long as the harness.
    _forge: Option<StubForgeCli>,
}

/// A subtask of a task on [`LANDING_FAN`] that built `file`, on its `land`
/// step, in a repository with no remote.
async fn on_land(file: &str) -> Landing {
    landing(file, false).await
}

/// [`on_land`] in a repository with the remote `origin` and a forge.
async fn on_remote_land(file: &str) -> Landing {
    landing(file, true).await
}

async fn landing(file: &str, remote: bool) -> Landing {
    let forge = remote.then(|| stub_forge_cli(script("OPEN", "unused", &[], &[])));
    let h = match &forge {
        Some(forge) => harness().forge_cli(forge).scheduler().await,
        None => harness().scheduler().await,
    };
    let task = task_on(&h, "landing-fan", LANDING_FAN, &["plan", "validate"]).await;
    if remote {
        let repo = h.store.get_repository(&task.repo_id).await.unwrap();
        with_forge(&h, &repo).await;
    }
    let plan = session_at(&h, &task, "plan").await;
    let made: TaskDto = h
        .json(
            as_session(
                "/v1/tasks",
                &plan.id,
                json!({"title": "Add the search", "parent_id": task.id, "host": "local",
                       "agents": [{"step": "build", "model": "stub:test-model"}]}),
            ),
            StatusCode::CREATED,
        )
        .await;
    h.complete_step(&task, &plan, "One subtask is planned.")
        .await;
    let subtask = h.store.get_task(&made.id).await.unwrap();
    let build = session_at(&h, &subtask, "build").await;
    let worktree = PathBuf::from(build.worktree_path.as_deref().unwrap());
    sh(
        &worktree,
        &format!(
            "echo first > {file} && {COMMIT} 'wip: one' && echo second >> {file} && {COMMIT} 'wip: two'"
        ),
    );
    h.complete_step(&subtask, &build, "The search is built.")
        .await;
    // `land` shares the session of `build`.
    let session = build;
    let parent = h.store.get_task(&task.id).await.unwrap();
    let parent_worktree = PathBuf::from(parent.worktree_path.as_deref().unwrap());
    let subtask = h.store.get_task(&subtask.id).await.unwrap();
    assert_eq!(subtask.step.as_deref(), Some("land"));
    Landing {
        h,
        parent,
        parent_worktree,
        subtask,
        worktree,
        session,
        _forge: forge,
    }
}

impl Landing {
    /// Squash the subtask to one commit on top of the branch of its parent,
    /// and answer the sha of that commit.
    fn squash(&self) -> String {
        sh(
            &self.worktree,
            &format!(
                "git reset -q --soft {} && {COMMIT} 'feat: add the search' && git rev-parse HEAD",
                self.parent.branch
            ),
        )
    }

    /// Fast-forward the branch of the parent to the subtask, in the worktree
    /// of the parent, and say whether git did it.
    fn fast_forward(&self) -> bool {
        Command::new("git")
            .args(["merge", "-q", "--ff-only", &self.subtask.branch])
            .current_dir(&self.parent_worktree)
            .output()
            .unwrap()
            .status
            .success()
    }

    /// Push the branch of the subtask to `base` on the remote.
    fn push(&self, base: &str) {
        sh(&self.worktree, &format!("git push -q origin HEAD:{base}"));
    }

    fn complete(&self, sha: &str) -> axum::http::Request<axum::body::Body> {
        self.complete_with(json!({"reason": "Landed.", "merge_commit": sha}))
    }

    fn complete_with(&self, body: Value) -> axum::http::Request<axum::body::Body> {
        as_session(
            &format!("/v1/tasks/{}/step/complete", self.subtask.id),
            &self.session.id,
            body,
        )
    }

    /// The refusal of the gate for the completion `body`.
    async fn refused(&self, body: Value) -> String {
        let refused: ErrorBody = self
            .h
            .json(self.complete_with(body), StatusCode::CONFLICT)
            .await;
        assert_eq!(refused.error.code, "step_gate_failed");
        refused.error.message
    }

    /// The words that tell the agent to fast-forward the branch of the parent.
    fn fast_forward_words(&self) -> String {
        format!(
            "fast-forward {} to it, in the worktree {}",
            self.parent.branch,
            self.parent_worktree.display()
        )
    }

    fn parent_tip(&self) -> String {
        sh(
            &self.parent_worktree,
            &format!("git rev-parse refs/heads/{}", self.parent.branch),
        )
    }
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

/// A subtask lands as one commit on the branch of its parent, in the
/// worktree of that parent. The primary checkout stays as it was (workflows,
/// "Landing of a subtask in the worktree of its parent", "Local branch of the
/// parent at a landing gate").
#[tokio::test]
async fn a_subtask_lands_as_one_commit_on_its_parent() {
    let l = on_land("search.rs").await;
    let repo = l.h.store.get_repository(&l.parent.repo_id).await.unwrap();
    let primary = Path::new(&repo.path);
    let main_before = sh(primary, "git rev-parse HEAD");
    let before = l.parent_tip();
    // The parent has an uncommitted change to another file.
    std::fs::write(l.parent_worktree.join("todo.md"), "later\n").unwrap();

    // The branch of the parent lacks the subtask: the gate refuses, also with
    // the sha of that branch, and says what to do.
    let sha = l.squash();
    for body in [
        json!({"reason": "Landed.", "merge_commit": sha}),
        json!({"reason": "Landed.", "merge_commit": before}),
    ] {
        let refused: ErrorBody =
            l.h.json(
                as_session(
                    &format!("/v1/tasks/{}/step/complete", l.subtask.id),
                    &l.session.id,
                    body,
                ),
                StatusCode::CONFLICT,
            )
            .await;
        assert_eq!(refused.error.code, "step_gate_failed");
        assert!(
            refused.error.message.contains(&l.fast_forward_words()),
            "{refused:?}"
        );
    }

    assert!(l.fast_forward());
    let landed: TaskDto = l.h.json(l.complete(&sha), StatusCode::OK).await;
    assert_eq!(landed.status, TaskStatus::Finished);
    assert_eq!(landed.merge_commit.as_deref(), Some(sha.as_str()));

    // One commit on the branch of the parent, with the file of the squash.
    assert_eq!(l.parent_tip(), sha);
    assert_eq!(
        sh(
            &l.parent_worktree,
            &format!("git rev-list --count {before}..{sha}")
        ),
        "1"
    );
    assert_eq!(
        read(&l.parent_worktree.join("search.rs")),
        "first\nsecond\n"
    );
    assert_eq!(read(&l.parent_worktree.join("todo.md")), "later\n");
    assert_eq!(
        sh(&l.parent_worktree, "git status --porcelain"),
        "?? todo.md"
    );
    // The primary checkout and its branch are as before.
    assert_eq!(sh(primary, "git rev-parse HEAD"), main_before);
    assert!(!primary.join("search.rs").exists());
}

/// An untracked file of the parent at a path that the squash adds blocks the
/// fast-forward. Nothing changes, the gate refuses and says so, and a second
/// fast-forward lands the subtask after the file is gone (workflows,
/// "Uncommitted change that blocks the landing of a subtask").
#[tokio::test]
async fn a_dirty_parent_blocks_the_landing_and_says_so() {
    let l = on_land("plan.md").await;
    let before = l.parent_tip();
    std::fs::write(l.parent_worktree.join("plan.md"), "of the parent\n").unwrap();

    let sha = l.squash();
    assert!(!l.fast_forward(), "the untracked file blocks the merge");
    assert_eq!(l.parent_tip(), before);
    assert_eq!(read(&l.parent_worktree.join("plan.md")), "of the parent\n");
    let refused: ErrorBody = l.h.json(l.complete(&sha), StatusCode::CONFLICT).await;
    assert_eq!(refused.error.code, "step_gate_failed");
    assert!(
        refused.error.message.contains("does not hold the landing"),
        "{refused:?}"
    );
    let still = l.h.store.get_task(&l.subtask.id).await.unwrap();
    assert_eq!(still.status(), TaskStatus::InProgress);
    assert_eq!(still.step.as_deref(), Some("land"));

    std::fs::remove_file(l.parent_worktree.join("plan.md")).unwrap();
    assert!(l.fast_forward());
    let landed: TaskDto = l.h.json(l.complete(&sha), StatusCode::OK).await;
    assert_eq!(landed.status, TaskStatus::Finished);
    assert_eq!(l.parent_tip(), sha);
    assert_eq!(read(&l.parent_worktree.join("plan.md")), "first\nsecond\n");
}

/// With a remote, a fast-forward of the local branch alone is no landing: the
/// fetched branch of the parent must hold the squash too (workflows, "The
/// merged gate", "Local branch of the parent at a landing gate").
#[tokio::test]
async fn a_remote_must_hold_the_landing_of_a_subtask() {
    let l = on_remote_land("search.rs").await;
    let sha = l.squash();
    assert!(l.fast_forward());
    assert_eq!(l.parent_tip(), sha);

    let refusal = l
        .refused(json!({"reason": "Landed.", "merge_commit": sha}))
        .await;
    let push = format!("push HEAD:{} to origin", l.parent.branch);
    assert!(refusal.contains(&push), "{refusal}");
    let still = l.h.store.get_task(&l.subtask.id).await.unwrap();
    assert_eq!(still.step.as_deref(), Some("land"));

    // Both branches have the squash: the gate passes.
    l.push(&l.parent.branch);
    let landed: TaskDto = l.h.json(l.complete(&sha), StatusCode::OK).await;
    assert_eq!(landed.status, TaskStatus::Finished);
    assert_eq!(landed.merge_commit.as_deref(), Some(sha.as_str()));
}

/// A squash that the remote alone has is no landing. The gate refuses each
/// completion, with `no_change` too, until the local branch of the parent has
/// the squash (workflows, "Local branch of the parent at a landing gate").
#[tokio::test]
async fn a_squash_on_the_remote_alone_is_no_landing() {
    let l = on_remote_land("search.rs").await;
    let before = l.parent_tip();
    let sha = l.squash();
    l.push(&l.parent.branch);
    assert_eq!(l.parent_tip(), before);

    for body in [
        json!({"reason": "Landed.", "no_change": true}),
        json!({"reason": "Landed.", "merge_commit": sha}),
        json!({"reason": "Landed.", "merge_commit": before}),
    ] {
        let refusal = l.refused(body.clone()).await;
        assert!(
            refusal.contains(&l.fast_forward_words()),
            "{body}: {refusal}"
        );
    }
    let still = l.h.store.get_task(&l.subtask.id).await.unwrap();
    assert_eq!(still.status(), TaskStatus::InProgress);
    assert_eq!(still.step.as_deref(), Some("land"));

    assert!(l.fast_forward());
    let landed: TaskDto = l.h.json(l.complete(&sha), StatusCode::OK).await;
    assert_eq!(landed.status, TaskStatus::Finished);
}

/// A parent with no branch gives its subtask no condition: the subtask lands
/// on the base as a task with no parent does (workflows, "Local branch of the
/// parent at a landing gate").
#[tokio::test]
async fn a_parent_with_no_branch_gives_no_condition() {
    let l = on_remote_land("search.rs").await;
    let repo = l.h.store.get_repository(&l.parent.repo_id).await.unwrap();
    let primary = Path::new(&repo.path);
    let sha = l.squash();
    // The upgrade makes such a parent from a goal: it has no branch.
    sqlx::query("UPDATE tasks SET branch = '' WHERE id = ?")
        .bind(&l.parent.id)
        .execute(&l.h.db)
        .await
        .unwrap();
    let base = l.h.store.task_base_branch(&l.subtask).await.unwrap();
    assert_eq!(base, repo.base_branch);
    let local_before = sh(primary, &format!("git rev-parse refs/heads/{base}"));
    l.push(&base);

    let landed: TaskDto = l.h.json(l.complete(&sha), StatusCode::OK).await;
    assert_eq!(landed.status, TaskStatus::Finished);
    assert_eq!(landed.merge_commit.as_deref(), Some(sha.as_str()));
    // The squash went to the remote base. The gate did not read the local one.
    assert_ne!(local_before, sha);
    assert!(
        sh(
            primary,
            &format!("git ls-remote --heads origin refs/heads/{base}")
        )
        .starts_with(&sha)
    );
}

/// A request of a subtask opens onto the branch of its parent. The daemon
/// pushes that branch first where the remote lacks it (pull-requests,
/// "Request of a subtask").
#[tokio::test]
async fn a_request_of_a_subtask_opens_onto_the_branch_of_its_parent() {
    let forge = stub_forge_cli(script("OPEN", "unused", &[], &[]));
    let h = harness().forge_cli(&forge).scheduler().await;
    let task = task_on(&h, "request-fan", REQUEST_FAN, &["plan", "validate"]).await;
    let repo = h.store.get_repository(&task.repo_id).await.unwrap();
    with_forge(&h, &repo).await;
    let plan = session_at(&h, &task, "plan").await;
    let subtask = crate::subtasks::subtask(&h, &task, &plan, "Add the search").await;
    h.complete_step(&task, &plan, "One subtask is planned.")
        .await;
    let build = session_at(&h, &subtask, "build").await;
    let worktree = PathBuf::from(build.worktree_path.as_deref().unwrap());
    sh(
        &worktree,
        &format!(
            "echo search > search.rs && {COMMIT} 'feat: add the search' && git push -q origin HEAD"
        ),
    );
    let parent = h.store.get_task(&task.id).await.unwrap();
    let on_remote = |branch: &str| {
        sh(
            Path::new(&repo.path),
            &format!("git ls-remote --heads origin refs/heads/{branch}"),
        )
    };
    assert_eq!(on_remote(&parent.branch), "");
    let subtask = h.store.get_task(&subtask.id).await.unwrap();
    forge.reprogram(script("OPEN", &subtask.branch, &[], &[]));

    let _: Value = h
        .json(
            as_session(
                &format!("/v1/tasks/{}/pull-request", subtask.id),
                &build.id,
                json!({"title": "feat: add the search", "body": "Add the search."}),
            ),
            StatusCode::OK,
        )
        .await;

    let create = forge
        .invocations()
        .into_iter()
        .find(|call| call.args.starts_with(&["pr".into(), "create".into()]))
        .expect("the request was opened");
    let base = create.args.iter().position(|arg| arg == "--base").unwrap();
    assert_eq!(create.args[base + 1], parent.branch);
    let local = sh(
        Path::new(&repo.path),
        &format!("git rev-parse refs/heads/{}", parent.branch),
    );
    assert!(on_remote(&parent.branch).starts_with(&local));
}
