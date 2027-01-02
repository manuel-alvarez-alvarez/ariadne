//! The link stream and the dispatch of `daemon-link`, part A: the goal's daemon
//! follows each host on one filtered stream that resumes from a cursor, and
//! sends a host only the requests that are due.
//!
//! The two daemons of [`crate::far_tasks`]: the far one behind a [`Front`]
//! that counts each request by its kind, and the goal's daemon with the
//! host `far`. A raw stream opened on the front reads what the far daemon
//! sends a source.

use std::sync::atomic::Ordering;

use ariadne_api::goals::GoalDto;
use ariadne_api::hosts::{HostDto, HostStatus};
use ariadne_api::stream::{DomainEvent, HeartbeatDto, LinkDto};
use ariadne_api::tasks::TaskDto;
use ariadne_client::{Client, SseEvent, SseStream};
use ariadne_core::{Actor, GoalStatus, SessionStatus, TaskStatus};
use ariadne_daemon::timeouts::Timeouts;
use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::common::{Harness, QUIET, RUNS_OUT, TIMEOUT, eventually, post, post_json};
use crate::far_tasks::posts::{posting, worker_posts_to_orchestrator};
use crate::far_tasks::{
    Pair, activate, back, create_task, far_task, forge_repository, go_away, goal_on, held_body,
    host, linked_goals, merge_on_far, pair, pair_037, pair_setup, pair_timed, pair_timeouts,
    start_on_far, task, task_body, until_far_is, until_sent,
};

/// A pair with these timeouts of the far daemon, where not the harness's
/// own, and of the goal's daemon, whose far task workers run.
async fn timed(far: Option<Timeouts>, local: Timeouts) -> Pair {
    let p = pair_timed(false, far, local).await;
    ariadne_daemon::far::start(&p.local.state, p.local.timeouts);
    p
}

/// Start an authorized worker draft in its first column on far.
async fn start_draft(far: &Harness, id: &str) {
    far.store.start_first_step(id).await.unwrap();
}

/// A pair with a goal on the goal's daemon, and the repository on both.
async fn setup(p: Pair) -> (Pair, GoalDto) {
    let repo = forge_repository(&p.local, "source", "owner/link").await;
    forge_repository(&p.far, "worker", "owner/link").await;
    let goal = goal_on(&p.local, &repo).await;
    (p, goal)
}

/// A worker draft of the goal's daemon on `far`: a source reference.
async fn draft(p: &Pair, goal: &GoalDto, title: &str, dependencies: &[&str]) -> TaskDto {
    let extra = json!({"host":"far", "depends_on": dependencies});
    let extra = held_body(&p.local, goal, extra).await;
    p.local
        .json(
            post_json(
                &format!("/v1/goals/{}/tasks", goal.id),
                task_body(goal, title, &p.model, extra),
            ),
            StatusCode::CREATED,
        )
        .await
}

async fn daemon_id(h: &Harness) -> String {
    h.store.daemon_id().await.unwrap()
}

/// A link stream of `source` on the far daemon, read raw.
async fn open_raw(p: &Pair, source: &str, after: Option<&str>) -> SseStream {
    let mut path = format!("/v1/events/stream?source={source}&link=v1");
    if let Some(after) = after {
        path.push_str(&format!("&after={after}"));
    }
    Client::tcp(format!("http://{}", p.address))
        .stream(&path)
        .await
        .unwrap()
}

async fn next(stream: &mut SseStream) -> SseEvent {
    tokio::time::timeout(TIMEOUT, stream.next())
        .await
        .expect("a frame in time")
        .expect("the stream is open")
        .expect("a readable frame")
}

/// The frames of a raw stream up to its `link` frame, without the opening
/// `heartbeat`, and what `link` says.
async fn until_link(stream: &mut SseStream) -> (Vec<SseEvent>, LinkDto) {
    let opening = next(stream).await;
    assert_eq!(opening.event, "heartbeat");
    let mut frames = Vec::new();
    loop {
        let frame = next(stream).await;
        if frame.event == "link" {
            return (frames, serde_json::from_str(&frame.data).unwrap());
        }
        frames.push(frame);
    }
}

/// The next frame of `kind`, skipping the others.
async fn next_of(stream: &mut SseStream, kind: &str) -> SseEvent {
    loop {
        let frame = next(stream).await;
        if frame.event == kind {
            return frame;
        }
    }
}

/// The first event on `events` that `pick` keeps.
async fn first_event<T>(
    events: &mut tokio::sync::broadcast::Receiver<ariadne_daemon::bus::BusEvent>,
    mut pick: impl FnMut(DomainEvent) -> Option<T>,
) -> T {
    tokio::time::timeout(TIMEOUT, async {
        loop {
            if let Ok(event) = events.recv().await
                && let Some(kept) = pick(event.event)
            {
                return kept;
            }
        }
    })
    .await
    .expect("the event in time")
}

/// The sequence number of a ring position.
fn seq(position: &str) -> u64 {
    position.rsplit_once('-').unwrap().1.parse().unwrap()
}

/// The far daemon as its own `local` host, with `error` as a mark: an event
/// that every link stream carries (daemon-link, "Frames of a link stream").
async fn far_itself(p: &Pair, mark: &str) -> HostDto {
    let hosts: Vec<HostDto> = p.far.get("/v1/hosts").await;
    let mut local = hosts.into_iter().find(|h| h.name == "local").unwrap();
    local.error = Some(mark.to_string());
    local
}

/// Read the ring position from the public opening link frame.
async fn ring_cursor(p: &Pair) -> u64 {
    let source = daemon_id(&p.local).await;
    let mut body = p
        .far
        .response(crate::common::get(&format!(
            "/v1/events/stream?source={source}&link=v1"
        )))
        .await
        .into_body();
    crate::common::expect_sse(&mut body, "heartbeat").await;
    let link = crate::common::expect_sse(&mut body, "link").await;
    seq(link["cursor"].as_str().unwrap())
}

/// Publish excluded events and observe each chunk before publishing more.
async fn flood(p: &Pair, n: usize) {
    let mut other = far_itself(p, "flood").await;
    other.name = "elsewhere".into();
    for chunk in 0..n.div_ceil(200) {
        let before = ring_cursor(p).await;
        let count = 200.min(n - chunk * 200);
        for _ in 0..count {
            p.far.bus.host_updated(other.clone());
        }
        eventually(TIMEOUT, "the ring records the chunk", async || {
            ring_cursor(p).await >= before + count as u64
        })
        .await;
    }
}

/// Timeouts of a far daemon whose link streams beat each `RUNS_OUT / 10`.
fn beating() -> Timeouts {
    Timeouts {
        host_check: RUNS_OUT / 10,
        ..Timeouts::default()
    }
}

/// The idle heartbeat of a raw link stream whose cursor reaches `seq`.
async fn heartbeat_at(stream: &mut SseStream, at_least: u64) -> String {
    loop {
        let frame = next_of(stream, "heartbeat").await;
        let beat: HeartbeatDto = serde_json::from_str(&frame.data).unwrap();
        if let Some(cursor) = beat.cursor
            && seq(&cursor) >= at_least
        {
            return cursor;
        }
    }
}

/// The `after` of the last stream the goal's daemon opened.
fn last_after(p: &Pair) -> Option<String> {
    let queries = p.front.stream_queries.lock().unwrap();
    let query = queries.last()?;
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix("after="))
        .map(str::to_string)
}

/// Cut the link stream of the goal's daemon, and wait until it tried to
/// open it again.
async fn cut(p: &Pair) {
    let opened = p.front.count("stream");
    p.front.stream_cut.send_replace(true);
    eventually(
        TIMEOUT,
        "an open refused while the stream is cut",
        async || p.front.count("stream") > opened,
    )
    .await;
}

/// Let the link stream open again, and wait until it did.
async fn uncut(p: &Pair) {
    let answered = p.front.answers("stream");
    p.front.stream_cut.send_replace(false);
    eventually(TIMEOUT, "the stream opened again", async || {
        p.front.answers("stream") > answered
    })
    .await;
}

/// Wait until the goal's daemon holds `id` in `status`.
async fn until_status(p: &Pair, id: &str, status: TaskStatus) {
    eventually(TIMEOUT, "the status here", async || {
        task(&p.local, id).await.status == status
    })
    .await;
}

/// Every request of the far task worker that the far daemon got since
/// `from`, by kind. The settings sync of `hosts` (`other`), its digest reads,
/// the health checks and the fleet pusher of part C, which reads the protocol
/// before each push, run on their own, and are left out.
fn requests_since(p: &Pair, from: usize) -> Vec<&'static str> {
    p.front.seen.lock().unwrap()[from..]
        .iter()
        .copied()
        .filter(|kind| !matches!(*kind, "other" | "digest" | "health" | "fleet" | "protocol"))
        .collect()
}

#[tokio::test]
async fn worker_request_observation_excludes_digest_but_keeps_actions_and_reads() {
    let p = pair().await;
    // Use a stable log range so unrelated background traffic cannot affect this claim.
    let mut recorded = p.front.seen.lock().unwrap();
    let from = recorded.len();
    recorded.extend(["digest", "authorize", "read task", "list goals"]);
    drop(recorded);
    assert_eq!(
        requests_since(&p, from),
        ["authorize", "read task", "list goals"]
    );
}

fn seen(p: &Pair) -> usize {
    p.front.seen.lock().unwrap().len()
}

#[tokio::test]
async fn an_old_host_keeps_the_health_checks_and_the_full_reads() {
    let p = pair_037().await;
    let (p, goal) = setup(p).await;
    let source = draft(&p, &goal, "Old host", &[]).await;
    // The health checks run while the stream is open: no link stands in.
    let health = p.front.count("health");
    p.local
        .json::<HostDto>(post("/v1/hosts/far/reconnect"), StatusCode::OK)
        .await;
    assert!(p.front.count("health") > health);
    let stream = p
        .front
        .stream_queries
        .lock()
        .unwrap()
        .last()
        .cloned()
        .unwrap();
    assert!(!stream.contains("link=v1"), "{stream}");
    // A next `ready` reads each task again, one request each.
    let reads = p.front.count("read task");
    go_away(&p).await;
    back(&p).await;
    eventually(TIMEOUT, "the full read", async || {
        p.front.count("read task") > reads && !task(&p.local, &source.id).await.host_unreachable
    })
    .await;
    assert_eq!(p.front.count("batch read"), 0);
}

#[tokio::test]
async fn a_link_stream_sends_only_the_frames_of_its_source() {
    let (p, goal) = setup(pair().await).await;
    let source = daemon_id(&p.local).await;
    let mut raw = open_raw(&p, &source, None).await;
    let (_, link) = until_link(&mut raw).await;
    assert!(!link.resumed);

    // A task of this source.
    let mine = draft(&p, &goal, "Mine", &[]).await;
    // A legacy mirror task: it records no source, so every source gets it.
    let legacy = create_task(
        &p.local,
        &goal,
        task_body(&goal, "Legacy", &p.model, json!({"host": "far"})),
    )
    .await;
    activate(&p.local, &goal).await;
    let legacy_far = far_task(&p.far, &goal, "Legacy").await;
    // A task of another source, and a task of the far daemon's own goal.
    let worker_repo = p.far.store.list_repositories().await.unwrap()[0].clone();
    let other: TaskDto = p
        .far
        .json(
            axum::http::Request::put("/v1/remote-tasks/othertask")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    json!({
                        "repo_id": worker_repo.id,
                        "title": "Theirs",
                        "landing": "merge",
                        "source_goal": null,
                        "source_daemon_id": "another-source",
                        "workflow": {"name": "", "steps": []},
                        "agents": [{"model": p.model}],
                    })
                    .to_string(),
                ))
                .unwrap(),
            StatusCode::CREATED,
        )
        .await;
    let own_repo = forge_repository(&p.far, "own", "owner/own").await;
    let own_goal = goal_on(&p.far, &own_repo).await;
    let own = create_task(
        &p.far,
        &own_goal,
        task_body(&own_goal, "Own", &p.model, json!({})),
    )
    .await;
    // Hosts: the far daemon itself, and another host of it.
    let mut elsewhere = far_itself(&p, "elsewhere").await;
    elsewhere.name = "elsewhere".into();
    p.far.bus.host_updated(elsewhere);
    p.far.bus.host_updated(far_itself(&p, "end").await);

    let mut frames = Vec::new();
    loop {
        let frame = next(&mut raw).await;
        if frame.event == "host_updated" && frame.data.contains("\"error\":\"end\"") {
            frames.push(frame);
            break;
        }
        frames.push(frame);
    }
    let about = |id: &str| frames.iter().any(|f| f.data.contains(id));
    assert!(about(&mine.id), "the task of this source");
    assert!(about(&legacy_far.id), "the legacy task");
    assert!(!about(&other.id), "a task of another source");
    assert!(!about(&own.id), "a task of no source");
    for frame in &frames {
        assert!(
            matches!(
                frame.event.as_str(),
                "task_created"
                    | "task_updated"
                    | "task_branch_updated"
                    | "session_created"
                    | "session_updated"
                    | "host_updated"
                    | "heartbeat"
            ),
            "a frame no link stream sends: {}",
            frame.event
        );
        if frame.event == "host_updated" {
            let host: HostDto = serde_json::from_str(&frame.data).unwrap();
            assert_eq!(host.name, "local");
        }
        if frame.event != "heartbeat" {
            assert!(frame.id.as_deref().is_some_and(|id| id.contains('-')));
        }
    }
    let _ = legacy;
}

#[tokio::test]
async fn a_session_frame_is_followed_by_its_task_and_no_read() {
    let s = posting(pair().await).await;
    let p = &s.p;
    let mut raw = open_raw(p, &daemon_id(&p.local).await, None).await;
    until_link(&mut raw).await;
    let mut local_events = p.local.bus.subscribe();
    let reads = p.front.count("read task");

    p.far.set_status(&s.worker, SessionStatus::Running).await;
    let session = next_of(&mut raw, "session_updated").await;
    let task_frame = next(&mut raw).await;
    assert_eq!(task_frame.event, "task_updated");
    let update: Value = serde_json::from_str(&task_frame.data).unwrap();
    assert_eq!(update["task"]["id"], s.task.id.as_str());
    assert!(update.get("transition").is_none_or(Value::is_null));
    assert_eq!(
        seq(task_frame.id.as_deref().unwrap()),
        seq(session.id.as_deref().unwrap()) + 1
    );

    // The goal's daemon shows the session with no read of the task.
    let relayed = format!("far~{}~{}", s.task.id, s.worker.id);
    first_event(&mut local_events, |event| match event {
        DomainEvent::SessionUpdated(session) if session.id == relayed => Some(()),
        _ => None,
    })
    .await;
    assert_eq!(p.front.count("read task"), reads);
}

#[tokio::test]
async fn a_break_between_a_session_frame_and_its_task_frame_resumes_with_the_task() {
    let s = posting(pair().await).await;
    let p = &s.p;
    let source = daemon_id(&p.local).await;
    let mut raw = open_raw(p, &source, None).await;
    until_link(&mut raw).await;
    p.far.set_status(&s.worker, SessionStatus::Running).await;
    let session = next_of(&mut raw, "session_updated").await;
    // The connection drops after the session frame.
    drop(raw);

    let mut again = open_raw(p, &source, session.id.as_deref()).await;
    let (mut replay, link) = until_link(&mut again).await;
    assert!(link.resumed);
    // The task frame goes into the ring a moment after its session frame:
    // it is in the replay, or the first live frame after `link`.
    if replay.is_empty() {
        replay.push(next(&mut again).await);
    }
    let first = &replay[0];
    assert_eq!(first.event, "task_updated");
    assert!(first.data.contains(&s.task.id));
}

#[tokio::test]
async fn a_reconnect_replays_the_missed_frames_from_the_cursor() {
    let (p, goal) = setup(pair().await).await;
    let source = draft(&p, &goal, "Replayed", &[]).await;
    let reads = p.front.count("read task");
    cut(&p).await;
    p.far
        .store
        .transition_task(&source.id, TaskStatus::Cancelled, Actor::User, None, None)
        .await
        .unwrap();
    uncut(&p).await;
    until_status(&p, &source.id, TaskStatus::Cancelled).await;
    assert!(last_after(&p).is_some(), "the stream opens from the cursor");
    assert_eq!(p.front.count("batch read"), 0);
    assert_eq!(p.front.count("read task"), reads);
}

#[tokio::test]
async fn a_cursor_of_another_boot_or_out_of_the_ring_is_not_resumed() {
    let p = timed(Some(beating()), pair_timeouts()).await;
    let source = daemon_id(&p.local).await;
    let mut raw = open_raw(&p, &source, None).await;
    let (_, link) = until_link(&mut raw).await;
    let boot = link.cursor.rsplit_once('-').unwrap().0.to_string();

    let mut other = open_raw(&p, &source, Some("01ANOTHERBOOTANOTHERBOOT0-1")).await;
    assert!(!until_link(&mut other).await.1.resumed);

    let start = seq(&link.cursor);
    flood(&p, 2100).await;
    heartbeat_at(&mut raw, start + 2100).await;
    let gone = format!("{boot}-{}", start + 1);
    let mut old = open_raw(&p, &source, Some(&gone)).await;
    assert!(!until_link(&mut old).await.1.resumed);
    let held = format!("{boot}-{}", start + 100);
    let mut kept = open_raw(&p, &source, Some(&held)).await;
    assert!(until_link(&mut kept).await.1.resumed);
}

#[tokio::test]
async fn a_change_during_the_replay_is_sent_once_and_in_order() {
    let p = pair().await;
    let source = daemon_id(&p.local).await;
    let mut raw = open_raw(&p, &source, None).await;
    let (_, link) = until_link(&mut raw).await;
    p.far.bus.host_updated(far_itself(&p, "one").await);
    p.far.bus.host_updated(far_itself(&p, "two").await);
    next_of(&mut raw, "host_updated").await;
    next_of(&mut raw, "host_updated").await;

    let mut again = open_raw(&p, &source, Some(&link.cursor)).await;
    // A change while the new stream sends its replay.
    p.far.bus.host_updated(far_itself(&p, "three").await);
    let (replay, resumed) = until_link(&mut again).await;
    assert!(resumed.resumed);
    let mut frames = replay;
    while !frames
        .iter()
        .any(|f| f.data.contains("\"error\":\"three\""))
    {
        frames.push(next_of(&mut again, "host_updated").await);
    }
    let marks: Vec<&str> = ["one", "two", "three"]
        .into_iter()
        .filter(|mark| {
            frames
                .iter()
                .filter(|f| f.data.contains(&format!("\"error\":\"{mark}\"")))
                .count()
                == 1
        })
        .collect();
    assert_eq!(marks, ["one", "two", "three"], "each change once");
    let positions: Vec<u64> = frames
        .iter()
        .filter_map(|f| f.id.as_deref())
        .map(seq)
        .collect();
    assert!(positions.windows(2).all(|w| w[0] < w[1]), "{positions:?}");
}

#[tokio::test]
async fn a_new_worker_of_the_same_host_resumes_from_the_cursor() {
    let (p, goal) = setup(pair().await).await;
    let source = draft(&p, &goal, "New worker", &[]).await;
    let far = host(&p.local, "far").await;
    let opened = p.front.count("stream");
    // The worker of `far` ends, and a new one starts for the same host.
    p.local.bus.host_deleted(far.clone());
    p.local.bus.host_updated(far);
    eventually(TIMEOUT, "the new worker's stream", async || {
        p.front.answers("stream") > opened
    })
    .await;
    assert!(
        last_after(&p).is_some(),
        "the new worker opens from the cursor"
    );
    p.far
        .store
        .transition_task(&source.id, TaskStatus::Cancelled, Actor::User, None, None)
        .await
        .unwrap();
    until_status(&p, &source.id, TaskStatus::Cancelled).await;
    assert_eq!(p.front.count("batch read"), 0);
}

#[tokio::test]
async fn a_replay_never_sends_a_post_again() {
    let s = posting(pair().await).await;
    let p = &s.p;
    let source = daemon_id(&p.local).await;
    // The newest stream of the source gets the post.
    let mut raw = open_raw(p, &source, None).await;
    let (_, link) = until_link(&mut raw).await;
    worker_posts_to_orchestrator(&s, "Only once.").await;
    let post = next_of(&mut raw, "source_post").await;
    assert!(post.data.contains("Only once."));
    p.far
        .bus
        .host_updated(far_itself(p, "after the post").await);
    next_of(&mut raw, "host_updated").await;
    drop(raw);

    let mut again = open_raw(p, &source, Some(&link.cursor)).await;
    let (replay, resumed) = until_link(&mut again).await;
    assert!(resumed.resumed);
    assert!(
        replay.iter().any(|f| f.data.contains("after the post")),
        "the replay holds what came after"
    );
    assert!(
        !replay.iter().any(|f| f.event == "source_post"),
        "a replay holds no post"
    );
}

/// Make the goal's daemon open its link stream with a cursor that the ring
/// no longer holds, while `while_cut` runs.
async fn lose_the_cursor(p: &Pair, while_cut: impl AsyncFnOnce()) {
    cut(p).await;
    while_cut().await;
    flood(p, 2100).await;
}

#[tokio::test]
async fn a_reconnect_that_is_not_resumed_reads_the_open_tasks_in_one_request() {
    let (p, goal) = setup(pair().await).await;
    let first = draft(&p, &goal, "First", &[]).await;
    let second = draft(&p, &goal, "Second", &[]).await;
    let reads = p.front.count("read task");
    lose_the_cursor(&p, async || {
        for id in [&first.id, &second.id] {
            p.far
                .store
                .transition_task(id, TaskStatus::Cancelled, Actor::User, None, None)
                .await
                .unwrap();
        }
    })
    .await;
    uncut(&p).await;
    until_status(&p, &first.id, TaskStatus::Cancelled).await;
    until_status(&p, &second.id, TaskStatus::Cancelled).await;
    assert_eq!(p.front.count("batch read"), 1);
    assert_eq!(p.front.count("read task"), reads);
}

#[tokio::test]
async fn a_change_during_the_batched_read_is_applied_after_it() {
    let (p, goal) = setup(pair().await).await;
    let source = draft(&p, &goal, "Changed during the read", &[]).await;
    lose_the_cursor(&p, async || {}).await;
    p.front.hold("batch read");
    uncut(&p).await;
    eventually(TIMEOUT, "the read waits", async || p.front.waiting() > 0).await;
    // The change goes out on the stream while the read waits.
    let mut raw = open_raw(&p, &daemon_id(&p.local).await, None).await;
    until_link(&mut raw).await;
    p.far
        .store
        .transition_task(&source.id, TaskStatus::Cancelled, Actor::User, None, None)
        .await
        .unwrap();
    next_of(&mut raw, "task_updated").await;
    tokio::time::sleep(QUIET).await;
    let waiting = task(&p.local, &source.id).await;
    assert_eq!(
        waiting.status,
        TaskStatus::Pending,
        "a frame kept during the read waits for it"
    );
    assert!(waiting.host_unreachable, "stale until the catch-up is done");
    p.front.release();
    until_status(&p, &source.id, TaskStatus::Cancelled).await;
    eventually(TIMEOUT, "fresh after the kept frames", async || {
        !task(&p.local, &source.id).await.host_unreachable
    })
    .await;
}

#[tokio::test]
async fn the_batched_read_takes_at_most_500_ids() {
    let (p, goal) = setup(pair().await).await;
    let known = draft(&p, &goal, "Known", &[]).await;
    let mut ids: Vec<String> = (0..499).map(|n| format!("missing{n}")).collect();
    ids.insert(1, known.id.clone());
    let read: Value = p
        .far
        .json(
            post_json("/v1/remote-tasks/read", json!({"ids": ids})),
            StatusCode::OK,
        )
        .await;
    assert_eq!(read["tasks"].as_array().unwrap().len(), 1);
    assert_eq!(read["tasks"][0]["id"], known.id.as_str());
    assert_eq!(read["missing"].as_array().unwrap().len(), 499);
    assert_eq!(read["missing"][0], "missing0");
    assert_eq!(read["missing"][1], "missing1");

    ids.push("one-too-many".into());
    p.far
        .error(
            post_json("/v1/remote-tasks/read", json!({"ids": ids})),
            StatusCode::BAD_REQUEST,
        )
        .await;
}

#[tokio::test]
async fn openapi_carries_the_batched_read() {
    let p = pair().await;
    let doc: Value = p.far.get("/api-docs/openapi.json").await;
    let route = &doc["paths"]["/v1/remote-tasks/read"]["post"];
    assert!(route.is_object());
    let snapshot: Value =
        serde_json::from_str(include_str!("../../../../ui/openapi.json")).unwrap();
    assert_eq!(*route, snapshot["paths"]["/v1/remote-tasks/read"]["post"]);
    for name in [
        "ReadRemoteTasksRequest",
        "ReadRemoteTasksResponse",
        "LinkDto",
    ] {
        assert!(doc["components"]["schemas"][name].is_object(), "{name}");
        assert_eq!(
            doc["components"]["schemas"][name],
            snapshot["components"]["schemas"][name]
        );
    }
}

#[tokio::test]
async fn host_unreachable_clears_after_the_replay_or_the_batched_read() {
    let (p, goal) = setup(pair().await).await;
    let source = draft(&p, &goal, "Away", &[]).await;
    let clear = async || {
        eventually(TIMEOUT, "host_unreachable cleared", async || {
            !task(&p.local, &source.id).await.host_unreachable
        })
        .await;
    };
    clear().await;

    // After a replay.
    go_away(&p).await;
    eventually(TIMEOUT, "stale while the host is away", async || {
        task(&p.local, &source.id).await.host_unreachable
    })
    .await;
    back(&p).await;
    clear().await;
    assert_eq!(p.front.count("batch read"), 0);

    // After the batched read, and not before it is answered.
    lose_the_cursor(&p, async || {}).await;
    p.front.hold("batch read");
    uncut(&p).await;
    eventually(TIMEOUT, "the read waits", async || p.front.waiting() > 0).await;
    go_away(&p).await;
    p.front.release();
    back(&p).await;
    clear().await;
    assert!(p.front.count("batch read") >= 1);
}

#[tokio::test]
async fn a_heartbeat_moves_the_cursor_of_a_quiet_source() {
    let p = timed(Some(beating()), pair_timeouts()).await;
    let (p, goal) = setup(p).await;
    let source = draft(&p, &goal, "Quiet", &[]).await;
    let mut raw = open_raw(&p, "a-quiet-observer", None).await;
    let (_, link) = until_link(&mut raw).await;
    let start = seq(&link.cursor);
    // Entries that no stream of this source carries.
    flood(&p, 1500).await;
    heartbeat_at(&mut raw, start + 1500).await;
    // A second beat: the source's stream has beaten since the flood too.
    let beat = heartbeat_at(&mut raw, start + 1500).await;
    cut(&p).await;
    flood(&p, 1500).await;
    uncut(&p).await;
    let after = last_after(&p).expect("a cursor");
    assert!(seq(&after) >= start + 1500, "{after} after {beat}");
    assert_eq!(p.front.count("batch read"), 0, "the stream resumed");
    let _ = source;
}

#[tokio::test]
async fn a_drop_before_the_replay_is_done_keeps_the_cursor() {
    let (p, goal) = setup(pair().await).await;
    let source = draft(&p, &goal, "Dropped replay", &[]).await;
    cut(&p).await;
    let before = last_after(&p);
    p.far
        .store
        .transition_task(&source.id, TaskStatus::Cancelled, Actor::User, None, None)
        .await
        .unwrap();
    // Each connection drops after the replay, before `link`.
    p.front.cut_at_link.store(true, Ordering::SeqCst);
    let opened = p.front.answers("stream");
    let mut local_events = p.local.bus.subscribe();
    p.front.stream_cut.send_replace(false);
    eventually(TIMEOUT, "two opens that drop before link", async || {
        p.front.answers("stream") >= opened + 2
    })
    .await;
    // The replay is written, and the task stays stale: no replay that is
    // not done makes it fresh.
    until_status(&p, &source.id, TaskStatus::Cancelled).await;
    while let Ok(event) = local_events.try_recv() {
        if let DomainEvent::TaskUpdated(update) = event.event
            && update.task.id == source.id
        {
            assert!(update.task.host_unreachable, "{:?}", update.task);
        }
    }
    let kept = last_after(&p);
    assert!(kept.is_some());
    p.front.cut_at_link.store(false, Ordering::SeqCst);
    eventually(TIMEOUT, "the next open from the same cursor", async || {
        p.front.answers("stream") >= opened + 3
    })
    .await;
    let queries = p.front.stream_queries.lock().unwrap().clone();
    let afters: Vec<&str> = queries[queries.len() - 3..]
        .iter()
        .map(|q| q.split("after=").nth(1).unwrap_or_default())
        .collect();
    assert!(afters.iter().all(|a| *a == afters[0]), "{afters:?}");
    let _ = before;
    eventually(TIMEOUT, "fresh once the replay is done", async || {
        !task(&p.local, &source.id).await.host_unreachable
    })
    .await;
}

#[tokio::test]
async fn a_drop_before_the_batched_read_is_done_keeps_the_cursor() {
    let (p, goal) = setup(pair().await).await;
    let source = draft(&p, &goal, "Dropped read", &[]).await;
    lose_the_cursor(&p, async || {}).await;
    let before = last_after(&p).expect("a cursor");
    // The answer of the first read is lost.
    p.front.lose_next("batch read");
    p.front.stream_cut.send_replace(false);
    eventually(TIMEOUT, "a second read", async || {
        p.front.count("batch read") >= 2
    })
    .await;
    assert_eq!(last_after(&p).as_deref(), Some(before.as_str()));
    eventually(TIMEOUT, "host_unreachable cleared", async || {
        !task(&p.local, &source.id).await.host_unreachable
    })
    .await;
}

#[tokio::test]
async fn the_opening_heartbeat_does_not_move_the_cursor() {
    let p = pair().await;
    let raw_source = daemon_id(&p.local).await;
    let mut raw = open_raw(&p, &raw_source, None).await;
    let opening = next(&mut raw).await;
    assert_eq!(opening.event, "heartbeat");
    let beat: Value = serde_json::from_str(&opening.data).unwrap();
    assert!(beat.get("cursor").is_none(), "{beat}");
    assert!(opening.id.is_none());
}

#[tokio::test]
async fn the_cursor_never_moves_back_after_kept_frames() {
    let (p, goal) = setup(pair().await).await;
    let source = draft(&p, &goal, "Kept", &[]).await;
    lose_the_cursor(&p, async || {}).await;
    p.front.hold("batch read");
    uncut(&p).await;
    eventually(TIMEOUT, "the read waits", async || p.front.waiting() > 0).await;
    let mut raw = open_raw(&p, &daemon_id(&p.local).await, None).await;
    until_link(&mut raw).await;
    p.far
        .store
        .transition_task(&source.id, TaskStatus::Cancelled, Actor::User, None, None)
        .await
        .unwrap();
    let kept = next_of(&mut raw, "task_updated").await;
    let kept = kept.id.unwrap();
    p.front.release();
    until_status(&p, &source.id, TaskStatus::Cancelled).await;
    // The catch-up is done once the task is fresh: the cursor is committed.
    eventually(TIMEOUT, "the catch-up done", async || {
        !task(&p.local, &source.id).await.host_unreachable
    })
    .await;
    cut(&p).await;
    uncut(&p).await;
    let after = last_after(&p).expect("a cursor");
    assert!(seq(&after) >= seq(&kept), "{after} before {kept}");
}

#[tokio::test]
async fn the_load_of_a_host_comes_from_its_stream_with_no_health_check() {
    let local = Timeouts {
        host_check: RUNS_OUT / 10,
        host_unanswered: TIMEOUT,
        ..pair_timeouts()
    };
    let p = timed(Some(beating()), local).await;
    let mut loaded = far_itself(&p, "loaded").await;
    loaded.stats = Some(
        serde_json::from_value(json!({
            "sampled_at": "2026-12-01T00:00:00Z",
            "cpu_percent": 42.0,
            "load_per_core": 0.5,
            "cores": 8,
            "memory_used_percent": 30.0,
            "memory_total_bytes": 1000,
            "memory_available_bytes": 700,
            "swap_used_bytes": 0,
            "disk_free_bytes": 500,
            "disk_total_bytes": 1000,
        }))
        .unwrap(),
    );
    loaded.pressure = Some(
        serde_json::from_value(json!({
            "level": "ok", "cpu": "ok", "load": "ok", "memory": "ok", "swap": "ok", "disk": "ok",
        }))
        .unwrap(),
    );
    // Sent again until the link stream, open by then, carries it.
    eventually(TIMEOUT, "the load of far here", async || {
        p.far.bus.host_updated(loaded.clone());
        host(&p.local, "far")
            .await
            .stats
            .is_some_and(|stats| stats.cpu_percent == 42.0)
    })
    .await;
    // The load came on the link stream, so it is open: ten beats of the
    // stream, and no health check among them.
    let health = p.front.count("health");
    let mut raw = open_raw(&p, "an-observer", None).await;
    until_link(&mut raw).await;
    for _ in 0..10 {
        next_of(&mut raw, "heartbeat").await;
    }
    assert_eq!(p.front.count("health"), health);
}

#[tokio::test]
async fn a_silent_link_stream_makes_the_host_down() {
    let local = Timeouts {
        host_check: RUNS_OUT / 10,
        host_unanswered: RUNS_OUT,
        ..pair_timeouts()
    };
    // The far daemon beats each five seconds: the stream is silent longer.
    // Until the stream opens, the health checks keep far `ready`.
    let p = timed(None, local).await;
    let mut updates = p.local.bus.subscribe();
    let down = first_event(&mut updates, |event| match event {
        DomainEvent::HostUpdated(host) if host.name == "far" && host.status == HostStatus::Down => {
            Some(host)
        }
        _ => None,
    })
    .await;
    let error = down.error.unwrap();
    assert!(error.ends_with(": the event stream is silent"), "{error}");
    // The health checks answered all along.
    assert!(p.front.answers("health") > 0);
}

#[tokio::test]
async fn the_health_checks_start_again_when_the_link_stream_closes() {
    let local = Timeouts {
        host_check: RUNS_OUT / 10,
        host_unanswered: TIMEOUT,
        ..pair_timeouts()
    };
    let p = timed(Some(beating()), local).await;
    eventually(TIMEOUT, "the link stream open", async || {
        p.front.answers("stream") > 0
    })
    .await;
    let mut raw = open_raw(&p, "an-observer", None).await;
    until_link(&mut raw).await;
    let health = p.front.count("health");
    for _ in 0..5 {
        next_of(&mut raw, "heartbeat").await;
    }
    assert_eq!(p.front.count("health"), health, "no check while it is open");
    cut(&p).await;
    eventually(TIMEOUT, "the checks again", async || {
        p.front.count("health") > health
    })
    .await;
    until_far_is(&p.local, HostStatus::Ready).await;
}

#[tokio::test]
async fn a_local_task_change_reaches_only_its_host_with_no_list() {
    let (p, goal) = setup(pair().await).await;
    draft(&p, &goal, "On far", &[]).await;
    // A goal of this daemon alone, with a local task.
    let repo = forge_repository(&p.local, "alone", "owner/alone").await;
    let alone = goal_on(&p.local, &repo).await;
    let from = seen(&p);
    let local_task = create_task(
        &p.local,
        &alone,
        task_body(
            &alone,
            "Here",
            &crate::common::test_pin().model,
            json!({"host": "local"}),
        ),
    )
    .await;
    activate(&p.local, &alone).await;
    p.local
        .store
        .transition_task(
            &local_task.id,
            TaskStatus::Cancelled,
            Actor::User,
            None,
            None,
        )
        .await
        .unwrap();
    // The far task's goal changes: its host acts on that goal alone.
    activate(&p.local, &goal).await;
    tokio::time::sleep(QUIET).await;
    let sent = requests_since(&p, from);
    assert!(!sent.contains(&"list goals"), "{sent:?}");
    assert!(!sent.contains(&"read task"), "{sent:?}");
    assert!(!sent.contains(&"find task"), "{sent:?}");
}

#[tokio::test]
async fn a_merged_dependency_reaches_the_host_of_the_task_that_waits() {
    let (p, goal) = setup(pair().await).await;
    let first = create_task(
        &p.local,
        &goal,
        task_body(
            &goal,
            "Here first",
            &crate::common::test_pin().model,
            json!({"host": "local"}),
        ),
    )
    .await;
    let waits = draft(&p, &goal, "Waits on far", &[&first.id]).await;
    activate(&p.local, &goal).await;
    tokio::time::sleep(QUIET).await;
    assert_eq!(
        p.front.count("authorize"),
        0,
        "the dependency is not merged"
    );
    for (to, actor) in [
        (TaskStatus::Ready, Actor::Daemon),
        (TaskStatus::InProgress, Actor::Daemon),
    ] {
        p.local
            .store
            .transition_task(&first.id, to, actor, None, None)
            .await
            .unwrap();
    }
    p.local
        .store
        .transition_task(
            &first.id,
            TaskStatus::Finished,
            Actor::Agent,
            None,
            Some("abc123"),
        )
        .await
        .unwrap();
    eventually(TIMEOUT, "the waiting task authorized on far", async || {
        let far: TaskDto = p.far.get(&format!("/v1/tasks/{}", waits.id)).await;
        far.execution_context.unwrap().authorized
    })
    .await;
    assert_eq!(p.front.count("authorize"), 1);
}

#[tokio::test]
async fn a_routed_event_sends_only_a_due_action() {
    let (p, goal) = setup(pair().await).await;
    let source = draft(&p, &goal, "Authorized once", &[]).await;
    activate(&p.local, &goal).await;
    eventually(TIMEOUT, "the authorization", async || {
        let far: TaskDto = p.far.get(&format!("/v1/tasks/{}", source.id)).await;
        far.execution_context.unwrap().authorized
    })
    .await;
    eventually(TIMEOUT, "the authorization cached here", async || {
        task(&p.local, &source.id)
            .await
            .execution_context
            .is_some_and(|c| c.authorized)
    })
    .await;
    // More events of the goal: nothing is due.
    let from = seen(&p);
    p.local
        .store
        .set_goal_status(&goal.id, GoalStatus::Active)
        .await
        .unwrap();
    let local_task = create_task(
        &p.local,
        &goal,
        task_body(
            &goal,
            "Another",
            &crate::common::test_pin().model,
            json!({"host": "local"}),
        ),
    )
    .await;
    p.local
        .store
        .transition_task(
            &local_task.id,
            TaskStatus::Cancelled,
            Actor::User,
            None,
            None,
        )
        .await
        .unwrap();
    tokio::time::sleep(QUIET).await;
    assert_eq!(requests_since(&p, from), Vec::<&str>::new());
    assert_eq!(p.front.count("authorize"), 1);
}

#[tokio::test]
async fn a_mirror_write_sends_nothing_back_to_its_host() {
    let (p, goal) = setup(pair().await).await;
    let source = draft(&p, &goal, "Mirrored", &[]).await;
    activate(&p.local, &goal).await;
    eventually(TIMEOUT, "the authorization cached here", async || {
        task(&p.local, &source.id)
            .await
            .execution_context
            .is_some_and(|c| c.authorized)
    })
    .await;
    let from = seen(&p);
    start_draft(&p.far, &source.id).await;
    until_status(&p, &source.id, TaskStatus::InProgress).await;
    tokio::time::sleep(QUIET).await;
    assert_eq!(requests_since(&p, from), Vec::<&str>::new());
}

/// A legacy far task sent and merged on far, with its goal ended here.
async fn ended_legacy_goal(p: &Pair, goal: &GoalDto) -> GoalDto {
    let task = create_task(
        &p.local,
        goal,
        task_body(goal, "Legacy", &p.model, json!({"host": "far"})),
    )
    .await;
    activate(&p.local, goal).await;
    let sent = far_task(&p.far, goal, "Legacy").await;
    until_sent(&p.local, &task, &sent).await;
    start_on_far(&p.far, &sent.id).await;
    merge_on_far(&p.far, &sent.id, "l3gacy").await;
    until_status(p, &task.id, TaskStatus::Finished).await;
    linked_goals(&p.far, goal).await.remove(0)
}

#[tokio::test]
async fn a_legacy_linked_goal_ends_by_its_recorded_id() {
    let (p, goal) = setup(pair().await).await;
    let linked = ended_legacy_goal(&p, &goal).await;
    p.local
        .store
        .end_goal(&goal.id, GoalStatus::Completed)
        .await
        .unwrap();
    eventually(TIMEOUT, "the linked goal completed on far", async || {
        let far: GoalDto = p.far.get(&format!("/v1/goals/{}", linked.id)).await;
        far.status == GoalStatus::Completed
    })
    .await;
    assert_eq!(p.front.count("end goal"), 1);
    assert_eq!(p.front.count("list goals"), 0);
}

#[tokio::test]
async fn a_conflict_reads_that_one_task_again() {
    let (p, goal) = setup(pair().await).await;
    let source = draft(&p, &goal, "Finishes first", &[]).await;
    activate(&p.local, &goal).await;
    eventually(TIMEOUT, "the authorization cached here", async || {
        task(&p.local, &source.id)
            .await
            .execution_context
            .is_some_and(|c| c.authorized)
    })
    .await;
    // The cancel waits; meanwhile the worker ends the task.
    p.front.hold_before("cancel task");
    p.local
        .json::<TaskDto>(
            post(&format!("/v1/tasks/{}/cancel", source.id)),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the cancel waits", async || p.front.waiting() > 0).await;
    let reads = p.front.count("read task");
    start_draft(&p.far, &source.id).await;
    merge_on_far(&p.far, &source.id, "f1rst").await;
    p.front.release();
    eventually(TIMEOUT, "the task read after the conflict", async || {
        p.front.count("read task") > reads
    })
    .await;
    until_status(&p, &source.id, TaskStatus::Finished).await;
    assert_eq!(p.front.count("read task"), reads + 1);
    assert_eq!(p.front.count("list goals"), 0);
}

#[tokio::test]
async fn a_lost_goal_end_is_confirmed_by_the_goal_id() {
    let (p, goal) = setup(pair().await).await;
    let linked = ended_legacy_goal(&p, &goal).await;
    // The host ends the goal, and its answer is lost.
    p.front.lose_next("end goal");
    p.local
        .store
        .end_goal(&goal.id, GoalStatus::Completed)
        .await
        .unwrap();
    eventually(TIMEOUT, "the goal read by its id", async || {
        p.front.count("read goal") >= 1
    })
    .await;
    let far: GoalDto = p.far.get(&format!("/v1/goals/{}", linked.id)).await;
    assert_eq!(far.status, GoalStatus::Completed);
    let ends = p.front.count("end goal");
    // `far_retry` is shorter than the listen: a retry would come in it.
    tokio::time::sleep(QUIET).await;
    assert_eq!(p.front.count("end goal"), ends, "the end is confirmed");
    assert_eq!(p.front.count("list goals"), 0);
}

#[tokio::test]
async fn each_open_of_the_stream_makes_one_pass_over_the_host() {
    let (p, goal) = setup(pair().await).await;
    let source = draft(&p, &goal, "Sent on the pass", &[]).await;
    go_away(&p).await;
    // While the host is away, the task becomes free to authorize.
    activate(&p.local, &goal).await;
    tokio::time::sleep(QUIET).await;
    assert_eq!(p.front.count("authorize"), 0);
    // The first authorization is not answered: it is tried again.
    p.front.refuse_next("authorize");
    back(&p).await;
    eventually(TIMEOUT, "the pass authorizes it", async || {
        task(&p.local, &source.id)
            .await
            .execution_context
            .is_some_and(|c| c.authorized)
    })
    .await;
    assert_eq!(p.front.count("authorize"), 2);
}

#[tokio::test]
async fn part_a_works_on_a_host_without_the_digest_and_the_fleet_routes() {
    let p = pair_setup(false).await;
    // A far daemon with part A alone: no digest route, no fleet route.
    p.front.absent.lock().unwrap().extend(["digest", "fleet"]);
    ariadne_daemon::far::start(&p.local.state, p.local.timeouts);
    let (p, goal) = setup(p).await;
    let front = Client::tcp(format!("http://{}", p.address));
    for route in ["/v1/sync/digest", "/v1/fleet"] {
        let answer = front.get_json::<Value>(route).await;
        assert!(
            matches!(&answer, Err(ariadne_client::ClientError::Api { status, .. }) if *status == StatusCode::NOT_FOUND),
            "{route}: {answer:?}"
        );
    }
    let source = draft(&p, &goal, "Linked", &[]).await;
    let stream = p
        .front
        .stream_queries
        .lock()
        .unwrap()
        .last()
        .cloned()
        .unwrap();
    assert!(stream.contains("link=v1"), "{stream}");
    p.far
        .store
        .transition_task(&source.id, TaskStatus::Cancelled, Actor::User, None, None)
        .await
        .unwrap();
    until_status(&p, &source.id, TaskStatus::Cancelled).await;
    assert_eq!(p.front.count("read task"), 0);
}

#[tokio::test]
async fn a_stream_that_opens_again_in_the_same_ready_agrees_once() {
    // The fleet pusher of part C reads the protocol too. A host without the
    // fleet route stops it after its first push, until the next `ready`.
    let p = pair_setup(false).await;
    p.front.absent.lock().unwrap().push("fleet");
    ariadne_daemon::far::start(&p.local.state, p.local.timeouts);
    let (p, goal) = setup(p).await;
    draft(&p, &goal, "Agreed", &[]).await;
    eventually(TIMEOUT, "the fleet push refused", async || {
        p.front.count("fleet") > 0
    })
    .await;
    let agreed = p.front.count("protocol");
    let opened = p.front.answers("stream");
    cut(&p).await;
    uncut(&p).await;
    assert!(p.front.answers("stream") > opened);
    assert_eq!(p.front.count("protocol"), agreed);
    // A next `ready` agrees again.
    go_away(&p).await;
    back(&p).await;
    eventually(TIMEOUT, "the agreement of the next ready", async || {
        p.front.count("protocol") > agreed
    })
    .await;
}

#[tokio::test]
async fn a_burst_past_the_bus_capacity_keeps_the_ring() {
    let p = pair().await;
    let source = daemon_id(&p.local).await;
    let mut raw = open_raw(&p, &source, None).await;
    let (_, link) = until_link(&mut raw).await;
    // More events at once than the bus holds for a subscriber (1024).
    let mut other = far_itself(&p, "burst").await;
    other.name = "elsewhere".into();
    for _ in 0..1500 {
        p.far.bus.host_updated(other.clone());
    }
    p.far
        .bus
        .host_updated(far_itself(&p, "after the burst").await);
    while !next_of(&mut raw, "host_updated")
        .await
        .data
        .contains("after the burst")
    {}
    let mut again = open_raw(&p, &source, Some(&link.cursor)).await;
    let (replay, resumed) = until_link(&mut again).await;
    assert!(resumed.resumed, "the ring kept each entry of its boot");
    assert_eq!(
        resumed.cursor.rsplit_once('-').unwrap().0,
        link.cursor.rsplit_once('-').unwrap().0
    );
    assert!(replay.iter().any(|f| f.data.contains("after the burst")));
}

#[tokio::test]
async fn an_older_snapshot_of_a_legacy_task_writes_nothing() {
    let (p, goal) = setup(pair().await).await;
    let legacy = create_task(
        &p.local,
        &goal,
        task_body(&goal, "Legacy", &p.model, json!({"host": "far"})),
    )
    .await;
    activate(&p.local, &goal).await;
    let sent = far_task(&p.far, &goal, "Legacy").await;
    until_sent(&p.local, &legacy, &sent).await;
    let older: TaskDto = p.far.get(&format!("/v1/tasks/{}", sent.id)).await;
    start_on_far(&p.far, &sent.id).await;
    until_status(&p, &legacy.id, TaskStatus::InProgress).await;
    // The older snapshot comes after the newer one, as a frame kept during
    // a batched read would.
    let frame = format!("event: task_updated\ndata: {}\n\n", json!({"task": older}));
    let _ = p
        .front
        .stream_frames
        .send(Box::leak(frame.into_boxed_str()));
    tokio::time::sleep(QUIET).await;
    assert_eq!(
        task(&p.local, &legacy.id).await.status,
        TaskStatus::InProgress
    );
}

#[tokio::test]
async fn a_request_longer_than_the_silence_bound_keeps_the_host_ready() {
    let local = Timeouts {
        host_check: RUNS_OUT / 10,
        host_unanswered: RUNS_OUT / 2,
        ..pair_timeouts()
    };
    let p = timed(Some(beating()), local).await;
    let (p, goal) = setup(p).await;
    let source = draft(&p, &goal, "Slow", &[]).await;
    let mut local_events = p.local.bus.subscribe();
    // The authorization waits longer than `host_unanswered`.
    p.front.hold("authorize");
    activate(&p.local, &goal).await;
    eventually(TIMEOUT, "the authorization waits", async || {
        p.front.waiting() > 0
    })
    .await;
    let mut raw = open_raw(&p, "an-observer", None).await;
    until_link(&mut raw).await;
    // Twice the bound: the request outlasts it.
    for _ in 0..10 {
        next_of(&mut raw, "heartbeat").await;
    }
    assert_eq!(host(&p.local, "far").await.status, HostStatus::Ready);
    while let Ok(event) = local_events.try_recv() {
        if let DomainEvent::HostUpdated(host) = event.event
            && host.name == "far"
        {
            assert_ne!(host.status, HostStatus::Down, "{:?}", host.error);
        }
    }
    p.front.release();
    eventually(TIMEOUT, "the authorization cached here", async || {
        task(&p.local, &source.id)
            .await
            .execution_context
            .is_some_and(|c| c.authorized)
    })
    .await;
}

#[tokio::test]
async fn a_lost_send_of_an_ended_goal_is_recorded_and_its_goal_ended() {
    // No retry comes while the test runs: the end of the goal recovers it.
    let local = Timeouts {
        far_retry: TIMEOUT,
        ..pair_timeouts()
    };
    let p = timed(None, local).await;
    let (p, goal) = setup(p).await;
    let legacy = create_task(
        &p.local,
        &goal,
        task_body(&goal, "Lost send", &p.model, json!({"host": "far"})),
    )
    .await;
    // The host makes the task, and its answer is lost.
    p.front.lose_next("create task");
    activate(&p.local, &goal).await;
    far_task(&p.far, &goal, "Lost send").await;
    eventually(TIMEOUT, "the answer lost", async || {
        p.front.answers("create task") > 0
    })
    .await;
    p.local
        .store
        .end_goal(&goal.id, GoalStatus::Cancelled)
        .await
        .unwrap();
    let linked = linked_goals(&p.far, &goal).await.remove(0);
    eventually(TIMEOUT, "the linked goal cancelled on far", async || {
        let far: GoalDto = p.far.get(&format!("/v1/goals/{}", linked.id)).await;
        far.status == GoalStatus::Cancelled
    })
    .await;
    assert_eq!(p.front.count("list goals"), 0);
    let recorded = p.local.store.get_task(&legacy.id).await.unwrap();
    assert_eq!(recorded.far_goal_id.as_deref(), Some(linked.id.as_str()));
}

#[tokio::test]
async fn an_action_conflict_reads_that_one_task_again() {
    let (p, goal) = setup(pair().await).await;
    let source = draft(&p, &goal, "Conflicted", &[]).await;
    let reads = p.front.count("read task");
    p.front.conflict_next("authorize");
    activate(&p.local, &goal).await;
    eventually(
        TIMEOUT,
        "the one task read after the conflict",
        async || p.front.count("read task") > reads,
    )
    .await;
    tokio::time::sleep(QUIET).await;
    assert_eq!(p.front.count("read task"), reads + 1);
    assert_eq!(p.front.count("list goals"), 0);
    // The read shows the task still waits: the next event of its goal
    // authorizes it.
    for status in [GoalStatus::Planning, GoalStatus::Active] {
        p.local
            .store
            .set_goal_status(&goal.id, status)
            .await
            .unwrap();
    }
    eventually(TIMEOUT, "the authorization", async || {
        let far: TaskDto = p.far.get(&format!("/v1/tasks/{}", source.id)).await;
        far.execution_context.unwrap().authorized
    })
    .await;
    assert_eq!(p.front.count("read task"), reads + 1);
}

/// A legacy far task whose send waits on the answer of its create: the far
/// daemon made the task, and this daemon does not know it yet.
async fn held_send(p: &Pair, goal: &GoalDto, title: &str) -> (TaskDto, TaskDto) {
    p.front.hold_after("create task");
    let legacy = create_task(
        &p.local,
        goal,
        task_body(goal, title, &p.model, json!({"host": "far"})),
    )
    .await;
    activate(&p.local, goal).await;
    let made = far_task(&p.far, goal, title).await;
    eventually(TIMEOUT, "the answer waits", async || p.front.waiting() > 0).await;
    (legacy, made)
}

#[tokio::test]
async fn a_frame_before_a_held_send_answer_is_kept() {
    let (p, goal) = setup(pair().await).await;
    let (legacy, made) = held_send(&p, &goal, "Held answer").await;
    // The host moves the task on; its frame comes before the answer.
    let mut raw = open_raw(&p, &daemon_id(&p.local).await, None).await;
    until_link(&mut raw).await;
    start_on_far(&p.far, &made.id).await;
    next_of(&mut raw, "task_updated").await;
    tokio::time::sleep(QUIET).await;
    // The send reads its task once it records it: the frame it could not
    // write is in that read.
    p.front.release();
    until_status(&p, &legacy.id, TaskStatus::InProgress).await;
    // The older answer does not take the place of the newer frame, and the
    // cursor that passed the frame lost nothing.
    tokio::time::sleep(QUIET).await;
    assert_eq!(
        task(&p.local, &legacy.id).await.status,
        TaskStatus::InProgress
    );
    cut(&p).await;
    uncut(&p).await;
    tokio::time::sleep(QUIET).await;
    assert_eq!(
        task(&p.local, &legacy.id).await.status,
        TaskStatus::InProgress
    );
}

#[tokio::test]
async fn concurrent_writes_of_a_legacy_task_keep_the_newest_snapshot() {
    let (p, goal) = setup(pair().await).await;
    let legacy = create_task(
        &p.local,
        &goal,
        task_body(&goal, "Raced", &p.model, json!({"host": "far"})),
    )
    .await;
    let state = |step: &str| ariadne_store::FarTaskState {
        status: TaskStatus::InProgress,
        step: Some(step.to_string()),
        branch: "raced".into(),
        pr_url: None,
        merge_commit: None,
        reason: None,
    };
    for round in 0..20 {
        let newer = format!("2026-12-02T00:00:{:02}.000Z", round * 2 + 1);
        let older = format!("2026-12-02T00:00:{:02}.000Z", round * 2);
        let (new_step, old_step) = (format!("new{round}"), format!("old{round}"));
        let (new_state, old_state) = (state(&new_step), state(&old_step));
        let (a, b) = tokio::join!(
            p.local
                .store
                .mirror_far_task(&legacy.id, &new_state, true, Some(&newer)),
            p.local
                .store
                .mirror_far_task(&legacy.id, &old_state, true, Some(&older)),
        );
        a.unwrap();
        b.unwrap();
        assert_eq!(
            task(&p.local, &legacy.id).await.step.as_deref(),
            Some(new_step.as_str()),
            "round {round}"
        );
    }
}

#[tokio::test]
async fn a_cancel_during_a_send_reaches_the_task_the_host_made() {
    let (p, goal) = setup(pair().await).await;
    // A sibling on the same linked goal, sent before: its answer is in
    // before the next answer is held.
    let sibling = create_task(
        &p.local,
        &goal,
        task_body(&goal, "Sibling", &p.model, json!({"host": "far"})),
    )
    .await;
    activate(&p.local, &goal).await;
    far_task(&p.far, &goal, "Sibling").await;
    eventually(TIMEOUT, "the sibling recorded", async || {
        p.local
            .store
            .get_task(&sibling.id)
            .await
            .unwrap()
            .far_task_id
            .is_some()
    })
    .await;
    let (legacy, made) = held_send(&p, &goal, "Cancelled in flight").await;
    p.local
        .json::<TaskDto>(
            post(&format!("/v1/tasks/{}/cancel", legacy.id)),
            StatusCode::OK,
        )
        .await;
    p.front.release();
    eventually(TIMEOUT, "the task the host made cancelled", async || {
        task(&p.far, &made.id).await.status == TaskStatus::Cancelled
    })
    .await;
    let linked = linked_goals(&p.far, &goal).await.remove(0);
    assert_eq!(linked.status, GoalStatus::Active);
    let sibling_far = far_task(&p.far, &goal, "Sibling").await;
    assert_ne!(sibling_far.status, TaskStatus::Cancelled);
}

#[tokio::test]
async fn a_cancel_after_a_lost_send_answer_reaches_the_task_the_host_made() {
    // No retry comes while the test runs: the cancel recovers the send.
    let local = Timeouts {
        far_retry: TIMEOUT,
        ..pair_timeouts()
    };
    let p = timed(None, local).await;
    let (p, goal) = setup(p).await;
    let legacy = create_task(
        &p.local,
        &goal,
        task_body(
            &goal,
            "Lost then cancelled",
            &p.model,
            json!({"host": "far"}),
        ),
    )
    .await;
    p.front.lose_next("create task");
    activate(&p.local, &goal).await;
    let made = far_task(&p.far, &goal, "Lost then cancelled").await;
    eventually(TIMEOUT, "the answer lost", async || {
        p.front.answers("create task") > 0
    })
    .await;
    p.local
        .json::<TaskDto>(
            post(&format!("/v1/tasks/{}/cancel", legacy.id)),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the task the host made cancelled", async || {
        task(&p.far, &made.id).await.status == TaskStatus::Cancelled
    })
    .await;
    let linked = linked_goals(&p.far, &goal).await.remove(0);
    assert_eq!(linked.status, GoalStatus::Active);
    assert_eq!(p.front.count("list goals"), 0);
}

#[tokio::test]
async fn a_local_cancel_after_the_record_reaches_the_host() {
    let (p, goal) = setup(pair().await).await;
    let legacy = create_task(
        &p.local,
        &goal,
        task_body(&goal, "Cancelled here", &p.model, json!({"host": "far"})),
    )
    .await;
    activate(&p.local, &goal).await;
    let made = far_task(&p.far, &goal, "Cancelled here").await;
    until_sent(&p.local, &legacy, &made).await;
    // The cancel of the route lands after the send checked the task: only
    // the local task is cancelled.
    p.local
        .store
        .transition_task(&legacy.id, TaskStatus::Cancelled, Actor::User, None, None)
        .await
        .unwrap();
    eventually(TIMEOUT, "the task the host made cancelled", async || {
        task(&p.far, &made.id).await.status == TaskStatus::Cancelled
    })
    .await;
    let linked = linked_goals(&p.far, &goal).await.remove(0);
    assert_eq!(linked.status, GoalStatus::Active);
    // The host's status is recorded: no cancel is sent again.
    let cancels = p.front.count("cancel task");
    tokio::time::sleep(QUIET).await;
    assert_eq!(p.front.count("cancel task"), cancels);
}

#[tokio::test]
async fn a_cancel_of_a_task_the_host_lost_is_sent_once() {
    let (p, goal) = setup(pair().await).await;
    let legacy = create_task(
        &p.local,
        &goal,
        task_body(&goal, "Lost there", &p.model, json!({"host": "far"})),
    )
    .await;
    activate(&p.local, &goal).await;
    let made = far_task(&p.far, &goal, "Lost there").await;
    until_sent(&p.local, &legacy, &made).await;
    // The host answers the cancel with 404: it has no such task.
    p.front.absent.lock().unwrap().push("cancel task");
    p.local
        .store
        .transition_task(&legacy.id, TaskStatus::Cancelled, Actor::User, None, None)
        .await
        .unwrap();
    eventually(TIMEOUT, "the cancel sent", async || {
        p.front.count("cancel task") > 0
    })
    .await;
    // The last snapshot of the task comes again, late: it writes nothing
    // over the answer that the host has no such task.
    let last: TaskDto = p.far.get(&format!("/v1/tasks/{}", made.id)).await;
    let frame = format!("event: task_updated\ndata: {}\n\n", json!({"task": last}));
    let _ = p
        .front
        .stream_frames
        .send(Box::leak(frame.into_boxed_str()));
    tokio::time::sleep(QUIET).await;
    // More events of the goal: the cancel is due no more.
    for status in [GoalStatus::Planning, GoalStatus::Active] {
        p.local
            .store
            .set_goal_status(&goal.id, status)
            .await
            .unwrap();
    }
    tokio::time::sleep(QUIET).await;
    assert_eq!(p.front.count("cancel task"), 1);
}

fn stats(cpu: f64) -> ariadne_api::hosts::HostStatsDto {
    serde_json::from_value(json!({
        "sampled_at": "2026-12-01T00:00:00Z",
        "cpu_percent": cpu,
        "load_per_core": 0.5,
        "cores": 8,
        "memory_used_percent": 30.0,
        "memory_total_bytes": 1000,
        "memory_available_bytes": 700,
        "swap_used_bytes": 0,
        "disk_free_bytes": 500,
        "disk_total_bytes": 1000,
    }))
    .unwrap()
}

fn ok_pressure() -> ariadne_api::hosts::HostPressureDto {
    serde_json::from_value(json!({
        "level": "ok", "cpu": "ok", "load": "ok", "memory": "ok", "swap": "ok", "disk": "ok",
    }))
    .unwrap()
}

#[tokio::test]
async fn a_refused_send_with_an_active_goal_holds_nothing_back() {
    let (p, goal) = setup(pair().await).await;
    // The host refuses the task after it made the linked goal.
    p.front.conflict_next("create task");
    let legacy = create_task(
        &p.local,
        &goal,
        task_body(&goal, "Refused", &p.model, json!({"host": "far"})),
    )
    .await;
    activate(&p.local, &goal).await;
    until_status(&p, &legacy.id, TaskStatus::Failed).await;
    assert_eq!(
        p.local.store.get_goal(&goal.id).await.unwrap().status(),
        GoalStatus::Active
    );
    // A later frame moves the cursor: its load shows here once written.
    let mut raw = open_raw(&p, "an-observer", None).await;
    until_link(&mut raw).await;
    let mut loaded = far_itself(&p, "after the refusal").await;
    loaded.stats = Some(stats(66.0));
    loaded.pressure = Some(ok_pressure());
    p.far.bus.host_updated(loaded);
    let position = next_of(&mut raw, "host_updated").await.id.unwrap();
    eventually(TIMEOUT, "the later frame written", async || {
        host(&p.local, "far")
            .await
            .stats
            .is_some_and(|stats| stats.cpu_percent == 66.0)
    })
    .await;
    let opened = p.front.answers("stream");
    go_away(&p).await;
    back(&p).await;
    eventually(TIMEOUT, "the stream opened again", async || {
        p.front.answers("stream") > opened
    })
    .await;
    let after = last_after(&p).expect("a cursor");
    assert!(
        seq(&after) >= seq(&position),
        "{after} is before {position}"
    );
    // No send of it holds the task stale once the stream caught up.
    eventually(TIMEOUT, "the refused task fresh", async || {
        !task(&p.local, &legacy.id).await.host_unreachable
    })
    .await;
}

#[tokio::test]
async fn a_cancelled_task_is_fresh_after_its_send_recovers() {
    // No retry comes while the test runs: the cancel recovers the send.
    let local = Timeouts {
        far_retry: TIMEOUT,
        ..pair_timeouts()
    };
    let (p, goal) = setup(timed(None, local).await).await;
    let legacy = create_task(
        &p.local,
        &goal,
        task_body(&goal, "Recovered", &p.model, json!({"host": "far"})),
    )
    .await;
    p.front.lose_next("create task");
    activate(&p.local, &goal).await;
    let made = far_task(&p.far, &goal, "Recovered").await;
    eventually(TIMEOUT, "the answer lost", async || {
        p.front.answers("create task") > 0
    })
    .await;
    // The host goes away, the task is cancelled here, and the host is back.
    go_away(&p).await;
    p.local
        .store
        .transition_task(&legacy.id, TaskStatus::Cancelled, Actor::User, None, None)
        .await
        .unwrap();
    eventually(TIMEOUT, "stale while the host is away", async || {
        task(&p.local, &legacy.id).await.host_unreachable
    })
    .await;
    back(&p).await;
    eventually(TIMEOUT, "the task the host made cancelled", async || {
        task(&p.far, &made.id).await.status == TaskStatus::Cancelled
    })
    .await;
    eventually(TIMEOUT, "fresh after the recovery", async || {
        !task(&p.local, &legacy.id).await.host_unreachable
    })
    .await;
    assert_eq!(
        task(&p.local, &legacy.id).await.status,
        TaskStatus::Cancelled
    );
}

#[tokio::test]
async fn a_held_frame_holds_the_cursor_and_its_task_stale_until_the_replay() {
    let (p, goal) = setup(pair().await).await;
    // A task with no held frame: fresh once a catch-up is over.
    let sentinel = draft(&p, &goal, "Sentinel", &[]).await;
    let (legacy, made) = held_send(&p, &goal, "Held frame").await;
    // The recovery read of the send waits too: it would clear the stale flag
    // before the assertion below. `release` lets it and the create go.
    p.front.hold_before("find task");
    let mut raw = open_raw(&p, &daemon_id(&p.local).await, None).await;
    until_link(&mut raw).await;
    start_on_far(&p.far, &made.id).await;
    let frame = loop {
        let frame = next_of(&mut raw, "task_updated").await;
        if frame.data.contains(&made.id) {
            break frame;
        }
    };
    let held = frame.id.unwrap();
    // The stream opens again while the send waits: from before the frame,
    // and the task stays stale after the catch-up.
    cut(&p).await;
    uncut(&p).await;
    let after = last_after(&p).expect("a cursor");
    assert!(seq(&after) < seq(&held), "{after} is not before {held}");
    eventually(TIMEOUT, "the catch-up done", async || {
        !task(&p.local, &sentinel.id).await.host_unreachable
    })
    .await;
    assert!(task(&p.local, &legacy.id).await.host_unreachable);
    // The send ends: the stream opens again, and the replay writes the
    // frame to the task the send recorded.
    p.front.release();
    until_status(&p, &legacy.id, TaskStatus::InProgress).await;
    eventually(TIMEOUT, "fresh after the replay", async || {
        !task(&p.local, &legacy.id).await.host_unreachable
    })
    .await;
    assert_eq!(p.front.count("batch read"), 0);
}

#[tokio::test]
async fn an_old_host_send_ends_at_its_answer_with_no_read() {
    let (p, goal) = setup(pair_037().await).await;
    let legacy = create_task(
        &p.local,
        &goal,
        task_body(&goal, "Old send", &p.model, json!({"host": "far"})),
    )
    .await;
    let reads = p.front.count("read task");
    activate(&p.local, &goal).await;
    eventually(TIMEOUT, "the send recorded", async || {
        p.local
            .store
            .get_task(&legacy.id)
            .await
            .unwrap()
            .far_task_id
            .is_some()
    })
    .await;
    tokio::time::sleep(QUIET).await;
    assert_eq!(p.front.count("read task"), reads);
}

/// The ring position of the next frame of host task `id` on `raw`.
async fn frame_of(raw: &mut SseStream, id: &str) -> String {
    loop {
        let frame = next_of(raw, "task_updated").await;
        if frame.data.contains(id) {
            return frame.id.unwrap();
        }
    }
}

#[tokio::test]
async fn a_held_send_stays_stale_across_a_stream_that_did_not_resume() {
    let (p, goal) = setup(pair().await).await;
    let sentinel = draft(&p, &goal, "Sentinel", &[]).await;
    let (legacy, made) = held_send(&p, &goal, "Held across").await;
    let mut raw = open_raw(&p, &daemon_id(&p.local).await, None).await;
    until_link(&mut raw).await;
    start_on_far(&p.far, &made.id).await;
    frame_of(&mut raw, &made.id).await;
    // A later host frame proves the source has processed the held frame.
    let mut processed = far_itself(&p, "held frame processed").await;
    processed.stats = Some(stats(77.0));
    processed.pressure = Some(ok_pressure());
    p.far.bus.host_updated(processed);
    eventually(TIMEOUT, "the source processes the held frame", async || {
        host(&p.local, "far")
            .await
            .stats
            .is_some_and(|s| s.cpu_percent == 77.0)
    })
    .await;

    // The ring loses the held frame; the send of the next stream waits.
    p.front.hold_before("find task");
    lose_the_cursor(&p, async || {}).await;
    uncut(&p).await;
    eventually(TIMEOUT, "the catch-up done", async || {
        !task(&p.local, &sentinel.id).await.host_unreachable
    })
    .await;
    assert!(
        p.front.count("batch read") >= 1,
        "the stream did not resume"
    );
    assert!(
        task(&p.local, &legacy.id).await.host_unreachable,
        "stale while its send is under way"
    );
    // The stream opens again, and resumes, while the send still waits:
    // the frame the ring lost cannot come again, and the task stays stale.
    let resumed = p.front.count("batch read");
    cut(&p).await;
    uncut(&p).await;
    eventually(TIMEOUT, "the second catch-up done", async || {
        !task(&p.local, &sentinel.id).await.host_unreachable
    })
    .await;
    assert_eq!(p.front.count("batch read"), resumed, "the stream resumed");
    assert!(
        task(&p.local, &legacy.id).await.host_unreachable,
        "stale while its send is under way, after a resumed stream"
    );
    // The send ends: it records the task as the host has it now.
    p.front.release();
    until_status(&p, &legacy.id, TaskStatus::InProgress).await;
    eventually(TIMEOUT, "fresh once the send is over", async || {
        !task(&p.local, &legacy.id).await.host_unreachable
    })
    .await;
}

#[tokio::test]
async fn an_evicted_wait_does_not_make_a_recovered_send_stale() {
    let (p, goal) = setup(pair().await).await;
    let sentinel = draft(&p, &goal, "Sentinel", &[]).await;
    let (legacy, made) = held_send(&p, &goal, "Held across").await;
    let mut raw = open_raw(&p, &daemon_id(&p.local).await, None).await;
    until_link(&mut raw).await;
    p.far
        .store
        .set_task_wait(&made.id, Some("Waiting: old wait"))
        .await
        .unwrap();
    frame_of(&mut raw, &made.id).await;
    // A later host frame proves the source has processed the held frame.
    let mut processed = far_itself(&p, "held frame processed").await;
    processed.stats = Some(stats(77.0));
    processed.pressure = Some(ok_pressure());
    p.far.bus.host_updated(processed);
    eventually(TIMEOUT, "the source processes the held frame", async || {
        host(&p.local, "far")
            .await
            .stats
            .is_some_and(|s| s.cpu_percent == 77.0)
    })
    .await;

    // The ring loses the held frame; the send of the next stream waits.
    p.front.hold_before("find task");
    lose_the_cursor(&p, async || {
        p.far.store.set_task_wait(&made.id, None).await.unwrap();
    })
    .await;
    let current: TaskDto = p.far.get(&format!("/v1/tasks/{}", made.id)).await;
    assert_eq!(current.updated_at, made.updated_at);
    assert_eq!(current.reason, None);
    uncut(&p).await;
    eventually(TIMEOUT, "the catch-up done", async || {
        !task(&p.local, &sentinel.id).await.host_unreachable
    })
    .await;
    assert!(
        p.front.count("batch read") >= 1,
        "the stream did not resume"
    );
    assert!(
        task(&p.local, &legacy.id).await.host_unreachable,
        "stale while its send is under way"
    );
    // The stream opens again, and resumes, while the send still waits:
    // the frame the ring lost cannot come again, and the task stays stale.
    let resumed = p.front.count("batch read");
    cut(&p).await;
    uncut(&p).await;
    eventually(TIMEOUT, "the second catch-up done", async || {
        !task(&p.local, &sentinel.id).await.host_unreachable
    })
    .await;
    assert_eq!(p.front.count("batch read"), resumed, "the stream resumed");
    assert!(
        task(&p.local, &legacy.id).await.host_unreachable,
        "stale while its send is under way, after a resumed stream"
    );
    // The send ends: it records the task as the host has it now.
    p.front.release();
    eventually(TIMEOUT, "the recovered mapping", async || {
        p.local
            .store
            .get_task(&legacy.id)
            .await
            .unwrap()
            .far_task_id
            .is_some()
    })
    .await;
    assert_eq!(task(&p.local, &legacy.id).await.reason, None);
    eventually(TIMEOUT, "fresh once the send is over", async || {
        !task(&p.local, &legacy.id).await.host_unreachable
    })
    .await;
}

#[tokio::test]
async fn a_deleted_task_releases_its_hold() {
    // No retry comes while the test runs.
    let local = Timeouts {
        far_retry: TIMEOUT,
        ..pair_timeouts()
    };
    let (p, goal) = setup(timed(None, local).await).await;
    let legacy = create_task(
        &p.local,
        &goal,
        task_body(&goal, "Deleted", &p.model, json!({"host": "far"})),
    )
    .await;
    // The answer of the send is lost, and the host's tasks cannot be
    // found: the send stays under way.
    p.front.lose_next("create task");
    // The send waits after its first look for what the host made; each
    // later look goes unanswered.
    p.front.hold_before("create goal");
    activate(&p.local, &goal).await;
    eventually(TIMEOUT, "the send waits", async || p.front.waiting() > 0).await;
    p.front
        .refuse
        .lock()
        .unwrap()
        .extend(std::iter::repeat_n("find task", 50));
    p.front.release();
    let made = far_task(&p.far, &goal, "Deleted").await;
    eventually(TIMEOUT, "the answer lost", async || {
        p.front.answers("create task") > 0
    })
    .await;
    let mut raw = open_raw(&p, &daemon_id(&p.local).await, None).await;
    until_link(&mut raw).await;
    start_on_far(&p.far, &made.id).await;
    let held = frame_of(&mut raw, &made.id).await;
    // The goal is cancelled and deleted here, with the task.
    p.local
        .json::<GoalDto>(
            post(&format!("/v1/goals/{}/cancel", goal.id)),
            StatusCode::OK,
        )
        .await;
    let (status, _) = p
        .local
        .send(
            axum::http::Request::delete(format!("/v1/goals/{}", goal.id))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await;
    assert!(status.is_success(), "{status}");
    assert!(
        p.local.store.get_task(&legacy.id).await.is_err(),
        "the task row is gone"
    );
    p.front.refuse.lock().unwrap().clear();
    // The next pass ends the send of the deleted task, and the hold goes:
    // a later frame then moves the cursor past the held one.
    go_away(&p).await;
    back(&p).await;
    let mut cpu = 50.0;
    eventually(TIMEOUT, "the cursor past the held frame", async || {
        cpu += 1.0;
        let mut loaded = far_itself(&p, "after the delete").await;
        loaded.stats = Some(stats(cpu));
        loaded.pressure = Some(ok_pressure());
        p.far.bus.host_updated(loaded);
        eventually(TIMEOUT, "the later frame written", async || {
            host(&p.local, "far")
                .await
                .stats
                .is_some_and(|stats| stats.cpu_percent == cpu)
        })
        .await;
        let opened = p.front.answers("stream");
        go_away(&p).await;
        back(&p).await;
        eventually(TIMEOUT, "the stream opened again", async || {
            p.front.answers("stream") > opened
        })
        .await;
        last_after(&p).is_some_and(|after| seq(&after) > seq(&held))
    })
    .await;
}

#[tokio::test]
async fn a_wait_changed_as_the_answer_was_made_is_replayed() {
    let (p, goal) = setup(pair().await).await;
    let (legacy, made) = held_send(&p, &goal, "Waits there").await;
    // The host holds the task back after it made the answer: the wait
    // moves no `updated_at`.
    let mut raw = open_raw(&p, &daemon_id(&p.local).await, None).await;
    until_link(&mut raw).await;
    p.far
        .store
        .set_task_wait(&made.id, Some("Waiting: on the host"))
        .await
        .unwrap();
    loop {
        let frame = next_of(&mut raw, "task_updated").await;
        if frame.data.contains(&made.id) && frame.data.contains("Waiting: on the host") {
            let update: Value = serde_json::from_str(&frame.data).unwrap();
            assert_eq!(update["task"]["updated_at"], made.updated_at.as_str());
            break;
        }
    }
    p.front.release();
    eventually(TIMEOUT, "the wait written here", async || {
        task(&p.local, &legacy.id).await.reason.as_deref() == Some("Waiting: on the host")
    })
    .await;
    eventually(TIMEOUT, "fresh after the replay", async || {
        !task(&p.local, &legacy.id).await.host_unreachable
    })
    .await;
}

#[tokio::test]
async fn a_frame_held_during_the_batched_read_holds_the_cursor() {
    let (p, goal) = setup(pair().await).await;
    let sentinel = draft(&p, &goal, "Sentinel", &[]).await;
    let (legacy, made) = held_send(&p, &goal, "Held in the batch").await;
    // The ring loses the cursor; the next stream reads the open tasks in a
    // batch, and its send waits on its look for what the host made.
    p.front.hold_before("find task");
    lose_the_cursor(&p, async || {}).await;
    p.front.hold("batch read");
    uncut(&p).await;
    eventually(TIMEOUT, "the batched read waits", async || {
        p.front.waiting() > 0
    })
    .await;
    // A frame of the task that the send made comes during the batch.
    let mut raw = open_raw(&p, &daemon_id(&p.local).await, None).await;
    until_link(&mut raw).await;
    start_on_far(&p.far, &made.id).await;
    let held = frame_of(&mut raw, &made.id).await;
    tokio::time::sleep(QUIET).await;
    p.front.release_kind("batch read");
    eventually(TIMEOUT, "the catch-up done", async || {
        !task(&p.local, &sentinel.id).await.host_unreachable
    })
    .await;
    // The stream opens again before the send ends: from before that frame.
    cut(&p).await;
    uncut(&p).await;
    let after = last_after(&p).expect("a cursor");
    assert!(seq(&after) < seq(&held), "{after} is not before {held}");
    p.front.release();
    until_status(&p, &legacy.id, TaskStatus::InProgress).await;
}

#[tokio::test]
async fn an_answer_and_its_mapping_commit_together() {
    // The goal stays in planning: no worker sends the tasks.
    let (p, goal) = setup(pair().await).await;
    let state = ariadne_store::FarTaskState {
        status: TaskStatus::InProgress,
        step: None,
        branch: "answered".into(),
        pr_url: None,
        merge_commit: None,
        reason: None,
    };
    // Cut the record off after each await in turn, as a stream that drops
    // the send does; then let it run to the end.
    for polls in 1.. {
        let legacy = create_task(
            &p.local,
            &goal,
            task_body(
                &goal,
                &format!("Answer {polls}"),
                &p.model,
                json!({"host": "far"}),
            ),
        )
        .await;
        let far_id = format!("far-{polls}");
        // The record is dropped at the end of this block, as a cut send is.
        let done = {
            let record = p.local.store.record_far_task(
                &legacy.id,
                "a-linked-goal",
                &far_id,
                &state,
                "2026-12-02T00:00:00.000Z",
            );
            let mut record = std::pin::pin!(record);
            let mut polled = 0;
            std::future::poll_fn(|cx| {
                polled += 1;
                match record.as_mut().poll(cx) {
                    std::task::Poll::Ready(result) => std::task::Poll::Ready(Some(result)),
                    std::task::Poll::Pending if polled >= polls => std::task::Poll::Ready(None),
                    std::task::Poll::Pending => std::task::Poll::Pending,
                }
            })
            .await
        };
        let here = p.local.store.get_task(&legacy.id).await.unwrap();
        assert_eq!(
            here.far_task_id.is_some(),
            here.status() == TaskStatus::InProgress,
            "cut off after {polls} polls: the answer and the mapping go together"
        );
        if let Some(result) = done {
            result.unwrap();
            assert_eq!(here.far_task_id.as_deref(), Some(far_id.as_str()));
            assert_eq!(here.status(), TaskStatus::InProgress);
            break;
        }
    }
}

#[tokio::test]
async fn a_frame_during_the_look_for_what_the_host_made_is_held() {
    let (p, goal) = setup(pair().await).await;
    let legacy = create_task(
        &p.local,
        &goal,
        task_body(&goal, "Made before", &p.model, json!({"host": "far"})),
    )
    .await;
    // The host made the task before, and this daemon holds no record of a
    // send of it, as after a restart of this daemon.
    let repos: Vec<ariadne_api::repositories::RepositoryDto> = p.far.get("/v1/repositories").await;
    let far_goal = goal_on(&p.far, &repos[0]).await;
    activate(&p.far, &far_goal).await;
    let agents = far_goal
        .steps
        .iter()
        .filter(|step| step.session.is_none())
        .map(|step| {
            ariadne_store::NewTaskAgent::new(
                &step.id,
                Vec::<String>::new(),
                crate::common::test_pin(),
            )
        })
        .collect();
    let (made, _) = p
        .far
        .store
        .create_linked_task(
            ariadne_store::NewTask {
                goal_id: far_goal.id.clone(),
                repo_id: repos[0].id.clone(),
                title: "Made before".into(),
                description: String::new(),
                agents,
                depends_on: vec![],
            },
            &legacy.id,
        )
        .await
        .unwrap();
    // The send finds it, and the answer waits; the host moves the task on
    // meanwhile.
    p.front.hold_after("find task");
    activate(&p.local, &goal).await;
    eventually(TIMEOUT, "the answer waits", async || p.front.waiting() > 0).await;
    let mut raw = open_raw(&p, &daemon_id(&p.local).await, None).await;
    until_link(&mut raw).await;
    start_on_far(&p.far, &made.id).await;
    frame_of(&mut raw, &made.id).await;
    tokio::time::sleep(QUIET).await;
    p.front.release();
    // The older answer does not take the place of the frame.
    until_status(&p, &legacy.id, TaskStatus::InProgress).await;
    eventually(TIMEOUT, "fresh after the replay", async || {
        !task(&p.local, &legacy.id).await.host_unreachable
    })
    .await;
}

#[tokio::test]
async fn a_reservation_without_a_goal_is_tried_again() {
    let p = pair().await;
    let repo = forge_repository(&p.local, "source", "owner/link").await;
    forge_repository(&p.far, "worker", "owner/link").await;
    p.front.refuse_next("create remote task");
    let created: TaskDto = p
        .local
        .json(
            post_json(
                "/v1/tasks",
                json!({
                    "title": "Alone", "repo_id": repo.id, "host": "far",
                    "agents": crate::common::staffed(&p.model),
                }),
            ),
            StatusCode::CREATED,
        )
        .await;
    eventually(TIMEOUT, "the request is sent again", async || {
        p.local
            .store
            .source_task_reference(&created.id)
            .await
            .unwrap()
            .is_some_and(|reference| reference.request.is_none())
    })
    .await;
    assert_eq!(p.front.count("create remote task"), 2);
}
