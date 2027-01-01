//! An open request that no task opened gets a keeper session
//! once asked for by hand (babysitting-a-request-by-hand): on the worktree and
//! local branch named above, told of the author's news once, accepting its
//! `ready` report, and taken down with its worktree and its branch once the
//! request ends or asking stops.
use std::path::{Path, PathBuf};
use std::time::Duration;

use axum::body::Body;
use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::common::forge::{StubForgeCli, answer, request_harness, stub_forge_cli};
use crate::common::{
    Harness, RUNS_OUT, TIMEOUT, as_session, assert_quiet, eventually, get, harness, post_json,
    put_json, sh,
};
use ariadne_core::{Seat, SessionStatus};
use ariadne_daemon::forge::poll::Mode;
use ariadne_daemon::scheduler::SPAWN_RETRY_BUDGET;
use ariadne_daemon::timeouts::Timeouts;
use ariadne_store::{AgentSession, SessionFilter};

const PIN: &str = "stub:babysit-model";

/// How the stub forge shows one request: its state, the head
/// repository it lives in, and the comments on its conversation, oldest
/// first.
struct Shown<'a> {
    author: &'a str,
    state: &'a str,
    head: &'a str,
    updated_at: &'a str,
    head_repo: &'a str,
    comments: Value,
    checks: &'a str,
    review_decision: &'a str,
    mergeable: &'a str,
}

impl Shown<'_> {
    fn open(head: &str) -> Shown<'_> {
        Shown {
            author: "me",
            state: "OPEN",
            head,
            updated_at: "2026-10-01T00:00:00Z",
            head_repo: "https://github.com/acme/widgets",
            comments: json!([]),
            checks: "NONE",
            review_decision: "",
            mergeable: "UNKNOWN",
        }
    }
}

/// What the stub forge answers for one request, read for the
/// scheduler's own detail fetch.
fn script(shown: &Shown) -> Value {
    let read = json!({"number": 1, "url": "https://github.com/acme/widgets/pull/1",
        "title": "Add widgets", "author": {"login": shown.author}, "state": shown.state,
        "isDraft": false, "headRefName": "fix", "headRefOid": shown.head,
        "headRepository": {"url": shown.head_repo},
        "baseRefName": "main", "reviewDecision": shown.review_decision,
        "mergeStateStatus": shown.mergeable,
        "createdAt": "2026-10-01T00:00:00Z", "updatedAt": shown.updated_at});
    let listed = match shown.state == "OPEN" {
        true => json!([read]),
        false => json!([]),
    };
    let threads = json!({"data": {"repository": {"pullRequest": {"reviewThreads": {"nodes": []}},
            "pr1": {"statusCheckRollup": {"state": shown.checks}}}}});
    json!([
        answer(&["api", "repos/acme/widgets/issues/1/timeline"], 0, "[]"),
        answer(&["auth", "status"], 0, ""),
        answer(&["api", "user"], 0, "me"),
        answer(&["pr", "list"], 0, &listed.to_string()),
        answer(&["pr", "view"], 0, &read.to_string()),
        answer(
            &["api", "repos/acme/widgets/issues/1/comments"],
            0,
            &shown.comments.to_string()
        ),
        answer(&["api", "repos/acme/widgets/pulls/1/comments"], 0, "[]"),
        answer(&["api", "repos/acme/widgets/pulls/1/reviews"], 0, "[]"),
        answer(&["api", "graphql"], 0, &threads.to_string()),
        answer(
            &["pr", "comment"],
            0,
            "https://github.com/acme/widgets/pull/1#issuecomment-301"
        ),
        answer(
            &[
                "api",
                &format!("repos/acme/widgets/commits/{}/check-runs", shown.head)
            ],
            0,
            &if shown.checks == "FAILURE" {
                json!({"check_runs":[{"name":"lint","conclusion":"failure","status":"completed","html_url":"https://ci/1"}]}).to_string()
            } else {
                json!({"check_runs":[]}).to_string()
            }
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
/// of `main`.
fn checkout(h: &Harness) -> (PathBuf, String) {
    let (repo_tpl, _, head) = crate::common::babysit_git_template();
    let path = h.at("widgets");
    crate::common::copy_tree(&repo_tpl, &path);
    (path, head)
}

/// The repository registered with its integration on, `fix` pushed to its
/// own bare remote: the forge CLI is stubbed, so only the push and the
/// `ls-remote` a keeper's teardown runs (babysitting-a-request-by-hand) need a
/// real remote behind `origin` — and behind the head repository URL the stub
/// always names, which a keeper's own push and safety check read straight off
/// the request rather than off `origin` (babysitting-a-request-by-hand).
async fn repository(h: &Harness, path: &Path) -> String {
    let repo = h.repository(path).await;
    let (_, bare_tpl, _) = crate::common::babysit_git_template();
    let remote = h.at("remote.git");
    crate::common::copy_tree(&bare_tpl, &remote);
    let mut cfg = std::fs::OpenOptions::new()
        .append(true)
        .open(path.join(".git/config"))
        .unwrap();
    std::io::Write::write_all(
        &mut cfg,
        format!(
            "\n[remote \"origin\"]\n\turl = {remote}\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n\
             [url \"{remote}\"]\n\tinsteadOf = https://github.com/acme/widgets.git\n",
            remote = remote.display(),
        )
        .as_bytes(),
    )
    .unwrap();
    h.store
        .set_forge_integration(ariadne_store::SetForgeIntegration {
            repository_id: repo.id.clone(),
            kind: ariadne_core::ForgeKind::Github,
            host: "github.com".into(),
            owner: "acme".into(),
            name: "widgets".into(),
            remote: "origin".into(),
            enabled: true,
            login: Some("me".into()),
            webhook_enabled: true,
            poll_interval_minutes: None,
        })
        .await
        .unwrap();
    repo.id
}

/// Ask Ariadne to babysit request `number` on `model`
/// (babysitting-a-request-by-hand).
fn babysit(repo: &str, number: i64, body: Value) -> axum::http::Request<Body> {
    put_json(
        &format!("/v1/repositories/{repo}/pull-requests/{number}/ariadne-babysit"),
        body,
    )
}

/// Fetch the repository once more, and wait for the resulting pass to end,
/// so a test that proves "no news the second time" first proves the
/// second fetch actually ran.
async fn fetch_again(h: &Harness, stub: &StubForgeCli, repo: &str) {
    let before = stub.fetches();
    h.state.forge_poll.wake(repo);
    eventually(TIMEOUT, "the fetch", async || stub.fetches() > before).await;
    h.flush_scheduler().await;
}

async fn sessions(h: &Harness, pull_request_id: &str) -> Vec<AgentSession> {
    h.store
        .list_sessions(SessionFilter {
            pull_request_id: Some(pull_request_id.to_string()),
            ..Default::default()
        })
        .await
        .unwrap()
}

/// The live keeper session of a request, once its briefing turn has ended.
async fn idle_keeper(h: &Harness, pull_request_id: &str) -> AgentSession {
    let mut found = None;
    eventually(TIMEOUT, "the keeper session to be idle", async || {
        found = sessions(h, pull_request_id).await.into_iter().find(|s| {
            s.seat() == Some(Seat::Keeper)
                && s.status() == SessionStatus::Idle
                && s.launched_at.is_some()
        });
        found.is_some()
    })
    .await;
    found.unwrap()
}

/// Asking Ariadne to babysit a request starts a keeper session on the pin
/// picked, loading `pr-babysit`, in a worktree on a local branch named after
/// the request — distinct from a reviewer's own, detached worktree. The
/// author's news, a comment by another login, reaches it once; its `ready`
/// report is accepted; and the merge ends it, taking its worktree and branch
/// down with it, for my own request, Dependabot's and another person's.
#[tokio::test]
async fn asking_keeps_a_request_of_mine_by_hand_until_the_merge() {
    keep_until_merge("me").await;
}

#[tokio::test]
async fn asking_keeps_a_dependabot_request_until_the_merge() {
    keep_until_merge("dependabot[bot]").await;
}

#[tokio::test]
async fn asking_keeps_another_authors_request_until_the_merge() {
    keep_until_merge("alice").await;
}

async fn keep_until_merge(author: &str) {
    let stub = stub_forge_cli(json!([]));
    let h = harness()
        .timeouts(Timeouts {
            cancel_grace: RUNS_OUT / 10,
            forge_wake_debounce: RUNS_OUT / 100,
            ..Timeouts::default()
        })
        .scheduler()
        .forge_cli(&stub)
        .await;
    let (path, head) = checkout(&h);
    let shown = || Shown {
        author,
        ..Shown::open(&head)
    };
    stub.reprogram(script(&shown()));
    let repo = repository(&h, &path).await;
    // The repository's own worker starts a fetch of its own the moment it
    // is created: waited out before the script changes below, since one
    // still under way would answer its own remaining calls from the new
    // script instead of this one.
    eventually(TIMEOUT, "the first fetch to end", async || {
        stub.fetches() >= 1
    })
    .await;
    // Nobody works on a request of mine until there is a reason to: no
    // task opened it, nobody asked for a review of it, and nobody has
    // asked to babysit it yet.
    let mut rows: Vec<Value> = Vec::new();
    eventually(TIMEOUT, "the request to be listed", async || {
        rows = h.pull_requests("/v1/pull-requests").await;
        rows.len() == 1
    })
    .await;
    assert!(rows[0]["id"].is_null(), "nobody works on it yet");
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    h.flush_scheduler().await;

    let before_ask = stub.fetches();
    let asked: Value = h
        .json(
            babysit(
                &repo,
                1,
                json!({"asked": true, "model": PIN, "skills": ["coding"]}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(asked["babysit_asked"], true);
    assert_eq!(asked["babysit_model"], PIN);
    assert_eq!(asked["babysit_skills"], json!(["coding"]));
    // Asking starts Ariadne's work on the request.
    let id = asked["id"].as_str().expect("a row").to_string();
    assert_eq!(
        h.store.get_pull_request(&id).await.unwrap().role,
        if author == "me" { "author" } else { "reviewer" }
    );

    let session = idle_keeper(&h, &id).await;
    assert_eq!(
        sessions(&h, &id)
            .await
            .iter()
            .filter(|s| s.seat() == Some(Seat::Keeper) && s.status().is_live())
            .count(),
        1,
        "exactly one live keeper session, never two on the same request"
    );
    assert_eq!(session.model, PIN);
    let launch = h.launch_file(&session.id).expect("a launch file");
    assert!(
        launch.system_prompt.contains("- pr-babysit: "),
        "{}",
        launch.system_prompt
    );
    let worktree = PathBuf::from(session.worktree_path.clone().unwrap());
    assert!(
        worktree
            .display()
            .to_string()
            .ends_with(&format!("pr-{id}-keep")),
        "{}",
        worktree.display()
    );
    assert_eq!(
        sh(&worktree, "git rev-parse --abbrev-ref HEAD"),
        format!("ariadne/keep-{id}"),
        "the keeper works on its own branch, not a detached head"
    );
    assert_eq!(sh(&worktree, "git rev-parse HEAD"), head);
    // The ask itself wakes a round of its own (`http::pull_requests`'s
    // babysit handler). Its process may still be reading the old script, so
    // it must finish before the next script version is published.
    eventually(TIMEOUT, "the ask's own fetch to finish", async || {
        stub.fetches() > before_ask
    })
    .await;

    // A comment by another login is the author's news, told once.
    stub.reprogram(script(&Shown {
        updated_at: "2026-10-02T00:00:00Z",
        checks: "FAILURE",
        comments: json!([
            {"id": 301, "user": {"login": "alice"}, "body": "Looks good but one nit.",
             "created_at": "2099-10-02T00:00:00Z"}
        ]),
        ..shown()
    }));
    let before_alice = stub.fetches();
    h.state.forge_poll.wake(&repo);
    eventually(TIMEOUT, "the news to reach the keeper", async || {
        h.prompts_to(&session)
            .last()
            .is_some_and(|news| news.contains("ic-301"))
    })
    .await;
    let news = h.prompts_to(&session).pop().unwrap();
    assert!(news.contains("alice"), "{news}");
    eventually(TIMEOUT, "failed checks to reach the keeper", async || {
        h.prompts_to(&session)
            .iter()
            .any(|news| news.contains("Failed checks:") && news.contains("failure"))
    })
    .await;

    // The news above lands mid-round, well before the round's own trailing
    // calls do: wait for the round itself to finish before `fetch_again`
    // below takes its own baseline, or that baseline could still be taken
    // during this round, letting its completion, not the next fetch's,
    // satisfy `fetch_again`'s own wait.
    eventually(TIMEOUT, "the alice fetch to end", async || {
        stub.fetches() > before_alice
    })
    .await;

    let told = h.prompts_to(&session).len();

    // The same comment is told once: a later fetch that reads the same
    // details hands the keeper no second prompt naming it. `fetch_again`'s
    // own flush proves the fetch's reconciliation ran, not that a prompt it
    // queued has reached the agent, since that drains on a task of its own
    // behind the scheduler.
    fetch_again(&h, &stub, &repo).await;
    assert_quiet(async || {
        assert_eq!(
            h.prompts_to(&session).len(),
            told,
            "the same comment is no news the second time"
        );
    })
    .await;

    // Another person's push reaches the keeper once.
    let other_head = sh(&path, "git rev-parse main");
    stub.reprogram(script(&Shown {
        head: &other_head,
        updated_at: "2026-10-02T01:00:00Z",
        comments: json!([
            {"id": 301, "user": {"login": "alice"}, "body": "Looks good but one nit.",
             "created_at": "2099-10-02T00:00:00Z"}
        ]),
        ..shown()
    }));
    fetch_again(&h, &stub, &repo).await;
    eventually(TIMEOUT, "the new head to reach the keeper", async || {
        h.prompts_to(&session)
            .iter()
            .any(|news| news.contains("New head:") && news.contains(&other_head))
    })
    .await;
    let told = h.prompts_to(&session).len();
    fetch_again(&h, &stub, &repo).await;
    assert_quiet(async || {
        assert_eq!(h.prompts_to(&session).len(), told);
    })
    .await;

    // The worktree's own head updates the mark without a prompt.
    stub.reprogram(script(&Shown {
        updated_at: "2026-10-02T02:00:00Z",
        comments: json!([
            {"id": 301, "user": {"login": "alice"}, "body": "Looks good but one nit.",
             "created_at": "2099-10-02T00:00:00Z"}
        ]),
        ..shown()
    }));
    fetch_again(&h, &stub, &repo).await;
    eventually(TIMEOUT, "the own head to be marked told", async || {
        h.store
            .get_pull_request(&id)
            .await
            .unwrap()
            .told_keeper_head_sha
            .as_deref()
            == Some(head.as_str())
    })
    .await;
    assert_quiet(async || {
        assert_eq!(h.prompts_to(&session).len(), told);
    })
    .await;

    // A reply from the keeper follows the keeping agent's own rule
    // (pull-requests, "Inline replies of the column agent"): it answers an
    // inline review comment, the thread of a defect, and a comment of the other
    // side in the conversation too. The prior fetch completed above, so this
    // version is safe to publish before the reply-triggered fetch reads it.
    // That round supplies the forge evidence for the ready report that follows.
    stub.reprogram(script(&Shown {
        updated_at: "2026-10-03T00:00:00Z",
        checks: "SUCCESS",
        review_decision: "APPROVED",
        mergeable: "CLEAN",
        ..shown()
    }));
    let before = stub.fetches();
    let reply: Value = h
        .json(
            as_session(
                &format!("/v1/pull-requests/{id}/comments/ic-301/reply"),
                &session.id,
                json!({"body": "Thanks!"}),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(reply["body"], "Thanks!");
    // The reply itself wakes a round of its own too
    // (`http::pull_requests`'s comment-reply handler): wait for it to
    // finish before the script changes below.
    eventually(TIMEOUT, "the reply's own fetch to finish", async || {
        stub.fetches() > before
    })
    .await;

    // The merge takes the keeper session, its worktree and its branch
    // down: nothing keeps the row any more, since no task opened it and
    // no review was ever asked of it.
    stub.reprogram(script(&Shown {
        state: "MERGED",
        ..shown()
    }));
    h.state.forge_poll.wake(&repo);
    eventually(
        TIMEOUT,
        "the keeper session to end, its worktree to go and its branch with it",
        async || {
            !h.session_status(&session).await.is_live()
                && !worktree.exists()
                && sh(&path, "git branch --list ariadne/keep-*").is_empty()
        },
    )
    .await;
    eventually(TIMEOUT, "Ariadne to stop working on it", async || {
        h.store.get_pull_request(&id).await.is_err()
    })
    .await;
}

/// The two live seats of a Dependabot request, once both asks have made
/// their own worktree and completed their briefing turn.
struct BothSeats {
    h: Harness,
    _stub: StubForgeCli,
    repo: String,
    id: String,
    keeper: AgentSession,
    reviewer: AgentSession,
    review_route: String,
}

/// Start both manually asked seats on a request whose author maps to the
/// reviewer role.
async fn both_seats() -> BothSeats {
    both_seats_script(None).await
}

async fn both_seats_script(turn: Option<Value>) -> BothSeats {
    let stub = stub_forge_cli(json!([]));
    let h = harness()
        .timeouts(Timeouts {
            // Both seats are ordinary idle stubs. Their cancellation is the
            // transition under test, so the production grace for an agent
            // that stops answering would only slow its observation.
            cancel_grace: RUNS_OUT / 100,
            forge_wake_debounce: RUNS_OUT / 100,
            ..Timeouts::default()
        })
        .scheduler()
        .forge_cli(&stub)
        .await;
    if let Some(turn) = turn {
        h.agent.reprogram(turn);
    }
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown {
        author: "dependabot[bot]",
        ..Shown::open(&head)
    }));
    let repo = repository(&h, &path).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    let asked: Value = h
        .json(
            babysit(&repo, 1, json!({"asked": true, "model": PIN})),
            StatusCode::OK,
        )
        .await;
    let id = asked["id"].as_str().unwrap().to_string();
    let keeper = idle_keeper(&h, &id).await;
    let review_route = format!("/v1/repositories/{repo}/pull-requests/1/ariadne-review");
    let _: Value = h
        .json(
            put_json(&review_route, json!({"asked": true, "model": PIN})),
            StatusCode::OK,
        )
        .await;
    let mut reviewer = None;
    eventually(TIMEOUT, "the reviewer beside the keeper", async || {
        reviewer = sessions(&h, &id).await.into_iter().find(|s| {
            s.seat() == Some(Seat::Reviewer)
                && s.status() == SessionStatus::Idle
                && s.launched_at.is_some()
        });
        reviewer.is_some()
    })
    .await;
    BothSeats {
        h,
        _stub: stub,
        repo,
        id,
        keeper,
        reviewer: reviewer.unwrap(),
        review_route,
    }
}

/// Each seat follows its own ask on a PR by another author. Stopping review
/// keeps the keeper and its row until its own ask stops.
#[tokio::test]
async fn stopping_review_keeps_a_dependabot_keeper() {
    let BothSeats {
        h,
        repo,
        id,
        keeper,
        reviewer,
        review_route,
        _stub,
    } = both_seats().await;
    let _: Value = h
        .json(
            put_json(&review_route, json!({"asked": false})),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "only the review to stop", async || {
        !h.session_status(&reviewer).await.is_live()
    })
    .await;
    h.flush_scheduler().await;
    assert!(h.session_status(&keeper).await.is_live());
    assert!(h.store.get_pull_request(&id).await.unwrap().babysit_asked);

    let _: Value = h
        .json(babysit(&repo, 1, json!({"asked": false})), StatusCode::OK)
        .await;
    eventually(
        TIMEOUT,
        "the last keeper and its request to end",
        async || {
            !h.session_status(&keeper).await.is_live()
                && h.store.get_pull_request(&id).await.is_err()
        },
    )
    .await;
}

/// Stopping babysitting keeps the reviewer and its row until review stops.
#[tokio::test]
async fn stopping_babysitting_keeps_a_dependabot_reviewer() {
    let BothSeats {
        h,
        repo,
        id,
        keeper,
        reviewer,
        review_route,
        _stub,
    } = both_seats().await;
    let _: Value = h
        .json(babysit(&repo, 1, json!({"asked": false})), StatusCode::OK)
        .await;
    eventually(TIMEOUT, "only the keeper to stop", async || {
        !h.session_status(&keeper).await.is_live()
    })
    .await;
    h.flush_scheduler().await;
    assert!(h.session_status(&reviewer).await.is_live());
    assert!(h.store.get_pull_request(&id).await.unwrap().review_asked);
    let _: Value = h
        .json(
            put_json(&review_route, json!({"asked": false})),
            StatusCode::OK,
        )
        .await;
    eventually(
        TIMEOUT,
        "the last session and its request to end",
        async || {
            !h.session_status(&reviewer).await.is_live()
                && h.store.get_pull_request(&id).await.is_err()
        },
    )
    .await;
}

/// The route that asks for `seat`'s operation on request 1.
fn ask_route(repo: &str, seat: Seat) -> String {
    let route = match seat {
        Seat::Keeper => "ariadne-babysit",
        _ => "ariadne-review",
    };
    format!("/v1/repositories/{repo}/pull-requests/1/{route}")
}

/// The field of a request row that names `seat`'s session.
fn session_field(seat: Seat) -> &'static str {
    match seat {
        Seat::Keeper => "babysit_session_id",
        _ => "review_session_id",
    }
}

/// The idle session of `seat` on a request, once its briefing turn has
/// ended, other than any of `old`.
async fn idle_seat(h: &Harness, id: &str, seat: Seat, old: &[&AgentSession]) -> AgentSession {
    let mut found = None;
    eventually(TIMEOUT, "a new idle session of the seat", async || {
        found = sessions(h, id).await.into_iter().find(|s| {
            s.seat() == Some(seat)
                && s.status() == SessionStatus::Idle
                && s.launched_at.is_some()
                && old.iter().all(|o| o.id != s.id)
        });
        found.is_some()
    })
    .await;
    found.unwrap()
}

/// A request row names its review session and its keeper session
/// (pull-requests, "Review session of a request", "Babysit session of a
/// request"): neither with no ask, one with one ask, both with both, and each
/// only as the session of the operation that runs now. Stopped and asked again
/// on a held host, `seat` has no session yet, and the row names none rather
/// than the stopped one; the new one once it starts.
async fn a_row_names_only_the_session_of_the_current_operation(seat: Seat) {
    use crate::host_load::{FULL, held, limits, push_limits};
    let other = match seat {
        Seat::Keeper => Seat::Reviewer,
        _ => Seat::Keeper,
    };
    let stub = stub_forge_cli(json!([]));
    let h = harness()
        .timeouts(Timeouts {
            cancel_grace: RUNS_OUT / 10,
            forge_wake_debounce: RUNS_OUT / 100,
            ..crate::host_load::timeouts()
        })
        .scheduler()
        .forge_cli(&stub)
        .host_load(FULL)
        .await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown {
        author: "dependabot[bot]",
        ..Shown::open(&head)
    }));
    let repo = repository(&h, &path).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    let list = format!("/v1/pull-requests?repo={repo}");
    let mut row = Value::Null;
    h.state.forge_poll.wake(&repo);
    eventually(TIMEOUT, "the request in the list", async || {
        row = h.pull_requests(&list).await.pop().unwrap_or_default();
        row.is_object()
    })
    .await;
    assert!(row["review_session_id"].is_null(), "{row}");
    assert!(row["babysit_session_id"].is_null(), "{row}");

    push_limits(&h, limits(None)).await;
    held(&h, false).await;
    let ask = |seat: Seat, asked: bool| {
        let body = match asked {
            true => json!({"asked": true, "model": PIN}),
            false => json!({"asked": false}),
        };
        put_json(&ask_route(&repo, seat), body)
    };
    let asked: Value = h.json(ask(other, true), StatusCode::OK).await;
    let id = asked["id"].as_str().unwrap().to_string();
    let kept = idle_seat(&h, &id, other, &[]).await;
    let row = h.pull_requests(&list).await.remove(0);
    assert!(row[session_field(seat)].is_null(), "{row}");
    assert_eq!(row[session_field(other)], kept.id.as_str());

    let _: Value = h.json(ask(seat, true), StatusCode::OK).await;
    let first = idle_seat(&h, &id, seat, &[]).await;
    let row = h.pull_requests(&list).await.remove(0);
    assert_eq!(row[session_field(seat)], first.id.as_str());
    assert_eq!(row[session_field(other)], kept.id.as_str());

    push_limits(&h, limits(Some(0.0))).await;
    held(&h, true).await;
    let _: Value = h.json(ask(seat, false), StatusCode::OK).await;
    eventually(TIMEOUT, "the stopped session to end", async || {
        !h.session_status(&first).await.is_live()
    })
    .await;
    let _: Value = h.json(ask(seat, true), StatusCode::OK).await;
    h.flush_scheduler().await;
    assert!(
        sessions(&h, &id)
            .await
            .iter()
            .all(|s| s.seat() != Some(seat) || s.id == first.id),
        "no new session starts on a held host"
    );
    let restarting = h.pull_requests(&list).await.remove(0);
    assert!(restarting[session_field(seat)].is_null(), "{restarting}");
    assert_eq!(restarting[session_field(other)], kept.id.as_str());

    push_limits(&h, limits(None)).await;
    held(&h, false).await;
    let second = idle_seat(&h, &id, seat, &[&first]).await;
    let row = h.pull_requests(&list).await.remove(0);
    assert_eq!(row[session_field(seat)], second.id.as_str());
    assert_eq!(row[session_field(other)], kept.id.as_str());
}

#[tokio::test]
async fn a_row_names_only_the_review_session_of_the_current_review() {
    a_row_names_only_the_session_of_the_current_operation(Seat::Reviewer).await;
}

#[tokio::test]
async fn a_row_names_only_the_keeper_session_of_the_current_babysit() {
    a_row_names_only_the_session_of_the_current_operation(Seat::Keeper).await;
}

/// Stopping before the keeper ever pushes leaves its worktree and its
/// branch on disk: teardown must not throw away the only copy of a commit
/// nobody has (babysitting-a-request-by-hand).
#[tokio::test]
async fn stopping_before_a_push_preserves_the_keepers_unpublished_commit() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    h.flush_scheduler().await;

    let asked: Value = h
        .json(
            babysit(&repo, 1, json!({"asked": true, "model": PIN})),
            StatusCode::OK,
        )
        .await;
    let id = asked["id"].as_str().expect("a row").to_string();
    let session = idle_keeper(&h, &id).await;
    let worktree = PathBuf::from(session.worktree_path.clone().unwrap());

    // The keeper commits a fix but never pushes it before the user stops
    // babysitting.
    sh(
        &worktree,
        "echo b > b.txt && git add b.txt && \
         git -c user.email=t@t -c user.name=t commit -qm b",
    );
    let unpublished = sh(&worktree, "git rev-parse HEAD");
    assert_ne!(unpublished, head, "the keeper has a commit of its own");

    let stopped: Value = h
        .json(babysit(&repo, 1, json!({"asked": false})), StatusCode::OK)
        .await;
    assert_eq!(stopped["babysit_asked"], false);

    eventually(TIMEOUT, "the keeper session to end", async || {
        !h.session_status(&session).await.is_live()
    })
    .await;
    eventually(TIMEOUT, "Ariadne to stop working on it", async || {
        h.store.get_pull_request(&id).await.is_err()
    })
    .await;
    assert!(
        worktree.exists(),
        "the worktree holding the unpublished commit is left on disk"
    );
    assert_eq!(
        sh(&worktree, "git rev-parse HEAD"),
        unpublished,
        "the commit is still there"
    );
    assert!(
        !sh(&path, "git branch --list ariadne/keep-*").is_empty(),
        "the branch naming that commit is left too"
    );
}

/// The branch itself holds the only copy of an unpublished commit once its
/// worktree is already gone: teardown must keep checking it against the
/// request's head repository rather than skip straight to deleting it
/// because there is no worktree left to check against
/// (babysitting-a-request-by-hand).
#[tokio::test]
async fn a_branch_with_no_worktree_left_keeps_its_unpublished_commit_too() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    h.flush_scheduler().await;

    let asked: Value = h
        .json(
            babysit(&repo, 1, json!({"asked": true, "model": PIN})),
            StatusCode::OK,
        )
        .await;
    let id = asked["id"].as_str().expect("a row").to_string();
    let session = idle_keeper(&h, &id).await;
    let worktree = PathBuf::from(session.worktree_path.clone().unwrap());

    sh(
        &worktree,
        "echo b > b.txt && git add b.txt && \
         git -c user.email=t@t -c user.name=t commit -qm b",
    );
    let unpublished = sh(&worktree, "git rev-parse HEAD");
    let branch = format!("ariadne/keep-{id}");

    // The worktree is gone before teardown ever runs: the branch is its
    // only trace now, and nothing has checked it against the remote yet.
    sh(
        &path,
        &format!("git worktree remove --force '{}'", worktree.display()),
    );
    assert!(!worktree.exists());

    let _: Value = h
        .json(babysit(&repo, 1, json!({"asked": false})), StatusCode::OK)
        .await;
    eventually(TIMEOUT, "the keeper session to end", async || {
        !h.session_status(&session).await.is_live()
    })
    .await;
    eventually(TIMEOUT, "Ariadne to stop working on it", async || {
        h.store.get_pull_request(&id).await.is_err()
    })
    .await;
    assert_eq!(
        sh(&path, &format!("git rev-parse {branch}")),
        unpublished,
        "the branch naming the unpublished commit is left too"
    );
}

/// A second ask that moves the keeper's model while its session still runs
/// kills that session and starts a fresh one on the new pin, reusing the
/// same worktree and local branch rather than cutting them again
/// (babysitting-a-request-by-hand).
#[tokio::test]
async fn a_second_ask_that_moves_the_pin_restarts_the_live_keeper() {
    const PIN2: &str = "stub:babysit-model-2";
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    h.store
        .set_model_ranks(&[(PIN2, Some(ariadne_core::models::ModelRank::Frontier))])
        .await
        .unwrap();
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    h.flush_scheduler().await;

    let asked: Value = h
        .json(
            babysit(&repo, 1, json!({"asked": true, "model": PIN})),
            StatusCode::OK,
        )
        .await;
    let id = asked["id"].as_str().expect("a row").to_string();
    let session = idle_keeper(&h, &id).await;
    let worktree = session.worktree_path.clone().unwrap();

    let moved: Value = h
        .json(
            babysit(&repo, 1, json!({"asked": true, "model": PIN2})),
            StatusCode::OK,
        )
        .await;
    assert_eq!(moved["babysit_model"], PIN2);

    let mut restarted = None;
    eventually(
        TIMEOUT,
        "the keeper to restart on the new pin",
        async || {
            restarted = sessions(&h, &id).await.into_iter().find(|s| {
                s.seat() == Some(Seat::Keeper)
                    && s.model == PIN2
                    && s.status() == SessionStatus::Idle
                    && s.launched_at.is_some()
            });
            restarted.is_some()
        },
    )
    .await;
    let session2 = restarted.unwrap();
    assert_ne!(session2.id, session.id, "a new session, not the old one");
    assert!(
        !h.session_status(&session).await.is_live(),
        "the old pin's session is gone"
    );
    assert_eq!(
        session2.worktree_path.as_deref(),
        Some(worktree.as_str()),
        "the restart reuses the worktree rather than cutting another"
    );
    assert_eq!(
        sh(PathBuf::from(&worktree).as_path(), "git rev-parse HEAD"),
        head,
        "no work was lost across the restart"
    );
}

/// A second ask that moves only the keeper's skills, its model and effort
/// left as they were, relaunches the live session on its own row — the
/// same agent and model need no new one — rather than leave it running on
/// the skills it was first briefed on: the skills a running session loads
/// are not on its own row, read instead off the pin the scheduler last
/// applied, so a skills-only change must move that mark as surely as a
/// model change does (babysitting-a-request-by-hand).
#[tokio::test]
async fn a_second_ask_that_moves_only_the_skills_restarts_the_live_keeper() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    h.flush_scheduler().await;

    let asked: Value = h
        .json(
            babysit(
                &repo,
                1,
                json!({"asked": true, "model": PIN, "skills": ["coding"]}),
            ),
            StatusCode::OK,
        )
        .await;
    let id = asked["id"].as_str().expect("a row").to_string();
    let session = idle_keeper(&h, &id).await;
    let first_launch = session.launch_id.clone();

    let moved: Value = h
        .json(
            babysit(
                &repo,
                1,
                json!({"asked": true, "model": PIN, "skills": ["research"]}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(moved["babysit_skills"], json!(["research"]));

    eventually(
        TIMEOUT,
        "the keeper to relaunch, its model and effort letting it keep its row",
        async || {
            sessions(&h, &id).await.into_iter().any(|s| {
                s.seat() == Some(Seat::Keeper)
                    && s.id == session.id
                    && s.status() == SessionStatus::Idle
                    && s.launch_id.is_some()
                    && s.launch_id != first_launch
            })
        },
    )
    .await;
    let launch = h.launch_file(&session.id).expect("a launch file");
    assert!(
        launch.system_prompt.contains("- research: "),
        "{}",
        launch.system_prompt
    );
    assert!(
        !launch.system_prompt.contains("- coding: "),
        "{}",
        launch.system_prompt
    );
}

/// A keeper pushes a fix onto the request's own head repository, not the
/// base repository's remote: a fork's head lives away from it, and the
/// command the briefing names must reach the fork, not `origin`
/// (babysitting-a-request-by-hand).
#[tokio::test]
async fn a_keeper_on_a_fork_is_told_to_push_to_the_forks_own_repository() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown {
        head_repo: "https://github.com/alice/widgets",
        ..Shown::open(&head)
    }));
    let repo = repository(&h, &path).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    h.flush_scheduler().await;

    let asked: Value = h
        .json(
            babysit(&repo, 1, json!({"asked": true, "model": PIN})),
            StatusCode::OK,
        )
        .await;
    let id = asked["id"].as_str().expect("a row").to_string();
    let session = idle_keeper(&h, &id).await;

    let told = h.told(&session.id);
    assert!(
        told.contains("git push 'https://github.com/alice/widgets.git' HEAD:'fix'"),
        "{told}"
    );
    assert!(
        !told.contains("git push origin"),
        "a fork's head is not origin's to push to: {told}"
    );
}

/// A keeper on the same repository as its base pushes through the
/// repository's own configured remote, not the HTTPS URL the forge always
/// reports for the head: an SSH-only remote could never push to that one
/// (babysitting-a-request-by-hand).
#[tokio::test]
async fn a_keeper_on_the_same_repository_pushes_through_the_configured_remote() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    h.flush_scheduler().await;

    let asked: Value = h
        .json(
            babysit(&repo, 1, json!({"asked": true, "model": PIN})),
            StatusCode::OK,
        )
        .await;
    let id = asked["id"].as_str().expect("a row").to_string();
    let session = idle_keeper(&h, &id).await;

    let told = h.told(&session.id);
    assert!(told.contains("git push 'origin' HEAD:'fix'"), "{told}");
}

/// A merge that deletes its head branch at once still lets teardown clean
/// up a commit the keeper already pushed: `ls-remote` finds no ref any
/// more, but the local tip is exactly the head the forge itself last read
/// for the request, which is confirmation enough that it is not only on
/// disk here (babysitting-a-request-by-hand).
#[tokio::test]
async fn a_merge_that_auto_deletes_the_head_branch_still_cleans_up_published_work() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    // The repository's own worker starts a fetch of its own the moment it
    // is created: waited out before anything that wakes it again, since
    // one still under way would answer its own remaining calls from a
    // later script instead of this one.
    eventually(TIMEOUT, "the first fetch to end", async || {
        stub.fetches() >= 1
    })
    .await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    h.flush_scheduler().await;

    let before = stub.fetches();
    let asked: Value = h
        .json(
            babysit(&repo, 1, json!({"asked": true, "model": PIN})),
            StatusCode::OK,
        )
        .await;
    let id = asked["id"].as_str().expect("a row").to_string();
    let session = idle_keeper(&h, &id).await;
    // The ask itself wakes a round of its own too
    // (`http::pull_requests`'s babysit handler): wait for it to finish
    // before the script changes below.
    eventually(TIMEOUT, "the ask's own fetch to finish", async || {
        stub.fetches() > before
    })
    .await;
    let worktree = PathBuf::from(session.worktree_path.clone().unwrap());
    let branch = format!("ariadne/keep-{id}");

    // The keeper pushes its fix to the request's head branch.
    sh(
        &worktree,
        "echo b > b.txt && git add b.txt && \
         git -c user.email=t@t -c user.name=t commit -qm b",
    );
    let pushed = sh(&worktree, "git rev-parse HEAD");
    sh(&worktree, &format!("git push -q origin {branch}:fix"));

    // GitHub records the pushed head, merges it, and deletes its head
    // branch — all before Ariadne's own teardown ever runs.
    sh(&path, "git push -q origin --delete fix");
    stub.reprogram(script(&Shown {
        state: "MERGED",
        ..Shown::open(&pushed)
    }));
    h.state.forge_poll.wake(&repo);

    eventually(
        TIMEOUT,
        "the keeper session to end, its worktree to go and its branch with it",
        async || {
            !h.session_status(&session).await.is_live()
                && !worktree.exists()
                && sh(&path, "git branch --list ariadne/keep-*").is_empty()
        },
    )
    .await;
    eventually(TIMEOUT, "Ariadne to stop working on it", async || {
        h.store.get_pull_request(&id).await.is_err()
    })
    .await;
}

/// A source branch that disappears without a merge is not proof of
/// anything: the forge's last recorded head is the one the keeper itself
/// pushed, but nobody merged it, so teardown must still preserve the
/// branch naming it rather than trust that head as it would once the
/// request actually landed (babysitting-a-request-by-hand).
#[tokio::test]
async fn a_branch_whose_source_vanished_before_any_merge_is_preserved() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    // The repository's own worker starts a fetch of its own the moment it
    // is created: waited out before anything that wakes it again, since
    // one still under way would answer its own remaining calls from a
    // later script instead of this one.
    eventually(TIMEOUT, "the first fetch to end", async || {
        stub.fetches() >= 1
    })
    .await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    h.flush_scheduler().await;

    let before = stub.fetches();
    let asked: Value = h
        .json(
            babysit(&repo, 1, json!({"asked": true, "model": PIN})),
            StatusCode::OK,
        )
        .await;
    let id = asked["id"].as_str().expect("a row").to_string();
    let session = idle_keeper(&h, &id).await;
    // The ask itself wakes a round of its own too
    // (`http::pull_requests`'s babysit handler): wait for it to finish
    // before the script changes below.
    eventually(TIMEOUT, "the ask's own fetch to finish", async || {
        stub.fetches() > before
    })
    .await;
    let worktree = PathBuf::from(session.worktree_path.clone().unwrap());
    let branch = format!("ariadne/keep-{id}");

    // The keeper pushes a fix, the forge reads it as the request's head,
    // and then — before anybody merges it — its source branch vanishes:
    // force-deleted, or a fork the user removed.
    sh(
        &worktree,
        "echo b > b.txt && git add b.txt && \
         git -c user.email=t@t -c user.name=t commit -qm b",
    );
    let pushed = sh(&worktree, "git rev-parse HEAD");
    sh(&worktree, &format!("git push -q origin {branch}:fix"));
    sh(&path, "git push -q origin --delete fix");
    stub.reprogram(script(&Shown::open(&pushed)));
    fetch_again(&h, &stub, &repo).await;

    let _: Value = h
        .json(babysit(&repo, 1, json!({"asked": false})), StatusCode::OK)
        .await;
    eventually(TIMEOUT, "the keeper session to end", async || {
        !h.session_status(&session).await.is_live()
    })
    .await;
    eventually(TIMEOUT, "Ariadne to stop working on it", async || {
        h.store.get_pull_request(&id).await.is_err()
    })
    .await;
    assert_eq!(
        sh(&path, &format!("git rev-parse {branch}")),
        pushed,
        "the branch naming the unmerged commit is left too"
    );
}

/// A keeper on a fork is reached the way the configured remote reaches its
/// own repository, not the plain HTTPS URL the forge always reports for a
/// head: a private fork needs the same credentials the base already has,
/// which an SSH remote does not carry over HTTPS
/// (babysitting-a-request-by-hand).
#[tokio::test]
async fn a_keeper_on_a_fork_pushes_through_the_configured_remotes_own_scheme() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown {
        head_repo: "https://github.com/alice/widgets",
        ..Shown::open(&head)
    }));
    let repo = repository(&h, &path).await;
    sh(
        &path,
        "git remote set-url origin git@github.com:acme/widgets.git",
    );
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    h.flush_scheduler().await;

    let asked: Value = h
        .json(
            babysit(&repo, 1, json!({"asked": true, "model": PIN})),
            StatusCode::OK,
        )
        .await;
    let id = asked["id"].as_str().expect("a row").to_string();
    let session = idle_keeper(&h, &id).await;

    let told = h.told(&session.id);
    assert!(
        told.contains("git push 'git@github.com:alice/widgets.git' HEAD:'fix'"),
        "{told}"
    );
}

/// A keeper on a fork pushes through the configured remote's own push
/// URL, not the one it fetches from, where a remote reads over one
/// protocol and writes over another: the fetch and the push are not
/// always the same credentials (babysitting-a-request-by-hand).
#[tokio::test]
async fn a_keeper_on_a_fork_pushes_through_the_configured_remotes_own_push_url() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown {
        head_repo: "https://github.com/alice/widgets",
        ..Shown::open(&head)
    }));
    let repo = repository(&h, &path).await;
    sh(
        &path,
        "git remote set-url origin https://github.com/acme/widgets.git && \
         git remote set-url --push origin git@github.com:acme/widgets.git",
    );
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    h.flush_scheduler().await;

    let asked: Value = h
        .json(
            babysit(&repo, 1, json!({"asked": true, "model": PIN})),
            StatusCode::OK,
        )
        .await;
    let id = asked["id"].as_str().expect("a row").to_string();
    let session = idle_keeper(&h, &id).await;

    let told = h.told(&session.id);
    assert!(
        told.contains("git push 'git@github.com:alice/widgets.git' HEAD:'fix'"),
        "the push command follows the push URL's own scheme: {told}"
    );
}

/// A keeper fetches a fork's head through the configured remote's own
/// push URL too, where the head is not already on disk: a private fork
/// needs authenticated transport to be read as surely as to be written,
/// and the push URL is the one the user's credentials are actually set
/// up for — the fetch URL is often plain HTTPS even where the push one is
/// SSH, since fetching never used to need to authenticate
/// (babysitting-a-request-by-hand).
#[tokio::test]
async fn a_keeper_fetches_a_forks_head_through_the_configured_remotes_own_push_url() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, _head) = checkout(&h);
    let repo = repository(&h, &path).await;
    sh(
        &path,
        "git remote set-url origin https://github.com/acme/widgets.git && \
         git remote set-url --push origin git@github.com:acme/widgets.git",
    );

    // The fork holds a commit of its own, never fetched into the base
    // checkout: a scratch clone pushes it to the fork's own bare remote,
    // which the push URL's rewrite — `git@github.com:alice/widgets.git`
    // — is mapped to, standing in for the fork the forge would otherwise
    // name.
    let fork_remote = h.at("fork.git");
    let scratch = h.at("fork-scratch");
    sh(
        &path,
        &format!(
            "git init -q --bare '{}' && \
             git clone -q '{}' '{}'",
            fork_remote.display(),
            path.display(),
            scratch.display(),
        ),
    );
    sh(
        &scratch,
        &format!(
            "git checkout -q fix && echo c > c.txt && git add c.txt && \
             git -c user.email=t@t -c user.name=t commit -qm c && \
             git remote add fork '{}' && git push -q fork fix",
            fork_remote.display(),
        ),
    );
    let fork_head = sh(&scratch, "git rev-parse fix");
    sh(
        &path,
        &format!(
            "git config 'url.{}.insteadOf' git@github.com:alice/widgets.git",
            fork_remote.display(),
        ),
    );

    stub.reprogram(script(&Shown {
        head_repo: "https://github.com/alice/widgets",
        ..Shown::open(&fork_head)
    }));
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    h.flush_scheduler().await;

    let asked: Value = h
        .json(
            babysit(&repo, 1, json!({"asked": true, "model": PIN})),
            StatusCode::OK,
        )
        .await;
    let id = asked["id"].as_str().expect("a row").to_string();
    let session = idle_keeper(&h, &id).await;
    let worktree = PathBuf::from(session.worktree_path.clone().unwrap());

    assert_eq!(
        sh(&worktree, "git rev-parse HEAD"),
        fork_head,
        "the fork's head, fetched through the push URL's own transport"
    );
}

/// A keeper's agent that comes up and exits at once — a broken binary, a
/// pin that will not run — spends the same spawn-retry budget a dead
/// reviewer launch does (`start_pull_request_session`), on a budget key of
/// its own: three dead launches, and Ariadne stops trying, rather than a
/// fresh session every pass for as long as the row lives
/// (babysitting-a-request-by-hand).
#[tokio::test]
async fn a_keeper_whose_agent_dies_the_moment_it_starts_gives_up_after_the_budget() {
    let stub = stub_forge_cli(json!([]));
    let timeouts = Timeouts {
        full_reconcile: RUNS_OUT,
        dead_launch_patience: Duration::from_secs(300),
        ..Timeouts::default()
    };
    let h = harness()
        .scheduler()
        .dying_agent()
        .timeouts(timeouts)
        .forge_cli(&stub)
        .await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    let mut rows: Vec<Value> = Vec::new();
    eventually(TIMEOUT, "the request to be listed", async || {
        rows = h.pull_requests("/v1/pull-requests").await;
        rows.len() == 1
    })
    .await;

    let asked: Value = h
        .json(
            babysit(&repo, 1, json!({"asked": true, "model": PIN})),
            StatusCode::OK,
        )
        .await;
    let id = asked["id"].as_str().expect("a row").to_string();

    // Each dead launch is driven and observed on its own, with the full
    // timeout to itself, rather than all three raced against one shared
    // wait: a host under load may take a while to notice any one of them
    // dead, but this still holds once it does, whatever that takes.
    for attempt in 1..=SPAWN_RETRY_BUDGET as usize {
        eventually(
            timeouts.dead_launch_patience,
            "the next dead launch to be counted",
            async || {
                h.state.forge_poll.wake(&repo);
                let rows = sessions(&h, &id).await;
                rows.len() >= attempt && rows.iter().all(|s| !s.status().is_live())
            },
        )
        .await;
    }
    // A pass that finds a keeper gone before its row says so starts the next
    // one uncounted, so the dead rows alone do not say the budget is out: the
    // mark of the give-up does.
    eventually(TIMEOUT, "the keeper to be given up on", async || {
        h.state.forge_poll.wake(&repo);
        let row = h.store.get_pull_request(&id).await.unwrap();
        row.keeper_given_up_at.is_some()
            && sessions(&h, &id)
                .await
                .iter()
                .all(|s| !s.status().is_live())
    })
    .await;

    // And nothing has been started again: given up on, rather than between
    // two launches. Three more wakes is what "a tick later" needs proving,
    // and a flush sent after them is what proves they ran, rather than a
    // wait that only bets they were fast enough.
    let exhausted = sessions(&h, &id).await.len();
    for _ in 0..3 {
        h.state.forge_poll.wake(&repo);
    }
    h.flush_scheduler().await;
    assert_eq!(
        sessions(&h, &id).await.len(),
        exhausted,
        "a keeper given up on after the budget is not spawned again"
    );
}

/// Asking needs a model the catalog holds, and a skill a task agent is
/// staffed on. A refusal starts no work. A request that a task already
/// keeps is refused with 409, regardless of its author.
#[tokio::test]
async fn asking_is_refused_with_no_model_an_unknown_one_an_untaskable_skill_or_the_wrong_request() {
    let stub = stub_forge_cli(json!([]));
    let h = harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    // The repository's own worker starts a fetch of its own the moment it
    // is created: waited out before the first script change below, since
    // one still under way would answer its own remaining calls from the
    // new script instead of this one. None of the refused asks below wake
    // a fetch of their own (each is refused before reaching that point),
    // so this one wait covers every reprogram this test makes.
    eventually(TIMEOUT, "the first fetch to end", async || {
        stub.fetches() >= 1
    })
    .await;

    h.error(
        babysit(&repo, 1, json!({"asked": true})),
        StatusCode::BAD_REQUEST,
    )
    .await;
    h.error(
        babysit(&repo, 1, json!({"asked": true, "model": "nosuch:model"})),
        StatusCode::BAD_REQUEST,
    )
    .await;
    h.error(
        babysit(
            &repo,
            1,
            json!({"asked": true, "model": PIN, "skills": ["orchestration"]}),
        ),
        StatusCode::BAD_REQUEST,
    )
    .await;
    h.error(
        babysit(
            &repo,
            1,
            json!({"asked": true, "model": PIN, "skills": ["pr-reviewer"]}),
        ),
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

    // A request not open is refused once asking actually starts work.
    stub.reprogram(script(&Shown {
        state: "CLOSED",
        ..Shown::open(&head)
    }));
    h.error(
        babysit(&repo, 1, json!({"asked": true, "model": PIN})),
        StatusCode::CONFLICT,
    )
    .await;

    // A request a task already keeps is refused too: `origin_task_id` on
    // its row is enough to prove it, with no need to drive a whole task
    // through its own workflow just to set it.
    stub.reprogram(script(&Shown::open(&head)));
    let goal = h
        .store
        .create_goal(ariadne_store::NewGoal {
            base_branch: None,
            workflow: None,
            title: "Widgets".into(),
            description: "d".into(),
            issue_url: None,
            repository_id: repo.clone(),
            pin: ariadne_store::AgentPin {
                model: "stub:m".into(),
                effort: None,
            },
        })
        .await
        .unwrap();
    let task = h
        .store
        .create_task(ariadne_store::NewTask {
            goal_id: goal.id.clone(),
            repo_id: repo.clone(),
            title: "Fix widgets".into(),
            description: "d".into(),
            agents: Vec::new(),
            depends_on: Vec::new(),
        })
        .await
        .unwrap();
    h.store
        .upsert_pull_request(ariadne_store::NewPullRequest {
            repository_id: repo.clone(),
            number: 1,
            url: "https://github.com/acme/widgets/pull/1".into(),
            role: "author".into(),
            origin_task_id: Some(task.id),
        })
        .await
        .unwrap();
    h.error(
        babysit(&repo, 1, json!({"asked": true, "model": PIN})),
        StatusCode::CONFLICT,
    )
    .await;
}

/// The open task of the babysit on request 1.
async fn babysit_task(h: &Harness, repo: &str) -> ariadne_store::Task {
    h.store
        .active_pr_task(repo, 1, ariadne_core::workflow::PrOperation::Babysit)
        .await
        .unwrap()
        .expect("the babysit's task")
}

/// Asking Ariadne to babysit makes one goal-less task in the fixed `babysit`
/// column, and the keeper session is that task's agent: the task and the
/// request's own DTO name each other, and no goal or orchestrator exists. A
/// repeated ask keeps the task and its session.
#[tokio::test]
async fn a_babysit_is_one_goal_less_task_and_a_repeat_keeps_it() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    h.flush_scheduler().await;
    let asked: Value = h
        .json(
            babysit(
                &repo,
                1,
                json!({"asked": true, "model": PIN, "skills": ["coding"]}),
            ),
            StatusCode::OK,
        )
        .await;
    let id = asked["id"].as_str().expect("a row").to_string();
    let session = idle_keeper(&h, &id).await;

    let open = babysit_task(&h, &repo).await;
    assert!(h.store.list_goals(&[]).await.unwrap().is_empty(), "no goal");
    assert_eq!(session.goal_id, None);
    assert!(
        h.sessions_of(&open.id)
            .await
            .iter()
            .all(|s| s.seat.as_deref() == Some("keeper")),
        "no orchestrator plans it"
    );
    let task: Value = h.get(&format!("/v1/tasks/{}", open.id)).await;
    assert_eq!(task["goal_id"], Value::Null);
    assert_eq!(task["status"], "in_progress");
    assert_eq!(task["step"], "babysit");
    assert_eq!(task["operation"], "babysit");
    assert_eq!(task["workflow"], "pr-babysit");
    assert_eq!(task["agents"].as_array().unwrap().len(), 1);
    assert_eq!(task["agents"][0]["skills"], json!(["pr-babysit", "coding"]));
    assert_eq!(task["agents"][0]["session_id"], session.id);
    assert_eq!(session.task_id.as_deref(), Some(open.id.as_str()));
    let row: Value = h.get(&format!("/v1/pull-requests/{id}")).await;
    assert_eq!(row["operations"][0]["operation"], "babysit");
    assert_eq!(row["operations"][0]["task_id"], open.id);

    // Asked again on the same pin: the task and session stay.
    let _: Value = h
        .json(
            babysit(&repo, 1, json!({"asked": true, "model": PIN})),
            StatusCode::OK,
        )
        .await;
    h.flush_scheduler().await;
    assert_eq!(babysit_task(&h, &repo).await.id, open.id);
    assert!(h.store.list_goals(&[]).await.unwrap().is_empty());
    assert!(h.session_status(&session).await.is_live());
    assert_eq!(sessions(&h, &id).await.len(), 1);
}

/// Stopping the babysit cancels its task and takes the keeper down; the
/// request's next ask is a new task, and the old one stays as history with
/// its session.
#[tokio::test]
async fn stopping_a_babysit_cancels_its_task_and_the_next_ask_starts_a_new_one() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    h.flush_scheduler().await;
    let asked: Value = h
        .json(
            babysit(&repo, 1, json!({"asked": true, "model": PIN})),
            StatusCode::OK,
        )
        .await;
    let id = asked["id"].as_str().unwrap().to_string();
    let session = idle_keeper(&h, &id).await;
    let first = babysit_task(&h, &repo).await;

    let _: Value = h
        .json(babysit(&repo, 1, json!({"asked": false})), StatusCode::OK)
        .await;
    assert_eq!(
        h.status(&first.id).await,
        ariadne_core::TaskStatus::Cancelled
    );
    eventually(
        TIMEOUT,
        "the keeper session and its request to end",
        async || {
            !h.session_status(&session).await.is_live()
                && h.store.get_pull_request(&id).await.is_err()
        },
    )
    .await;

    let _: Value = h
        .json(
            babysit(&repo, 1, json!({"asked": true, "model": PIN})),
            StatusCode::OK,
        )
        .await;
    let second = babysit_task(&h, &repo).await;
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
}

/// A request that merges finishes the babysit's task and takes the keeper
/// down.
#[tokio::test]
async fn a_merged_request_finishes_its_babysit_task() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    h.flush_scheduler().await;
    let asked: Value = h
        .json(
            babysit(&repo, 1, json!({"asked": true, "model": PIN})),
            StatusCode::OK,
        )
        .await;
    let id = asked["id"].as_str().unwrap().to_string();
    let session = idle_keeper(&h, &id).await;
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
    eventually(TIMEOUT, "the keeper to end", async || {
        !h.session_status(&session).await.is_live()
    })
    .await;
}

/// A closed request fails its task and leaves the failure visible: the
/// failed task stays the request's open one.
#[tokio::test]
async fn a_closed_request_fails_its_babysit_task() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    h.flush_scheduler().await;
    let asked: Value = h
        .json(
            babysit(&repo, 1, json!({"asked": true, "model": PIN})),
            StatusCode::OK,
        )
        .await;
    let id = asked["id"].as_str().unwrap().to_string();
    let session = idle_keeper(&h, &id).await;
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
    assert_eq!(babysit_task(&h, &repo).await.id, task_id);
    eventually(TIMEOUT, "the keeper to end", async || {
        !h.session_status(&session).await.is_live()
    })
    .await;
}

/// The babysit column's band decides which models a babysit accepts: a model
/// the user ranked outside it, or never ranked, is refused and starts no
/// task.
#[tokio::test]
async fn a_babysit_refuses_a_model_outside_the_workflow_band() {
    let stub = stub_forge_cli(json!([]));
    let h = harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    eventually(TIMEOUT, "the first fetch to end", async || {
        stub.fetches() >= 1
    })
    .await;
    h.store
        .set_model_ranks(&[("stub:strong", Some(ariadne_core::models::ModelRank::Fast))])
        .await
        .unwrap();
    for model in ["stub:strong", "stub:unranked"] {
        let error = h
            .error(
                babysit(&repo, 1, json!({"asked": true, "model": model})),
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

/// Cancelling the babysit's task from the board stops the babysit: the ask
/// on the request goes with it, so no later pass starts a session for a
/// babysit nobody owns.
#[tokio::test]
async fn cancelling_the_babysit_task_stops_the_babysit_and_it_stays_stopped() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    h.flush_scheduler().await;
    let asked: Value = h
        .json(
            babysit(&repo, 1, json!({"asked": true, "model": PIN})),
            StatusCode::OK,
        )
        .await;
    let id = asked["id"].as_str().unwrap().to_string();
    let session = idle_keeper(&h, &id).await;
    let task = babysit_task(&h, &repo).await;

    let cancelled: Value = h
        .json(
            post_json(&format!("/v1/tasks/{}/cancel", task.id), json!({})),
            StatusCode::OK,
        )
        .await;
    assert_eq!(cancelled["status"], "cancelled");
    eventually(TIMEOUT, "the keeper session to end", async || {
        !h.session_status(&session).await.is_live()
    })
    .await;
    h.flush_scheduler().await;
    let live = h
        .store
        .list_sessions(SessionFilter {
            live_only: true,
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(live.is_empty(), "no session starts after the cancel");
    if let Ok(row) = h.store.get_pull_request(&id).await {
        assert!(!row.babysit_asked, "the ask went with the task");
    }
}

/// A keeper from before operation tasks is not adopted: it runs on with no
/// task until the user asks again, and the ask puts a session under the new
/// task on the same worktree.
#[tokio::test]
async fn a_keeper_from_before_operation_tasks_runs_on_until_an_ask_puts_it_under_one() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    h.flush_scheduler().await;
    let asked: Value = h
        .json(
            babysit(&repo, 1, json!({"asked": true, "model": PIN})),
            StatusCode::OK,
        )
        .await;
    let id = asked["id"].as_str().unwrap().to_string();
    let session = idle_keeper(&h, &id).await;
    let worktree = session.worktree_path.clone().unwrap();
    // Take the task away and leave the ask: the row a build without
    // operation tasks wrote. Under the request's lock, so no pass reads the
    // task half gone.
    let held = h.store.pr_operation_lock(&repo, 1).await;
    h.store
        .end_pr_operation(
            &repo,
            1,
            ariadne_core::workflow::PrOperation::Babysit,
            ariadne_store::PrOperationEnd::Cancelled,
            "as before operation tasks",
        )
        .await
        .unwrap();
    drop(held);
    h.flush_scheduler().await;
    assert!(h.session_status(&session).await.is_live(), "it runs on");

    let _: Value = h
        .json(
            babysit(&repo, 1, json!({"asked": true, "model": PIN})),
            StatusCode::OK,
        )
        .await;
    let task = babysit_task(&h, &repo).await;
    let mut owned = None;
    eventually(TIMEOUT, "a keeper under the new task", async || {
        h.flush_scheduler().await;
        owned = h
            .sessions_of(&task.id)
            .await
            .into_iter()
            .find(|s| s.status().is_live());
        owned.is_some()
    })
    .await;
    let owned = owned.unwrap();
    assert_ne!(owned.id, session.id);
    assert_eq!(owned.worktree_path.as_deref(), Some(worktree.as_str()));
    assert!(!h.session_status(&session).await.is_live());
}

/// Two asks at once make one task between them.
#[tokio::test]
async fn two_babysit_asks_at_once_make_one_task() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    h.flush_scheduler().await;
    let ask = || h.send(babysit(&repo, 1, json!({"asked": true, "model": PIN})));
    let (a, b) = tokio::join!(ask(), ask());
    assert_eq!(a.0, StatusCode::OK);
    assert_eq!(b.0, StatusCode::OK);
    let _ = babysit_task(&h, &repo).await;
    assert!(h.store.list_goals(&[]).await.unwrap().is_empty());
    assert_eq!(
        h.store.list_tasks(Default::default()).await.unwrap().len(),
        1
    );
}

/// A review of a request is independent of its babysit: each is a task of
/// its own, and stopping one leaves the other open.
#[tokio::test]
async fn a_babysit_and_a_review_of_one_request_are_two_tasks() {
    use ariadne_core::workflow::PrOperation;
    let BothSeats {
        h,
        repo,
        keeper,
        reviewer,
        review_route,
        _stub,
        ..
    } = both_seats().await;
    let babysit = babysit_task(&h, &repo).await;
    let review = h
        .store
        .active_pr_task(&repo, 1, PrOperation::Review)
        .await
        .unwrap()
        .expect("the review's task");
    assert_ne!(babysit.id, review.id);
    assert_eq!(keeper.task_id.as_deref(), Some(babysit.id.as_str()));
    assert_eq!(reviewer.task_id.as_deref(), Some(review.id.as_str()));
    assert_eq!(keeper.goal_id, None);
    assert_eq!(reviewer.goal_id, None);

    let _: Value = h
        .json(
            put_json(&review_route, json!({"asked": false})),
            StatusCode::OK,
        )
        .await;
    assert_eq!(
        h.status(&review.id).await,
        ariadne_core::TaskStatus::Cancelled
    );
    assert_eq!(
        h.status(&babysit.id).await,
        ariadne_core::TaskStatus::InProgress
    );
}

#[tokio::test]
async fn a_draft_kept_by_hand_is_marked_ready() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    let mut shown = Shown::open(&head);
    shown.checks = "SUCCESS";
    shown.mergeable = "DRAFT";
    let mut answers = script(&shown);
    for entry in answers.as_array_mut().unwrap() {
        if entry["args"] == json!(["pr", "list"]) || entry["args"] == json!(["pr", "view"]) {
            let mut value: Value = serde_json::from_str(entry["stdout"].as_str().unwrap()).unwrap();
            let read = if value.is_array() {
                &mut value[0]
            } else {
                &mut value
            };
            read["isDraft"] = json!(true);
            read["mergeable"] = json!("MERGEABLE");
            entry["stdout"] = json!(value.to_string());
        }
    }
    let entries = answers.as_array_mut().unwrap();
    entries.insert(
        0,
        answer(
            &["api", "repos/acme/widgets/pulls/1"],
            0,
            r#"{"node_id":"PR_one"}"#,
        ),
    );
    entries.insert(0, answer(&["api", "graphql", "--hostname", "github.com", "-f", "query=mutation($id: ID!) { markPullRequestReadyForReview(input: {pullRequestId: $id}) { pullRequest { isDraft } } }"], 0, r#"{"data":{"markPullRequestReadyForReview":{"pullRequest":{"isDraft":false}}}}"#));
    stub.reprogram(answers);
    let repo = repository(&h, &path).await;
    eventually(TIMEOUT, "the first fetch", async || stub.fetches() >= 1).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    let _: Value = h
        .json(
            babysit(
                &repo,
                1,
                json!({"asked": true, "model": PIN, "skills": ["coding"]}),
            ),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the draft mark", async || {
        stub.invocations().iter().any(|c| {
            c.args
                .iter()
                .any(|a| a.contains("markPullRequestReadyForReview"))
        })
    })
    .await;
}

// Head delivery to one seat must not consume the other seat's head.
#[tokio::test]
async fn keeper_push_and_external_push_reach_the_reviewer_independently() {
    let release_dir = tempfile::tempdir().unwrap();
    let release = release_dir.path().join("release");
    let mut turn = crate::common::acp::script();
    let mut held = turn["prompts"][0].clone();
    held["wait_for"] = json!(release.display().to_string());
    let first = turn["prompts"][0].clone();
    turn["prompts"] = json!([first.clone(), held, first]);
    let BothSeats {
        h,
        _stub: stub,
        repo,
        keeper,
        reviewer,
        ..
    } = both_seats_script(Some(turn)).await;
    let worktree = PathBuf::from(keeper.worktree_path.clone().unwrap());
    h.launcher
        .acp
        .send_prompt(&reviewer.id, "Hold this review.".into())
        .unwrap();
    eventually(TIMEOUT, "the review to pause", async || {
        release.with_extension("reached").exists()
    })
    .await;
    sh(
        &worktree,
        "git -c user.name=Test -c user.email=test@example.com commit --allow-empty -m fix",
    );
    let own = sh(&worktree, "git rev-parse HEAD");
    let count = h.prompts_to(&keeper).len();
    stub.reprogram(script(&Shown {
        author: "dependabot[bot]",
        ..Shown::open(&own)
    }));
    fetch_again(&h, &stub, &repo).await;
    assert_quiet(async || {
        assert_eq!(h.prompts_to(&keeper).len(), count);
    })
    .await;
    std::fs::write(&release, "").unwrap();
    eventually(
        TIMEOUT,
        "the reviewer to hear the keeper push",
        async || {
            h.prompts_to(&reviewer)
                .iter()
                .any(|p| p.contains("new head") && p.contains(&own))
        },
    )
    .await;

    std::fs::remove_file(&release).unwrap();
    std::fs::remove_file(release.with_extension("reached")).unwrap();
    h.launcher
        .acp
        .send_prompt(&keeper.id, "Hold this turn.".into())
        .unwrap();
    eventually(TIMEOUT, "the keeper to pause", async || {
        release.with_extension("reached").exists()
    })
    .await;
    let external = sh(&worktree, "git rev-parse HEAD~1");
    stub.reprogram(script(&Shown {
        author: "dependabot[bot]",
        ..Shown::open(&external)
    }));
    fetch_again(&h, &stub, &repo).await;
    eventually(
        TIMEOUT,
        "the reviewer to hear the external push",
        async || {
            h.prompts_to(&reviewer)
                .iter()
                .any(|p| p.contains("new head") && p.contains(&external))
        },
    )
    .await;
    std::fs::write(&release, "").unwrap();
    eventually(
        TIMEOUT,
        "the keeper to hear the external push",
        async || {
            h.prompts_to(&keeper)
                .iter()
                .any(|p| p.contains("New head:") && p.contains(&external))
        },
    )
    .await;
}

/// While the host is held, an ask for a keeper or a reviewer starts no
/// session, and the operation's task says why it waits (hosts,
/// scheduler-attention-and-watchdogs). When the hold lifts, the session starts
/// with no new ask, and no periodic pass is near.
async fn a_held_host_starts_the_operation_when_the_hold_lifts(seat: Seat) {
    use crate::host_load::{FULL, held, limits, push_limits, waits_on_memory};
    let stub = stub_forge_cli(json!([]));
    let h = harness()
        .timeouts(Timeouts {
            cancel_grace: RUNS_OUT / 10,
            forge_wake_debounce: RUNS_OUT / 100,
            ..crate::host_load::timeouts()
        })
        .scheduler()
        .forge_cli(&stub)
        .host_load(FULL)
        .await;
    held(&h, true).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown {
        author: "dependabot[bot]",
        ..Shown::open(&head)
    }));
    let repo = repository(&h, &path).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    let route = match seat {
        Seat::Keeper => "ariadne-babysit",
        _ => "ariadne-review",
    };
    let asked: Value = h
        .json(
            put_json(
                &format!("/v1/repositories/{repo}/pull-requests/1/{route}"),
                json!({"asked": true, "model": PIN}),
            ),
            StatusCode::OK,
        )
        .await;
    let id = asked["id"].as_str().expect("a row").to_string();
    let row: Value = h.get(&format!("/v1/pull-requests/{id}")).await;
    let task = row["operations"][0]["task_id"]
        .as_str()
        .expect("the operation's task")
        .to_string();
    let reason = || async {
        let dto: Value = h.get(&format!("/v1/tasks/{task}")).await;
        dto["reason"].as_str().map(str::to_string)
    };
    eventually(TIMEOUT, "the reason of the held operation", async || {
        reason().await.is_some_and(|r| waits_on_memory(&r))
    })
    .await;
    h.flush_scheduler().await;
    assert!(
        sessions(&h, &id)
            .await
            .iter()
            .all(|s| s.seat() != Some(seat)),
        "no session starts on a held host"
    );

    push_limits(&h, limits(None)).await;
    held(&h, false).await;
    eventually(TIMEOUT, "the session once the hold lifts", async || {
        sessions(&h, &id).await.iter().any(|s| {
            s.seat() == Some(seat) && s.status() == SessionStatus::Idle && s.launched_at.is_some()
        })
    })
    .await;
    assert_eq!(reason().await, None);
}

#[tokio::test]
async fn a_held_host_starts_no_keeper_until_the_hold_lifts() {
    a_held_host_starts_the_operation_when_the_hold_lifts(Seat::Keeper).await;
}

#[tokio::test]
async fn a_held_host_starts_no_reviewer_until_the_hold_lifts() {
    a_held_host_starts_the_operation_when_the_hold_lifts(Seat::Reviewer).await;
}

/// A harness that runs one agent at a time, with a calm sample in and no wait
/// between two starts but for a newer sample
/// (scheduler-attention-and-watchdogs, "Starts that are paced", "Agents at
/// work"), and the request that the stub forge shows.
async fn one_agent_at_a_time(stub: &StubForgeCli) -> (Harness, String, String) {
    use crate::agent_starts::{CALM, push_agent_limit, sample};
    let h = harness()
        .timeouts(Timeouts {
            cancel_grace: RUNS_OUT / 10,
            forge_wake_debounce: RUNS_OUT / 100,
            agent_start_settle: Duration::ZERO,
            ..crate::host_load::timeouts()
        })
        .scheduler()
        .forge_cli(stub)
        .await;
    push_agent_limit(&h, 1).await;
    sample(&h, CALM);
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown {
        author: "dependabot[bot]",
        ..Shown::open(&head)
    }));
    let repo = repository(&h, &path).await;
    h.state.forge_poll.set_mode(&repo, Mode::WakeOnly);
    (h, repo, head)
}

/// Ask for `seat` on the request. Answers the request and the task of the
/// operation.
async fn ask_for(h: &Harness, repo: &str, seat: Seat) -> (String, String) {
    let body = json!({"asked": true, "model": PIN});
    let asked: Value = h
        .json(put_json(&ask_route(repo, seat), body), StatusCode::OK)
        .await;
    let id = asked["id"].as_str().unwrap().to_string();
    let kind = match seat {
        Seat::Keeper => "babysit",
        _ => "review",
    };
    let row: Value = h.get(&format!("/v1/pull-requests/{id}")).await;
    let task = row["operations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|operation| operation["operation"] == kind)
        .unwrap_or_else(|| panic!("no {kind} operation: {row}"))["task_id"]
        .as_str()
        .unwrap()
        .to_string();
    (id, task)
}

async fn task_reason(h: &Harness, task: &str) -> String {
    let dto: Value = h.get(&format!("/v1/tasks/{task}")).await;
    dto["reason"].as_str().unwrap_or_default().to_string()
}

/// While the agent of one operation is at work, the operation of the other
/// seat waits for the limit and spends no launch. It starts when that agent
/// ends its turn.
async fn an_operation_waits_for_a_place(at_work: Seat, waits: Seat) {
    use crate::agent_starts::{CALM, full_pass, hold_turns, sample, waits_for_limit};
    let stub = stub_forge_cli(json!([]));
    let (h, repo, _) = one_agent_at_a_time(&stub).await;
    let release = h.at("release");
    hold_turns(&h, "", &release);
    let (id, _) = ask_for(&h, &repo, at_work).await;
    let of = async |seat: Seat| {
        let mut all = sessions(&h, &id).await;
        all.retain(|s| s.seat() == Some(seat));
        all
    };
    eventually(TIMEOUT, "the first operation at work", async || {
        of(at_work)
            .await
            .iter()
            .any(|s| !h.prompts_to(s).is_empty())
    })
    .await;
    sample(&h, CALM);
    let (_, task) = ask_for(&h, &repo, waits).await;
    for _ in 0..=SPAWN_RETRY_BUDGET {
        full_pass(&h).await;
    }
    assert!(of(waits).await.is_empty());
    let reason = task_reason(&h, &task).await;
    assert!(waits_for_limit(&reason, 1), "{reason}");

    std::fs::write(&release, "").unwrap();
    idle_seat(&h, &id, waits, &[]).await;
    assert_eq!(task_reason(&h, &task).await, "");
}

#[tokio::test]
async fn a_babysit_operation_waits_for_a_place_under_the_agent_limit() {
    an_operation_waits_for_a_place(Seat::Reviewer, Seat::Keeper).await;
}

#[tokio::test]
async fn a_review_operation_waits_for_a_place_under_the_agent_limit() {
    an_operation_waits_for_a_place(Seat::Keeper, Seat::Reviewer).await;
}

/// The news of a request gives its idle agent a turn, which takes a place
/// too: it waits while the host is at its limit, and goes out once.
async fn the_news_waits_for_a_place(revived: bool) {
    use crate::agent_starts::{CALM, full_pass, hold_turns, revive, sample, waits_for_limit};
    let stub = stub_forge_cli(json!([]));
    let (h, repo, head) = one_agent_at_a_time(&stub).await;
    let (id, task) = ask_for(&h, &repo, Seat::Keeper).await;
    let keeper = idle_keeper(&h, &id).await;
    let release = h.at("release");
    hold_turns(&h, "", &release);
    sample(&h, CALM);
    ask_for(&h, &repo, Seat::Reviewer).await;
    eventually(TIMEOUT, "the reviewer at work", async || {
        sessions(&h, &id)
            .await
            .iter()
            .any(|s| s.seat() == Some(Seat::Reviewer) && !h.prompts_to(s).is_empty())
    })
    .await;
    if revived {
        revive(&h, &keeper).await;
    }

    stub.reprogram(script(&Shown {
        author: "dependabot[bot]",
        updated_at: "2026-10-02T00:00:00Z",
        comments: json!([
            {"id": 301, "user": {"login": "alice"}, "body": "One nit.",
             "created_at": "2099-10-02T00:00:00Z"}
        ]),
        ..Shown::open(&head)
    }));
    let told = |id: &str| {
        h.prompts_to(&keeper)
            .iter()
            .filter(|prompt| prompt.contains(id))
            .count()
    };
    h.state.forge_poll.wake(&repo);
    eventually(TIMEOUT, "the news to wait", async || {
        waits_for_limit(&task_reason(&h, &task).await, 1)
    })
    .await;
    full_pass(&h).await;
    assert_eq!(told("ic-301"), 0);
    assert!(waits_for_limit(&task_reason(&h, &task).await, 1));

    std::fs::write(&release, "").unwrap();
    eventually(TIMEOUT, "the news to reach the keeper", async || {
        told("ic-301") == 1
    })
    .await;
    assert_eq!(task_reason(&h, &task).await, "");
}

#[tokio::test]
async fn the_news_for_an_idle_keeper_waits_for_a_place_under_the_agent_limit() {
    the_news_waits_for_a_place(false).await;
}

/// A revived keeper says running and has no turn, so its news waits too.
#[tokio::test]
async fn the_news_for_a_revived_keeper_waits_for_a_place_under_the_agent_limit() {
    the_news_waits_for_a_place(true).await;
}

/// The task of a babysit cuts no branch, so its reads answer the change of
/// its request.
#[tokio::test]
async fn the_reads_of_a_babysit_task_answer_the_change_of_its_request() {
    let stub = stub_forge_cli(json!([]));
    let h = request_harness().forge_cli(&stub).await;
    let (path, head) = checkout(&h);
    stub.reprogram(script(&Shown::open(&head)));
    let repo = repository(&h, &path).await;
    let asked: Value = h
        .json(
            babysit(&repo, 1, json!({"asked": true, "model": PIN})),
            StatusCode::OK,
        )
        .await;
    idle_keeper(&h, asked["id"].as_str().expect("a row")).await;
    let task = babysit_task(&h, &repo).await.id;

    let tree: Value = h.get(&format!("/v1/tasks/{task}/tree")).await;
    assert_eq!(tree["head_sha"], head);
    assert_eq!(tree["base_sha"], sh(&path, "git merge-base main fix"));
    let (status, body) = h.send(get(&format!("/v1/tasks/{task}/diff"))).await;
    let diff = String::from_utf8(body).unwrap();
    assert_eq!(status, StatusCode::OK, "{diff}");
    assert!(diff.contains("+v2"), "{diff}");
}
