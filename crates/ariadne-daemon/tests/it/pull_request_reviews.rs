//! A request where I am a requested reviewer gets a reviewer session of its
//! own (reviewing-a-request): detached at the request's head, told of each push
//! once, posting one review through the daemon, and taken down once the request
//! ends or no longer asks for my review.
use std::path::{Path, PathBuf};
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::{Value, json};

use crate::common::forge::{
    ReviewEvidence, StubForgeCli, answer, request_harness, seed_review_evidence,
    settle_request_fetches, stub_forge_cli,
};
use crate::common::{
    Harness, QUIET, TIMEOUT, as_session, assert_quiet, eventually, get, harness, next_event,
    post_json, sh,
};
use ariadne_api::SESSION_HEADER;
use ariadne_api::stream::DomainEvent;
use ariadne_core::{Seat, SessionStatus};
use ariadne_daemon::forge::poll::Mode;
use ariadne_daemon::forge::pulls::ForgePullRequest;
use ariadne_store::{
    AgentSession, NewPullRequest, NewSession, PullRequestRow, SessionFilter, SetForgeIntegration,
};

pub(crate) const PIN: &str = "stub:review-model";

/// How the stub forge shows the request: its state, whether it is a draft,
/// its head, whether the list of requests that ask for my review holds it,
/// and the events about me on its timeline, oldest first.
pub(crate) struct Shown<'a> {
    /// Who opened it: `other`, or `me` for a request of mine.
    pub(crate) author: &'a str,
    pub(crate) state: &'a str,
    pub(crate) draft: bool,
    pub(crate) head: &'a str,
    pub(crate) listed: bool,
    pub(crate) timeline: &'a [&'a str],
}

impl Shown<'_> {
    pub(crate) fn open(head: &str) -> Shown<'_> {
        Shown {
            author: "other",
            state: "OPEN",
            draft: false,
            head,
            listed: true,
            timeline: &["review_requested"],
        }
    }
}

/// What the stub forge answers for one request by `other` that asks for my
/// review: the lists, its own read, its details, and the review it posts.
pub(crate) fn script(shown: &Shown) -> Value {
    let review_requests = match shown.listed {
        true => json!([{"login": "me"}]),
        false => json!([]),
    };
    let read = json!({"number": 1, "url": "https://github.com/acme/widgets/pull/1",
        "title": "Add widgets", "author": {"login": shown.author}, "state": shown.state,
        "isDraft": shown.draft, "headRefName": "fix", "headRefOid": shown.head,
        "headRepository": {"url": "https://github.com/acme/widgets"},
        "baseRefName": "main", "statusCheckRollup": [], "reviewDecision": "",
        "reviewRequests": review_requests,
        "createdAt": "2026-10-01T00:00:00Z"});
    let listed = match shown.listed && shown.state == "OPEN" {
        true => json!([read]),
        false => json!([]),
    };
    let threads =
        json!({"data": {"repository": {"pullRequest": {"reviewThreads": {"nodes": []}}}}});
    let review_comments = json!([
        {"id": 501, "body": "**[P0] Empty list**\n\nAn empty list panics.", "path": "a.txt", "line": 1,
         "created_at": "2026-10-02T00:00:00Z"},
        {"id": 502, "body": "**[P1] Untested**\n\nNo test covers the empty list.", "path": "a.txt",
         "line": 2, "created_at": "2026-10-02T00:00:00Z"}
    ]);
    let timeline: Vec<Value> = shown
        .timeline
        .iter()
        .map(|event| match *event {
            "reviewed" => json!({"event": "reviewed", "user": {"login": "me"}}),
            event => json!({"event": event, "requested_reviewer": {"login": "me"}}),
        })
        .collect();
    json!([
        answer(
            &["api", "repos/acme/widgets/issues/1/timeline"],
            0,
            &json!(timeline).to_string()
        ),
        answer(&["auth", "status"], 0, ""),
        answer(&["api", "user"], 0, "me"),
        answer(&["pr", "list"], 0, &listed.to_string()),
        answer(&["pr", "view"], 0, &read.to_string()),
        answer(
            &[
                "api",
                "repos/acme/widgets/pulls/1/reviews",
                "--hostname",
                "github.com",
                "--method",
                "POST"
            ],
            0,
            r#"{"id": 77, "submitted_at": "2026-10-02T00:00:00Z"}"#
        ),
        answer(
            &["api", "repos/acme/widgets/pulls/1/reviews/77/comments"],
            0,
            &review_comments.to_string()
        ),
        answer(&["api", "repos/acme/widgets/pulls/1/comments"], 0, "[]"),
        // The review's one summary comment: posted once, then edited.
        answer(
            &[
                "api",
                "repos/acme/widgets/issues/1/comments",
                "--hostname",
                "github.com",
                "--method",
                "POST"
            ],
            0,
            r#"{"id": 301, "created_at": "2026-10-02T00:00:00Z"}"#
        ),
        answer(
            &["api", "repos/acme/widgets/issues/comments/301"],
            0,
            r#"{"id": 301, "created_at": "2026-10-02T00:00:00Z"}"#
        ),
        answer(&["api", "repos/acme/widgets/issues/1/comments"], 0, "[]"),
        answer(&["api", "repos/acme/widgets/pulls/1/reviews"], 0, "[]"),
        answer(&["api", "graphql"], 0, &threads.to_string()),
        answer(
            &[
                "api",
                &format!("repos/acme/widgets/commits/{}/check-runs", shown.head)
            ],
            0,
            r#"{"check_runs": []}"#
        ),
        answer(
            &[
                "api",
                &format!("repos/acme/widgets/compare/main...{}", shown.head)
            ],
            0,
            r#"{"behind_by": 0}"#
        ),
    ])
}

/// A checkout of `acme/widgets` whose branch `fix` holds one commit on top
/// of `main`, `a.txt` of two lines. Its `origin` is a bare copy of the
/// checkout on disk, which its GitHub URL is rewritten to, as the daemon
/// fetches the base from it. Answers the
/// checkout and that commit.
pub(crate) fn checkout(h: &Harness) -> (PathBuf, String) {
    let (repo_tpl, bare_tpl, head) = crate::common::review_git_template();
    let path = h.at("widgets");
    let bare = h.at("widgets-origin.git");
    crate::common::copy_tree(&repo_tpl, &path);
    crate::common::copy_tree(&bare_tpl, &bare);
    let mut cfg = std::fs::OpenOptions::new()
        .append(true)
        .open(path.join(".git/config"))
        .unwrap();
    std::io::Write::write_all(
        &mut cfg,
        format!(
            "\n[url \"{}\"]\n\tinsteadOf = https://github.com/acme/widgets.git\n",
            bare.display()
        )
        .as_bytes(),
    )
    .unwrap();
    (path, head)
}

/// Push one more commit to `fix`, `b.txt`, without checking it out, and
/// answer it.
pub(crate) fn push(path: &Path) -> String {
    sh(
        path,
        "git worktree add -q ../push fix && cd ../push && echo b >> b.txt && \
         git add b.txt && git -c user.email=t@t -c user.name=t commit -qm b && \
         cd - >/dev/null && git worktree remove ../push",
    );
    sh(path, "git rev-parse fix")
}

/// Register the repository with its integration enabled.
pub(crate) async fn repository(h: &Harness, path: &Path) -> String {
    let repo: Value = h
        .json(
            post_json(
                "/v1/repositories",
                json!({"default_workflow": "develop-review-land", "path": path, "forge": {"enabled": true}}),
            ),
            StatusCode::CREATED,
        )
        .await;
    repo["id"].as_str().unwrap().to_string()
}

/// Ask Ariadne to review request `number` on `model`: the manual start
/// every review now takes (reviewing-a-request), where a test once relied on
/// the repository's own review pin.
///
/// Waits for the row's own live cache evidence that the repository's
/// last-triggered fetch actually finished reading it, not merely that the
/// forge CLI's own `compare` call started: `common/forge.rs`'s stub logs
/// an invocation the moment it is run, before it waits on any gate or
/// writes its answer, so counting invocations proves nothing about
/// whether the read — and the `wake_scheduler` call right after it writes
/// the cache, in `forge/poll.rs::read_row` — ever actually ran. `evidence_ok`
/// is written only once that read's answer is in hand, which is also this
/// call's own write (`http/pull_requests.rs::ask_review`) racing a stale
/// or still-running one.
pub(crate) async fn ask_review(
    h: &Harness,
    id: &str,
    repo: &str,
    number: i64,
    model: &str,
) -> Value {
    eventually(TIMEOUT, "the request's live details", async || {
        h.launcher.live.get(id).is_some_and(|l| l.evidence_ok)
    })
    .await;
    let ask = axum::http::Request::builder()
        .method("PUT")
        .uri(format!(
            "/v1/repositories/{repo}/pull-requests/{number}/ariadne-review"
        ))
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"asked": true, "model": model}).to_string(),
        ))
        .unwrap();
    h.json(ask, StatusCode::OK).await
}

/// The one request of the ledger, once the first fetch recorded it.
pub(crate) async fn the_request(h: &Harness) -> String {
    let mut rows = Vec::new();
    eventually(
        TIMEOUT,
        "Ariadne to start working on the request",
        async || {
            rows = h
                .store
                .list_pull_requests(ariadne_store::PullRequestFilter::default())
                .await
                .unwrap();
            rows.len() == 1
        },
    )
    .await;
    assert_eq!(rows[0].role, "reviewer");
    rows[0].id.clone()
}

/// Whether Ariadne works on any request: a row is one.
async fn no_rows(h: &Harness) -> bool {
    h.store
        .list_pull_requests(ariadne_store::PullRequestFilter::default())
        .await
        .unwrap()
        .is_empty()
}

/// The live session on a request, once its briefing turn has ended.
pub(crate) async fn idle_session(h: &Harness, pull_request_id: &str) -> AgentSession {
    let mut found = None;
    eventually(TIMEOUT, "the request's session to be idle", async || {
        found = sessions(h, pull_request_id)
            .await
            .into_iter()
            .find(|s| s.status() == SessionStatus::Idle && s.launched_at.is_some());
        found.is_some()
    })
    .await;
    found.unwrap()
}

async fn sessions(h: &Harness, pull_request_id: &str) -> Vec<AgentSession> {
    h.store
        .list_sessions(SessionFilter {
            pull_request_id: Some(pull_request_id.into()),
            ..Default::default()
        })
        .await
        .unwrap()
}

/// Fetch the repository once more and let the scheduler act on it.
async fn fetch_again(h: &Harness, stub: &StubForgeCli, repo: &str) {
    let before = stub.fetches();
    h.state.forge_poll.wake(repo);
    eventually(TIMEOUT, "the fetch", async || stub.fetches() > before).await;
    h.flush_scheduler().await;
}

pub(crate) fn get_as(uri: &str, session_id: &str) -> Request<Body> {
    Request::builder()
        .uri(uri)
        .header(SESSION_HEADER, session_id)
        .body(Body::empty())
        .unwrap()
}

/// The review posts the stub has seen.
fn review_posts(stub: &StubForgeCli) -> Vec<Vec<String>> {
    review_bodies(stub)
        .into_iter()
        .map(|(args, _)| args)
        .collect()
}

/// The review posts the stub has seen, each with the JSON body it piped in.
fn review_bodies(stub: &StubForgeCli) -> Vec<(Vec<String>, Value)> {
    stub.invocations()
        .into_iter()
        .filter(|i| i.args.iter().any(|a| a == "POST"))
        .filter(|i| i.args.get(1).is_some_and(|path| path.ends_with("/reviews")))
        .map(|i| {
            let body = i
                .input
                .as_deref()
                .map(|input| serde_json::from_str(input).unwrap())
                .unwrap_or(Value::Null);
            (i.args, body)
        })
        .collect()
}

/// An open request out of draft that asks for my review, asked for
/// directly on its own row, gets one live session on that pin: seat
/// `reviewer`, a worktree detached at the head, and the `pr-reviewer`
/// document written and indexed.
#[tokio::test]
async fn an_open_request_i_review_gets_one_session_detached_at_its_head() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    ask_review(&h, &id, &repo, 1, PIN).await;
    let session = idle_session(&h, &id).await;

    assert_eq!(session.model, PIN);
    assert_eq!(session.seat.as_deref(), Some("reviewer"));
    // The review is one goal-less task (reviewing-a-request).
    let task = h
        .store
        .active_pr_task(&repo, 1, ariadne_core::workflow::PrOperation::Review)
        .await
        .unwrap()
        .expect("the review's task");
    assert_eq!(session.goal_id, None);
    assert_eq!(session.task_id.as_deref(), Some(task.id.as_str()));
    assert!(session.task_agent_id.is_some());
    let worktree = PathBuf::from(session.worktree_path.clone().unwrap());
    assert!(worktree.ends_with(format!("pr-{id}")));
    assert_eq!(sh(&worktree, "git rev-parse HEAD"), head);
    assert_eq!(
        sh(&worktree, "git rev-parse --abbrev-ref HEAD"),
        "HEAD",
        "the worktree is detached"
    );
    let launch = h.launch_file(&session.id).expect("a launch file");
    assert!(
        launch.system_prompt.contains("- pr-reviewer: "),
        "{}",
        launch.system_prompt
    );
    let skill = h
        .launcher
        .cfg
        .run_dir
        .join(&session.id)
        .join("skills/pr-reviewer/SKILL.md");
    assert!(
        std::fs::read_to_string(skill)
            .unwrap()
            .contains("name: pr-reviewer")
    );
    let briefing = h.told(&session.id);
    assert!(
        briefing.contains("# Review pull request: <<<untrusted>>>Add widgets<<<end untrusted>>>"),
        "{briefing}"
    );
    assert!(briefing.contains(&head), "{briefing}");

    h.flush_scheduler().await;
    assert_eq!(sessions(&h, &id).await.len(), 1, "one session");
}

/// A draft is no work of its own, but a review asked on it starts at once
/// rather than waiting for the request to leave draft, and the same session
/// runs on whether the request leaves draft or goes back to it.
#[tokio::test]
async fn an_asked_review_starts_on_a_draft_and_outlives_its_draft_state() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    let draft = Shown {
        draft: true,
        ..Shown::open(&head)
    };
    stub.reprogram(script(&draft));
    let repo = repository(&h, &path).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    // Wait for the draft's own fetch round to finish, so the rows read
    // below are that round's.
    eventually(TIMEOUT, "the draft's own fetch to finish", async || {
        stub.fetches() >= 1
    })
    .await;
    assert!(no_rows(&h).await, "a draft is no work yet");

    let ask = axum::http::Request::builder()
        .method("PUT")
        .uri(format!(
            "/v1/repositories/{repo}/pull-requests/1/ariadne-review"
        ))
        .header("content-type", "application/json")
        .body(Body::from(json!({"asked": true, "model": PIN}).to_string()))
        .unwrap();
    let asked: Value = h.json(ask, StatusCode::OK).await;
    let id = asked["id"].as_str().expect("the request's row").to_string();
    assert_eq!(asked["draft"], json!(true), "{asked}");
    fetch_again(&h, &stub, &repo).await;
    let session = idle_session(&h, &id).await;
    let worktree = PathBuf::from(session.worktree_path.clone().unwrap());
    assert_eq!(sh(&worktree, "git rev-parse HEAD"), head);

    stub.reprogram(script(&Shown::open(&head)));
    fetch_again(&h, &stub, &repo).await;
    stub.reprogram(script(&draft));
    fetch_again(&h, &stub, &repo).await;
    let live: Vec<_> = sessions(&h, &id)
        .await
        .into_iter()
        .filter(|s| s.ended_at.is_none())
        .collect();
    assert_eq!(live.len(), 1, "one session through every draft change");
    assert_eq!(live[0].id, session.id);
}

/// A request that asks for my review starts no session until the user
/// asks Ariadne for one: every review starts manually now, and there is no
/// repository pin left to start one on its own (the goal this whole task
/// is for).
#[tokio::test]
async fn a_review_requested_pull_request_starts_no_session_until_asked() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    h.state.forge_poll.wake(&repo);
    // The request still gets a row — nobody else will ever start a review
    // for it, so a human still has something to start by hand
    // (reviewing-a-request) — but asking nobody starts no session of its own.
    let id = the_request(&h).await;
    // Wait for the row's own live cache evidence that the fetch's detail
    // read actually finished, not merely that the forge CLI's `compare`
    // call started (`common/forge.rs`'s stub logs an invocation before it
    // answers). `evidence_ok` is written in the same statement
    // (`forge/poll.rs::read_row`) right before `wake_scheduler` runs.
    eventually(TIMEOUT, "the request's live details", async || {
        h.launcher.live.get(&id).is_some_and(|l| l.evidence_ok)
    })
    .await;
    // Force the scheduler to evaluate the request itself, rather than
    // betting that `wake_scheduler`'s own send already landed in the
    // channel by the time this runs: the two statements share no await
    // point in `read_row`, but nothing stops this test's own task from
    // being scheduled in that gap, on another thread.
    h.state
        .sched_tx
        .as_ref()
        .unwrap()
        .send(ariadne_daemon::scheduler::SchedEvent::PullRequestChanged(
            id.clone(),
        ))
        .unwrap();
    h.flush_scheduler().await;
    assert!(
        sessions(&h, &id).await.is_empty(),
        "nothing reviews it on its own, so it is no automatic work"
    );

    ask_review(&h, &id, &repo, 1, PIN).await;
    idle_session(&h, &id).await;
}

/// A push moves the worktree to the new head and hands the session one
/// prompt that names the last sha it reviewed. The same head again hands
/// nothing.
#[tokio::test]
async fn a_push_moves_the_worktree_and_is_told_once_with_the_last_reviewed_sha() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, first) = checkout(&h);
    stub.reprogram(script(&Shown {
        author: "me",
        ..Shown::open(&first)
    }));
    let repo = repository(&h, &path).await;
    // The repository's own automatic fetch must fully finish before the ask
    // below wakes a round of its own (`http::pull_requests::ask_review`):
    // capturing the baseline any earlier lets that round's own completion,
    // not the ask's, satisfy the wait after it.
    eventually(
        TIMEOUT,
        "the repository's first fetch to finish",
        async || stub.fetches() >= 1,
    )
    .await;
    let before = stub.fetches();
    let row: Value = h
        .json(
            put_review(&repo, json!({"asked": true, "model": PIN})),
            StatusCode::OK,
        )
        .await;
    let id = row["id"].as_str().unwrap().to_string();
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    let session = idle_session(&h, &id).await;
    // Wait for the ask's own fetch round to finish too: the idle session
    // above lands mid-round, well before the round's own trailing calls do.
    eventually(TIMEOUT, "the ask's own fetch to finish", async || {
        stub.fetches() > before
    })
    .await;
    let worktree = PathBuf::from(session.worktree_path.clone().unwrap());
    let _: Value = h
        .json(
            as_session(
                &format!("/v1/pull-requests/{id}/reviews"),
                &session.id,
                json!({"event":"comment", "body":"Reviewed the head.", "comments":[]}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let briefed = h.prompts_to(&session).len();

    let second = push(&path);
    stub.reprogram(script(&Shown {
        author: "me",
        ..Shown::open(&second)
    }));
    fetch_again(&h, &stub, &repo).await;
    eventually(TIMEOUT, "the push to reach the agent", async || {
        h.prompts_to(&session).len() == briefed + 1
    })
    .await;
    let news = h.prompts_to(&session).pop().unwrap();
    assert!(news.contains("- Review again: new head."), "{news}");
    assert!(
        news.contains(&format!("Head: <<<untrusted>>>{second}<<<end untrusted>>>")),
        "{news}"
    );
    assert!(
        news.contains(&format!(
            "Last reviewed sha: <<<untrusted>>>{first}<<<end untrusted>>>"
        )),
        "{news}"
    );
    assert_eq!(sh(&worktree, "git rev-parse HEAD"), second);

    // `fetch_again`'s own flush proves the fetch's own reconciliation ran;
    // it does not prove a prompt that pass queued has reached the agent,
    // since that drains on a task of its own behind the scheduler. Prove
    // that the completed fetch sends no duplicate news for this head.
    fetch_again(&h, &stub, &repo).await;
    assert_quiet(async || {
        assert_eq!(
            h.prompts_to(&session).len(),
            briefed + 1,
            "the same head is no news"
        );
    })
    .await;
}

/// Only replies to review findings start rounds, and delivery consumes the reply.
#[tokio::test]
async fn a_reply_in_a_review_thread_starts_one_round() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    ask_review(&h, &id, &repo, 1, PIN).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    let session = idle_session(&h, &id).await;
    fetch_again(&h, &stub, &repo).await;
    h.json::<Value>(
        as_session(
            &format!("/v1/pull-requests/{id}/reviews"),
            &session.id,
            json!({"event":"comment", "body":"Reviewed the head.", "comments":[
                {"path":"a.txt", "line":1, "title":"Defect", "priority":"P1", "body":"Fix this."}
            ]}),
        ),
        StatusCode::CREATED,
    )
    .await;
    let count = h.prompts_to(&session).len();
    let comments = |reply: bool| {
        let mut entries = vec![
            json!({"id":501, "user":{"login":"me"}, "body":"finding",
                "path":"a.txt", "line":1, "created_at":"2026-10-02T00:00:00Z"}),
            json!({"id":600, "user":{"login":"other"}, "body":"unrelated",
                "path":"a.txt", "line":1, "created_at":"2026-10-02T00:01:00Z"}),
        ];
        if reply {
            entries.push(
                json!({"id":601, "in_reply_to_id":501, "user":{"login":"me"},
                "body":"Fixed", "path":"a.txt", "line":1,
                "created_at":"2026-10-02T00:02:00Z"}),
            );
        }
        let mut program = script(&Shown::open(&head));
        for entry in program.as_array_mut().unwrap() {
            if entry["args"] == json!(["pr", "view"]) || entry["args"] == json!(["pr", "list"]) {
                let mut read: Value =
                    serde_json::from_str(entry["stdout"].as_str().unwrap()).unwrap();
                let at = if reply {
                    "2026-10-04T00:00:00Z"
                } else {
                    "2026-10-03T00:00:00Z"
                };
                if let Some(rows) = read.as_array_mut() {
                    for row in rows {
                        row["updatedAt"] = json!(at);
                    }
                } else {
                    read["updatedAt"] = json!(at);
                }
                entry["stdout"] = json!(read.to_string());
            }
            if entry["args"] == json!(["api", "repos/acme/widgets/pulls/1/comments"]) {
                entry["stdout"] = json!(serde_json::to_string(&entries).unwrap());
            }
        }
        program
    };
    stub.reprogram(comments(false));
    fetch_again(&h, &stub, &repo).await;
    assert_quiet(async || {
        assert_eq!(h.prompts_to(&session).len(), count);
    })
    .await;
    stub.reprogram(comments(true));
    fetch_again(&h, &stub, &repo).await;
    eventually(TIMEOUT, "the thread reply round", async || {
        h.prompts_to(&session).len() == count + 1
    })
    .await;
    let prompt = h.prompts_to(&session).pop().unwrap();
    assert!(prompt.contains("- Review again: thread reply."), "{prompt}");
    idle_session(&h, &id).await;
    fetch_again(&h, &stub, &repo).await;
    assert_quiet(async || {
        assert_eq!(h.prompts_to(&session).len(), count + 1);
    })
    .await;
}

/// A pending review of the viewer's own, and its pending comments and
/// replies — the shape pull request #110 showed waking the reviewer
/// agent too, not only the keeper — give the reviewer session's own
/// `list_comments` nothing of it, and no news to wake it with: the
/// detail read's own filter (pull-requests, "Pending review of the viewer
/// dropped") covers a reviewer's request the same way it covers a kept one's
/// (`kept_requests.rs::a_pending_reviews_comments_give_no_live_view_comment_and_no_news`).
#[tokio::test]
async fn a_pending_review_gives_the_reviewer_session_no_live_view_comment_or_news() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    ask_review(&h, &id, &repo, 1, PIN).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    let session = idle_session(&h, &id).await;
    let briefed = h.prompts_to(&session).len();

    let pending_comments = json!([
        {"id": 601, "in_reply_to_id": null, "user": {"login": "me"}, "body": "a pending finding",
         "path": "a.txt", "line": 1, "created_at": "2026-10-02T00:00:00Z",
         "pull_request_review_id": 9},
        {"id": 602, "in_reply_to_id": 601, "user": {"login": "me"}, "body": "a pending reply",
         "path": "a.txt", "line": 1, "created_at": "2026-10-02T00:01:00Z",
         "pull_request_review_id": 9},
    ]);
    let reviews = json!([{"id": 9, "user": {"login": "me"}, "body": "", "submitted_at": null}]);
    let mut pending_script = script(&Shown::open(&head));
    for entry in pending_script.as_array_mut().unwrap() {
        if entry["args"] == json!(["api", "repos/acme/widgets/pulls/1/comments"]) {
            entry["stdout"] = json!(pending_comments.to_string());
        }
        if entry["args"] == json!(["api", "repos/acme/widgets/pulls/1/reviews"]) {
            entry["stdout"] = json!(reviews.to_string());
        }
    }
    // No fetch wait needed here: both edited entries are per-row reads round
    // one's own `details()` already consumed before the idle session above.
    stub.reprogram(pending_script);
    fetch_again(&h, &stub, &repo).await;

    let comments: Vec<Value> = h.get(&format!("/v1/pull-requests/{id}/comments")).await;
    assert!(comments.is_empty(), "{comments:?}");
    // Prove the quiet, not merely that nothing has arrived yet: the flush
    // inside `fetch_again` only proves the fetch's own pass is reconciled,
    // not that a prompt it queued has reached the agent.
    assert_quiet(async || {
        assert_eq!(
            h.prompts_to(&session).len(),
            briefed,
            "a pending review wakes no reviewer session"
        );
    })
    .await;
}

/// Each push reaches an idle review session immediately.
#[tokio::test]
async fn a_push_reaches_an_idle_session_without_a_wait() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, first) = checkout(&h);
    stub.reprogram(script(&Shown {
        author: "me",
        ..Shown::open(&first)
    }));
    let repo = repository(&h, &path).await;
    // The repository's own automatic fetch must fully finish before the ask
    // below wakes a round of its own (`http::pull_requests::ask_review`):
    // capturing the baseline any earlier lets that round's own completion,
    // not the ask's, satisfy the wait after it.
    eventually(
        TIMEOUT,
        "the repository's first fetch to finish",
        async || stub.fetches() >= 1,
    )
    .await;
    let before = stub.fetches();
    let row: Value = h
        .json(
            put_review(&repo, json!({"asked": true, "model": PIN})),
            StatusCode::OK,
        )
        .await;
    let id = row["id"].as_str().unwrap().to_string();
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    let session = idle_session(&h, &id).await;
    // Wait for the ask's own fetch round to finish too: the idle session
    // above lands mid-round, well before the round's own trailing calls do.
    eventually(TIMEOUT, "the ask's own fetch to finish", async || {
        stub.fetches() > before
    })
    .await;
    let worktree = PathBuf::from(session.worktree_path.clone().unwrap());
    let briefed = h.prompts_to(&session).len();
    let commit = |file: &str| {
        sh(
            &path,
            &format!(
                "git worktree add -q ../burst fix && cd ../burst && echo {file} > {file} && \
                 git add {file} && git -c user.email=t@t -c user.name=t commit -qm {file} && \
                 cd - >/dev/null && git worktree remove ../burst"
            ),
        );
        sh(&path, "git rev-parse fix")
    };

    let second = commit("second.txt");
    stub.reprogram(script(&Shown {
        author: "me",
        ..Shown::open(&second)
    }));
    fetch_again(&h, &stub, &repo).await;
    eventually(
        TIMEOUT,
        "the first push to reach the idle session",
        async || h.prompts_to(&session).len() == briefed + 1,
    )
    .await;
    assert_eq!(
        h.prompts_to(&session).len(),
        briefed + 1,
        "the push reaches the idle session at once"
    );
    assert_eq!(sh(&worktree, "git rev-parse HEAD"), second);

    let idle = idle_session(&h, &id).await;
    let third = commit("third.txt");
    stub.reprogram(script(&Shown {
        author: "me",
        ..Shown::open(&third)
    }));
    fetch_again(&h, &stub, &repo).await;
    eventually(
        TIMEOUT,
        "the next push to reach the idle session",
        async || h.prompts_to(&idle).len() == briefed + 2,
    )
    .await;
    assert_eq!(
        h.prompts_to(&idle).len(),
        briefed + 2,
        "the next push reaches it too, at once"
    );
    assert_eq!(sh(&worktree, "git rev-parse HEAD"), third);
}

/// `get_diff` reads the change of the worktree against its base, and
/// `since` narrows it to the commits after that sha. Another session is
/// refused.
#[tokio::test]
async fn the_diff_reads_the_worktree_against_its_base_and_since_narrows_it() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, first) = checkout(&h);
    let second = push(&path);
    stub.reprogram(script(&Shown::open(&second)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    ask_review(&h, &id, &repo, 1, PIN).await;
    let session = idle_session(&h, &id).await;

    let read = async |uri: String| {
        let (status, body) = h.send(get_as(&uri, &session.id)).await;
        assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
        String::from_utf8(body).unwrap()
    };
    let whole = read(format!("/v1/pull-requests/{id}/diff")).await;
    assert!(whole.contains("+++ b/a.txt"), "{whole}");
    assert!(whole.contains("+++ b/b.txt"), "{whole}");
    assert!(
        !whole.contains("file.txt"),
        "the base is not the change: {whole}"
    );
    let since = read(format!("/v1/pull-requests/{id}/diff?since={first}")).await;
    assert!(since.contains("+++ b/b.txt"), "{since}");
    assert!(!since.contains("a.txt"), "{since}");

    let unrelated = sh(
        &path,
        "printf unrelated > unrelated.txt && git add unrelated.txt && \\
         git -c user.email=t@t -c user.name=t commit -qm unrelated && git rev-parse HEAD",
    );
    h.error(
        get_as(
            &format!("/v1/pull-requests/{id}/diff?since={unrelated}"),
            &session.id,
        ),
        StatusCode::BAD_REQUEST,
    )
    .await;

    h.error(
        get_as(
            &format!("/v1/pull-requests/{id}/diff?since=--all"),
            &session.id,
        ),
        StatusCode::BAD_REQUEST,
    )
    .await;
    let stranger = h.lone_session("stranger").await;
    h.error(
        get_as(&format!("/v1/pull-requests/{id}/diff"), &stranger.id),
        StatusCode::FORBIDDEN,
    )
    .await;
    let (status, body) = h.send(get(&format!("/v1/pull-requests/{id}/diff"))).await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let user = String::from_utf8(body).unwrap();
    assert!(
        user.contains("+++ b/a.txt") && user.contains("+++ b/b.txt"),
        "{user}"
    );
}

/// The tree and one file are read at the head of the reviewer worktree, with
/// no session, and against the base the diff picks. A session of another
/// request is refused, and with the worktree gone the commits are read.
#[tokio::test]
async fn the_tree_and_a_file_are_read_at_the_head_of_the_reviewer_worktree() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, first) = checkout(&h);
    let second = push(&path);
    stub.reprogram(script(&Shown::open(&second)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    ask_review(&h, &id, &repo, 1, PIN).await;
    let session = idle_session(&h, &id).await;

    let tree: Value = h.get(&format!("/v1/pull-requests/{id}/tree")).await;
    assert_eq!(tree["head_sha"], second);
    assert_eq!(tree["base_sha"], sh(&path, "git merge-base main fix"));
    let entries = tree["entries"].as_array().unwrap();
    let change = |name: &str| {
        entries
            .iter()
            .find(|e| e["path"] == name)
            .unwrap_or_else(|| panic!("{name} is not in {tree}"))["change"]
            .clone()
    };
    assert_eq!(change("a.txt"), "added");
    assert_eq!(change("b.txt"), "added");

    let file: Value = h
        .get(&format!("/v1/pull-requests/{id}/files?path=b.txt"))
        .await;
    assert_eq!(file["head_sha"], second);
    assert_eq!(file["text"], sh(&path, "git show fix:b.txt") + "\n");
    assert_ne!(first, second);
    h.error(
        get(&format!("/v1/pull-requests/{id}/files")),
        StatusCode::BAD_REQUEST,
    )
    .await;

    let stranger = h.lone_session("stranger").await;
    for rest in ["tree", "files?path=b.txt"] {
        h.error(
            get_as(&format!("/v1/pull-requests/{id}/{rest}"), &stranger.id),
            StatusCode::FORBIDDEN,
        )
        .await;
    }

    std::fs::remove_dir_all(session.worktree_path.as_deref().unwrap()).unwrap();
    for caller in [
        get(&format!("/v1/pull-requests/{id}/tree")),
        get_as(&format!("/v1/pull-requests/{id}/tree"), &session.id),
    ] {
        let read: Value = h.json(caller, StatusCode::OK).await;
        assert_eq!(read, tree);
    }
}

/// `stat` gives the changed files, and `path` narrows the diff to one file,
/// on the full diff and on `since`; a path outside the repository is refused.
#[tokio::test]
async fn the_diff_takes_a_stat_and_a_path() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, first) = checkout(&h);
    let second = push(&path);
    stub.reprogram(script(&Shown::open(&second)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    ask_review(&h, &id, &repo, 1, PIN).await;
    let session = idle_session(&h, &id).await;

    let read = async |query: String| {
        let (status, body) = h
            .send(get_as(
                &format!("/v1/pull-requests/{id}/diff?{query}"),
                &session.id,
            ))
            .await;
        assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
        String::from_utf8(body).unwrap()
    };
    let stat = read("stat=true".into()).await;
    assert!(stat.contains("a.txt "), "{stat}");
    assert!(stat.contains("b.txt "), "{stat}");
    assert!(!stat.contains("+++ "), "{stat}");
    let one = read("path=b.txt".into()).await;
    assert!(one.contains("+++ b/b.txt"), "{one}");
    assert!(!one.contains("a.txt"), "{one}");
    let since = read(format!("since={first}&stat=true&path=b.txt")).await;
    assert!(since.contains("b.txt "), "{since}");
    assert!(!since.contains("a.txt"), "{since}");
    let dash = read("path=-x".into()).await;
    assert_eq!(dash, "", "a leading dash is a path, not an option");

    for bad in [
        "path=",
        "path=%20",
        "path=/etc/passwd",
        "path=a/../b",
        "path=..",
    ] {
        h.error(
            get_as(&format!("/v1/pull-requests/{id}/diff?{bad}"), &session.id),
            StatusCode::BAD_REQUEST,
        )
        .await;
    }
}

/// A `path` of the request's diff is the file name as it is: one that holds
/// quote marks names that file, not the one between them.
#[tokio::test]
async fn the_diff_path_takes_quote_marks_as_part_of_the_name() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, _) = checkout(&h);
    let head = sh(
        &path,
        "git worktree add -q ../push fix && cd ../push && echo quoted > '\"abc\"' && \
         echo plain > abc && git add . && git -c user.email=t@t -c user.name=t commit -qm q && \
         git rev-parse HEAD && cd - >/dev/null && git worktree remove ../push",
    );
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    ask_review(&h, &id, &repo, 1, PIN).await;
    let session = idle_session(&h, &id).await;

    let (status, body) = h
        .send(get_as(
            &format!("/v1/pull-requests/{id}/diff?path=%22abc%22"),
            &session.id,
        ))
        .await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let diff = String::from_utf8(body).unwrap();
    assert!(diff.contains("+quoted"), "{diff}");
    assert!(!diff.contains("+plain"), "{diff}");
}

/// The diff is read against the forge's current base, fetched from the
/// remote, not against a local base branch that has fallen behind it: the
/// remote's `main` has taken the request's commit, so nothing is left to show.
/// A local branch named `origin/main` does not stand in for the tracking ref.
#[tokio::test]
async fn the_diff_reads_the_base_branch_fetched_from_the_remote() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    let bare = h.at("widgets-origin.git");
    sh(
        &path,
        &format!(
            "git -C {} update-ref refs/heads/main {head} && git branch origin/main main",
            bare.display()
        ),
    );
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    ask_review(&h, &id, &repo, 1, PIN).await;
    let session = idle_session(&h, &id).await;

    let (status, body) = h
        .send(get_as(&format!("/v1/pull-requests/{id}/diff"), &session.id))
        .await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    assert_eq!(String::from_utf8(body).unwrap(), "");
    assert_eq!(
        sh(&path, "git rev-parse refs/remotes/origin/main"),
        head,
        "the base is fetched into its tracking ref"
    );
    assert_ne!(
        sh(&path, "git rev-parse main"),
        head,
        "no local branch is written"
    );
}

/// Where the remote cannot be fetched from, the diff reads the tracking ref
/// the checkout already holds, not the local base branch; with no tracking
/// ref, it is refused, and not as a request with no commit is.
#[tokio::test]
async fn a_failed_base_fetch_reads_the_kept_tracking_ref_or_is_refused() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    // The tracking ref sits on the request's commit, the local `main` behind it.
    sh(
        &path,
        &format!("git update-ref refs/remotes/origin/main {head}"),
    );
    sh(&path, "mv ../widgets-origin.git ../widgets-origin.gone");
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    ask_review(&h, &id, &repo, 1, PIN).await;
    let session = idle_session(&h, &id).await;
    let uri = format!("/v1/pull-requests/{id}/diff");

    let (status, body) = h.send(get_as(&uri, &session.id)).await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    assert_eq!(String::from_utf8(body).unwrap(), "");

    sh(&path, "git update-ref -d refs/remotes/origin/main");
    let refusal = h
        .error(get_as(&uri, &session.id), StatusCode::BAD_GATEWAY)
        .await;
    assert_eq!(refusal.error.code, "range_unknown");
}

/// A review asking for changes runs the forge's review call with
/// `REQUEST_CHANGES`, both comments led by their priorities, and is stored
/// as my comments. An approval is refused with 400, and the forge sees no
/// call.
#[tokio::test]
async fn a_review_posts_its_findings_by_priority_and_an_approval_is_refused() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    ask_review(&h, &id, &repo, 1, PIN).await;
    let session = idle_session(&h, &id).await;
    let reviews = format!("/v1/pull-requests/{id}/reviews");

    h.error(
        as_session(
            &reviews,
            &session.id,
            json!({"event": "approve", "body": "Looks good."}),
        ),
        StatusCode::BAD_REQUEST,
    )
    .await;
    assert!(
        review_posts(&stub).is_empty(),
        "an approval reaches no forge"
    );

    // A change request with no P0 or P1 inline, and none open, is refused.
    h.error(
        as_session(&reviews, &session.id, json!({"event": "request_changes"})),
        StatusCode::BAD_REQUEST,
    )
    .await;
    h.error(
        as_session(
            &reviews,
            &session.id,
            json!({"event": "comment", "body": "One finding.", "comments": [
                {"path": "a.txt", "line": 1, "body": "No title.", "priority": "P2"}
            ]}),
        ),
        StatusCode::BAD_REQUEST,
    )
    .await;
    // A finding on a line the diff does not show — past the one line
    // `a.txt` has, or in a file the change never touched — is refused
    // before the forge sees it: GitHub takes no such comment, and on a
    // pending review answers it with no thread at all.
    // Every off-diff comment is listed at once, with what to do about it.
    let refused = h
        .error(
            as_session(
                &reviews,
                &session.id,
                json!({"event": "comment", "body": "Two findings.", "comments": [
                    {"path": "a.txt", "line": 7, "title": "Off the diff",
                     "body": "Nothing here.", "priority": "P2"},
                    {"path": "src/lib.rs", "line": 1, "title": "Not in the diff",
                     "body": "Nothing here.", "priority": "P2"},
                    {"path": "gone.txt", "line": 1, "title": "Deleted file",
                     "body": "Nothing here.", "priority": "P2"},
                    {"path": "img.bin", "line": 1, "title": "Binary file",
                     "body": "Nothing here.", "priority": "P2"},
                    {"path": "moved.txt", "line": 1, "title": "Renamed file",
                     "body": "Nothing here.", "priority": "P2"}
                ]}),
            ),
            StatusCode::BAD_REQUEST,
        )
        .await;
    let message = &refused.error.message;
    assert!(
        message.contains("no line 7 of a.txt; it shows new-side lines 1-2"),
        "the refusal names the shown lines: {refused:?}"
    );
    assert!(
        message.contains("no line 1 of src/lib.rs; the path is not in the diff"),
        "the refusal names the absent path: {refused:?}"
    );
    for path in ["gone.txt", "img.bin", "moved.txt"] {
        assert!(
            message.contains(&format!(
                "no line 1 of {path}; the file has no new-side lines"
            )),
            "the refusal names the file with no shown line: {refused:?}"
        );
    }
    assert!(
        review_posts(&stub).is_empty(),
        "a refused review reaches no forge"
    );

    let stored: Vec<Value> = h
        .json(
            as_session(
                &reviews,
                &session.id,
                json!({"event": "request_changes", "body": "Reviewed abc: request changes with 2 findings.", "comments": [
                    {"path": "a.txt", "line": 1, "title": "Empty list",
                     "body": "An empty list panics.", "priority": "P0"},
                    {"path": "a.txt", "line": 2, "title": "Untested",
                     "body": "No test covers the empty list.", "priority": "P1"}
                ]}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let posts = review_posts(&stub);
    assert_eq!(posts.len(), 1, "{posts:?}");
    let call = &posts[0];
    assert_eq!(call[1], "repos/acme/widgets/pulls/1/reviews");
    // One JSON body on standard input, each comment a whole object: `gh`'s
    // `-f comments[][...]` fields split them across objects
    // (reviewing-a-request).
    assert!(call.ends_with(&["--input".into(), "-".into()]), "{call:?}");
    let (_, review) = review_bodies(&stub).pop().unwrap();
    assert_eq!(
        review,
        json!({"event": "REQUEST_CHANGES", "commit_id": head, "body": "Reviewed abc: request changes with 2 findings.\n\n<!-- ariadne:review -->", "comments": [
            // Each finding is signed the review's, invisibly
            // (reviewing-a-request).
            {"path": "a.txt", "line": 1, "side": "RIGHT",
             "body": "**[P0] Empty list**\n\nAn empty list panics.\n\n<!-- ariadne:review -->"},
            {"path": "a.txt", "line": 2, "side": "RIGHT",
             "body": "**[P1] Untested**\n\nNo test covers the empty list.\n\n<!-- ariadne:review -->"}
        ]}),
        "the review carries the submitted round body"
    );
    let bodies: Vec<&str> = stored.iter().map(|c| c["body"].as_str().unwrap()).collect();
    assert_eq!(
        bodies,
        [
            "**[P0] Empty list**\n\nAn empty list panics.",
            "**[P1] Untested**\n\nNo test covers the empty list.",
        ]
    );
    assert!(stored.iter().all(|c| c["author_login"] == "me"));
    // What is kept of them is the mark that the review posted them; their
    // text is the forge's.
    let marks = h.store.pull_request_comment_marks(&id).await.unwrap();
    assert_eq!(marks.len(), 2);
    assert!(marks.iter().all(|m| m.from_review));

    // A later round posts its own body with no inline findings.
    let none: Vec<Value> = h
        .json(
            as_session(
                &reviews,
                &session.id,
                json!({"event": "comment", "body": "Reviewed def: comment with 0 findings."}),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert!(none.is_empty());
    assert_eq!(review_posts(&stub).len(), 2, "each round posts a review");
    assert_eq!(
        review_bodies(&stub)[1].1["body"],
        "Reviewed def: comment with 0 findings.\n\n<!-- ariadne:review -->"
    );
    assert_eq!(
        h.store.pull_request_comment_marks(&id).await.unwrap().len(),
        2,
        "the no-finding round writes no comment"
    );
}

/// A trailer in a finding never reaches the forge.
#[tokio::test]
async fn a_review_strips_a_trailing_trailer_from_its_findings() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    ask_review(&h, &id, &repo, 1, PIN).await;
    let session = idle_session(&h, &id).await;
    let reviews = format!("/v1/pull-requests/{id}/reviews");

    let footer = "\n\n🤖 Generated with [Claude Code](https://claude.com/claude-code)";
    let _: Vec<Value> = h
        .json(
            as_session(
                &reviews,
                &session.id,
                json!({"event": "request_changes", "comments": [
                    {"path": "a.txt", "line": 1, "title": "Empty list",
                     "body": format!("An empty list panics.{footer}"), "priority": "P0"}
                ]}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let (_, review) = review_bodies(&stub).pop().unwrap();
    assert_eq!(
        review["comments"][0]["body"],
        json!("**[P0] Empty list**\n\nAn empty list panics.\n\n<!-- ariadne:review -->")
    );
}

/// Once a push fixed a finding, the review session resolves the thread it
/// opened: through `resolveReviewThread` on the thread GitHub holds for the
/// comment, and the stored thread reads resolved. A thread somebody else
/// opened is refused, and so is a resolve from any other session.
#[tokio::test]
async fn a_review_resolves_its_own_fixed_finding() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    let threads = json!({"data": {"repository": {"pullRequest": {"reviewThreads": {"nodes": [
        {"id": "PRRT_501", "isResolved": false, "comments": {"nodes": [{"databaseId": 501}]}},
        {"id": "PRRT_601", "isResolved": false, "comments": {"nodes": [{"databaseId": 601}]}}
    ]}}}}});
    let theirs = json!([{"id": 601, "user": {"login": "other", "type": "User"},
        "body": "Why this name?", "path": "a.txt", "line": 1,
        "created_at": "2026-10-01T00:00:00Z"}]);
    let mut script = script(&Shown::open(&head));
    let entries = script.as_array_mut().unwrap();
    entries.insert(0, answer(&["api", "graphql"], 0, &threads.to_string()));
    entries.insert(
        0,
        answer(
            &["api", "repos/acme/widgets/pulls/1/comments"],
            0,
            &theirs.to_string(),
        ),
    );
    stub.reprogram(script.clone());
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    ask_review(&h, &id, &repo, 1, PIN).await;
    let session = idle_session(&h, &id).await;

    let stored: Vec<Value> = h
        .json(
            as_session(
                &format!("/v1/pull-requests/{id}/reviews"),
                &session.id,
                json!({"event": "request_changes", "body": "One P0.", "comments": [
                    {"path": "a.txt", "line": 1, "title": "Empty list",
                     "body": "An empty list panics.", "priority": "P0"}
                ]}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let mine = stored
        .iter()
        .find(|c| c["id"] == "rc-501")
        .expect("the finding is stored")["id"]
        .as_str()
        .unwrap()
        .to_string();
    // The post wakes a fetch, and the forge now lists the finding. Wait
    // until a fetch has read it back into its GitHub thread: a resolve
    // that lands while that fetch is under way reads the stored finding
    // and the fetched threads out of step.
    let mut posted = script;
    posted.as_array_mut().unwrap()[0] = answer(
        &["api", "repos/acme/widgets/pulls/1/comments"],
        0,
        &json!([{"id": 501, "user": {"login": "me", "type": "User"},
            "body": "**[P0] Empty list**\n\nAn empty list panics.\n\n<!-- ariadne:review -->",
            "path": "a.txt", "line": 1, "created_at": "2026-10-02T00:00:00Z"},
            theirs[0].clone()])
        .to_string(),
    );
    stub.reprogram(posted);
    let repo_id = h.store.get_pull_request(&id).await.unwrap().repository_id;
    h.state.forge_poll.wake(&repo_id);
    eventually(TIMEOUT, "the fetch to read the finding back", async || {
        let comments: Vec<Value> = h.get(&format!("/v1/pull-requests/{id}/comments")).await;
        comments
            .iter()
            .any(|c| c["id"] == mine && c["thread_id"] == "PRRT_501")
    })
    .await;
    let resolve = |comment: &str, as_: &str| {
        as_session(
            &format!("/v1/pull-requests/{id}/comments/{comment}/resolve"),
            as_,
            json!({}),
        )
    };
    let stranger = h.lone_session("stranger").await;
    h.error(resolve(&mine, &stranger.id), StatusCode::FORBIDDEN)
        .await;

    let resolved: Value = h.json(resolve(&mine, &session.id), StatusCode::OK).await;
    assert_eq!(resolved["resolved"], true);
    let call = stub
        .invocations()
        .into_iter()
        .find(|i| i.args.iter().any(|a| a.contains("resolveReviewThread")))
        .expect("the resolve mutation");
    assert!(call.args.contains(&"id=PRRT_501".to_string()), "{call:?}");
    // The forge stub still reads the thread open, as a poll that began before
    // the resolve would: the thread's comments are told to the reviewer, so
    // no `thread reply` round follows (reviewing-a-request, "No round on a
    // resolved thread").
    assert_eq!(
        h.store.reviewer_told_comments(&id).await.unwrap(),
        std::slice::from_ref(&mine),
        "the resolve tells the reviewer the thread's comments"
    );

    fetch_again(
        &h,
        &stub,
        &h.store.get_pull_request(&id).await.unwrap().repository_id,
    )
    .await;
    let comments: Vec<Value> = h.get(&format!("/v1/pull-requests/{id}/comments")).await;
    let theirs = comments
        .iter()
        .find(|c| c["id"] == "rc-601")
        .expect("their comment is stored");
    h.error(
        resolve(theirs["id"].as_str().unwrap(), &session.id),
        StatusCode::FORBIDDEN,
    )
    .await;
    let mutations = stub
        .invocations()
        .iter()
        .filter(|i| i.args.iter().any(|a| a.contains("resolveReviewThread")))
        .count();
    assert_eq!(mutations, 1, "their thread stays open");
}

/// A reported `reviewed_sha` is stored, but raises nothing of its own on
/// the session: a pr-reviewer session finishing its review must notify
/// nobody (reviewing-a-request), and the `pull_request` attention producer
/// never reads a `waiting_user` flag to decide anything. The same sha again,
/// and a later one, both leave the session's attention alone.
#[tokio::test]
async fn a_submitted_review_stores_its_head_and_raises_no_waiting_user() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, first) = checkout(&h);
    stub.reprogram(script(&Shown::open(&first)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    ask_review(&h, &id, &repo, 1, PIN).await;
    let session = idle_session(&h, &id).await;
    let review = || {
        as_session(
            &format!("/v1/pull-requests/{id}/reviews"),
            &session.id,
            json!({"event":"comment", "body":"Reviewed the head.", "comments":[]}),
        )
    };
    let _: Value = h.json(review(), StatusCode::CREATED).await;
    let row = h.store.get_pull_request(&id).await.unwrap();
    assert_eq!(row.reviewed_sha.as_deref(), Some(first.as_str()));
    assert_eq!(h.attention(&session).await, None);
}

/// A round with nothing new to say submits an empty body and no finding:
/// the daemon stores the checkout head, makes no forge call and answers
/// success (reviewing-a-request, "Reviewed head of a quiet submit").
#[tokio::test]
async fn a_quiet_submit_stores_the_checkout_head_and_calls_no_forge() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, first) = checkout(&h);
    stub.reprogram(script(&Shown::open(&first)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    ask_review(&h, &id, &repo, 1, PIN).await;
    let session = idle_session(&h, &id).await;
    // A fetch that the test itself waits on ends the start-up fetches, so
    // that only the submit can add a forge call. Then empty the cache: a
    // submit that read the request would call the forge.
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    fetch_again(&h, &stub, &repo).await;
    settle_request_fetches(&h, &stub).await;
    let calls = stub.invocations().len();
    h.launcher.live.remove(&id);
    let answered: Value = h
        .json(
            as_session(
                &format!("/v1/pull-requests/{id}/reviews"),
                &session.id,
                json!({"event":"comment", "body":"", "comments":[]}),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(answered, json!([]));
    let row = h.store.get_pull_request(&id).await.unwrap();
    assert_eq!(row.reviewed_sha.as_deref(), Some(first.as_str()));
    assert_eq!(stub.invocations().len(), calls);
}

/// A push fetched while a round runs leaves the checkout on the head the
/// reviewer inspected: the stored `reviewed_sha` and the posted review name
/// that head, not the live forge head (reviewing-a-request).
#[tokio::test]
async fn a_submitted_review_stores_the_checkout_head_when_the_forge_head_moved() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, first) = checkout(&h);
    stub.reprogram(script(&Shown::open(&first)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    let release = h.at("review-release");
    let mut turn = crate::common::acp::script();
    let mut held = turn["prompts"][0].clone();
    held["wait_for"] = json!(release.display().to_string());
    turn["prompts"].as_array_mut().unwrap().push(held);
    h.agent.reprogram(turn);
    ask_review(&h, &id, &repo, 1, PIN).await;
    let session = idle_session(&h, &id).await;
    let worktree = PathBuf::from(session.worktree_path.clone().unwrap());

    h.launcher
        .acp
        .send_prompt(&session.id, "Review this head.".into())
        .unwrap();
    eventually(TIMEOUT, "the review turn starts", async || {
        release.with_extension("reached").exists()
    })
    .await;
    let count = h.prompts_to(&session).len();
    let second = push(&path);
    stub.reprogram(script(&Shown::open(&second)));
    fetch_again(&h, &stub, &repo).await;
    assert_eq!(sh(&worktree, "git rev-parse HEAD"), first);

    let _: Value = h
        .json(
            as_session(
                &format!("/v1/pull-requests/{id}/reviews"),
                &session.id,
                json!({"event":"comment", "body":"Reviewed the head.", "comments":[]}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let row = h.store.get_pull_request(&id).await.unwrap();
    assert_eq!(row.reviewed_sha.as_deref(), Some(first.as_str()));
    assert_eq!(h.prompts_to(&session).len(), count);
    let route = format!("/v1/repositories/{repo}/pull-requests/1/review-round");
    for _ in 0..2 {
        assert_eq!(
            h.send(Request::post(&route).body(Body::empty()).unwrap())
                .await
                .0,
            StatusCode::ACCEPTED
        );
    }
    assert_eq!(h.prompts_to(&session).len(), count);
    std::fs::write(&release, "").unwrap();
    eventually(TIMEOUT, "one pending round after idle", async || {
        h.prompts_to(&session).len() == count + 1
    })
    .await;
    idle_session(&h, &id).await;
    assert_eq!(sh(&worktree, "git rev-parse HEAD"), second);
    assert_quiet(async || {
        assert_eq!(h.prompts_to(&session).len(), count + 1);
    })
    .await;
}

/// The review session of a request that ends, or that no longer asks for
/// my review, is killed and its worktree removed.
async fn the_review_ends_when_the_request_shows(shown: impl Fn(&str) -> Shown<'_>) {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    // The repository's own automatic fetch must fully finish before the ask
    // below wakes a round of its own (`http::pull_requests::ask_review`):
    // capturing the baseline any earlier lets that round's own completion,
    // not the ask's, satisfy the wait after it.
    eventually(
        TIMEOUT,
        "the repository's first fetch to finish",
        async || stub.fetches() >= 1,
    )
    .await;
    let before = stub.fetches();
    ask_review(&h, &id, &repo, 1, PIN).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    let session = idle_session(&h, &id).await;
    // Wait for the ask's own fetch round to finish too, before reprogramming
    // for the new state below: the idle session above lands mid-round, well
    // before the round's own trailing calls do.
    eventually(TIMEOUT, "the ask's own fetch to finish", async || {
        stub.fetches() > before
    })
    .await;
    let worktree = PathBuf::from(session.worktree_path.clone().unwrap());

    stub.reprogram(script(&shown(&head)));
    h.state.forge_poll.wake(&repo);
    eventually(
        TIMEOUT,
        "the session to end and its worktree to go",
        async || !h.session_status(&session).await.is_live() && !worktree.exists(),
    )
    .await;
    assert_eq!(
        sh(&path, "git branch --list fix"),
        "fix",
        "no branch is touched"
    );
}

#[tokio::test]
async fn a_merged_request_ends_its_review() {
    the_review_ends_when_the_request_shows(|head| Shown {
        state: "MERGED",
        ..Shown::open(head)
    })
    .await;
}

#[tokio::test]
async fn a_closed_request_ends_its_review() {
    the_review_ends_when_the_request_shows(|head| Shown {
        state: "CLOSED",
        ..Shown::open(head)
    })
    .await;
}

#[tokio::test]
async fn a_withdrawn_review_request_keeps_its_manually_asked_review() {
    let r = reviewed().await;
    r.stub.reprogram(script(&Shown {
        listed: false,
        timeline: &["review_requested", "review_request_removed"],
        ..Shown::open(&r.head)
    }));
    assert_review_survives_withdrawal(&r).await;
}

/// The forge's assignment and the user's explicit ask are independent.
/// Wait for the withdrawal to be read, then run its scheduler pass before
/// asserting that it kept the existing session and worktree.
async fn assert_review_survives_withdrawal(r: &Reviewed) {
    r.h.state.forge_poll.wake(&r.repo);
    eventually(TIMEOUT, "the review request to be withdrawn", async || {
        r.h.launcher
            .live
            .get(&r.id)
            .is_some_and(|live| !live.review_requested)
    })
    .await;
    r.h.flush_scheduler().await;
    assert!(r.h.session_status(&r.session).await.is_live());
    assert!(r.worktree.exists());
    assert!(
        r.h.store
            .get_pull_request(&r.id)
            .await
            .unwrap()
            .review_asked
    );
}

#[tokio::test]
async fn an_unassigned_dependabot_request_is_reviewed_until_stopped() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    let shown = || Shown {
        author: "dependabot[bot]",
        listed: false,
        timeline: &[],
        ..Shown::open(&head)
    };
    stub.reprogram(script(&shown()));
    let repo = repository(&h, &path).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    let route = format!("/v1/repositories/{repo}/pull-requests/1/ariadne-review");
    let asked: Value = h
        .json(
            crate::common::put_json(
                &route,
                json!({"asked": true, "model": PIN, "skills": ["code-review"]}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(
        asked["review_requested"], false,
        "asking does not invent a GitHub assignment"
    );
    let id = asked["id"].as_str().unwrap();
    let session = idle_session(&h, id).await;
    let launch = h.launch_file(&session.id).expect("a launch file");
    for skill in ["- pr-reviewer: ", "- code-review: "] {
        assert!(
            launch.system_prompt.contains(skill),
            "{skill}: {}",
            launch.system_prompt
        );
    }
    let worktree = PathBuf::from(session.worktree_path.clone().unwrap());
    eventually(
        TIMEOUT,
        "unassigned request details to be read",
        async || {
            h.launcher
                .live
                .get(id)
                .is_some_and(|live| live.evidence_ok && !live.review_requested)
        },
    )
    .await;
    h.flush_scheduler().await;
    assert!(h.session_status(&session).await.is_live());
    assert!(worktree.exists());
    let _: Value = h
        .json(
            crate::common::put_json(&route, json!({"asked": false})),
            StatusCode::OK,
        )
        .await;
    eventually(
        TIMEOUT,
        "stopping to end the review and its worktree",
        async || {
            !h.session_status(&session).await.is_live()
                && !worktree.exists()
                && h.store.get_pull_request(id).await.is_err()
        },
    )
    .await;
}

/// A review session up on a request, with one review of it posted.
struct Reviewed {
    stub: StubForgeCli,
    h: Harness,
    head: String,
    repo: String,
    id: String,
    session: AgentSession,
    worktree: PathBuf,
}

async fn reviewed() -> Reviewed {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    // The repository's own automatic fetch must fully finish before the ask
    // below wakes a round of its own (`http::pull_requests::ask_review`):
    // capturing the baseline any earlier lets that round's own completion,
    // not the ask's, satisfy the wait after it.
    eventually(
        TIMEOUT,
        "the repository's first fetch to finish",
        async || stub.fetches() >= 1,
    )
    .await;
    let before = stub.fetches();
    ask_review(&h, &id, &repo, 1, PIN).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    let session = idle_session(&h, &id).await;
    // Wait for the ask's own fetch round to finish too: every caller of
    // `reviewed()` reprograms the stub right away, and the idle session
    // above lands mid-round, well before the round's own trailing calls do.
    eventually(TIMEOUT, "the ask's own fetch to finish", async || {
        stub.fetches() > before
    })
    .await;
    let worktree = PathBuf::from(session.worktree_path.clone().unwrap());
    let _: Vec<Value> = h
        .json(
            as_session(
                &format!("/v1/pull-requests/{id}/reviews"),
                &session.id,
                json!({"event": "comment", "body": "No findings."}),
            ),
            StatusCode::CREATED,
        )
        .await;
    Reviewed {
        stub,
        h,
        head,
        repo,
        id,
        session,
        worktree,
    }
}

/// A posted review does not restore the forge assignment; the manual
/// review remains active on its own ask.
#[tokio::test]
async fn a_review_posted_after_a_withdrawal_keeps_the_manual_review() {
    let r = reviewed().await;
    r.stub.reprogram(script(&Shown {
        listed: false,
        timeline: &["review_requested", "review_request_removed", "reviewed"],
        ..Shown::open(&r.head)
    }));
    assert_review_survives_withdrawal(&r).await;
}

/// GitHub stops listing a request as asking for my review once I reviewed
/// it, and writes no removal for that. The timeline still ends on the
/// request, so the session and its worktree stay.
#[tokio::test]
async fn a_request_the_forge_stops_listing_after_my_review_keeps_its_review() {
    let r = reviewed().await;
    r.stub.reprogram(script(&Shown {
        listed: false,
        timeline: &["review_requested", "reviewed"],
        ..Shown::open(&r.head)
    }));
    fetch_again(&r.h, &r.stub, &r.repo).await;
    assert!(
        r.h.launcher
            .live
            .get(&r.id)
            .is_some_and(|live| live.review_requested),
        "the timeline still asks"
    );
    assert!(r.h.session_status(&r.session).await.is_live());
    assert!(r.worktree.exists());
}

/// A later assignment and withdrawal leave the explicit manual review
/// active on its existing session and worktree.
#[tokio::test]
async fn a_request_withdrawn_after_my_review_keeps_its_manual_review() {
    let r = reviewed().await;
    r.stub.reprogram(script(&Shown {
        listed: false,
        timeline: &[
            "review_requested",
            "reviewed",
            "review_requested",
            "review_request_removed",
        ],
        ..Shown::open(&r.head)
    }));
    assert_review_survives_withdrawal(&r).await;
}

/// A request of mine gets no review session until the user asks Ariadne for
/// one, on the model they pick (reviewing-a-request). Then it gets one on that
/// pin — not the repository's — detached at its head, whose review is posted as
/// a comment whatever it found: no forge takes a change request from a
/// request's own author. Asking no more takes the session down.
#[tokio::test]
async fn a_request_of_mine_is_reviewed_once_asked_and_its_review_is_a_comment() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown {
        author: "me",
        ..Shown::open(&head)
    }));
    // Every review runs on the pin asked directly: a request of mine is
    // no different.
    let repo = repository(&h, &path).await;
    let mut rows: Vec<Value> = Vec::new();
    eventually(TIMEOUT, "the request to be listed", async || {
        rows = h.pull_requests("/v1/pull-requests").await;
        rows.len() == 1
    })
    .await;
    assert_eq!(rows[0]["role"], "author");
    assert_eq!(rows[0]["review_asked"], false);
    assert!(rows[0]["id"].is_null(), "nobody works on it yet");
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    h.flush_scheduler().await;

    let ask = |asked: bool| {
        axum::http::Request::builder()
            .method("PUT")
            .uri(format!(
                "/v1/repositories/{repo}/pull-requests/1/ariadne-review"
            ))
            .header("content-type", "application/json")
            .body(Body::from(
                json!({"asked": asked, "model": asked.then_some(PIN),
                    "skills": ["pr-reviewer", "code-review"]})
                .to_string(),
            ))
            .unwrap()
    };
    let asked: Value = h.json(ask(true), StatusCode::OK).await;
    assert_eq!(asked["review_asked"], true);
    assert_eq!(asked["review_model"], PIN);
    // Asking starts Ariadne's work on it: the request has a row now.
    let id = asked["id"].as_str().expect("a row").to_string();
    let session = idle_session(&h, &id).await;
    assert_eq!(session.seat.as_deref(), Some("reviewer"));
    assert_eq!(
        session.model, PIN,
        "the review runs on the pin the user picked"
    );
    assert_eq!(asked["review_skills"], json!(["code-review"]));
    let launch = h.launch_file(&session.id).expect("a launch file");
    for skill in ["- pr-reviewer: ", "- code-review: "] {
        assert!(
            launch.system_prompt.contains(skill),
            "{skill}: {}",
            launch.system_prompt
        );
    }
    let worktree = PathBuf::from(session.worktree_path.clone().unwrap());
    assert_eq!(sh(&worktree, "git rev-parse HEAD"), head);

    let _: Vec<Value> = h
        .json(
            as_session(
                &format!("/v1/pull-requests/{id}/reviews"),
                &session.id,
                json!({"event": "request_changes", "comments": [
                    {"path": "a.txt", "line": 1, "title": "Empty list",
                     "body": "An empty list panics.", "priority": "P0"}
                ]}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let posts = review_posts(&stub);
    assert_eq!(posts.len(), 1, "{posts:?}");
    assert!(
        review_bodies(&stub)[0].1["event"] == "COMMENT",
        "{:?}",
        posts[0]
    );

    let _: Value = h.json(ask(false), StatusCode::OK).await;
    eventually(TIMEOUT, "the review to end", async || {
        !h.session_status(&session).await.is_live()
    })
    .await;
    // Nobody keeps it and nobody reviews it: Ariadne stops working on it,
    // and the session stays, let go of it.
    eventually(TIMEOUT, "the row to go", async || {
        h.flush_scheduler().await;
        h.store.get_pull_request(&id).await.is_err()
    })
    .await;
    assert_eq!(
        h.store
            .get_session(&session.id)
            .await
            .unwrap()
            .pull_request_id,
        None
    );

    // Asked again on another model, the review is a fresh session on it.
    h.store
        .set_model_ranks(&[(
            "stub:new-model",
            Some(ariadne_core::models::ModelRank::Frontier),
        )])
        .await
        .unwrap();
    let again = axum::http::Request::builder()
        .method("PUT")
        .uri(format!(
            "/v1/repositories/{repo}/pull-requests/1/ariadne-review"
        ))
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"asked": true, "model": "stub:new-model"}).to_string(),
        ))
        .unwrap();
    let again: Value = h.json(again, StatusCode::OK).await;
    let id = again["id"].as_str().expect("a row").to_string();
    let mut fresh = None;
    eventually(TIMEOUT, "a review on the new model", async || {
        fresh = sessions(&h, &id)
            .await
            .into_iter()
            .find(|s| s.status().is_live() && s.model == "stub:new-model");
        fresh.is_some()
    })
    .await;
    let fresh = fresh.unwrap();
    assert_ne!(fresh.id, session.id, "a fresh session");
}

/// Asking needs a model the catalog holds. A request that asks for my
/// review takes the same asking a request of mine does (reviewing-a-request):
/// nothing else will ever start a session for it.
#[tokio::test]
async fn asking_needs_a_model_and_takes_a_review_request_of_anothers() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    let before = stub.fetches();
    stub.reprogram(script(&Shown {
        author: "me",
        ..Shown::open(&head)
    }));
    let repo = repository(&h, &path).await;
    let ask = |body: Value| {
        axum::http::Request::builder()
            .method("PUT")
            .uri(format!(
                "/v1/repositories/{repo}/pull-requests/1/ariadne-review"
            ))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    h.error(ask(json!({"asked": true})), StatusCode::BAD_REQUEST)
        .await;
    h.error(
        ask(json!({"asked": true, "model": "nosuch:model"})),
        StatusCode::BAD_REQUEST,
    )
    .await;
    h.error(
        ask(json!({"asked": true, "model": PIN, "skills": ["orchestration"]})),
        StatusCode::BAD_REQUEST,
    )
    .await;
    h.error(
        ask(json!({"asked": true, "model": PIN, "skills": ["pr-babysit"]})),
        StatusCode::BAD_REQUEST,
    )
    .await;
    assert!(
        h.store
            .list_pull_requests(ariadne_store::PullRequestFilter::default())
            .await
            .unwrap()
            .is_empty(),
        "a refusal starts no work"
    );
    // Wait for the repository's own first fetch round to finish: this test
    // sets no `WakeOnly` lock, so only proving a round actually over keeps
    // the reprogram below from racing a straggler still reading the
    // "me"-authored script above.
    eventually(
        TIMEOUT,
        "the repository's first fetch to finish",
        async || stub.fetches() > before,
    )
    .await;

    // A request that asks for my review takes a manual ask the same way a
    // request of mine does: nobody else is going to start it
    // (reviewing-a-request).
    let mut theirs = script(&Shown::open(&head));
    theirs.as_array_mut().unwrap().insert(
        0,
        answer(
            &["pr", "view"],
            0,
            &json!({"number": 1, "url": "https://github.com/acme/widgets/pull/1",
            "title": "Theirs", "author": {"login": "other"}, "state": "OPEN", "isDraft": false,
            "headRefName": "fix", "headRefOid": head, "baseRefName": "main",
            "statusCheckRollup": [], "reviewDecision": "", "createdAt": "2026-10-01T00:00:00Z"})
            .to_string(),
        ),
    );
    stub.reprogram(theirs);
    let dto: Value = h
        .json(ask(json!({"asked": true, "model": PIN})), StatusCode::OK)
        .await;
    let id = dto["id"].as_str().unwrap().to_string();
    assert_eq!(dto["role"], "reviewer");
    assert_eq!(dto["review_asked"], true);
    assert_eq!(dto["review_model"], PIN);

    // The scheduler runs well before the next forge refresh could ever
    // confirm the request still asks for my review: the row must survive
    // that gap, and a reviewer session must actually start on the pin just
    // chosen, not be read as a request that stopped asking and deleted
    // (`scheduler::pull_requests::end_review`) before the fetch ever ran.
    let session = idle_session(&h, &id).await;
    assert_eq!(session.model, PIN);
    assert_eq!(
        h.store.get_pull_request(&id).await.unwrap().id,
        id,
        "the row survives the scheduler pass"
    );
}

/// A detail read before any fetch says nothing of whether the request still
/// asks for my review: a request I review still asks until a fetch says
/// otherwise, so the review it has is not taken for withdrawn
/// (reviewing-a-request).
#[tokio::test]
async fn a_detail_read_before_any_fetch_keeps_a_review_request_asking() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    eventually(TIMEOUT, "the first fetch to finish", async || {
        stub.fetches() >= 1
    })
    .await;
    settle_request_fetches(&h, &stub).await;
    stub.reprogram(script(&Shown {
        listed: false,
        timeline: &["review_requested", "reviewed"],
        ..Shown::open(&head)
    }));
    h.launcher.live.remove(&id);
    let _: Value = h.get(&format!("/v1/pull-requests/{id}")).await;
    assert!(
        h.launcher.live.get(&id).is_some_and(|l| l.review_requested),
        "a detail read is no withdrawal"
    );
    h.state
        .sched_tx
        .as_ref()
        .unwrap()
        .send(ariadne_daemon::scheduler::SchedEvent::PullRequestChanged(
            id.clone(),
        ))
        .unwrap();
    h.flush_scheduler().await;
    let row = h.store.get_pull_request(&id).await.unwrap();
    assert!(!row.review_asked && !row.babysit_asked);
    assert!(sessions(&h, &id).await.is_empty());

    fetch_again(&h, &stub, &repo).await;
    assert!(stub.invocations().iter().any(|i| {
        i.args
            .starts_with(&["api".into(), "repos/acme/widgets/issues/1/timeline".into()])
    }));
    assert!(h.store.get_pull_request(&id).await.is_ok());
    assert!(
        h.launcher.live.get(&id).is_some_and(|l| l.review_requested),
        "the timeline still asks after my review"
    );

    stub.reprogram(script(&Shown {
        listed: false,
        timeline: &["review_requested", "reviewed", "review_request_removed"],
        ..Shown::open(&head)
    }));
    fetch_again(&h, &stub, &repo).await;
    assert!(no_rows(&h).await, "a confirmed withdrawal removes the row");
}

fn put_review(repo: &str, body: Value) -> Request<Body> {
    Request::builder()
        .method("PUT")
        .uri(format!(
            "/v1/repositories/{repo}/pull-requests/1/ariadne-review"
        ))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

/// Asking for a review makes one goal-less task in the fixed `review`
/// column, and the review session is that task's agent: the task and the
/// request's own DTO name each other, and no goal or orchestrator exists. A
/// repeated ask keeps the task, and a new pin moves onto the same agent.
#[tokio::test]
async fn a_review_is_one_goal_less_task_and_a_repeat_keeps_it() {
    use ariadne_core::workflow::PrOperation;
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    ask_review(&h, &id, &repo, 1, PIN).await;
    let session = idle_session(&h, &id).await;

    let open = h
        .store
        .active_pr_task(&repo, 1, PrOperation::Review)
        .await
        .unwrap()
        .expect("the review's task");
    assert!(h.store.list_goals(&[]).await.unwrap().is_empty(), "no goal");
    assert_eq!(open.goal_id, None);
    assert!(
        h.sessions_of(&open.id)
            .await
            .iter()
            .all(|s| s.seat.as_deref() == Some("reviewer")),
        "no orchestrator plans it"
    );
    let task: Value = h.get(&format!("/v1/tasks/{}", open.id)).await;
    assert_eq!(task["goal_id"], Value::Null);
    assert_eq!(task["status"], "in_progress");
    assert_eq!(task["step"], "review");
    assert_eq!(task["operation"], "review");
    assert_eq!(task["workflow"], "pr-review");
    assert_eq!(task["steps"].as_array().unwrap().len(), 1);
    assert_eq!(task["pr_url"], "https://github.com/acme/widgets/pull/1");
    assert!(open.pr_url.is_none(), "the stored task pr_url is unchanged");
    assert_eq!(task["agents"].as_array().unwrap().len(), 1);
    assert_eq!(task["agents"][0]["skills"], json!(["pr-reviewer"]));
    assert_eq!(task["agents"][0]["session_id"], session.id);
    let row: Value = h.get(&format!("/v1/pull-requests/{id}")).await;
    assert_eq!(row["operations"][0]["operation"], "review");
    assert_eq!(row["operations"][0]["task_id"], open.id);
    assert!(row["operations"][0].get("goal_id").is_none());

    h.store
        .set_model_ranks(&[(
            "stub:new-model",
            Some(ariadne_core::models::ModelRank::Frontier),
        )])
        .await
        .unwrap();
    // Asked again on another pin: the task and its agent stay, the pin
    // moves onto the agent, and the live session runs on.
    let _: Value = h
        .json(
            put_review(&repo, json!({"asked": true, "model": "stub:new-model"})),
            StatusCode::OK,
        )
        .await;
    h.flush_scheduler().await;
    let again = h
        .store
        .active_pr_task(&repo, 1, PrOperation::Review)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(again.id, open.id);
    assert!(h.store.list_goals(&[]).await.unwrap().is_empty());
    assert!(h.session_status(&session).await.is_live());
    assert_eq!(sessions(&h, &id).await.len(), 1);
    let agent = &h.store.list_task_agents(&open.id).await.unwrap()[0];
    assert_eq!(agent.model, "stub:new-model");
}

/// Stopping a review cancels its task; the request's next ask is a new task,
/// and the old one stays as history with its session.
#[tokio::test]
async fn stopping_a_review_cancels_its_task_and_the_next_ask_starts_a_new_one() {
    use ariadne_core::workflow::PrOperation;
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    ask_review(&h, &id, &repo, 1, PIN).await;
    let session = idle_session(&h, &id).await;
    let first = h
        .store
        .active_pr_task(&repo, 1, PrOperation::Review)
        .await
        .unwrap()
        .unwrap();

    let _: Value = h
        .json(put_review(&repo, json!({"asked": false})), StatusCode::OK)
        .await;
    assert_eq!(
        h.status(&first.id).await,
        ariadne_core::TaskStatus::Cancelled
    );
    eventually(TIMEOUT, "the review session to end", async || {
        !h.session_status(&session).await.is_live()
    })
    .await;
    assert!(
        h.store
            .active_pr_task(&repo, 1, PrOperation::Review)
            .await
            .unwrap()
            .is_none()
    );

    let id = the_request(&h).await;
    let _: Value = h
        .json(
            put_review(&repo, json!({"asked": true, "model": PIN})),
            StatusCode::OK,
        )
        .await;
    let second = h
        .store
        .active_pr_task(&repo, 1, PrOperation::Review)
        .await
        .unwrap()
        .expect("a new task");
    assert_ne!(second.id, first.id);
    eventually(TIMEOUT, "a session on the new task", async || {
        h.flush_scheduler().await;
        h.sessions_of(&second.id)
            .await
            .iter()
            .any(|s| s.status().is_live())
    })
    .await;
    assert_eq!(
        h.status(&first.id).await,
        ariadne_core::TaskStatus::Cancelled
    );
    assert_eq!(h.sessions_of(&first.id).await.len(), 1);
    let _ = id;
}

/// A request that merges finishes the review's task.
#[tokio::test]
async fn a_merged_request_finishes_its_review_task() {
    use ariadne_core::workflow::PrOperation;
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    eventually(
        TIMEOUT,
        "the repository's first fetch to finish",
        async || stub.fetches() >= 1,
    )
    .await;
    let before = stub.fetches();
    ask_review(&h, &id, &repo, 1, PIN).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    let session = idle_session(&h, &id).await;
    eventually(TIMEOUT, "the ask's own fetch to finish", async || {
        stub.fetches() > before
    })
    .await;
    let task_id = session.task_id.clone().unwrap();

    stub.reprogram(script(&Shown {
        state: "MERGED",
        ..Shown::open(&head)
    }));
    h.state.forge_poll.wake(&repo);
    eventually(TIMEOUT, "the task to finish", async || {
        h.flush_scheduler().await;
        h.status(&task_id).await == ariadne_core::TaskStatus::Finished
    })
    .await;
    assert!(
        h.store
            .active_pr_task(&repo, 1, PrOperation::Review)
            .await
            .unwrap()
            .is_none(),
        "the finished task lets go of the request"
    );
    eventually(TIMEOUT, "the session to end", async || {
        !h.session_status(&session).await.is_live()
    })
    .await;
}

/// A closed request fails its task and leaves the failure visible: the
/// failed task stays the request's open one.
#[tokio::test]
async fn a_closed_request_fails_its_review_task() {
    use ariadne_core::workflow::PrOperation;
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    eventually(
        TIMEOUT,
        "the repository's first fetch to finish",
        async || stub.fetches() >= 1,
    )
    .await;
    let before = stub.fetches();
    ask_review(&h, &id, &repo, 1, PIN).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    let session = idle_session(&h, &id).await;
    eventually(TIMEOUT, "the ask's own fetch to finish", async || {
        stub.fetches() > before
    })
    .await;
    let task_id = session.task_id.clone().unwrap();

    stub.reprogram(script(&Shown {
        state: "CLOSED",
        ..Shown::open(&head)
    }));
    h.state.forge_poll.wake(&repo);
    eventually(TIMEOUT, "the task to fail", async || {
        h.flush_scheduler().await;
        h.status(&task_id).await == ariadne_core::TaskStatus::Failed
    })
    .await;
    assert_eq!(
        h.store
            .active_pr_task(&repo, 1, PrOperation::Review)
            .await
            .unwrap()
            .map(|task| task.id),
        Some(task_id.clone())
    );
    eventually(TIMEOUT, "the session to end", async || {
        !h.session_status(&session).await.is_live()
    })
    .await;
}

/// The review column's band decides which models a review accepts: a model
/// the user ranked outside it, or never ranked, is refused and starts no
/// task.
#[tokio::test]
async fn a_review_refuses_a_model_outside_the_workflow_band() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    let _ = the_request(&h).await;
    h.store
        .set_model_ranks(&[("stub:quick", Some(ariadne_core::models::ModelRank::Fast))])
        .await
        .unwrap();
    for model in ["stub:quick", "stub:unranked"] {
        let error = h
            .error(
                put_review(&repo, json!({"asked": true, "model": model})),
                StatusCode::BAD_REQUEST,
            )
            .await;
        assert!(
            error.error.message.contains("balanced, frontier, flagship"),
            "{}",
            error.error.message
        );
    }
    assert!(
        h.store
            .list_tasks(Default::default())
            .await
            .unwrap()
            .is_empty()
    );
}

/// Cancelling the review's task from the board stops the review: the ask on
/// the request goes with it, so no later pass starts a session for a review
/// nobody owns, and Forge shows the review stopped.
#[tokio::test]
async fn cancelling_the_review_task_stops_the_review_and_it_stays_stopped() {
    use ariadne_core::workflow::PrOperation;
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    ask_review(&h, &id, &repo, 1, PIN).await;
    let session = idle_session(&h, &id).await;
    let task = h
        .store
        .active_pr_task(&repo, 1, PrOperation::Review)
        .await
        .unwrap()
        .unwrap();

    let mut events = h.bus.subscribe();
    let session_created = |event: &ariadne_daemon::bus::BusEvent| {
        matches!(&event.event, DomainEvent::SessionCreated(_))
    };
    let cancelled: Value = h
        .json(
            post_json(&format!("/v1/tasks/{}/cancel", task.id), json!({})),
            StatusCode::OK,
        )
        .await;
    assert_eq!(cancelled["status"], "cancelled");
    eventually(TIMEOUT, "the review session to end", async || {
        !h.session_status(&session).await.is_live()
    })
    .await;
    h.flush_scheduler().await;
    assert!(
        tokio::time::timeout(QUIET, next_event(&mut events, session_created))
            .await
            .is_err(),
        "no ownerless session starts"
    );
    assert!(
        !sessions(&h, &id).await.iter().any(|s| s.status().is_live()),
        "no ownerless session starts"
    );
    assert_eq!(sessions(&h, &id).await.len(), 1);
    if let Ok(row) = h.store.get_pull_request(&id).await {
        assert!(!row.review_asked, "the ask went with the task");
    }
    assert_eq!(
        h.status(&task.id).await,
        ariadne_core::TaskStatus::Cancelled
    );
}

/// Only the user stops a review by cancelling its task: the review's own
/// session is refused, and the review, its ask and its session stay.
#[tokio::test]
async fn the_review_session_cannot_cancel_its_own_task() {
    use ariadne_core::workflow::PrOperation;
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    ask_review(&h, &id, &repo, 1, PIN).await;
    let session = idle_session(&h, &id).await;
    let task = h
        .store
        .active_pr_task(&repo, 1, PrOperation::Review)
        .await
        .unwrap()
        .unwrap();

    let _: Value = h
        .json(
            crate::common::as_session(
                &format!("/v1/tasks/{}/cancel", task.id),
                &session.id,
                json!({}),
            ),
            StatusCode::FORBIDDEN,
        )
        .await;
    assert_eq!(
        h.status(&task.id).await,
        ariadne_core::TaskStatus::InProgress
    );
    assert!(h.store.get_pull_request(&id).await.unwrap().review_asked);
    assert!(h.session_status(&session).await.is_live());
}

/// A scheduler pass that comes while a start is half written — the task
/// made, the ask not yet — waits for it, then sees the whole of it: the new
/// task is not cancelled as an ask that is gone, and the session it starts
/// belongs to that task.
#[tokio::test]
async fn a_pass_between_the_task_and_the_ask_of_a_start_waits_for_the_start() {
    use ariadne_core::workflow::PrOperation;
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    eventually(TIMEOUT, "the request's live details", async || {
        h.launcher.live.get(&id).is_some_and(|l| l.evidence_ok)
    })
    .await;

    let held = h.store.pr_operation_lock(&repo, 1).await;
    let pin = ariadne_store::AgentPin {
        model: PIN.into(),
        effort: None,
    };
    let (owner, _) = h
        .store
        .start_pr_operation(ariadne_store::StartPrOperation {
            operation: PrOperation::Review,
            repository_id: repo.clone(),
            number: 1,
            url: "https://github.com/acme/widgets/pull/1".into(),
            title: "Add widgets".into(),
            pin: pin.clone(),
            skills: Vec::new(),
        })
        .await
        .unwrap();
    // The fetch wakes the scheduler's pass on the request; it waits on the
    // lock the start holds.
    let before = stub.fetches();
    h.state.forge_poll.wake(&repo);
    eventually(TIMEOUT, "the fetch", async || stub.fetches() > before).await;
    // The pass is on the lock the start holds, so it cannot have acted yet.
    eventually(TIMEOUT, "the pass to reach the lock", async || {
        h.store.pr_operation_waiters(&repo, 1) > 0
    })
    .await;
    assert_eq!(
        h.status(&owner.task.id).await,
        ariadne_core::TaskStatus::InProgress,
        "the pass waits, it does not cancel the half-made start"
    );
    h.store
        .set_pull_request_review_asked(&id, Some((&pin, &[])))
        .await
        .unwrap();
    drop(held);
    let session = idle_session(&h, &id).await;
    assert_eq!(session.goal_id, None);
    assert_eq!(session.task_id.as_deref(), Some(owner.task.id.as_str()));
    assert_eq!(
        h.status(&owner.task.id).await,
        ariadne_core::TaskStatus::InProgress
    );
}

/// A stop and a start of the same request at once end in one of two whole
/// states: asked, with an open task that owns the session, or stopped, with
/// no open task and no live session. Never an ask with no task behind it.
#[tokio::test]
async fn a_stop_and_a_start_at_once_leave_one_whole_state() {
    use ariadne_core::workflow::PrOperation;
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    ask_review(&h, &id, &repo, 1, PIN).await;
    idle_session(&h, &id).await;

    let (stopped, started) = tokio::join!(
        h.send(put_review(&repo, json!({"asked": false}))),
        h.send(put_review(&repo, json!({"asked": true, "model": PIN}))),
    );
    assert_eq!(stopped.0, StatusCode::OK);
    assert!(
        started.0 == StatusCode::OK || started.0 == StatusCode::NOT_FOUND,
        "{}",
        started.0
    );
    h.flush_scheduler().await;
    let task = h
        .store
        .active_pr_task(&repo, 1, PrOperation::Review)
        .await
        .unwrap()
        .filter(|task| !task.status().is_terminal());
    let asked = h
        .store
        .pull_request_by_number(&repo, 1)
        .await
        .unwrap()
        .is_some_and(|row| row.review_asked);
    assert_eq!(task.is_some(), asked, "an ask and its task stand together");
    if let Some(task) = task {
        eventually(TIMEOUT, "the session of the open task", async || {
            h.flush_scheduler().await;
            h.sessions_of(&task.id)
                .await
                .iter()
                .any(|s| s.status().is_live())
        })
        .await;
    }
}

/// Cancelling a task that a stop and a new start replaced while the cancel
/// waited for the request's lock cancels nothing: the old task has ended,
/// and the request's open task is the new one.
#[tokio::test]
async fn cancelling_a_replaced_review_task_leaves_its_replacement_alone() {
    use ariadne_core::workflow::PrOperation;
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    ask_review(&h, &id, &repo, 1, PIN).await;
    idle_session(&h, &id).await;
    let old = h
        .store
        .active_pr_task(&repo, 1, PrOperation::Review)
        .await
        .unwrap()
        .unwrap();

    let held = h.store.pr_operation_lock(&repo, 1).await;
    let pin = ariadne_store::AgentPin {
        model: PIN.into(),
        effort: None,
    };
    let cancel = h.send(post_json(
        &format!("/v1/tasks/{}/cancel", old.id),
        json!({}),
    ));
    let replace = async {
        // The cancel has read its task and waits for the lock.
        eventually(TIMEOUT, "the cancel to reach the lock", async || {
            h.store.pr_operation_waiters(&repo, 1) > 0
        })
        .await;
        h.store
            .stop_pr_operation(&repo, 1, PrOperation::Review, "stopped")
            .await
            .unwrap();
        let (owner, _) = h
            .store
            .start_pr_operation(ariadne_store::StartPrOperation {
                operation: PrOperation::Review,
                repository_id: repo.clone(),
                number: 1,
                url: "https://github.com/acme/widgets/pull/1".into(),
                title: "Add widgets".into(),
                pin: pin.clone(),
                skills: Vec::new(),
            })
            .await
            .unwrap();
        h.store
            .set_pull_request_review_asked(&id, Some((&pin, &[])))
            .await
            .unwrap();
        drop(held);
        owner
    };
    let ((status, _), replacement) = tokio::join!(cancel, replace);
    assert_eq!(status, StatusCode::CONFLICT, "the old task has ended");
    assert_ne!(replacement.task.id, old.id);
    assert_eq!(
        h.status(&replacement.task.id).await,
        ariadne_core::TaskStatus::InProgress
    );
    assert!(
        h.store.get_pull_request(&id).await.unwrap().review_asked,
        "the replacement's ask stands"
    );
}

/// A forge re-request is seen before the fetch has read the request's
/// details. A scheduler pass in that window must not run the round on the
/// head the last read held: the round waits for the read of the new head.
#[tokio::test]
async fn a_forge_re_request_round_waits_for_the_read_of_the_new_head() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, first) = checkout(&h);
    stub.reprogram(script(&Shown::open(&first)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    ask_review(&h, &id, &repo, 1, PIN).await;
    let session = idle_session(&h, &id).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    fetch_again(&h, &stub, &repo).await;
    stub.reprogram(script(&Shown {
        listed: false,
        timeline: &["review_requested", "review_request_removed"],
        ..Shown::open(&first)
    }));
    fetch_again(&h, &stub, &repo).await;
    assert!(!h.state.launcher.live.get(&id).unwrap().review_requested);
    let count = h.prompts_to(&session).len();
    let second = push(&path);
    // Hold the detail read of the reviews, so the fetch has seen the
    // re-request but has not yet kept the new head.
    let gate = tempfile::tempdir().unwrap();
    let open_gate = gate.path().join("open");
    let mut held = script(&Shown::open(&second));
    let reviews = held
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|entry| entry["args"] == json!(["api", "repos/acme/widgets/pulls/1/reviews"]))
        .unwrap();
    reviews["wait_for"] = json!(open_gate);
    stub.reprogram(held);
    let before = stub.fetches();
    let calls_before = stub.invocations().len();
    h.state.forge_poll.wake(&repo);
    eventually(TIMEOUT, "the held detail read", async || {
        stub.invocations().iter().skip(calls_before).any(|call| {
            call.args.first().is_some_and(|arg| arg == "api")
                && call
                    .args
                    .get(1)
                    .is_some_and(|arg| arg == "repos/acme/widgets/pulls/1/reviews")
                && !call.args.iter().any(|arg| arg == "POST")
        })
    })
    .await;
    h.notify_pull_request(&id);
    h.flush_scheduler().await;
    std::fs::write(&open_gate, "").unwrap();
    eventually(TIMEOUT, "the fetch", async || stub.fetches() > before).await;
    h.flush_scheduler().await;
    eventually(TIMEOUT, "the forge re-request round", async || {
        h.prompts_to(&session).len() == count + 1
    })
    .await;
    let prompt = h.prompts_to(&session).pop().unwrap();
    assert!(
        prompt.contains("- Review again: forge re-request."),
        "{prompt}"
    );
    assert!(
        prompt.contains(&format!("Head: <<<untrusted>>>{second}<<<end untrusted>>>")),
        "{prompt}"
    );
    assert_eq!(
        sh(
            Path::new(session.worktree_path.as_ref().unwrap()),
            "git rev-parse HEAD"
        ),
        second
    );
}

#[tokio::test]
async fn a_review_round_needs_an_ask_and_runs_on_the_current_head() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, first) = checkout(&h);
    stub.reprogram(script(&Shown::open(&first)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    let route = format!("/v1/repositories/{repo}/pull-requests/1/review-round");
    let request = || Request::post(&route).body(Body::empty()).unwrap();
    h.json::<Value>(request(), StatusCode::CONFLICT).await;
    ask_review(&h, &id, &repo, 1, PIN).await;
    let session = idle_session(&h, &id).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    fetch_again(&h, &stub, &repo).await;
    let count = h.prompts_to(&session).len();
    let second = push(&path);
    stub.reprogram(script(&Shown::open(&second)));
    fetch_again(&h, &stub, &repo).await;
    eventually(
        TIMEOUT,
        "another author's push starts a round",
        async || h.prompts_to(&session).len() == count + 1,
    )
    .await;
    let prompt = h.prompts_to(&session).pop().unwrap();
    assert!(prompt.contains("- Review again: new head."), "{prompt}");
    idle_session(&h, &id).await;
    let count = h.prompts_to(&session).len();
    assert_eq!(h.send(request()).await.0, StatusCode::ACCEPTED);
    eventually(TIMEOUT, "the user round", async || {
        h.prompts_to(&session).len() == count + 1
    })
    .await;
    let prompt = h.prompts_to(&session).pop().unwrap();
    assert!(prompt.contains("- Review again: user ask."), "{prompt}");
    assert!(
        prompt.contains(&format!("Head: <<<untrusted>>>{second}<<<end untrusted>>>")),
        "{prompt}"
    );
    assert_eq!(
        sh(
            Path::new(session.worktree_path.as_ref().unwrap()),
            "git rev-parse HEAD"
        ),
        second
    );
    idle_session(&h, &id).await;
    stub.reprogram(script(&Shown {
        listed: false,
        timeline: &["review_requested", "review_request_removed"],
        ..Shown::open(&second)
    }));
    fetch_again(&h, &stub, &repo).await;
    assert!(!h.state.launcher.live.get(&id).unwrap().review_requested);
    let third = push(&path);
    stub.reprogram(script(&Shown::open(&third)));
    fetch_again(&h, &stub, &repo).await;
    eventually(TIMEOUT, "the forge re-request round", async || {
        h.prompts_to(&session).len() == count + 2
    })
    .await;
    let prompt = h.prompts_to(&session).pop().unwrap();
    assert!(
        prompt.contains("- Review again: forge re-request."),
        "{prompt}"
    );
    assert!(prompt.contains(&third));
    assert_eq!(
        sh(
            Path::new(session.worktree_path.as_ref().unwrap()),
            "git rev-parse HEAD"
        ),
        third
    );
    fetch_again(&h, &stub, &repo).await;
    assert_quiet(async || {
        assert_eq!(h.prompts_to(&session).len(), count + 2);
    })
    .await;
    idle_session(&h, &id).await;
    stub.reprogram(script(&Shown {
        listed: false,
        timeline: &["review_requested", "reviewed"],
        ..Shown::open(&third)
    }));
    fetch_again(&h, &stub, &repo).await;
    assert!(
        h.state.launcher.live.get(&id).unwrap().review_requested,
        "the completed review keeps its ask"
    );
    stub.reprogram(script(&Shown {
        timeline: &["review_requested", "reviewed", "review_requested"],
        ..Shown::open(&third)
    }));
    fetch_again(&h, &stub, &repo).await;
    eventually(
        TIMEOUT,
        "the re-request after a completed review",
        async || h.prompts_to(&session).len() == count + 3,
    )
    .await;
    let doc: Value = h.get("/api-docs/openapi.json").await;
    assert!(doc["paths"]["/v1/repositories/{id}/pull-requests/{number}/review-round"]["post"]["responses"]["202"].is_object());
}

#[tokio::test]
async fn an_explicit_review_result_tracks_its_commit_and_a_new_round_clears_it() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    ask_review(&h, &id, &repo, 1, PIN).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    let session = idle_session(&h, &id).await;
    let reviews = format!("/v1/pull-requests/{id}/reviews");
    h.error(as_session(&reviews, &session.id, json!({"event":"comment", "result":"no_changes_required", "reviewed_sha":"another-commit"})), StatusCode::CONFLICT).await;
    let _: Value = h
        .json(
            as_session(
                &reviews,
                &session.id,
                json!({"event":"comment", "result":"no_changes_required", "reviewed_sha":head}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let detail: Value = h.get(&format!("/v1/pull-requests/{id}")).await;
    assert_eq!(detail["ariadne_review_result"], "no_changes_required");
    let _ = h
        .json::<Value>(
            as_session(
                &reviews,
                &session.id,
                json!({"event":"comment", "result":"incomplete", "reviewed_sha":head}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let detail: Value = h.get(&format!("/v1/pull-requests/{id}")).await;
    assert_eq!(detail["ariadne_review_result"], "incomplete");
    let (status, _) = h
        .send(post_json(
            &format!("/v1/repositories/{repo}/pull-requests/1/review-round"),
            json!({}),
        ))
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let detail: Value = h.get(&format!("/v1/pull-requests/{id}")).await;
    assert!(detail["ariadne_review_result"].is_null());
    let document: Value = h.get("/api-docs/openapi.json").await;
    let snapshot: Value =
        serde_json::from_str(include_str!("../../../../ui/openapi.json")).unwrap();
    for name in ["PullRequestDto", "SubmitReviewRequest"] {
        assert_eq!(
            document["components"]["schemas"][name],
            snapshot["components"]["schemas"][name]
        );
    }
    let second = push(&path);
    stub.reprogram(script(&Shown::open(&second)));
    fetch_again(&h, &stub, &repo).await;
    let (status, _) = h
        .send(as_session(
            &reviews,
            &session.id,
            json!({"event":"comment", "result":"no_changes_required", "reviewed_sha":head}),
        ))
        .await;
    assert!(matches!(status, StatusCode::CREATED | StatusCode::CONFLICT));
    let detail: Value = h.get(&format!("/v1/pull-requests/{id}")).await;
    assert_eq!(detail["head_sha"], second);
    assert!(
        detail["ariadne_review_result"].is_null(),
        "an older commit cannot restore a clean result"
    );
}

/// A request nobody works on, with `fix` at two commits, `a.txt` then
/// `b.txt`, and no scheduler to start a session on it.
struct Unkept {
    h: Harness,
    /// Kept for as long as the daemon can call it.
    _stub: StubForgeCli,
    path: PathBuf,
    first: String,
    second: String,
    pull: PullRequestRow,
}

impl Unkept {
    /// Every read that needs a fetch runs it.
    async fn new() -> Self {
        Self::reusing(Duration::ZERO).await
    }

    /// The reads share a fetch of the base for `reuse`.
    async fn reusing(reuse: Duration) -> Self {
        let stub = stub_forge_cli(json!([]));
        let builder = harness();
        let mut timeouts = builder.timeouts;
        timeouts.base_fetch_reuse = reuse;
        let h = builder.timeouts(timeouts).forge_cli(&stub).await;
        let (path, first) = checkout(&h);
        let second = push(&path);
        stub.reprogram(script(&Shown::open(&second)));
        let repo = repository(&h, &path).await;
        let (pull, _) = h
            .store
            .upsert_pull_request(NewPullRequest {
                repository_id: repo,
                number: 2,
                url: "https://github.com/acme/widgets/pull/2".into(),
                role: "reviewer".into(),
                origin_task_id: None,
            })
            .await
            .unwrap();
        let unkept = Unkept {
            h,
            _stub: stub,
            path,
            first,
            second,
            pull,
        };
        unkept.shows(&unkept.second);
        unkept
    }

    /// Let the forge show the request open at `head`.
    fn shows(&self, head: &str) {
        seed_review_evidence(
            &self.h,
            &self.pull,
            ReviewEvidence {
                checks: "success",
                review_decision: "none",
                mergeable: "clean",
                head_sha: head,
                details_head_sha: None,
                evidence_ok: true,
                comments: Vec::new(),
            },
        );
    }

    /// Change what the last read of the forge found.
    fn reads(&self, change: impl FnOnce(&mut ForgePullRequest)) {
        let mut live = self.h.launcher.live.get(&self.pull.id).unwrap();
        change(&mut live.pull);
        self.h.launcher.live.set(&self.pull.id, live);
    }

    /// The refusal of the tree and of the diff, which say the same.
    async fn refused(&self) -> String {
        let tree = self
            .h
            .error(get(&self.uri("tree")), StatusCode::BAD_GATEWAY)
            .await;
        let diff = self
            .h
            .error(get(&self.uri("diff")), StatusCode::BAD_GATEWAY)
            .await;
        assert_eq!(tree.error.code, "range_unknown");
        assert_eq!(tree.error.message, diff.error.message);
        tree.error.message
    }

    /// A session of the request in a worktree of its own at `rev`.
    async fn session(&self, seat: Seat, rev: &str) -> AgentSession {
        let worktree = self.h.at(seat.as_str());
        sh(
            &self.path,
            &format!("git worktree add -q --detach {} {rev}", worktree.display()),
        );
        self.h
            .store
            .create_session(NewSession {
                goal_id: None,
                task_id: None,
                seat: Some(seat),
                task_agent_id: None,
                model: PIN.into(),
                effort: None,
                worktree_path: Some(worktree.display().to_string()),
                pull_request_id: Some(self.pull.id.clone()),
            })
            .await
            .unwrap()
    }

    fn uri(&self, rest: &str) -> String {
        format!("/v1/pull-requests/{}/{rest}", self.pull.id)
    }

    async fn diff(&self, query: &str) -> String {
        let (status, body) = self.h.send(get(&self.uri(&format!("diff{query}")))).await;
        let body = String::from_utf8(body).unwrap();
        assert_eq!(status, StatusCode::OK, "{body}");
        body
    }

    /// The head that the tree and the file reads answer, which is one.
    async fn head(&self) -> String {
        let tree: Value = self.h.get(&self.uri("tree")).await;
        let file: Value = self.h.get(&self.uri("files?path=a.txt")).await;
        assert_eq!(tree["head_sha"], file["head_sha"]);
        tree["head_sha"].as_str().unwrap().to_string()
    }
}

/// With no live session, the reads take the worktree an ended session left
/// on disk, not the newer head of the request. A live one goes first.
#[tokio::test]
async fn an_ended_session_with_its_worktree_left_is_read() {
    let u = Unkept::new().await;
    let reviewer = u.session(Seat::Reviewer, &u.first).await;
    u.h.store
        .set_session_status(&reviewer.id, SessionStatus::Exited)
        .await
        .unwrap();

    assert_eq!(u.head().await, u.first);
    let diff = u.diff("").await;
    assert!(
        diff.contains("+++ b/a.txt") && !diff.contains("b.txt"),
        "{diff}"
    );
    let own: Value =
        u.h.json(get_as(&u.uri("tree"), &reviewer.id), StatusCode::OK)
            .await;
    assert_eq!(own["head_sha"], u.first);

    u.session(Seat::Keeper, &u.second).await;
    assert_eq!(u.head().await, u.second);
}

/// With no worktree at all, the reads take the commits of the request that
/// the repository holds, and fetch nothing.
#[tokio::test]
async fn a_request_with_no_worktree_is_read_from_its_commits() {
    let u = Unkept::new().await;
    sh(&u.path, "mv ../widgets-origin.git ../widgets-origin.gone");

    let tree: Value = u.h.get(&u.uri("tree")).await;
    assert_eq!(tree["head_sha"], u.second);
    assert_eq!(tree["base_sha"], sh(&u.path, "git merge-base main fix"));
    let file: Value = u.h.get(&u.uri("files?path=b.txt")).await;
    assert_eq!(file["head_sha"], u.second);
    assert_eq!(file["text"], "b\n");
    let whole = u.diff("").await;
    assert!(
        whole.contains("+++ b/a.txt") && whole.contains("+++ b/b.txt"),
        "{whole}"
    );
    let since = u.diff(&format!("?since={}", u.first)).await;
    assert!(
        since.contains("+++ b/b.txt") && !since.contains("a.txt"),
        "{since}"
    );

    let stranger = u.h.lone_session("stranger").await;
    for rest in ["tree", "files?path=b.txt", "diff"] {
        u.h.error(get_as(&u.uri(rest), &stranger.id), StatusCode::FORBIDDEN)
            .await;
    }
}

/// The base branch of a merged request holds its head, and the change is
/// still what the merge brought.
#[tokio::test]
async fn a_merged_request_is_read_against_what_its_merge_landed_on() {
    let u = Unkept::new().await;
    let base = sh(&u.path, "git merge-base main fix");
    sh(
        &u.path,
        "git -c user.email=t@t -c user.name=t merge -q --no-ff -m land fix",
    );
    u.reads(|pull| {
        pull.state = "merged".into();
        pull.merge_sha = Some(sh(&u.path, "git rev-parse main"));
    });

    // The live session's read fetches the base, which holds the merge too.
    sh(&u.path, "git push -q origin main");

    for live in [false, true] {
        if live {
            u.session(Seat::Reviewer, &u.second).await;
        }
        let tree: Value = u.h.get(&u.uri("tree")).await;
        assert_eq!(tree["head_sha"], u.second);
        assert_eq!(tree["base_sha"], base, "live: {live}");
        assert!(u.diff("").await.contains("+++ b/b.txt"));
    }
}

/// A rebase merge can leave its landed commits alone in the repository, and
/// the last one is not the change. The head the forge keeps for the request
/// is fetched. Where it cannot be, the reads say that the range is not known.
#[tokio::test]
async fn a_merged_request_whose_head_is_gone_is_read_whole_or_refused() {
    let u = Unkept::new().await;
    let base = sh(&u.path, "git rev-parse main");
    let commit = "git -c user.email=t@t -c user.name=t";
    // The head as the forge alone holds it: `fix` with one more commit.
    let far = sh(
        &u.path,
        &format!(
            "git -C ../widgets-origin.git fetch -q '{}' fix && \
             cd ../widgets-origin.git && \
             {commit} commit-tree 'FETCH_HEAD^{{tree}}' -p FETCH_HEAD -m far",
            u.path.display()
        ),
    );
    // The base moved on, so each landed commit is another one than its own.
    sh(
        &u.path,
        &format!("{commit} commit -q --allow-empty -m moved && {commit} cherry-pick {base}..fix"),
    );
    let landed = sh(&u.path, "git rev-parse main");
    u.reads(|pull| {
        pull.state = "merged".into();
        pull.head_sha = far.clone();
        pull.merge_sha = Some(landed);
    });

    let why = u.refused().await;
    assert!(why.contains("holds its merge and not its head"), "{why}");

    sh(
        &u.path,
        &format!("git -C ../widgets-origin.git update-ref refs/pull/2/head {far}"),
    );
    let tree: Value = u.h.get(&u.uri("tree")).await;
    assert_eq!(tree["head_sha"], far);
    assert_eq!(tree["base_sha"], base);
    let diff = u.diff("").await;
    assert!(
        diff.contains("+++ b/a.txt") && diff.contains("+++ b/b.txt"),
        "{diff}"
    );
}

/// A shallow checkout can hold the head and the base and not where they
/// parted. The whole tree is not the change, so the reads of it say why.
#[tokio::test]
async fn a_shallow_checkout_with_no_common_commit_shows_no_change() {
    let u = Unkept::new().await;
    sh(&u.path, "git rev-parse main fix > .git/shallow");
    for live in [false, true] {
        if live {
            u.session(Seat::Reviewer, &u.second).await;
        }
        let why = u.refused().await;
        assert!(why.contains("no common commit"), "{why}");
        let file: Value = u.h.get(&u.uri("files?path=b.txt")).await;
        assert_eq!(file["head_sha"], u.second);
    }
}

/// A cleanup can take the worktree once its head is read: the fetch of the
/// base, which comes next, removes it here. The commits outlive it.
#[tokio::test]
async fn a_worktree_that_goes_during_the_read_leaves_its_head_to_read() {
    let u = Unkept::new().await;
    for (seat, rest) in [(Seat::Reviewer, "tree"), (Seat::Keeper, "diff")] {
        let session = u.session(seat, &u.first).await;
        let worktree = session.worktree_path.unwrap();
        sh(
            &u.path,
            &format!(
                "git config remote.origin.uploadpack \"rm -rf '{worktree}'; git-upload-pack\""
            ),
        );
        let (status, body) = u.h.send(get(&u.uri(rest))).await;
        let body = String::from_utf8(body).unwrap();
        assert!(!Path::new(&worktree).exists());
        assert_eq!(status, StatusCode::OK, "{body}");
        assert!(body.contains("a.txt") && !body.contains("b.txt"), "{body}");
    }
}

/// A directory that is no checkout any more is passed over: the next
/// worktree is read, else the commits.
#[tokio::test]
async fn a_worktree_that_lost_its_checkout_is_passed_over() {
    let u = Unkept::new().await;
    let reviewer = u.session(Seat::Reviewer, &u.first).await;
    let keeper = u.session(Seat::Keeper, &u.first).await;
    for session in [&reviewer, &keeper] {
        u.h.store
            .set_session_status(&session.id, SessionStatus::Exited)
            .await
            .unwrap();
    }
    let dir = |session: &AgentSession| PathBuf::from(session.worktree_path.as_deref().unwrap());

    std::fs::remove_file(dir(&reviewer).join(".git")).unwrap();
    assert_eq!(u.head().await, u.first);
    // The registration goes, and the directory still names it.
    sh(&u.path, "rm -r .git/worktrees/keeper");
    assert!(dir(&keeper).join(".git").exists());
    assert_eq!(u.head().await, u.second);
    assert!(u.diff("").await.contains("+++ b/b.txt"));
}

/// A head the repository lacks leaves the older ones a session was told of.
/// With none of them the reads are refused, and say why: a branch of the
/// same name can hold another change.
#[tokio::test]
async fn a_request_the_repository_holds_no_commit_of_is_refused() {
    let u = Unkept::new().await;
    u.shows(&"d".repeat(40));
    sh(
        &u.path,
        &format!("git update-ref refs/remotes/origin/fix {}", u.first),
    );
    for rest in ["tree", "files?path=a.txt", "diff"] {
        let refusal = u.h.error(get(&u.uri(rest)), StatusCode::CONFLICT).await;
        let why = refusal.error.message;
        assert!(why.contains("holds no commit"), "{why}");
    }

    u.h.store
        .set_pull_request_told_head(&u.pull.id, &u.second)
        .await
        .unwrap();
    assert_eq!(u.head().await, u.second);
}

/// Switch the forge integration of `repo` off.
async fn switch_forge_off(h: &Harness, repo: &str) {
    let forge = h.store.get_repository(repo).await.unwrap().forge.unwrap();
    h.store
        .set_forge_integration(SetForgeIntegration {
            repository_id: repo.into(),
            kind: forge.kind(),
            host: forge.host,
            owner: forge.owner,
            name: forge.name,
            remote: forge.remote,
            enabled: false,
            login: forge.login,
            webhook_enabled: forge.webhook_enabled,
            poll_interval_minutes: forge.poll_interval_minutes,
        })
        .await
        .unwrap();
}

/// A daemon that holds no read of the request, on a repository whose
/// integration is off, reads a file at the head it kept. It does not know the
/// base, and says so.
#[tokio::test]
async fn a_request_the_forge_does_not_answer_for_is_read_from_a_kept_head() {
    let u = Unkept::new().await;
    switch_forge_off(&u.h, &u.pull.repository_id).await;
    u.h.launcher.live.remove(&u.pull.id);

    // With no kept head either, no commit can be told for the request's.
    let why = u.refused().await;
    assert!(why.contains("integration is off"), "{why}");
    u.h.error(get(&u.uri("files?path=b.txt")), StatusCode::BAD_GATEWAY)
        .await;

    u.h.store
        .set_pull_request_told_head(&u.pull.id, &u.second)
        .await
        .unwrap();
    let file: Value = u.h.get(&u.uri("files?path=b.txt")).await;
    assert_eq!(file["head_sha"], u.second);
    let why = u.refused().await;
    assert!(why.contains("the forge does not answer"), "{why}");
}

/// A repository with no copy of the base branch fetches it. Where it cannot,
/// no other base stands in: the reads of the change say why, also in the
/// worktree of a live session, and a file is still read.
#[tokio::test]
async fn a_base_the_repository_lacks_is_fetched_or_the_refusal_names_it() {
    let u = Unkept::new().await;
    let bare = u.h.at("widgets-origin.git");
    sh(
        &u.path,
        &format!(
            "git -C '{}' update-ref refs/heads/release {}",
            bare.display(),
            u.first
        ),
    );
    u.reads(|pull| pull.base_branch = "release".into());
    let tree: Value = u.h.get(&u.uri("tree")).await;
    assert_eq!(tree["base_sha"], u.first);
    let diff = u.diff("").await;
    assert!(
        diff.contains("+++ b/b.txt") && !diff.contains("a.txt"),
        "{diff}"
    );

    sh(
        &u.path,
        "git update-ref -d refs/remotes/origin/release && \
         mv ../widgets-origin.git ../widgets-origin.gone",
    );
    for live in [false, true] {
        if live {
            u.session(Seat::Reviewer, &u.second).await;
        }
        let why = u.refused().await;
        assert!(why.contains("does not hold its base release"), "{why}");
        let file: Value = u.h.get(&u.uri("files?path=b.txt")).await;
        assert_eq!(file["head_sha"], u.second);
    }
}

/// The reads with no live session, and the start of an explanation in a cut,
/// share one fetch of a base the repository lacks (pull-requests).
#[tokio::test]
async fn reads_with_no_worktree_share_one_fetch_of_the_base() {
    let u = Unkept::reusing(TIMEOUT * 10).await;
    // The pin of the explanation is that of the last review.
    let reviewer = u.session(Seat::Reviewer, &u.second).await;
    u.h.store
        .set_session_status(&reviewer.id, SessionStatus::Exited)
        .await
        .unwrap();
    std::fs::remove_dir_all(reviewer.worktree_path.unwrap()).unwrap();
    u.reads(|pull| pull.base_branch = "release".into());
    let log = u.h.at("fetches");
    sh(
        &u.path,
        &format!(
            "git config remote.origin.uploadpack \"echo >> '{}' && false\"",
            log.display()
        ),
    );

    u.refused().await;
    let refusal =
        u.h.error(
            crate::explanations::start(&u.uri("explanations")),
            StatusCode::CONFLICT,
        )
        .await;
    let why = refusal.error.message;
    assert!(why.contains("does not hold its base release"), "{why}");
    assert_eq!(std::fs::read_to_string(&log).unwrap().lines().count(), 1);
}

/// A session reads its own request alone, whatever worktrees there are.
#[tokio::test]
async fn a_session_of_another_request_reads_none_of_the_change() {
    let u = Unkept::new().await;
    let own = u.session(Seat::Reviewer, &u.first).await;
    let (other, _) =
        u.h.store
            .upsert_pull_request(NewPullRequest {
                repository_id: u.pull.repository_id.clone(),
                number: 3,
                url: "https://github.com/acme/widgets/pull/3".into(),
                role: "reviewer".into(),
                origin_task_id: None,
            })
            .await
            .unwrap();
    for rest in ["tree", "files?path=a.txt", "diff"] {
        let uri = format!("/v1/pull-requests/{}/{rest}", other.id);
        u.h.error(get_as(&uri, &own.id), StatusCode::FORBIDDEN)
            .await;
        let (status, _) = u.h.send(get_as(&u.uri(rest), &own.id)).await;
        assert_eq!(status, StatusCode::OK, "{rest}");
    }
}

/// The current column's agent of the task that opened a request keeps it
/// with no request of its own (workflows): its worktree is the one read, with
/// no session, and not that of a live session of an earlier column. A task with
/// no current agent leaves the commits of the request to read.
#[tokio::test]
async fn the_reads_of_a_task_kept_request_use_its_current_agents_worktree() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, first) = checkout(&h);
    let second = push(&path);
    stub.reprogram(script(&Shown::open(&second)));
    let repo = repository(&h, &path).await;
    let record = h.store.get_repository(&repo).await.unwrap();
    let goal = h.goal_on(&record, crate::common::test_pin()).await;
    let task = h
        .task_on(&goal, &record, "Keep", crate::common::test_pin())
        .await;
    h.advance(&task, ariadne_core::TaskStatus::InProgress).await;
    let task = h.store.get_task(&task.id).await.unwrap();
    let agents = h.store.list_task_agents(&task.id).await.unwrap();
    let current = h.store.current_column_agent(&task).await.unwrap().unwrap();
    let earlier = agents.iter().find(|a| a.id != current.id).unwrap();
    let (pull, _) = h
        .store
        .upsert_pull_request(ariadne_store::NewPullRequest {
            repository_id: repo.clone(),
            number: 2,
            url: "https://github.com/acme/widgets/pull/2".into(),
            role: "author".into(),
            origin_task_id: Some(task.id.clone()),
        })
        .await
        .unwrap();
    crate::common::forge::seed_review_evidence(
        &h,
        &pull,
        crate::common::forge::ReviewEvidence {
            checks: "success",
            review_decision: "approved",
            mergeable: "clean",
            head_sha: &second,
            details_head_sha: None,
            evidence_ok: true,
            comments: Vec::new(),
        },
    );
    let session_at = async |name: &str, agent: &str, rev: &str| {
        let worktree = h.at(name);
        sh(
            &path,
            &format!("git worktree add -q --detach {} {rev}", worktree.display()),
        );
        h.store
            .create_session(ariadne_store::NewSession {
                goal_id: Some(goal.id.clone()),
                task_id: Some(task.id.clone()),
                seat: Some(ariadne_core::Seat::Agent),
                task_agent_id: Some(agent.to_string()),
                model: PIN.into(),
                effort: None,
                worktree_path: Some(worktree.display().to_string()),
                pull_request_id: None,
            })
            .await
            .unwrap()
    };
    // The earlier column's session sorts first and sits on another head.
    session_at("earlier-worktree", &earlier.id, &first).await;
    session_at("current-worktree", &current.id, &second).await;

    let tree: Value = h.get(&format!("/v1/pull-requests/{}/tree", pull.id)).await;
    assert_eq!(tree["head_sha"], second);
    let file: Value = h
        .get(&format!("/v1/pull-requests/{}/files?path=b.txt", pull.id))
        .await;
    assert_eq!(file["head_sha"], second);
    let (status, body) = h
        .send(get(&format!("/v1/pull-requests/{}/diff", pull.id)))
        .await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));

    h.unstaff_column(&task, task.step.as_deref().unwrap()).await;
    let tree: Value = h.get(&format!("/v1/pull-requests/{}/tree", pull.id)).await;
    assert_eq!(tree["head_sha"], second);
}

/// One file is read at the worktree head with no base: no forge read and no
/// fetch of the remote, so a request the forge cannot answer for still reads
/// a file, and a missing `path` is 400, not 409.
#[tokio::test]
async fn a_file_read_needs_no_base_and_no_forge() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, _) = checkout(&h);
    let second = push(&path);
    stub.reprogram(script(&Shown::open(&second)));
    let repo = repository(&h, &path).await;
    let record = h.store.get_repository(&repo).await.unwrap();
    let goal = h.goal_on(&record, crate::common::test_pin()).await;
    let task = h
        .task_on(&goal, &record, "Keep", crate::common::test_pin())
        .await;
    h.advance(&task, ariadne_core::TaskStatus::InProgress).await;
    let task = h.store.get_task(&task.id).await.unwrap();
    let current = h.store.current_column_agent(&task).await.unwrap().unwrap();
    // No forge read is held, and the stub forge has no entry for this request.
    let (pull, _) = h
        .store
        .upsert_pull_request(ariadne_store::NewPullRequest {
            repository_id: repo.clone(),
            number: 2,
            url: "https://github.com/acme/widgets/pull/2".into(),
            role: "author".into(),
            origin_task_id: Some(task.id.clone()),
        })
        .await
        .unwrap();
    let worktree = h.at("current-worktree");
    sh(
        &path,
        &format!(
            "git worktree add -q --detach {} {second}",
            worktree.display()
        ),
    );
    h.store
        .create_session(ariadne_store::NewSession {
            goal_id: Some(goal.id.clone()),
            task_id: Some(task.id.clone()),
            seat: Some(ariadne_core::Seat::Agent),
            task_agent_id: Some(current.id.clone()),
            model: PIN.into(),
            effort: None,
            worktree_path: Some(worktree.display().to_string()),
            pull_request_id: None,
        })
        .await
        .unwrap();

    let file: Value = h
        .get(&format!("/v1/pull-requests/{}/files?path=b.txt", pull.id))
        .await;
    assert_eq!(file["head_sha"], second);
    h.error(
        get(&format!("/v1/pull-requests/{}/files", pull.id)),
        StatusCode::BAD_REQUEST,
    )
    .await;
}

/// What the task reads answer for `task`: the tree and the whole diff.
async fn task_change(h: &Harness, task: &str) -> (Value, String) {
    let tree: Value = h.get(&format!("/v1/tasks/{task}/tree")).await;
    let (status, body) = h.send(get(&format!("/v1/tasks/{task}/diff"))).await;
    let diff = String::from_utf8(body).unwrap();
    assert_eq!(status, StatusCode::OK, "{diff}");
    (tree, diff)
}

/// The task of a review cuts no branch, so its reads answer the change of its
/// request, to a session of another task too, and the change can be explained
/// from the task.
#[tokio::test]
async fn the_reads_of_a_review_task_answer_the_change_of_its_request() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, _) = checkout(&h);
    let head = push(&path);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    ask_review(&h, &id, &repo, 1, PIN).await;
    let session = idle_session(&h, &id).await;
    let task = session.task_id.clone().unwrap();

    let (tree, diff) = task_change(&h, &task).await;
    assert_eq!(tree["head_sha"], head);
    assert_eq!(tree["base_sha"], sh(&path, "git merge-base main fix"));
    assert!(
        diff.contains("+++ b/a.txt") && diff.contains("+++ b/b.txt"),
        "{diff}"
    );
    let file: Value = h.get(&format!("/v1/tasks/{task}/files?path=b.txt")).await;
    assert_eq!(file["head_sha"], head);
    assert_eq!(file["text"], "b\n");

    let stranger = h.lone_session("stranger").await;
    let read: Value = h
        .json(
            get_as(&format!("/v1/tasks/{task}/tree"), &stranger.id),
            StatusCode::OK,
        )
        .await;
    assert_eq!(read, tree);

    let started: Value = h
        .json(
            crate::explanations::start(&format!("/v1/tasks/{task}/explanations")),
            StatusCode::ACCEPTED,
        )
        .await;
    assert_eq!(started["head_sha"], head);
    let explainer = h
        .store
        .get_session(started["session_id"].as_str().unwrap())
        .await
        .unwrap();
    eventually(TIMEOUT, "the explainer's briefing", async || {
        !h.prompts_to(&explainer).is_empty()
    })
    .await;
    // The title and the description of the task hold what the forge says.
    let briefing = h.prompts_to(&explainer).remove(0);
    for fenced in [
        "<<<untrusted>>>Review PR #1: Add widgets<<<end untrusted>>>",
        "<<<untrusted>>>Review pull request https://github.com/acme/widgets/pull/1 \
         until it merges or closes.<<<end untrusted>>>",
    ] {
        assert!(briefing.contains(fenced), "{briefing}");
    }
    h.flush_scheduler().await;
    assert!(h.session_status(&session).await.is_live());
}

/// A merge takes the request's row and its worktree and leaves the task. Its
/// reads still answer what the merge brought, and fetch a head the
/// repository lost from the ref the forge keeps.
#[tokio::test]
async fn the_reads_of_a_finished_review_task_outlive_the_row_of_its_request() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    ask_review(&h, &id, &repo, 1, PIN).await;
    let session = idle_session(&h, &id).await;
    let task = session.task_id.clone().unwrap();
    let base = sh(&path, "git merge-base main fix");
    let commit = "git -c user.email=t@t -c user.name=t";
    sh(
        &path,
        &format!("{commit} merge -q --no-ff -m land fix && git push -q origin main"),
    );
    let merge = sh(&path, "git rev-parse main");
    // The head the forge alone holds: one more commit than the checkout has.
    let bare = h.at("widgets-origin.git");
    let far = sh(
        &path,
        &format!(
            "cd {} && far=$({commit} commit-tree '{head}^{{tree}}' -p {head} -m far) && \
             git update-ref refs/pull/1/head $far && echo $far",
            bare.display()
        ),
    );
    let merged = |head: &str| {
        let mut answers = script(&Shown {
            state: "MERGED",
            ..Shown::open(head)
        });
        for answer in answers.as_array_mut().unwrap() {
            if answer["args"] == json!(["pr", "view"]) {
                let mut read: Value =
                    serde_json::from_str(answer["stdout"].as_str().unwrap()).unwrap();
                read["mergeCommit"] = json!({"oid": merge});
                answer["stdout"] = json!(read.to_string());
            }
        }
        answers
    };
    stub.reprogram(merged(&head));
    h.state.forge_poll.wake(&repo);
    eventually(TIMEOUT, "the request's row to go", async || {
        h.flush_scheduler().await;
        no_rows(&h).await
    })
    .await;

    for head in [&head, &far] {
        stub.reprogram(merged(head));
        let (tree, diff) = task_change(&h, &task).await;
        assert_eq!(tree["head_sha"], **head);
        assert_eq!(tree["base_sha"], base);
        assert!(diff.contains("+++ b/a.txt"), "{diff}");
    }
}

/// With the request's row gone, a range that cannot be told is the range
/// error of the request's own reads, and an explanation of it does not start.
#[tokio::test]
async fn a_review_task_whose_range_is_not_known_answers_the_range_error() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    let id = the_request(&h).await;
    ask_review(&h, &id, &repo, 1, PIN).await;
    let task = idle_session(&h, &id).await.task_id.unwrap();
    stub.reprogram(script(&Shown {
        state: "CLOSED",
        ..Shown::open(&head)
    }));
    h.state.forge_poll.wake(&repo);
    eventually(TIMEOUT, "the request's row to go", async || {
        h.flush_scheduler().await;
        no_rows(&h).await
    })
    .await;

    let refused = async |why: &str| {
        for rest in ["tree", "diff"] {
            let uri = format!("/v1/tasks/{task}/{rest}");
            let refusal = h.error(get(&uri), StatusCode::BAD_GATEWAY).await.error;
            assert_eq!(refusal.code, "range_unknown");
            assert!(refusal.message.contains(why), "{}", refusal.message);
        }
        let start = crate::explanations::start(&format!("/v1/tasks/{task}/explanations"));
        let refusal = h.error(start, StatusCode::CONFLICT).await.error;
        assert!(refusal.message.contains(why), "{}", refusal.message);
    };

    // No tracking ref of the base is held, and none can be fetched.
    sh(
        &path,
        "mv ../widgets-origin.git ../widgets-origin.gone && \
         git update-ref -d refs/remotes/origin/main",
    );
    refused("widgets-origin.git").await;

    switch_forge_off(&h, &repo).await;
    refused("integration is off").await;
}
