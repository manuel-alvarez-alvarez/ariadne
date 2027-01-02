//! Session pages contain only Ariadne work.
use std::sync::atomic::{AtomicU64, Ordering};

use crate::common;
use ariadne_api::sessions::{SessionEntryDto, SessionPageDto};
use ariadne_core::{AttentionReason, Seat, SessionStatus, TokenUsage};
use ariadne_daemon::forge::live::Live;
use ariadne_daemon::forge::pulls::ForgePullRequest;
use ariadne_store::{NewPullRequest, NewSession};
use axum::http::StatusCode;
use common::{Harness, get, harness};
use serde_json::Value;
use tracing::Instrument;
use tracing_subscriber::layer::{Context, SubscriberExt};
use tracing_subscriber::registry::LookupSpan;

/// One listing request, `query` being what follows the `?`.
async fn listing(h: &Harness, query: &str) -> SessionPageDto {
    h.get(&format!("/v1/sessions?{query}")).await
}

fn ids(page: &SessionPageDto) -> Vec<&str> {
    page.sessions
        .iter()
        .map(|session| session.id.as_str())
        .collect()
}

/// The one row of a page that answers a single session.
fn only(page: &SessionPageDto) -> &SessionEntryDto {
    assert_eq!(page.total, 1, "{:?}", ids(page));
    &page.sessions[0]
}

/// A directory named after a title: no space in it, since a path with one
/// cannot go in a URI.
fn slug(title: &str) -> String {
    title.replace(' ', "-")
}

/// One Ariadne session of its own, on a task titled `title` and a model of
/// `agent`: the row the listing reads a task, an agent, a title and a
/// directory off. Its worktree is `slug(title)` under the harness.
async fn ariadne_session(h: &Harness, title: &str, agent: &str) -> ariadne_store::AgentSession {
    let repo = h.repository(&h.at(&format!("repo-{}", slug(title)))).await;
    let task = h
        .store
        .create_standalone_task(ariadne_store::NewStandaloneTask {
            repo_id: repo.id,
            title: title.into(),
            description: "desc".into(),
            workflow: None,
            agents: vec![ariadne_store::NewTaskAgent::new(
                "",
                Vec::<String>::new(),
                common::test_pin(),
            )],
            base_branch: None,
            issue_url: None,
        })
        .await
        .unwrap();
    let agents = h.store.list_task_agents(&task.id).await.unwrap();
    h.store
        .create_session(NewSession {
            task_id: Some(task.id),
            seat: Some(Seat::Agent),
            task_agent_id: Some(agents[0].id.clone()),
            model: format!("{agent}:test-model"),
            effort: None,
            worktree_path: Some(h.at(&slug(title)).display().to_string()),
            pull_request_id: None,
        })
        .await
        .unwrap()
}

#[tokio::test]
async fn dir_narrows_the_listing_by_an_ariadne_sessions_worktree() {
    let h = harness().await;
    let session = ariadne_session(&h, "Ship the UI", "stub").await;
    ariadne_session(&h, "Ship the API", "stub").await;

    let page = listing(&h, &format!("dir={}", h.at(&slug("Ship the UI")).display())).await;

    assert_eq!(ids(&page), [session.id.as_str()]);
}

#[tokio::test]
async fn task_narrows_the_listing_to_one_tasks_sessions() {
    let h = harness().await;
    let cast = h.cast().await;
    let agent = h.agent_session(&cast, "develop").await;
    h.orchestrator_session(&cast.parent).await;

    let page = listing(&h, &format!("task={}", cast.task.id)).await;

    assert_eq!(ids(&page), [agent.id.as_str()]);
    assert_eq!(only(&page).title.as_deref(), Some(cast.task.title.as_str()));
    assert_eq!(only(&page).step.as_deref(), Some("develop"));
}

#[tokio::test]
async fn seat_narrows_the_listing_to_one_seat() {
    let h = harness().await;
    let cast = h.cast().await;
    let agent = h.agent_session(&cast, "develop").await;
    h.orchestrator_session(&cast.parent).await;

    let page = listing(&h, "seat=agent").await;

    assert_eq!(ids(&page), [agent.id.as_str()]);
    assert_eq!(only(&page).seat, Some(Seat::Agent));
}

#[tokio::test]
async fn status_narrows_the_listing_to_one_status() {
    let h = harness().await;
    let live = ariadne_session(&h, "Ship the UI", "stub").await;
    let ended = ariadne_session(&h, "Ship the API", "stub").await;
    h.set_status(&ended, SessionStatus::Exited).await;

    let page = listing(&h, "status=exited").await;
    assert_eq!(ids(&page), [ended.id.as_str()]);
    assert_eq!(only(&page).status, Some(SessionStatus::Exited));

    let live_page = listing(&h, "status=starting").await;
    assert_eq!(ids(&live_page), [live.id.as_str()]);
}

#[tokio::test]
async fn attention_narrows_the_listing_to_the_sessions_waiting_on_somebody() {
    let h = harness().await;
    let waiting = ariadne_session(&h, "Ship the UI", "stub").await;
    ariadne_session(&h, "Ship the API", "stub").await;
    h.raise(&waiting, AttentionReason::WaitingInput).await;

    let page = listing(&h, "attention=true").await;

    assert_eq!(ids(&page), [waiting.id.as_str()]);
    assert_eq!(
        only(&page).attention_reason,
        Some(AttentionReason::WaitingInput)
    );
}

#[tokio::test]
async fn all_lists_an_ended_ariadne_session() {
    let h = harness().await;
    let live = ariadne_session(&h, "Ship the UI", "stub").await;
    let ended = ariadne_session(&h, "Ship the API", "stub").await;
    h.set_status(&ended, SessionStatus::Exited).await;

    let page = listing(&h, "").await;
    assert_eq!(ids(&page), [live.id.as_str()]);

    let all = listing(&h, "all=true").await;

    assert_eq!(all.total, 2);
    assert!(ids(&all).contains(&ended.id.as_str()));
}

#[tokio::test]
async fn an_unreadable_cursor_is_refused() {
    let h = harness().await;

    let error = h
        .error(
            get("/v1/sessions?cursor=not-a-cursor"),
            StatusCode::BAD_REQUEST,
        )
        .await;

    assert_eq!(error.error.code, "invalid_cursor");
}

#[tokio::test]
async fn the_query_and_the_page_are_in_the_openapi_document() {
    let h = harness().await;

    let doc: Value = h.get("/api-docs/openapi.json").await;

    let operation = &doc["paths"]["/v1/sessions"]["get"];
    let mut names: Vec<&str> = operation["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|parameter| parameter["name"].as_str().unwrap())
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "agent",
            "all",
            "attention",
            "cursor",
            "dir",
            "limit",
            "pull_request",
            "q",
            "seat",
            "since",
            "status",
            "task",
            "tree",
            "until"
        ]
    );
    assert_eq!(
        operation["responses"]["200"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/SessionPageDto"
    );
    let page = &doc["components"]["schemas"]["SessionPageDto"];
    let mut fields: Vec<&str> = page["properties"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    fields.sort_unstable();
    assert_eq!(
        fields,
        ["next_cursor", "sessions", "total", "unreachable_hosts"]
    );
    assert!(doc["paths"]["/v1/sessions"]["post"].is_null());
    assert!(doc["paths"]["/v1/outside-sessions/resume"].is_null());
    let schemas = doc["components"]["schemas"].as_object().unwrap();
    for name in [
        "OutsideSessionDto",
        "NewSessionRequest",
        "ResumeOutsideSessionRequest",
        "SessionKind",
    ] {
        assert!(!schemas.contains_key(name));
    }
    assert!(schemas["SessionDto"]["properties"].get("title").is_none());
    for name in ["SessionDto", "SessionEntryDto"] {
        assert_eq!(
            schemas[name]["properties"]["host"]["type"], "string",
            "{name}"
        );
        assert_eq!(
            schemas[name]["properties"]["host_daemon_id"]["type"], "string",
            "{name}"
        );
    }
}

#[tokio::test]
async fn five_sessions_at_limit_two_are_three_pages_newest_first() {
    let h = harness().await;
    let mut expected = Vec::new();
    for i in 0..5 {
        let session = ariadne_session(&h, &format!("Session {i}"), "stub").await;
        h.idle_for(&session, (5 - i) * 3600).await;
        expected.insert(0, session.id);
    }
    let mut actual = Vec::new();
    let mut query = "limit=2".to_string();
    let mut sizes = Vec::new();
    loop {
        let page = listing(&h, &query).await;
        assert_eq!(page.total, 5);
        sizes.push(page.sessions.len());
        actual.extend(page.sessions.into_iter().map(|row| row.id));
        match page.next_cursor {
            Some(cursor) => query = format!("limit=2&cursor={cursor}"),
            None => break,
        }
    }
    assert_eq!(sizes, [2, 2, 1]);
    assert_eq!(actual, expected);
}

#[tokio::test]
async fn agent_task_directory_and_title_narrow_ariadne_sessions() {
    let h = harness().await;
    let wanted = ariadne_session(&h, "Fix Login", "one").await;
    ariadne_session(&h, "Ship docs", "two").await;
    for query in [
        "agent=one".to_string(),
        "q=LOGIN".to_string(),
        format!("task={}", wanted.task_id.as_deref().unwrap()),
        format!("dir={}", wanted.worktree_path.as_deref().unwrap()),
    ] {
        let page = listing(&h, &query).await;
        assert_eq!(ids(&page), [wanted.id.as_str()], "{query}");
    }
}

#[tokio::test]
async fn the_default_page_holds_the_last_seven_days_and_all_widens_it() {
    let h = harness().await;
    let recent = ariadne_session(&h, "Recent", "stub").await;
    let old = ariadne_session(&h, "Old", "stub").await;
    h.idle_for(&old, 8 * 24 * 3600).await;
    assert_eq!(ids(&listing(&h, "").await), [recent.id.as_str()]);
    assert_eq!(listing(&h, "all=true").await.total, 2);
    assert_eq!(listing(&h, "since=2000-01-01T00:00:00Z").await.total, 2);
    assert_eq!(listing(&h, "until=2000-01-01T00:00:00Z").await.total, 0);
}

#[tokio::test]
async fn removed_session_creation_routes_refuse_posts() {
    let h = harness().await;
    for (path, expected) in [
        ("/v1/sessions", StatusCode::METHOD_NOT_ALLOWED),
        ("/v1/outside-sessions/resume", StatusCode::NOT_FOUND),
    ] {
        let (status, _) = h.send(common::post_json(path, serde_json::json!({}))).await;
        assert_eq!(status, expected);
    }
}

#[tokio::test]
async fn cursor_preserves_precision_and_breaks_ties_by_agent_then_session() {
    let h = harness().await;
    let cast = h.cast().await;
    let db = sqlx::SqlitePool::connect(&format!("sqlite://{}", h.at("test.db").display()))
        .await
        .unwrap();
    for (id, agent, at, dir) in [
        ("z", "b", "2026-01-01T00:00:00.001500Z", "/work/alphabet"),
        ("b", "a", "2026-01-01T00:00:00.001500Z", "/work/alpha/sub"),
        ("a", "a", "2026-01-01T00:00:00.001500Z", "/work/alpha"),
        ("older", "a", "2026-01-01T00:00:00.001200Z", "/work/alpha"),
    ] {
        sqlx::query("INSERT INTO agent_sessions (id, task_id, seat, model, status, created_at, last_activity_at, worktree_path) VALUES (?, ?, 'orchestrator', ?, 'idle', ?, ?, ?)")
            .bind(id).bind(&cast.parent.id).bind(format!("{agent}:model")).bind(at).bind(at).bind(dir).execute(&db).await.unwrap();
    }
    db.close().await;
    let mut actual = Vec::new();
    let mut query = "all=true&limit=1".to_string();
    loop {
        let page = listing(&h, &query).await;
        actual.extend(page.sessions.into_iter().map(|row| row.id));
        match page.next_cursor {
            Some(cursor) => query = format!("all=true&limit=1&cursor={cursor}"),
            None => break,
        }
    }
    assert_eq!(actual, ["a", "b", "z", "older"]);
    let bounded = listing(&h, "all=true&dir=/work/alpha&since=2026-01-01T00:00:00.001500Z&until=2026-01-01T00:00:00.001500Z").await;
    assert_eq!(ids(&bounded), ["a", "b"]);
}

/// Every page of `query` in turn: the ids, and the totals each page gave.
async fn walk(h: &Harness, query: &str) -> (Vec<String>, Vec<usize>) {
    let (mut walked, mut totals) = (Vec::new(), Vec::new());
    let mut cursor = String::new();
    loop {
        let page = listing(h, &format!("{query}{cursor}")).await;
        totals.push(page.total);
        assert!(
            totals.len() <= page.total.max(1),
            "a row came twice: {walked:?}"
        );
        walked.extend(page.sessions.into_iter().map(|row| row.id));
        match page.next_cursor {
            Some(next) => cursor = format!("&cursor={next}"),
            None => return (walked, totals),
        }
    }
}

/// An idle session row as it stands in the database, whatever its values.
async fn raw_session(h: &Harness, parent: &str, id: &str, activity: Option<&str>, created: &str) {
    sqlx::query(
        "INSERT INTO agent_sessions (id, task_id, seat, model, status, created_at,
                                     last_activity_at, worktree_path)
         VALUES (?, ?, 'orchestrator', 'stub:model', 'idle', ?, ?, ?)",
    )
    .bind(id)
    .bind(parent)
    .bind(created)
    .bind(activity)
    .bind(format!("/work/{id}"))
    .execute(&h.db)
    .await
    .unwrap();
}

/// The moment orders the rows, not its text: the length of a fraction and the
/// offset say nothing. A row whose activity nothing can read comes last, and
/// is outside every bound.
#[tokio::test]
async fn the_moment_of_the_activity_orders_the_rows_whatever_its_text() {
    let h = harness().await;
    let parent = h.cast().await.parent.id;
    for (id, activity, created) in [
        (
            "whole",
            Some("2026-01-01T00:00:10Z"),
            "2025-01-01T00:00:00Z",
        ),
        (
            "same",
            Some("2026-01-01T00:00:10.000Z"),
            "2025-01-01T00:00:00Z",
        ),
        (
            "half",
            Some("2026-01-01T00:00:10.5Z"),
            "2025-01-01T00:00:00Z",
        ),
        (
            "fine",
            Some("2026-01-01T00:00:10.9999Z"),
            "2025-01-01T00:00:00Z",
        ),
        (
            "offset",
            Some("2026-01-01T02:00:10.250+02:00"),
            "2025-01-01T00:00:00Z",
        ),
        ("created", None, "2026-01-01T00:00:11.000Z"),
        ("unread-b", Some("yesterday"), "2027-01-01T00:00:00Z"),
        ("unread-a", Some("2026-01-01"), "2027-01-01T00:00:00Z"),
    ] {
        raw_session(&h, &parent, id, activity, created).await;
    }

    let (walked, totals) = walk(&h, "all=true&limit=1").await;
    assert_eq!(
        walked,
        [
            "created", "fine", "half", "offset", "same", "whole", "unread-a", "unread-b"
        ]
    );
    assert_eq!(totals, [8; 8]);

    let bounded = |bound: &str| listing_ids(&h, format!("all=true&{bound}"));
    assert_eq!(
        bounded("since=2026-01-01T00:00:10.500Z").await,
        ["created", "fine", "half"]
    );
    assert_eq!(
        bounded("until=2026-01-01T01:00:10%2B01:00").await,
        ["same", "whole"]
    );
    assert_eq!(bounded("until=9999-12-31T23:59:59-05:00").await.len(), 6);
    assert!(bounded("since=9999-12-31T23:59:59-05:00").await.is_empty());
}

/// Each text that RFC 3339 permits places its row by its moment, down to the
/// nanosecond, and a text that names no moment places it last. The filters and
/// the pages agree with that order.
#[tokio::test]
async fn every_form_of_a_time_places_its_row_by_its_moment() {
    let h = harness().await;
    let parent = h.cast().await.parent.id;
    // Newest first. Rows of one moment stand together, by their id.
    let ordered = [
        ("far-zone", "2026-01-01T00:00:00-23:59"),
        ("after-leap", "2026-01-01T00:00:00Z"),
        ("leap-half", "2025-12-31T23:59:60.5Z"),
        ("leap", "2026-01-01T15:29:60+15:30"),
        ("before-leap", "2025-12-31T23:59:59.999999999Z"),
        ("nano-next", "2025-12-31T10:00:00.123456790Z"),
        ("nano-a", "2025-12-31T10:00:00.123456789Z"),
        ("nano-b", "2025-12-31T10:00:00.1234567891Z"),
        ("nano-c", "2025-12-31t10:00:00.12345678999z"),
        ("space", "2025-12-31 09:00:00Z"),
        ("lower", "2025-12-31t08:00:00.5z"),
        ("minus", "2025-12-31T06:00:00\u{2212}01:00"),
        ("bad-day", "2026-02-31T00:00:00Z"),
        ("bad-fraction", "2026-03-01T00:00:00.Z"),
        ("bad-hour", "2026-03-01T24:00:00Z"),
        ("bad-second", "2026-03-01T00:00:61Z"),
        ("bad-tail", "2026-03-01T00:00:00Z\0 and more"),
        ("bad-zone", "2026-03-01T00:00:00+24:00"),
    ];
    for (id, at) in ordered {
        raw_session(&h, &parent, id, Some(at), "2020-01-01T00:00:00Z").await;
    }
    let expected = ordered.map(|(id, _)| id);

    for limit in [1, 2, 50] {
        let (walked, _) = walk(&h, &format!("all=true&limit={limit}")).await;
        assert_eq!(walked, expected, "limit {limit}");
    }
    let bounded = |bound: &str| listing_ids(&h, format!("all=true&{bound}"));
    assert_eq!(
        bounded("since=2025-12-31T23:59:60Z").await,
        ["far-zone", "after-leap", "leap-half", "leap"]
    );
    assert_eq!(
        bounded("since=2025-12-31T10:00:00.123456789Z&until=2025-12-31T10:00:00.123456789Z").await,
        ["nano-a", "nano-b", "nano-c"]
    );
    assert_eq!(
        bounded("until=2025-12-31t08:00:00.5z").await,
        ["lower", "minus"]
    );
}

async fn listing_ids(h: &Harness, query: String) -> Vec<String> {
    let page = listing(h, &query).await;
    assert_eq!(page.total, page.sessions.len(), "{query}");
    page.sessions.into_iter().map(|row| row.id).collect()
}

/// `dir` matches by the parts of a path: a name that only starts alike is
/// another directory, and an extra slash or a `.` changes nothing.
#[tokio::test]
async fn dir_matches_whole_path_parts_however_either_side_is_written() {
    let h = harness().await;
    let parent = h.cast().await.parent.id;
    for id in ["a", "a/deep", "a-b", "A", "a//b/./c", "."] {
        raw_session(&h, &parent, id, None, "2026-01-01T00:00:00.000Z").await;
    }

    for dir in ["/work/a", "/work/a/", "/work//a", "/work/./a/."] {
        let kept = listing_ids(&h, format!("all=true&dir={dir}")).await;
        assert_eq!(kept, ["a", "a//b/./c", "a/deep"], "{dir}");
    }
    let nested = listing_ids(&h, "all=true&dir=/work/a/b/c".into()).await;
    assert_eq!(nested, ["a//b/./c"]);
    for id in [
        "//////a/////b/c",
        "a/./././././b/.//./c",
        "a./b/c",
        "a/../b/c",
    ] {
        raw_session(&h, &parent, id, None, "2026-01-01T00:00:00.000Z").await;
    }
    let nested = listing_ids(&h, "all=true&dir=/work/a/b/c".into()).await;
    assert_eq!(
        nested,
        ["//////a/////b/c", "a/./././././b/.//./c", "a//b/./c"]
    );
    assert_eq!(listing_ids(&h, "all=true&dir=/work".into()).await.len(), 10);
    assert_eq!(listing_ids(&h, "all=true&dir=/".into()).await.len(), 10);
}

/// The session of a pull request titled `title`, as the last read of the
/// forge holds it; no title is a request that no fetch has read.
async fn pull_request_session(
    h: &Harness,
    repository_id: &str,
    number: i64,
    title: Option<&str>,
) -> String {
    let url = format!("https://github.com/owner/repo/pull/{number}");
    let (row, _) = h
        .store
        .upsert_pull_request(NewPullRequest {
            repository_id: repository_id.into(),
            number,
            url: url.clone(),
            role: "reviewer".into(),
            origin_task_id: None,
        })
        .await
        .unwrap();
    if let Some(title) = title {
        let pull = ForgePullRequest {
            number,
            url,
            title: title.into(),
            body: String::new(),
            author_login: "other".into(),
            state: "open".into(),
            draft: false,
            head_branch: "feature".into(),
            head_sha: "abc".into(),
            head_repo: None,
            base_branch: "main".into(),
            checks: "none".into(),
            review_decision: "none".into(),
            mergeable: "clean".into(),
            opened_at: "2026-01-01T00:00:00Z".into(),
            updated_at: "2026-01-01T00:00:00Z".into(),
            merge_sha: None,
        };
        let live = Live::new(pull, false, None, true);
        h.launcher.live.set(&row.id, live);
    }
    h.store
        .create_session(NewSession {
            task_id: None,
            seat: Some(Seat::Reviewer),
            task_agent_id: None,
            model: "stub:test-model".into(),
            effort: None,
            worktree_path: None,
            pull_request_id: Some(row.id),
        })
        .await
        .unwrap()
        .id
}

/// `q` matches the title that the row shows: the task's or the
/// request's, in any case of any letter.
#[tokio::test]
async fn q_matches_the_title_of_the_task_or_the_request() {
    let h = harness().await;
    let cast = h.cast().await;
    let of_task = h.agent_session(&cast, "develop").await.id;
    let of_summer = ariadne_session(&h, "L'ÉTÉ 100%", "stub").await.id;
    let of_pull = pull_request_session(&h, &cast.repo.id, 1, Some("Été in the request")).await;
    let unread = pull_request_session(&h, &cast.repo.id, 2, None).await;

    let page = listing(&h, "").await;
    let title = |id: &str| {
        let row = page.sessions.iter().find(|row| row.id == id).unwrap();
        row.title.clone()
    };
    assert_eq!(title(&of_task).as_deref(), Some(cast.task.title.as_str()));
    assert_eq!(title(&of_summer).as_deref(), Some("L'ÉTÉ 100%"));
    assert_eq!(title(&of_pull).as_deref(), Some("Été in the request"));
    assert_eq!(title(&unread), None);

    let (mut summer, totals) = walk(&h, "limit=1&q=%C3%A9T%C3%A9").await;
    summer.sort();
    let mut expected = vec![of_summer.clone(), of_pull.clone()];
    expected.sort();
    assert_eq!(summer, expected);
    assert_eq!(totals, [2, 2]);
    assert_eq!(listing_ids(&h, "q=0%25".into()).await, [of_summer]);
    assert_eq!(listing_ids(&h, "q=REQUEST".into()).await, [of_pull]);
    // The session of a subtask shows the title of the subtask, so the title of
    // its parent matches nothing.
    assert_ne!(cast.parent.title, cast.task.title);
    let by_task = listing_ids(&h, format!("q={}", cast.task.title)).await;
    assert_eq!(by_task, [of_task]);
    let by_parent = listing_ids(&h, format!("q={}", cast.parent.title.replace(' ', "%20"))).await;
    assert!(by_parent.is_empty(), "{by_parent:?}");
}

/// A row that `q` kept shows the title that `q` matched, also while the work
/// behind it gets another title.
#[tokio::test(flavor = "multi_thread")]
async fn a_row_that_q_kept_shows_the_title_that_it_matched() {
    let h = harness().await;
    let cast = h.cast().await;
    h.agent_session(&cast, "develop").await;
    ariadne_session(&h, "Summer", "stub").await;
    let request = pull_request_session(&h, &cast.repo.id, 1, Some("Summer")).await;
    let request = h.store.get_session(&request).await.unwrap();
    let request = request.pull_request_id.unwrap();
    let (db, live) = (h.db.clone(), h.launcher.live.clone());
    let read = live.get(&request).unwrap();
    let mut renames = tokio::task::JoinSet::new();
    renames.spawn(async move {
        for title in ["Winter", "Summer"].into_iter().cycle() {
            sqlx::query("UPDATE tasks SET title = ?")
                .bind(title)
                .execute(&db)
                .await
                .unwrap();
            let mut renamed = read.clone();
            renamed.pull.title = title.into();
            live.set(&request, renamed);
        }
    });

    let mut kept = 0;
    for _ in 0..300 {
        for row in listing(&h, "q=summer").await.sessions {
            assert_eq!(row.title.as_deref(), Some("Summer"), "{}", row.id);
            kept += 1;
        }
    }
    assert!(kept > 0, "no request came while a title matched");
}

/// Each row carries what its own session spent, and the column of its agent.
#[tokio::test]
async fn each_row_of_a_page_has_its_own_usage_and_step() {
    let h = harness().await;
    let cast = h.cast().await;
    let agent = h.agent_session(&cast, "develop").await.id;
    let orchestrator = h.orchestrator_session(&cast.parent).await.id;
    for (id, source, input) in [
        (&agent, "one", 10),
        (&agent, "two", 5),
        (&orchestrator, "one", 700),
    ] {
        let spent = TokenUsage {
            input_tokens: input,
            ..Default::default()
        };
        h.store
            .upsert_session_usage(id, source, spent)
            .await
            .unwrap();
    }

    let page = listing(&h, "").await;

    let row = |id: &str| {
        let row = page.sessions.iter().find(|row| row.id == id).unwrap();
        (row.usage.unwrap().input_tokens, row.step.clone())
    };
    assert_eq!(row(&agent), (15, Some("develop".into())));
    assert_eq!(row(&orchestrator), (700, Some("plan".into())));
}

/// The statements that run inside the span `list_read`, and the rows that
/// they gave. sqlx logs one event for each statement, and its connection
/// thread runs it in the caller's span.
static STATEMENTS: AtomicU64 = AtomicU64::new(0);
static ROWS: AtomicU64 = AtomicU64::new(0);

struct CountReads;

struct RowsReturned;

impl tracing::field::Visit for RowsReturned {
    fn record_u64(&mut self, field: &tracing::field::Field, value: u64) {
        if field.name() == "rows_returned" {
            ROWS.fetch_add(value, Ordering::SeqCst);
        }
    }

    fn record_debug(&mut self, _: &tracing::field::Field, _: &dyn std::fmt::Debug) {}
}

impl<S> tracing_subscriber::Layer<S> for CountReads
where
    S: tracing::Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_event(&self, event: &tracing::Event<'_>, context: Context<'_, S>) {
        let counted = event.metadata().target() == "sqlx::query"
            && context
                .event_scope(event)
                .is_some_and(|mut scope| scope.any(|span| span.name() == "list_read"));
        if counted {
            STATEMENTS.fetch_add(1, Ordering::SeqCst);
            event.record(&mut RowsReturned);
        }
    }
}

/// What one listing request costs the store.
#[derive(Debug, PartialEq)]
struct Cost {
    statements: u64,
    rows: u64,
}

async fn cost_of(h: &Harness, query: &str) -> (SessionPageDto, Cost) {
    let read = |counter: &AtomicU64| counter.load(Ordering::SeqCst);
    let before = (read(&STATEMENTS), read(&ROWS));
    let page = listing(h, query)
        .instrument(tracing::info_span!("list_read"))
        .await;
    let cost = Cost {
        statements: read(&STATEMENTS) - before.0,
        rows: read(&ROWS) - before.1,
    };
    (page, cost)
}

/// Count the reads of this process: the statements run on the threads of the
/// database connections, which only a global subscriber reaches.
fn count_reads() {
    tracing::subscriber::set_global_default(tracing_subscriber::registry().with(CountReads))
        .unwrap();
}

#[tokio::test]
async fn a_page_runs_as_many_queries_for_many_sessions_as_for_few() {
    count_reads();
    let h = harness().await;
    let cast = h.cast().await;
    let repo = &cast.repo.id;
    h.agent_session(&cast, "develop").await;
    pull_request_session(&h, repo, 1, Some("Request 1")).await;
    ariadne_session(&h, "Task 1", "stub").await;
    // The first read of a new database also writes the daemon's identity.
    listing(&h, "").await;

    let (few, of_few) = cost_of(&h, "").await;
    for number in 2..6 {
        h.agent_session(&cast, "develop").await;
        pull_request_session(&h, repo, number, Some("Another request")).await;
        ariadne_session(&h, &format!("Task {number}"), "stub").await;
    }
    let (many, of_many) = cost_of(&h, "").await;

    assert_eq!((few.sessions.len(), many.sessions.len()), (3, 15));
    assert!(of_few.statements > 0, "no statement was counted");
    assert_eq!(of_many.statements, of_few.statements);
}

/// The sessions, tasks and requests that are on no row of the page
/// cost it nothing.
#[tokio::test]
async fn a_page_loads_as_many_rows_whatever_the_daemon_holds() {
    count_reads();
    let h = harness().await;
    let cast = h.cast().await;
    for hour in 1..4 {
        let session = h.agent_session(&cast, "develop").await;
        h.idle_for(&session, hour * 60).await;
    }
    listing(&h, "").await;

    let (page, of_few) = cost_of(&h, "limit=2").await;
    for number in 0..10 {
        let old = ariadne_session(&h, &format!("Old {number}"), "stub").await;
        h.idle_for(&old, 3600 + number).await;
        let old = pull_request_session(&h, &cast.repo.id, number + 1, Some("Old request")).await;
        let old = h.store.get_session(&old).await.unwrap();
        h.idle_for(&old, 7200 + number).await;
    }
    let (same, of_many) = cost_of(&h, "limit=2").await;

    assert_eq!(ids(&page), ids(&same));
    assert_eq!((page.total, same.total), (3, 23));
    assert!(of_few.rows > 0, "no row was counted");
    assert_eq!(of_many, of_few);
}

/// The agent of a row is what its model names before the first colon, or all
/// of a model with none, in the filter as in the order.
#[tokio::test]
async fn the_agent_is_what_the_model_names_before_its_first_colon() {
    let h = harness().await;
    let parent = h.cast().await.parent.id;
    for (id, model) in [
        ("a", "two:x"),
        ("b", "one:x:y"),
        ("c", "one"),
        ("d", "one-more:x"),
        ("e", "one\0:x"),
    ] {
        raw_session(&h, &parent, id, None, "2026-01-01T00:00:00Z").await;
        sqlx::query("UPDATE agent_sessions SET model = ? WHERE id = ?")
            .bind(model)
            .bind(id)
            .execute(&h.db)
            .await
            .unwrap();
    }

    assert_eq!(
        walk(&h, "all=true&limit=1").await.0,
        ["b", "c", "e", "d", "a"]
    );
    assert_eq!(
        listing_ids(&h, "all=true&agent=one".into()).await,
        ["b", "c"]
    );
}
