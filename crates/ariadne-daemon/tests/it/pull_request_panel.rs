//! The panel route (pull-requests): it answers the held read at once, reads the
//! forge behind the answer, and identical forge reads share one.
use crate::common::forge::{StubForgeCli, answer, stub_forge_cli};
use crate::common::{
    Harness, QUIET, TIMEOUT, drain_events, eventually, harness, next_event, post_json, sh,
};
use ariadne_api::SESSION_HEADER;
use ariadne_api::stream::DomainEvent;
use ariadne_daemon::bus::BusEvent;
use ariadne_daemon::forge::poll::Mode;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::{Value, json};
use std::path::PathBuf;
use tokio::sync::broadcast::Receiver;

const NO_COMMENTS: &str = "[]";

/// Request #2. With `asked` it asks for my review, so the first fetch gives
/// it a row and holds a read of it.
fn pull(title: &str, asked: bool) -> Value {
    let requests = if asked {
        json!([{"login": "me"}])
    } else {
        json!([])
    };
    json!({"number": 2, "url": "https://github.com/acme/widgets/pull/2",
        "title": title, "body": "Fixes widgets.", "author": {"login": "other"},
        "state": "OPEN", "isDraft": false, "headRefName": "fix", "headRefOid": "abc",
        "headRepository": {"url": "https://github.com/acme/widgets"},
        "baseRefName": "main", "reviewDecision": "", "reviewRequests": requests,
        "createdAt": "2026-10-01T00:00:00Z", "updatedAt": "2026-10-02T00:00:00Z"})
}

fn script(pull: &Value, issue_comments: &str) -> Value {
    let threads =
        json!({"data": {"repository": {"pullRequest": {"reviewThreads": {"nodes": []}}}}});
    json!([
        answer(&["auth", "status"], 0, ""),
        answer(&["api", "user"], 0, "me"),
        answer(&["pr", "list"], 0, &json!([pull]).to_string()),
        answer(&["pr", "view"], 0, &pull.to_string()),
        answer(&["api", "graphql"], 0, &threads.to_string()),
        answer(&["api", "repos/acme/widgets/pulls/2/comments"], 0, "[]"),
        answer(
            &["api", "repos/acme/widgets/issues/2/comments"],
            0,
            issue_comments
        ),
        answer(&["api", "repos/acme/widgets/pulls/2/reviews"], 0, "[]"),
        answer(
            &["api", "repos/acme/widgets/commits/abc/check-runs"],
            0,
            r#"{"check_runs": []}"#
        ),
        answer(
            &["api", "repos/acme/widgets/compare/main...abc"],
            0,
            r#"{"behind_by": 0}"#
        ),
        answer(
            &["api", "repos/acme/widgets/issues?state=open&per_page=100"],
            0,
            "[]"
        ),
    ])
}

/// A repository whose first fetch ended, with no other fetch to come.
struct Panel {
    h: Harness,
    stub: StubForgeCli,
    repo: String,
    events: Receiver<BusEvent>,
}

async fn panel(asked: bool) -> Panel {
    let stub = stub_forge_cli(script(&pull("Fix widgets", asked), NO_COMMENTS));
    let h = harness().forge_cli(&stub).await;
    let mut events = h.bus.subscribe();
    let path = h.git_repo("enabled");
    sh(
        &path,
        "git remote add origin https://github.com/acme/widgets.git",
    );
    let repo: Value = h
        .json(
            post_json(
                "/v1/repositories",
                json!({"default_workflow": "develop-review-land", "path": path, "forge": {"enabled": true}}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let repo: String = repo["id"].as_str().unwrap().into();
    eventually(TIMEOUT, "the first fetch", async || stub.fetches() >= 1).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    drain_events(&mut events);
    Panel {
        h,
        stub,
        repo,
        events,
    }
}

impl Panel {
    fn uri(&self) -> String {
        format!("/v1/repositories/{}/pull-requests/2", self.repo)
    }

    /// The panel's own read. A route that waits for a held forge call fails
    /// here rather than at the end of the test run.
    async fn read(&self) -> Value {
        tokio::time::timeout(TIMEOUT, self.h.get::<Value>(&self.uri()))
            .await
            .expect("the panel route answers")
    }

    /// How many detail reads the forge was asked for: each one views the
    /// request once.
    fn forge_reads(&self) -> usize {
        self.stub
            .invocations()
            .iter()
            .filter(|call| call.args.starts_with(&["pr".into(), "view".into()]))
            .count()
    }

    fn gate(&self) -> PathBuf {
        self.h.dir.path().join("release")
    }

    /// Answer `script` from now on, each call that `held` picks only once
    /// [`Self::release`] runs.
    fn hold(&self, mut script: Value, held: impl Fn(&Value) -> bool) {
        for entry in script.as_array_mut().unwrap() {
            if held(&entry["args"]) {
                entry["wait_for"] = json!(self.gate());
            }
        }
        self.stub.reprogram(script);
    }

    fn release(&self) {
        std::fs::write(self.gate(), "").unwrap();
    }

    /// Wait until `count` callers are at a shared forge read.
    async fn readers(&self, count: usize) {
        eventually(TIMEOUT, "the callers at the shared read", async || {
            self.h.launcher.live.reads.readers() == count
        })
        .await;
    }

    async fn changed(&mut self) {
        let repo = self.repo.clone();
        next_event(&mut self.events, |event| changes(event, &repo)).await;
    }

    async fn says_nothing_more(&mut self) {
        let repo = self.repo.clone();
        assert!(
            tokio::time::timeout(
                QUIET,
                next_event(&mut self.events, |event| changes(event, &repo))
            )
            .await
            .is_err(),
            "nothing changed, so nothing is said"
        );
    }
}

fn changes(event: &BusEvent, repo: &str) -> bool {
    matches!(&event.event, DomainEvent::PullRequestsChanged(p) if p.repository_id == repo)
}

#[tokio::test]
async fn a_held_read_answers_the_panel_before_the_forge_does() {
    let mut p = panel(true).await;
    let reads = p.forge_reads();
    p.hold(
        script(&pull("Fix widgets, renamed", true), NO_COMMENTS),
        |_| true,
    );

    assert_eq!(p.read().await["title"], "Fix widgets");

    p.release();
    p.changed().await;
    assert_eq!(p.forge_reads(), reads + 1, "the refresh is the only read");
    assert_eq!(p.read().await["title"], "Fix widgets, renamed");
    // The app reads again on that event. The refresh of this read finds
    // nothing new, so the app hears nothing and the reads stop there.
    eventually(TIMEOUT, "the second refresh", async || {
        p.forge_reads() == reads + 2 && p.h.launcher.live.reads.readers() == 0
    })
    .await;
    p.says_nothing_more().await;
}

#[tokio::test]
async fn simultaneous_panel_reads_of_a_held_request_run_one_forge_read() {
    let mut p = panel(true).await;
    let reads = p.forge_reads();
    p.hold(
        script(&pull("Fix widgets, renamed", true), NO_COMMENTS),
        |_| true,
    );

    let (first, second, third) = tokio::join!(p.read(), p.read(), p.read());
    for held in [first, second, third] {
        assert_eq!(held["title"], "Fix widgets");
    }
    p.readers(3).await;
    p.release();
    p.changed().await;
    p.readers(0).await;

    assert_eq!(p.forge_reads(), reads + 1);
    p.says_nothing_more().await;
}

#[tokio::test]
async fn simultaneous_panel_reads_with_no_held_read_run_one_forge_read() {
    let p = panel(false).await;
    let reads = p.forge_reads();
    p.hold(
        script(&pull("Fix widgets, renamed", false), NO_COMMENTS),
        |_| true,
    );

    let (first, second, third, ()) = tokio::join!(p.read(), p.read(), p.read(), async {
        p.readers(3).await;
        p.release();
    });

    for read in [first, second, third] {
        assert_eq!(read["title"], "Fix widgets, renamed");
    }
    assert_eq!(p.forge_reads(), reads + 1);
}

/// The refresh that runs when a session asks began before the session's call,
/// so the session does not get it: it gets the next read, and the sessions
/// that wait with it share that one (pull-requests).
#[tokio::test]
async fn a_session_read_never_joins_a_forge_read_that_began_before_it() {
    let p = panel(true).await;
    let row =
        p.h.store
            .list_pull_requests(Default::default())
            .await
            .unwrap()
            .remove(0);
    let reads = p.forge_reads();
    let finished = p.stub.completed();
    p.hold(script(&pull("Fix widgets", true), NO_COMMENTS), |args| {
        args[0] == "pr"
    });
    p.read().await;
    // The refresh is held at the request's own view; its comments, threads
    // and reviews are read, as the forge held them then.
    eventually(TIMEOUT, "the refresh's other calls", async || {
        p.stub.held().len() == 1 && p.stub.completed() == finished + 4
    })
    .await;
    let comment = json!([{"id": 301, "user": {"login": "other", "type": "User"},
        "body": "Why?", "created_at": "2026-10-02T00:00:00Z"}]);
    p.stub
        .reprogram(script(&pull("Fix widgets", true), &comment.to_string()));

    let uri = format!("/v1/pull-requests/{}/comments", row.id);
    let (first, second, ()) = tokio::join!(
        p.h.get::<Vec<Value>>(&uri),
        p.h.get::<Vec<Value>>(&uri),
        async {
            p.readers(3).await;
            p.release();
        }
    );

    for comments in [first, second] {
        assert_eq!(comments.len(), 1, "{comments:?}");
        assert_eq!(comments[0]["id"], "ic-301");
    }
    assert_eq!(p.forge_reads(), reads + 2);
}

#[tokio::test]
async fn a_session_reads_the_panel_route_off_the_forge() {
    let p = panel(true).await;
    let session = p.h.lone_session("asks").await;
    p.stub
        .reprogram(script(&pull("Fix widgets, renamed", true), NO_COMMENTS));

    let request = Request::builder()
        .uri(p.uri())
        .header(SESSION_HEADER, &session.id)
        .body(Body::empty())
        .unwrap();
    let read: Value = p.h.json(request, StatusCode::OK).await;

    assert_eq!(read["title"], "Fix widgets, renamed");
}

/// The description is on the panel and in no other field of the list: a
/// fetch that finds only it changed still says so.
#[tokio::test]
async fn a_fetch_that_finds_only_the_description_changed_says_so() {
    let mut p = panel(true).await;
    let mut described = pull("Fix widgets", true);
    described["body"] = json!("Fixes widgets and gadgets.");
    p.stub.reprogram(script(&described, NO_COMMENTS));

    p.h.state.forge_poll.wake(&p.repo);
    p.changed().await;

    assert_eq!(p.read().await["body"], "Fixes widgets and gadgets.");
}
