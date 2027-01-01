//! The reads of a pull request share one recent fetch of its base branch
//! (pull-requests), proved by the fetches the checkout's remote serves.

use std::path::{Path, PathBuf};

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::common::forge::{StubForgeCli, request_harness, stub_forge_cli};
use crate::common::{Harness, TIMEOUT, acp, eventually, get, sh};
use crate::pull_request_reviews::{
    PIN, Shown, ask_review, checkout, get_as, idle_session, push, repository, script, the_request,
};
use ariadne_store::AgentSession;

/// A request under review: its checkout, its id and its reviewer session.
struct Reviewed {
    h: Harness,
    _stub: StubForgeCli,
    path: PathBuf,
    id: String,
    reviewer: AgentSession,
}

/// A reuse time that no test outlasts.
async fn reviewed() -> Reviewed {
    let stub = stub_forge_cli(json!([]));
    let builder = request_harness();
    let mut timeouts = builder.timeouts;
    timeouts.base_fetch_reuse = TIMEOUT * 10;
    let h = builder.timeouts(timeouts).forge_cli(&stub).await;
    let (path, _) = checkout(&h);
    let head = push(&path);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    ask_review(&h, &id, &repo, 1, PIN).await;
    let reviewer = idle_session(&h, &id).await;
    Reviewed {
        h,
        _stub: stub,
        path,
        id,
        reviewer,
    }
}

impl Reviewed {
    fn uri(&self, rest: &str) -> String {
        format!("/v1/pull-requests/{}/{rest}", self.id)
    }

    async fn diff(&self) -> String {
        let (status, body) = self.h.send(get(&self.uri("diff"))).await;
        assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
        String::from_utf8(body).unwrap()
    }

    /// From here on, note each fetch `origin` serves, then run `serve`: git
    /// runs the remote's upload-pack once for each fetch.
    fn count_fetches(&self, serve: &str) {
        let log = self.h.at("fetches");
        sh(
            &self.path,
            &format!(
                "git config remote.origin.uploadpack \"echo >> '{}' && {serve}\"",
                log.display()
            ),
        );
    }

    fn fetches(&self) -> usize {
        std::fs::read_to_string(self.h.at("fetches")).map_or(0, |log| log.lines().count())
    }

    /// Read the diff three times and the tree once, all at the same time.
    /// The fetch holds until every read is at it, then runs `serve`.
    async fn simultaneous_reads(&self, serve: &str) -> ([String; 3], Value) {
        let gate = self.h.at("gate");
        // The held fetch also ends with the test's home.
        self.count_fetches(&format!(
            "while [ -d '{}' ] && [ ! -e '{}' ]; do sleep 0.01; done && {serve}",
            self.h.at("").display(),
            gate.display()
        ));
        let open_the_gate = async {
            eventually(TIMEOUT, "every read to reach the held fetch", async || {
                self.h.state.base_fetches.readers() == 4 && self.fetches() > 0
            })
            .await;
            std::fs::write(&gate, "").unwrap();
        };
        let tree_uri = self.uri("tree");
        let (first, second, third, tree, ()) = tokio::join!(
            self.diff(),
            self.diff(),
            self.diff(),
            self.h.get::<Value>(&tree_uri),
            open_the_gate,
        );
        ([first, second, third], tree)
    }
}

/// Commit `name` on the head of the worktree at `dir`, and answer the commit.
fn commit(dir: &Path, name: &str) -> String {
    sh(
        dir,
        &format!(
            "echo {name} > {name} && git add {name} && \
             git -c user.email=t@t -c user.name=t commit -qm {name} && git rev-parse HEAD"
        ),
    )
}

#[tokio::test]
async fn the_reads_of_a_request_in_the_reuse_time_share_one_fetch_of_its_base() {
    let r = reviewed().await;
    r.count_fetches("git-upload-pack");

    assert!(r.diff().await.contains("+++ b/b.txt"));
    assert_eq!(r.fetches(), 1, "the first read fetches");

    let head = commit(
        Path::new(r.reviewer.worktree_path.as_deref().unwrap()),
        "c.txt",
    );
    let diff = r.diff().await;
    assert!(diff.contains("+++ b/c.txt"), "the new commit shows: {diff}");
    let tree: Value = r.h.get(&r.uri("tree")).await;
    assert_eq!(tree["head_sha"], head);

    let mut held = acp::script();
    held["prompts"][0]["wait_for"] = json!(r.h.at("release"));
    r.h.agent.reprogram(held);
    let _: Value =
        r.h.json(
            crate::explanations::start(&r.uri("explanations")),
            StatusCode::ACCEPTED,
        )
        .await;
    std::fs::write(r.h.at("release"), "").unwrap();

    assert_eq!(r.fetches(), 1, "no later read fetches");
}

#[tokio::test]
async fn simultaneous_reads_of_a_request_run_one_fetch_of_its_base() {
    let r = reviewed().await;

    let (diffs, tree) = r.simultaneous_reads("git-upload-pack").await;

    for diff in diffs {
        assert!(diff.contains("+++ b/b.txt"), "{diff}");
    }
    assert_eq!(
        tree["entries"].as_array().map(|e| e.is_empty()),
        Some(false)
    );
    assert_eq!(r.fetches(), 1);
}

#[tokio::test]
async fn simultaneous_reads_of_a_request_share_a_failed_fetch_of_its_base() {
    let r = reviewed().await;
    // The tracking ref sits on the request's head, the local `main` behind it.
    sh(&r.path, "git update-ref refs/remotes/origin/main fix");

    let (diffs, tree) = r.simultaneous_reads("false").await;

    assert_eq!(diffs, ["", "", ""], "the tracking ref stands");
    assert_eq!(tree["base_sha"], tree["head_sha"]);
    assert_eq!(r.fetches(), 1);
}

#[tokio::test]
async fn a_failed_base_fetch_is_reused_and_reads_the_refs_on_disk() {
    let r = reviewed().await;
    // The tracking ref sits on the request's head, the local `main` behind it.
    sh(&r.path, "git update-ref refs/remotes/origin/main fix");
    r.count_fetches("false");

    assert_eq!(r.diff().await, "", "the tracking ref stands");
    assert_eq!(r.diff().await, "");
    assert_eq!(r.fetches(), 1);

    sh(&r.path, "git update-ref -d refs/remotes/origin/main");
    r.h.error(
        get_as(&r.uri("diff"), &r.reviewer.id),
        StatusCode::BAD_GATEWAY,
    )
    .await;
    assert_eq!(r.fetches(), 1);
}

#[tokio::test]
async fn a_checkout_with_no_such_remote_reads_the_refs_on_disk() {
    let r = reviewed().await;
    sh(&r.path, "git remote remove origin");

    let diff = r.diff().await;
    assert!(diff.contains("+++ b/b.txt"), "the local base: {diff}");
    sh(&r.path, "git update-ref refs/remotes/origin/main fix");
    assert_eq!(r.diff().await, "", "the tracking ref, where there is one");
}

/// With no answer of the forge and no read held, the request of a task is read
/// against the base in effect of the task.
#[tokio::test]
async fn a_task_request_with_no_forge_answer_reads_the_named_base() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, first) = checkout(&h);
    sh(&path, &format!("git branch release {first}"));
    let second = push(&path);
    stub.reprogram(script(&Shown::open(&second)));
    let repo = repository(&h, &path).await;
    let goal: Value = h
        .json(
            crate::common::post_json(
                "/v1/goals",
                json!({"title": "Ship it", "repository_id": repo, "model": PIN,
                       "base_branch": "release"}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let goal = h
        .store
        .get_goal(goal["id"].as_str().unwrap())
        .await
        .unwrap();
    let record = h.store.get_repository(&repo).await.unwrap();
    let task = h
        .task_on(&goal, &record, "Keep", crate::common::test_pin())
        .await;
    h.advance(&task, ariadne_core::TaskStatus::InProgress).await;
    let task = h.store.get_task(&task.id).await.unwrap();
    let agent = h.store.current_column_agent(&task).await.unwrap().unwrap();
    // The stub forge has no entry for this request.
    let (pull, _) = h
        .store
        .upsert_pull_request(ariadne_store::NewPullRequest {
            repository_id: repo,
            number: 2,
            url: "https://github.com/acme/widgets/pull/2".into(),
            role: "author".into(),
            origin_task_id: Some(task.id.clone()),
        })
        .await
        .unwrap();
    let worktree = h.at("task-worktree");
    sh(
        &path,
        &format!(
            "git worktree add -q --detach {} {second}",
            worktree.display()
        ),
    );
    h.store
        .create_session(ariadne_store::NewSession {
            goal_id: Some(goal.id),
            task_id: Some(task.id),
            seat: Some(ariadne_core::Seat::Agent),
            task_agent_id: Some(agent.id),
            model: PIN.into(),
            effort: None,
            worktree_path: Some(worktree.display().to_string()),
            pull_request_id: None,
        })
        .await
        .unwrap();

    let tree: Value = h.get(&format!("/v1/pull-requests/{}/tree", pull.id)).await;

    assert_eq!(tree["head_sha"], second);
    assert_eq!(tree["base_sha"], first, "the tip of `release`");
}
