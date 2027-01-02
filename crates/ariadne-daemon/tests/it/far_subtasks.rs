//! Subtasks of a parent on this daemon that run on another host (hosts): the
//! push of the branch of the parent, the squash that comes back to it, and the
//! end of the tree.
//!
//! Two harness daemons with one bare remote, and a real `git`. Each test does
//! the work of the agents. Each assertion reads a ref, a file, or the words of
//! Ariadne.

use std::path::{Path, PathBuf};

use ariadne_api::repositories::RepositoryDto;
use ariadne_api::tasks::TaskDto;
use ariadne_core::TaskStatus;
use ariadne_store::{AgentSession, Task};
use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::common::{
    Harness, QUIET, TIMEOUT, as_session, delete, eventually, eventually_some, get, post, sh,
};
use crate::far_tasks::{Pair, back, go_away, pair_with_remote, task};
use crate::subtasks::{FAN, on_step, workflow};
use crate::workflow_steps::session_at;

/// A fan-out step `plan`, whose subtasks run `build` and then `land`, which
/// has the `landed` gate.
pub(crate) const LANDING_FAN: &str = "name: landing-fan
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

const COMMIT: &str = "git add . && git -c user.name=Test -c user.email=test@test commit -qm";

/// An agent on `model` for each of `steps`.
pub(crate) fn staffed(model: &str, steps: &[&str]) -> Vec<Value> {
    steps
        .iter()
        .map(|step| json!({"step": step, "model": model}))
        .collect()
}

/// A parent on this daemon, on its fan-out step `plan`, and a far host.
pub(crate) struct Tree {
    pub(crate) p: Pair,
    pub(crate) repo: RepositoryDto,
    /// The bare remote of both daemons.
    pub(crate) origin: PathBuf,
    pub(crate) parent: Task,
    /// The session of the agent of `plan`.
    pub(crate) plan: AgentSession,
    /// The worktree of the parent.
    pub(crate) worktree: PathBuf,
}

/// A [`Tree`] whose subtasks have no landing step.
pub(crate) async fn tree() -> Tree {
    tree_on("fan", FAN, &["specify", "plan", "validate"]).await
}

async fn landing_tree() -> Tree {
    tree_on("landing-fan", LANDING_FAN, &["plan", "validate"]).await
}

async fn tree_on(name: &str, document: &str, steps: &[&str]) -> Tree {
    let (p, repo, origin) = pair_with_remote().await;
    workflow(&p.local, name, document).await;
    let made: TaskDto = p
        .local
        .json(
            crate::common::post_json(
                "/v1/tasks",
                json!({"title": "Add the search", "repo_id": repo.id, "host": "local",
                       "workflow": name, "agents": staffed(&p.model, steps)}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let parent = p.local.store.get_task(&made.id).await.unwrap();
    if steps.contains(&"specify") {
        let specify = session_at(&p.local, &parent, "specify").await;
        p.local
            .complete_step(&parent, &specify, "The specification is written.")
            .await;
    }
    let plan = session_at(&p.local, &parent, "plan").await;
    let parent = p.local.store.get_task(&made.id).await.unwrap();
    let worktree = PathBuf::from(parent.worktree_path.as_deref().unwrap());
    Tree {
        p,
        repo,
        origin,
        parent,
        plan,
        worktree,
    }
}

impl Tree {
    /// A subtask that the agent of `plan` creates, with `extra` fields.
    pub(crate) async fn subtask(&self, title: &str, extra: Value) -> TaskDto {
        let mut body = json!({"title": title, "parent_id": self.parent.id,
                              "agents": staffed(&self.p.model, &["build"])});
        for (key, value) in extra.as_object().unwrap() {
            body[key] = value.clone();
        }
        self.p
            .local
            .json(
                as_session("/v1/tasks", &self.plan.id, body),
                StatusCode::CREATED,
            )
            .await
    }

    pub(crate) async fn far_subtask(&self, title: &str) -> TaskDto {
        self.subtask(title, json!({"host": "far"})).await
    }

    /// The agent of `plan` passes it: its subtasks can start.
    pub(crate) async fn pass(&self) {
        let (parent, plan) = (&self.parent, &self.plan);
        self.p
            .local
            .complete_step(parent, plan, "The work is planned.")
            .await;
    }

    /// The task here, and the session of its `step` on the far host.
    pub(crate) async fn on_far(&self, id: &str, step: &str) -> (Task, AgentSession) {
        eventually(TIMEOUT, "the subtask on the far host", async || {
            self.p.far.store.get_task(id).await.is_ok()
        })
        .await;
        let copy = self.p.far.store.get_task(id).await.unwrap();
        let session = session_at(&self.p.far, &copy, step).await;
        (self.p.far.store.get_task(id).await.unwrap(), session)
    }

    /// Commit `content` as `file` in the worktree of the parent.
    fn commit(&self, file: &str, content: &str) -> String {
        commit(&self.worktree, file, content)
    }

    /// The tip of the branch of the parent in this checkout.
    fn local_tip(&self) -> String {
        tip(Path::new(&self.repo.path), &self.parent.branch)
    }

    /// The tip of the branch of the parent on the remote, empty for none.
    fn remote_tip(&self) -> String {
        tip(&self.origin, &self.parent.branch)
    }

    /// Make the remote refuse each push of the branch of the parent, or stop
    /// that.
    fn refuse_pushes(&self, refuse: bool) {
        let branch = &self.parent.branch;
        let command = match refuse {
            true => format!("git config receive.hideRefs refs/heads/{branch}"),
            false => "git config --unset receive.hideRefs".to_string(),
        };
        sh(&self.origin, &command);
    }

    /// The agent of the far subtask `id` builds `file`, squashes its work on
    /// the branch of the parent, pushes that, and completes `land`.
    async fn land(&self, id: &str, file: &str) {
        let (subtask, build) = self.on_far(id, "build").await;
        let worktree = PathBuf::from(build.worktree_path.as_deref().unwrap());
        commit(&worktree, file, "found");
        self.p
            .far
            .complete_step(&subtask, &build, "The search is built.")
            .await;
        let sha = self.squash(&worktree);
        sh(
            &worktree,
            &format!("git push -q origin HEAD:{}", self.parent.branch),
        );
        let _: Value = self
            .p
            .far
            .json(landed(&subtask, &build, &sha), StatusCode::OK)
            .await;
        assert_eq!(self.p.far.status(id).await, TaskStatus::Finished);
    }

    /// One commit for the work of `worktree` on the remote branch of the
    /// parent.
    fn squash(&self, worktree: &Path) -> String {
        let branch = &self.parent.branch;
        sh(
            worktree,
            &format!(
                "git fetch -q origin && git reset -q --soft origin/{branch} && \
                 {COMMIT} 'feat: add the search' && git rev-parse HEAD"
            ),
        )
    }

    async fn status(&self, id: &str) -> TaskStatus {
        task(&self.p.local, id).await.status
    }
}

pub(crate) fn commit(worktree: &Path, file: &str, content: &str) -> String {
    sh(
        worktree,
        &format!("echo {content} > {file} && {COMMIT} 'wip: {file}' && git rev-parse HEAD"),
    )
}

fn tip(repo: &Path, branch: &str) -> String {
    sh(
        repo,
        &format!("git for-each-ref --format='%(objectname)' refs/heads/{branch}"),
    )
}

pub(crate) fn landed(
    task: &Task,
    session: &AgentSession,
    sha: &str,
) -> axum::http::Request<axum::body::Body> {
    as_session(
        &format!("/v1/tasks/{}/step/complete", task.id),
        &session.id,
        json!({"reason": "Landed.", "merge_commit": sha}),
    )
}

/// The reason that `h` gives for task `id`, once it holds `words`.
async fn reason_with(h: &Harness, id: &str, words: &str) -> String {
    eventually_some(TIMEOUT, "the reason of the task", async || {
        task(h, id)
            .await
            .reason
            .filter(|reason| reason.contains(words))
    })
    .await
}

/// A subtask with a named host is a draft there from its creation, on the
/// branch of its parent. Its start needs the pass of the step and that branch
/// on the remote, also with the forge integration off.
#[tokio::test]
async fn the_parent_branch_is_pushed_before_the_start() {
    let t = tree().await;
    assert!(
        t.repo.forge.as_ref().is_none_or(|forge| !forge.enabled),
        "the forge integration is off"
    );
    let specified = t.commit("spec.md", "search");
    let made = t.far_subtask("Write the index").await;
    assert_eq!(made.status, TaskStatus::Pending);
    assert_eq!(made.host, "far");
    assert_eq!(made.parent_id.as_deref(), Some(t.parent.id.as_str()));

    // The draft on the worker: the parent is its base, and no task there.
    let draft = task(&t.p.far, &made.id).await;
    assert_eq!(draft.status, TaskStatus::Pending);
    assert_eq!(draft.base_branch, t.parent.branch);
    assert_eq!(draft.parent_id.as_deref(), Some(t.parent.id.as_str()));
    assert_eq!(draft.workflow.as_deref(), Some("fan/plan"));
    let (status, _) =
        t.p.far
            .send(get(&format!("/v1/tasks/{}", t.parent.id)))
            .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let context = t.p.far.store.remote_task_context(&made.id).await.unwrap();
    let parent = context.unwrap().parent().unwrap();
    assert_eq!(
        (parent.title.as_str(), parent.step.as_str()),
        ("Add the search", "plan")
    );
    assert!(t.p.far.sessions_of(&made.id).await.is_empty());
    assert_eq!(t.remote_tip(), "", "no subtask can start yet");

    // The remote refuses the branch: the subtask waits and says why.
    t.refuse_pushes(true);
    t.pass().await;
    let reason = reason_with(&t.p.local, &made.id, &t.parent.branch).await;
    assert!(reason.contains("cannot be pushed to origin"), "{reason}");
    assert_eq!(t.status(&made.id).await, TaskStatus::Pending);
    assert_eq!(t.p.front.count("authorize"), 0);
    assert!(t.p.far.sessions_of(&made.id).await.is_empty());

    // A later try starts it on the branch of its parent.
    t.refuse_pushes(false);
    let (_, build) = t.on_far(&made.id, "build").await;
    assert_eq!(t.remote_tip(), specified);
    let worktree = Path::new(build.worktree_path.as_deref().unwrap());
    assert_eq!(sh(worktree, "git rev-parse HEAD"), specified);
    eventually(TIMEOUT, "the reason to go", async || {
        task(&t.p.local, &made.id).await.reason.is_none()
    })
    .await;
}

#[tokio::test]
async fn a_failed_push_runs_a_free_subtask_here() {
    let t = tree().await;
    t.refuse_pushes(true);
    let made = t.subtask("Write the index", json!({})).await;
    assert!(made.host_pending, "the create chooses no host");
    t.pass().await;

    let subtask = t.p.local.store.get_task(&made.id).await.unwrap();
    let _ = session_at(&t.p.local, &subtask, "build").await;
    let here = task(&t.p.local, &made.id).await;
    assert_eq!(here.host, "local");
    assert!(!here.host_pending);
    assert!(
        t.p.far.tasks("/v1/tasks").await.is_empty(),
        "the far host holds no copy"
    );
}

#[tokio::test]
async fn a_far_squash_is_on_the_parent_before_the_finish() {
    let t = landing_tree().await;
    let made = t.far_subtask("Write the index").await;
    t.pass().await;
    let (subtask, build) = t.on_far(&made.id, "build").await;
    let main = tip(&t.origin, "main");

    // The parent gets a commit of its own, and a file that no commit has.
    let own = t.commit("notes.md", "notes");
    sh(&t.worktree, "echo draft > scratch.md");

    let worktree = PathBuf::from(build.worktree_path.as_deref().unwrap());
    commit(&worktree, "index.rs", "found");
    t.p.far
        .complete_step(&subtask, &build, "The index is built.")
        .await;
    let sha = t.squash(&worktree);

    // The gate reads the branch of the parent on the remote.
    let refused =
        t.p.far
            .error(landed(&subtask, &build, &sha), StatusCode::CONFLICT)
            .await;
    assert_eq!(refused.error.code, "step_gate_failed");
    assert!(
        refused.error.message.contains(&t.parent.branch),
        "{refused:?}"
    );
    sh(
        &worktree,
        &format!("git push -q origin HEAD:{}", t.parent.branch),
    );
    let _: Value =
        t.p.far
            .json(landed(&subtask, &build, &sha), StatusCode::OK)
            .await;

    eventually(TIMEOUT, "the subtask to finish here", async || {
        t.status(&made.id).await == TaskStatus::Finished
    })
    .await;
    // Both histories are on the parent, here and on the remote.
    for commit in [&sha, &own] {
        sh(
            &t.worktree,
            &format!("git merge-base --is-ancestor {commit} {}", t.parent.branch),
        );
    }
    assert_eq!(sh(&t.worktree, "cat index.rs"), "found");
    assert_eq!(sh(&t.worktree, "cat scratch.md"), "draft");
    assert_eq!(t.remote_tip(), t.local_tip());
    assert_eq!(tip(&t.origin, "main"), main, "the base has no commit of it");
    on_step(&t.p.local, &t.parent, "validate").await;
}

#[tokio::test]
async fn a_blocked_merge_is_told_once_and_tried_again() {
    let t = landing_tree().await;
    let made = t.far_subtask("Write the index").await;
    let next = t
        .subtask(
            "Write the route",
            json!({"host": "local", "depends_on": [made.id]}),
        )
        .await;
    t.pass().await;
    sh(&t.worktree, "echo mine > index.rs");
    let before = t.local_tip();
    t.land(&made.id, "index.rs").await;

    let reason = reason_with(&t.p.local, &made.id, "index.rs").await;
    assert!(reason.contains(&t.parent.branch), "{reason}");
    assert_eq!(t.status(&made.id).await, TaskStatus::InProgress);
    assert_eq!(t.local_tip(), before);
    assert_eq!(sh(&t.worktree, "cat index.rs"), "mine");

    // The agent of the step gets one message, however often the daemon tries.
    let told = || {
        let prompts = t.p.local.prompts_to(&t.plan);
        let news = prompts.iter().filter(|text| text.contains(&made.id));
        news.cloned().collect::<Vec<String>>()
    };
    eventually(TIMEOUT, "the news of the blocked merge", async || {
        !told().is_empty()
    })
    .await;
    tokio::time::sleep(QUIET).await;
    let news = told();
    assert_eq!(news.len(), 1, "{news:?}");
    assert!(news[0].contains("Write the index"), "{news:?}");
    assert!(news[0].contains("index.rs"), "{news:?}");
    assert_eq!(t.status(&next.id).await, TaskStatus::Pending);
    assert_eq!(t.status(&t.parent.id).await, TaskStatus::InProgress);

    // The file goes, and a later try takes the squash.
    sh(&t.worktree, "rm index.rs");
    eventually(TIMEOUT, "the subtask to finish", async || {
        t.status(&made.id).await == TaskStatus::Finished
    })
    .await;
    assert_eq!(sh(&t.worktree, "cat index.rs"), "found");
    let next = t.p.local.store.get_task(&next.id).await.unwrap();
    let build = session_at(&t.p.local, &next, "build").await;
    let worktree = Path::new(build.worktree_path.as_deref().unwrap());
    assert_eq!(sh(worktree, "cat index.rs"), "found");
}

/// The cancel of a parent reaches the worker of each far subtask, and its
/// deletion takes the copies there first.
#[tokio::test]
async fn a_cancel_reaches_each_far_subtask() {
    let t = tree().await;
    let first = t.far_subtask("Write the index").await;
    let second = t
        .subtask(
            "Write the route",
            json!({"host": "far", "depends_on": [first.id]}),
        )
        .await;
    t.pass().await;
    let _ = t.on_far(&first.id, "build").await;

    let parent = format!("/v1/tasks/{}", t.parent.id);
    let cancelled: TaskDto =
        t.p.local
            .json(post(&format!("{parent}/cancel")), StatusCode::OK)
            .await;
    assert_eq!(cancelled.status, TaskStatus::Cancelled);
    eventually(TIMEOUT, "both subtasks cancelled on both", async || {
        for id in [&first.id, &second.id] {
            for h in [&t.p.far, &t.p.local] {
                if task(h, id).await.status != TaskStatus::Cancelled {
                    return false;
                }
            }
        }
        true
    })
    .await;

    // A host that is away keeps its copies, so nothing goes.
    go_away(&t.p).await;
    let refused = t.p.local.error(delete(&parent), StatusCode::CONFLICT).await;
    assert!(refused.error.message.contains("far"), "{refused:?}");
    let _ = task(&t.p.local, &t.parent.id).await;
    let _ = task(&t.p.local, &first.id).await;

    back(&t.p).await;
    let (status, _) = t.p.local.send(delete(&parent)).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(t.p.local.tasks("/v1/tasks").await.is_empty());
    assert!(t.p.far.tasks("/v1/tasks").await.is_empty());
}

#[tokio::test]
async fn the_last_far_subtask_ends_the_step() {
    let t = tree().await;
    let here = t.subtask("Write the index", json!({"host": "local"})).await;
    let there = t.far_subtask("Write the route").await;
    t.pass().await;
    let (subtask, build) = t.on_far(&there.id, "build").await;

    let local = t.p.local.store.get_task(&here.id).await.unwrap();
    crate::subtasks::finish(&t.p.local, &local).await;
    eventually(TIMEOUT, "the local subtask to finish", async || {
        t.status(&here.id).await == TaskStatus::Finished
    })
    .await;
    t.p.local.flush_scheduler().await;
    let parent = task(&t.p.local, &t.parent.id).await;
    assert_eq!(parent.step.as_deref(), Some("plan"));

    t.p.far
        .complete_step(&subtask, &build, "The route is built.")
        .await;
    on_step(&t.p.local, &t.parent, "validate").await;
    assert_eq!(t.status(&there.id).await, TaskStatus::Finished);
}

/// The agent of the fan-out step and the agent of a far subtask of it post to
/// each other over the link (posts-to-a-session).
#[tokio::test]
async fn a_far_subtask_and_its_orchestrator_post_to_each_other() {
    let t = tree().await;
    let made = t.far_subtask("Write the index").await;
    t.pass().await;
    let (_, build) = t.on_far(&made.id, "build").await;
    let posts = format!("/v1/tasks/{}/posts", made.id);

    let _: Value =
        t.p.far
            .json(
                as_session(
                    &posts,
                    &build.id,
                    json!({"to": "orchestrator", "body": "Which table?"}),
                ),
                StatusCode::OK,
            )
            .await;
    eventually(TIMEOUT, "the post at the orchestrator", async || {
        let prompts = t.p.local.prompts_to(&t.plan);
        prompts.iter().any(|text| text.contains("Which table?"))
    })
    .await;

    let _: Value =
        t.p.local
            .json(
                as_session(
                    &posts,
                    &t.plan.id,
                    json!({"to": "build", "body": "The notes table."}),
                ),
                StatusCode::OK,
            )
            .await;
    eventually(TIMEOUT, "the answer at the subtask", async || {
        let prompts = t.p.far.prompts_to(&build);
        prompts.iter().any(|text| text.contains("The notes table."))
    })
    .await;
}

/// The parent of a linked subtask is on the source alone, and its worker still
/// treats it as a subtask: in the seat text of its agent, in the filters of the
/// list and in the metrics (hosts, "No record of the parent on a worker";
/// prompts-and-simplified-technical-english, "Requester by the parent of a
/// task"; http-api-event-stream-and-usage, "Filters of the tree in the task
/// list"; metrics, "Kind attribute").
#[tokio::test]
async fn a_worker_treats_a_linked_subtask_as_a_subtask() {
    let t = tree().await;
    let far = &t.p.far;
    let made = t.far_subtask("Write the index").await;
    t.pass().await;
    let (_, build) = t.on_far(&made.id, "build").await;

    let seat_text = far.launch_file(&build.id).unwrap().system_prompt;
    assert!(
        seat_text.contains("The requester is the orchestrator."),
        "{seat_text}"
    );

    assert!(far.tasks("/v1/tasks?top=true").await.is_empty());
    let listed = far
        .tasks(&format!("/v1/tasks?parent={}", t.parent.id))
        .await;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, made.id);
    assert!(
        far.tasks(&format!("/v1/tasks?parent={}", made.id))
            .await
            .is_empty()
    );
    // Only the worker records the transitions of it. The two daemons of the test
    // are one process with one meter, so either one can hold the record.
    let left = [("status", "ready"), ("kind", "subtask")];
    eventually(TIMEOUT, "the linked subtask in the metrics", async || {
        let name = "ariadne.task.status_time_count";
        far.metric(name, &left).await + t.p.local.metric(name, &left).await == 1.0
    })
    .await;
}
