//! The read-only fleet state that a source pushes to each host (daemon-link,
//! part C).
//!
//! Two harness daemons: the host, served on a loopback TCP port behind a
//! wire that records and can refuse what the source sends, and the source,
//! whose one `direct` host `far` is that port.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::common::{
    Harness, QUIET, RUNS_OUT, TIMEOUT, assert_quiet, eventually, eventually_some, get, harness,
    next_event, put_json, test_pin,
};
use ariadne_api::fleet::{FleetStateDto, FleetStatesResponse, ReceivedFleetStateDto};
use ariadne_api::hosts::{HostDto, HostStatus, SyncState};
use ariadne_api::stream::DomainEvent;
use ariadne_core::TaskStatus;
use ariadne_daemon::timeouts::Timeouts;
use ariadne_store::{Store, TaskUpdate};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde_json::{Value, json};

/// The shortest wait between two pushes in these tests.
const SETTLE: Duration = RUNS_OUT.checked_div(3).unwrap();

/// What stands in front of the host: it records each `PUT /v1/fleet`, and it
/// can refuse some of them or name other capabilities.
#[derive(Clone, Default)]
struct Wire {
    /// Each push that reached the wire: when, and its body.
    puts: Arc<Mutex<Vec<(Instant, Value)>>>,
    /// How many of the next pushes to refuse with `503`.
    refuse: Arc<AtomicUsize>,
    /// While set, a push is answered `404`, as by a host without part C.
    not_found: Arc<AtomicBool>,
    /// While set, the health check of the host answers `503`.
    health_off: Arc<AtomicBool>,
    /// While set, the next push waits at the wire for `release`.
    hold: Arc<AtomicBool>,
    release: Arc<tokio::sync::Notify>,
    /// How many times the source read the capabilities.
    protocol_reads: Arc<AtomicUsize>,
    /// The capabilities to answer, in place of the host's own.
    capabilities: Arc<Mutex<Option<Vec<String>>>>,
}

impl Wire {
    fn bodies(&self) -> Vec<Value> {
        self.puts
            .lock()
            .unwrap()
            .iter()
            .map(|(_, b)| b.clone())
            .collect()
    }

    fn count(&self) -> usize {
        self.puts.lock().unwrap().len()
    }
}

fn serve(host: &Harness, listener: tokio::net::TcpListener, wire: &Wire) {
    let wire = wire.clone();
    let router = host.router.clone().layer(axum::middleware::from_fn(
        move |request: axum::extract::Request, next: axum::middleware::Next| {
            let wire = wire.clone();
            async move {
                let path = request.uri().path().to_string();
                if path == "/v1/health" && wire.health_off.load(Ordering::SeqCst) {
                    return StatusCode::SERVICE_UNAVAILABLE.into_response();
                }
                if path == "/v1/remote-tasks/protocol" {
                    wire.protocol_reads.fetch_add(1, Ordering::SeqCst);
                }
                if path == "/v1/remote-tasks/protocol"
                    && let Some(capabilities) = wire.capabilities.lock().unwrap().clone()
                {
                    return axum::Json(json!({
                        "capabilities": capabilities,
                        "protocol": "remote-tasks-v1",
                        "daemon_id": "host",
                    }))
                    .into_response();
                }
                if path == "/v1/fleet" && request.method() == axum::http::Method::PUT {
                    let (parts, body) = request.into_parts();
                    let bytes = axum::body::to_bytes(body, usize::MAX).await.unwrap();
                    wire.puts
                        .lock()
                        .unwrap()
                        .push((Instant::now(), serde_json::from_slice(&bytes).unwrap()));
                    if wire.hold.swap(false, Ordering::SeqCst) {
                        wire.release.notified().await;
                    }
                    if wire.not_found.load(Ordering::SeqCst) {
                        return StatusCode::NOT_FOUND.into_response();
                    }
                    let refused = wire
                        .refuse
                        .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
                        .is_ok();
                    if refused {
                        return StatusCode::SERVICE_UNAVAILABLE.into_response();
                    }
                    let request = axum::extract::Request::from_parts(parts, bytes.into());
                    return next.run(request).await;
                }
                next.run(request).await
            }
        },
    ));
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
}

/// A source whose host `far` is `endpoint`. Its hosts are not started.
async fn source(endpoint: &str) -> (Harness, tempfile::TempDir) {
    source_on_bus(endpoint, None, RUNS_OUT / 10, SETTLE).await
}

/// [`source`] with a bus that buffers `capacity` events, where one is given.
async fn source_on_bus(
    endpoint: &str,
    capacity: Option<usize>,
    host_check: Duration,
    settle: Duration,
) -> (Harness, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(
        home.join("host-fixture.toml"),
        format!("[hosts.far]\nendpoint = \"{endpoint}\"\n"),
    )
    .unwrap();
    std::fs::write(home.join("config.toml"), "").unwrap();
    let builder = harness().home(home);
    let builder = match capacity {
        Some(capacity) => builder.bus_capacity(capacity),
        None => builder,
    };
    let h = builder
        .timeouts(Timeouts {
            host_sync_retry: SETTLE,
            fleet_settle: settle,
            host_unanswered: TIMEOUT,
            host_check,
            ..Timeouts::default()
        })
        .await;
    (h, dir)
}

/// The host behind a wire, and a source that points at it.
async fn pair() -> (Harness, Harness, Wire, tempfile::TempDir) {
    let host = harness().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let wire = Wire::default();
    serve(&host, listener, &wire);
    let (source, dir) = source(&format!("http://{address}")).await;
    (host, source, wire, dir)
}

async fn states(host: &Harness) -> Vec<ReceivedFleetStateDto> {
    host.get::<FleetStatesResponse>("/v1/fleet").await.states
}

/// The state the host keeps of the source, once it keeps one.
async fn state_of_source(host: &Harness) -> ReceivedFleetStateDto {
    eventually_some(TIMEOUT, "the host to keep a fleet state", || async {
        states(host).await.into_iter().next()
    })
    .await
}

fn keys(value: &Value) -> Vec<String> {
    let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    keys
}

fn names(keys: &[&str]) -> Vec<String> {
    keys.iter().map(|k| (*k).to_string()).collect()
}

#[tokio::test]
async fn an_old_host_gets_no_fleet_push() {
    let (_host, source, wire, _dir) = pair().await;
    *wire.capabilities.lock().unwrap() = Some(vec!["goal-less-tasks-v1".into()]);
    let (_, repo) = source.parent().await;
    source.state.hosts.start();
    // The source asks for the capabilities before it pushes: once it has
    // read them, a push would follow at once.
    // The host sync reads them too, once.
    eventually(TIMEOUT, "the source to read the capabilities", || async {
        wire.protocol_reads.load(Ordering::SeqCst) >= 2
    })
    .await;
    assert_quiet(async || assert_eq!(wire.count(), 0)).await;
    // Nor does a later change send one.
    let _ = source.parent_on(&repo, test_pin()).await;
    assert_quiet(async || assert_eq!(wire.count(), 0)).await;
}

#[tokio::test]
async fn a_ready_host_gets_the_fleet_state_of_its_source() {
    let (host, source, wire, _dir) = pair().await;
    let (parent, repo) = source.parent().await;
    let local_task = source
        .task_on(&parent, &repo, "Build it here", test_pin())
        .await;
    let far_task = source
        .task_on(&parent, &repo, "Build it there", test_pin())
        .await;
    source.task_runs_on_host(&far_task, "far").await;
    let changed: HostDto = source
        .json(
            crate::common::patch_json("/v1/hosts/local", json!({"icon":"cloud"})),
            StatusCode::OK,
        )
        .await;
    assert_eq!(changed.icon.as_deref(), Some("cloud"));
    source.state.hosts.start();
    let kept = state_of_source(&host).await;
    let state = kept.state;
    assert_eq!(state.hosts[0].icon.as_deref(), Some("cloud"));
    assert_eq!(state.hosts[1].icon, None);
    assert_eq!(
        state.source.daemon_id,
        source.store.daemon_id().await.unwrap()
    );
    assert_eq!(state.source.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(state.you, "far");
    assert!(state.revision >= 1);
    assert_eq!(
        state
            .hosts
            .iter()
            .map(|h| h.name.as_str())
            .collect::<Vec<_>>(),
        ["local", "far"]
    );
    let host_of = |id: &str| {
        state
            .tasks
            .iter()
            .find(|t| t.id == id)
            .unwrap_or_else(|| panic!("task {id} in the fleet state"))
            .host
            .clone()
    };
    assert_eq!(host_of(&local_task.id), "local");
    assert_eq!(host_of(&far_task.id), "far");
    assert_eq!(state.tasks.len(), 3, "the parent and its two subtasks");
    assert!(!state.truncated);
    // The host stamps the time of receipt. The source does not send it.
    assert!(chrono::DateTime::parse_from_rfc3339(&kept.received_at).is_ok());
    assert!(wire.bodies().iter().all(|b| b.get("received_at").is_none()));
}

#[tokio::test]
async fn a_restarted_source_with_an_earlier_clock_sends_a_higher_revision() {
    // A restart is a new open of the same database. The revision is a
    // counter in the store, so no clock decides it.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("source.db");
    let store = Store::open(&path).await.unwrap();
    let first = store.fleet_revision("one").await.unwrap();
    assert_eq!(store.fleet_revision("one").await.unwrap(), first);
    drop(store);
    let reopened = Store::open(&path).await.unwrap();
    assert_eq!(reopened.fleet_revision("one").await.unwrap(), first);
    let second = reopened.fleet_revision("two").await.unwrap();
    assert_eq!(second, first + 1);
}

#[tokio::test]
async fn the_fleet_state_carries_no_raw_stats_paths_or_session_content() {
    let (host, source, wire, _dir) = pair().await;
    let (parent, repo) = source.parent().await;
    let _ = source.task_on(&parent, &repo, "A task", test_pin()).await;
    source.state.hosts.start();
    let _ = state_of_source(&host).await;
    let body = wire.bodies().pop().unwrap();
    assert_eq!(
        keys(&body),
        names(&["hosts", "revision", "source", "tasks", "truncated", "you"])
    );
    assert_eq!(keys(&body["source"]), names(&["daemon_id", "version"]));
    assert_eq!(
        keys(&body["hosts"][0]),
        names(&[
            "color",
            "held",
            "held_reason",
            "icon",
            "kind",
            "name",
            "pressure",
            "status",
            "sync_state"
        ])
    );
    assert_eq!(
        keys(&body["tasks"][0]),
        names(&["host", "id", "parent_id", "status", "title"])
    );
}

/// A parent stays with each subtask below it while it is open, a finished
/// subtask too, and each one names its parent (daemon-link, "Open tasks of the
/// fleet state").
#[tokio::test]
async fn the_fleet_state_lists_tasks_with_their_parent() {
    let (host, source, _wire, _dir) = pair().await;
    let (parent, repo) = source.parent().await;
    let open = source.task_on(&parent, &repo, "Open", test_pin()).await;
    let done = source.task_on(&parent, &repo, "Done", test_pin()).await;
    source.advance(&done, TaskStatus::InProgress).await;
    source
        .store
        .transition_task(
            &done.id,
            TaskStatus::Finished,
            ariadne_core::Actor::Daemon,
            None,
            None,
        )
        .await
        .unwrap();
    source.state.hosts.start();
    let state = state_of_source(&host).await.state;
    let mut listed: Vec<_> = state
        .tasks
        .iter()
        .map(|t| (t.title.as_str(), t.status, t.parent_id.as_deref()))
        .collect();
    listed.sort_by_key(|(title, ..)| *title);
    assert_eq!(
        listed,
        [
            ("Done", TaskStatus::Finished, Some(parent.id.as_str())),
            ("Open", TaskStatus::Pending, Some(parent.id.as_str())),
            ("Ship the UI", TaskStatus::InProgress, None),
        ]
    );
    assert!(state.tasks.iter().any(|t| t.id == open.id));
}

#[tokio::test]
async fn an_ended_parent_leaves_the_fleet_state_with_its_subtasks() {
    let (host, source, _wire, _dir) = pair().await;
    let (ended, repo) = source.parent().await;
    let _ = source
        .task_on(&ended, &repo, "Ends with its parent", test_pin())
        .await;
    let open = source.parent_on(&repo, test_pin()).await;
    let _ = source.task_on(&open, &repo, "Stays", test_pin()).await;
    source.state.hosts.start();
    let first = state_of_source(&host).await.state;
    assert_eq!(first.tasks.len(), 4);
    source.cancel(&ended.id).await;
    let after = eventually_some(TIMEOUT, "the ended tree to leave", || async {
        let state = state_of_source(&host).await.state;
        (state.tasks.len() == 2).then_some(state)
    })
    .await;
    assert!(after.tasks.iter().any(|t| t.id == open.id));
    assert!(after.tasks.iter().any(|t| t.title == "Stays"));
}

#[tokio::test]
async fn the_fleet_state_keeps_the_latest_tasks_and_cuts_titles() {
    let (host, source, _wire, _dir) = pair().await;
    let (first, repo) = source.parent().await;
    // Rows made by one write each: the mirrors of far tasks all come after
    // `first`, so it is the oldest task. The newest one has a title of 300
    // characters.
    source.bulk_mirrored_tasks(500, &first.id, &repo.id).await;
    source
        .mirrored_task(
            &"x".repeat(300),
            &first.id,
            &repo.id,
            "2099-02-01T00:00:00.000Z",
            "in_progress",
        )
        .await;
    source.state.hosts.start();
    let state = state_of_source(&host).await.state;
    assert_eq!(state.tasks.len(), 500);
    assert!(state.truncated);
    // The two tasks that changed first are the ones left out.
    assert!(state.tasks.iter().all(|t| t.id != first.id));
    assert!(state.tasks.iter().all(|t| t.title != "task 001"));
    let cut = state
        .tasks
        .iter()
        .find(|t| t.title.starts_with("xxx"))
        .unwrap();
    assert_eq!(cut.title.chars().count(), 120);
}

#[tokio::test]
async fn a_fleet_change_is_pushed_once_for_each_settle() {
    let (host, source, wire, _dir) = pair().await;
    let (parent, repo) = source.parent().await;
    source.state.hosts.start();
    let _ = state_of_source(&host).await;
    let before = wire.count();
    let mut last = String::new();
    for i in 0..8 {
        last = format!("burst {i}");
        source.task_on(&parent, &repo, &last, test_pin()).await;
    }
    eventually(TIMEOUT, "the newest content on the host", || async {
        states(&host).await[0]
            .state
            .tasks
            .iter()
            .any(|t| t.title == last)
    })
    .await;
    let puts = wire.puts.lock().unwrap().clone();
    let burst = &puts[before..];
    assert!(
        burst.len() < 8,
        "a burst of 8 changes sent {} pushes",
        burst.len()
    );
    for pair in puts.windows(2) {
        assert!(
            pair[1].0 - pair[0].0 >= SETTLE - Duration::from_millis(50),
            "two pushes came within a settle"
        );
    }
}

#[tokio::test]
async fn a_change_outside_the_fleet_state_sends_no_push() {
    let (host, source, wire, _dir) = pair().await;
    let (parent, repo) = source.parent().await;
    let task = source
        .task_on(&parent, &repo, "Same title", test_pin())
        .await;
    source.state.hosts.start();
    // The sync of the host is part of the content: wait for it to settle.
    let first = eventually_some(TIMEOUT, "the host in sync in its fleet state", || async {
        let state = states(&host).await.into_iter().next()?.state;
        let far = state.hosts.iter().find(|h| h.name == "far")?;
        (far.sync_state == SyncState::InSync).then_some(state)
    })
    .await;
    let before = wire.count();
    // The description is no field of the fleet state.
    source
        .store
        .update_task(
            &task.id,
            TaskUpdate {
                description: Some("another description".into()),
                ..TaskUpdate::default()
            },
        )
        .await
        .unwrap();
    // A change that the state holds, as the proof that the one before it
    // was seen and sent nothing: the pusher takes the changes in order.
    source
        .store
        .update_task(
            &task.id,
            TaskUpdate {
                title: Some("Another title".into()),
                ..TaskUpdate::default()
            },
        )
        .await
        .unwrap();
    let after = eventually_some(TIMEOUT, "the new title on the host", || async {
        let state = states(&host).await.into_iter().next()?.state;
        state
            .tasks
            .iter()
            .any(|t| t.title == "Another title")
            .then_some(state)
    })
    .await;
    assert_eq!(wire.count(), before + 1);
    assert_eq!(after.revision, first.revision + 1);
}

#[tokio::test]
async fn a_failed_fleet_push_retries_with_the_newest_content() {
    let (host, source, wire, _dir) = pair().await;
    let (parent, repo) = source.parent().await;
    wire.refuse.store(2, Ordering::SeqCst);
    source.state.hosts.start();
    eventually(TIMEOUT, "the first push to be refused", || async {
        wire.count() >= 1
    })
    .await;
    // A newer content, while the failed push waits for its retry.
    source.task_on(&parent, &repo, "Newest", test_pin()).await;
    let state = eventually_some(TIMEOUT, "the retry to reach the host", || async {
        let state = states(&host).await.into_iter().next()?.state;
        state
            .tasks
            .iter()
            .any(|t| t.title == "Newest")
            .then_some(state)
    })
    .await;
    assert!(wire.count() >= 3);
    let last = wire.bodies().pop().unwrap();
    assert_eq!(last["revision"], json!(state.revision));
    // The failure moved no `sync.state`.
    let hosts: Vec<HostDto> = source.get("/v1/hosts").await;
    assert_ne!(hosts[1].sync.state, SyncState::Failed);
    assert!(hosts[1].sync.error.is_none());
}

#[tokio::test]
async fn the_fleet_push_works_on_a_host_without_a_link_stream_or_a_digest() {
    let (host, source, wire, _dir) = pair().await;
    *wire.capabilities.lock().unwrap() = Some(vec![ariadne_api::fleet::FLEET_STATE.into()]);
    let _ = source.parent().await;
    source.state.hosts.start();
    let state = state_of_source(&host).await.state;
    assert_eq!(state.tasks.len(), 1);
}

#[tokio::test]
async fn an_older_revision_changes_nothing() {
    let host = harness().await;
    let state = |revision: u64, title: &str| FleetStateDto {
        source: ariadne_api::fleet::FleetSourceDto {
            daemon_id: "source-one".into(),
            version: "1.0.0".into(),
        },
        revision,
        you: "far".into(),
        hosts: vec![],
        tasks: vec![ariadne_api::fleet::FleetTaskDto {
            id: "t".into(),
            title: title.into(),
            status: TaskStatus::InProgress,
            host: "local".into(),
            parent_id: None,
        }],
        truncated: false,
    };
    let put = |s: &FleetStateDto| put_json("/v1/fleet", serde_json::to_value(s).unwrap());
    let five: ReceivedFleetStateDto = host.json(put(&state(5, "five")), StatusCode::OK).await;
    let mut events = host.bus.subscribe();
    let older: ReceivedFleetStateDto = host.json(put(&state(4, "four")), StatusCode::OK).await;
    let equal: ReceivedFleetStateDto = host.json(put(&state(5, "again")), StatusCode::OK).await;
    assert_eq!(older.state.tasks[0].title, "five");
    assert_eq!(equal.state.tasks[0].title, "five");
    // A push of the same revision does not move the time of receipt.
    assert_eq!(equal.received_at, five.received_at);
    assert_eq!(states(&host).await.len(), 1);
    assert_eq!(states(&host).await[0].state.revision, 5);
    // A second source keeps a state of its own.
    let mut other = state(1, "other");
    other.source.daemon_id = "source-two".into();
    let _: ReceivedFleetStateDto = host.json(put(&other), StatusCode::OK).await;
    let kept = states(&host).await;
    assert_eq!(
        kept.iter()
            .map(|s| s.state.source.daemon_id.as_str())
            .collect::<Vec<_>>(),
        ["source-one", "source-two"]
    );
    // The refused pushes published nothing.
    let seen = tokio::time::timeout(
        QUIET,
        next_event(&mut events, |e| matches!(e.event, DomainEvent::FleetUpdated(ref f) if f.source.daemon_id == "source-one")),
    )
    .await;
    assert!(seen.is_err());
}

#[tokio::test]
async fn a_restarted_host_keeps_its_fleet_state() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let pushed = FleetStateDto {
        source: ariadne_api::fleet::FleetSourceDto {
            daemon_id: "source-one".into(),
            version: "1.0.0".into(),
        },
        revision: 7,
        you: "far".into(),
        hosts: vec![],
        tasks: vec![],
        truncated: false,
    };
    let first = ariadne_daemon::fleet::FleetStates::open(home);
    assert!(first.list().states.is_empty());
    let (kept, changed) = first.put(pushed.clone()).unwrap();
    assert!(changed);
    drop(first);
    let restarted = ariadne_daemon::fleet::FleetStates::open(home);
    let after = restarted.list().states;
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].state, pushed);
    assert_eq!(after[0].received_at, kept.received_at);
    assert!(home.join("fleet.json").exists());
}

#[tokio::test]
async fn the_fleet_route_is_read_only_for_agents() {
    let host = harness().await;
    let body = json!({
        "source": {"daemon_id": "s", "version": "1"}, "revision": 1, "you": "far",
        "hosts": [], "tasks": [], "truncated": false
    });
    // A request with a session header is refused.
    let request = axum::http::Request::builder()
        .method("PUT")
        .uri("/v1/fleet")
        .header("content-type", "application/json")
        .header(ariadne_api::SESSION_HEADER, "some-session")
        .body(axum::body::Body::from(body.to_string()))
        .unwrap();
    let (status, _) = host.send(request).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(states(&host).await.is_empty());
    // No other method writes it.
    for method in ["POST", "PATCH", "DELETE"] {
        let request = axum::http::Request::builder()
            .method(method)
            .uri("/v1/fleet")
            .header("content-type", "application/json")
            .body(axum::body::Body::from(body.to_string()))
            .unwrap();
        let (status, _) = host.send(request).await;
        assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED, "{method}");
    }
    // It answers an empty list where no source has pushed.
    let (status, bytes) = host.send(get("/v1/fleet")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        serde_json::from_slice::<Value>(&bytes).unwrap(),
        json!({"states": []})
    );
}

#[tokio::test]
async fn openapi_carries_the_fleet_routes() {
    let h = harness().await;
    let value: Value = h.get("/api-docs/openapi.json").await;
    assert!(value["paths"]["/v1/fleet"]["get"].is_object());
    assert!(value["paths"]["/v1/fleet"]["put"].is_object());
    assert!(value["components"]["schemas"]["FleetStateDto"].is_object());
    assert!(value["components"]["schemas"]["ReceivedFleetStateDto"].is_object());
}

#[tokio::test]
async fn a_changed_fleet_state_publishes_fleet_updated() {
    let host = harness().await;
    let mut events = host.bus.subscribe();
    let body = json!({
        "source": {"daemon_id": "s", "version": "1"}, "revision": 1, "you": "far",
        "hosts": [], "tasks": [], "truncated": false
    });
    let _: ReceivedFleetStateDto = host.json(put_json("/v1/fleet", body), StatusCode::OK).await;
    let event = next_event(&mut events, |e| {
        matches!(e.event, DomainEvent::FleetUpdated(_))
    })
    .await;
    assert_eq!(event.event.kind(), "fleet_updated");
    assert!(event.task_id.is_none());
    let DomainEvent::FleetUpdated(state) = event.event else {
        unreachable!()
    };
    assert_eq!(state.source.daemon_id, "s");
    assert_eq!(state.revision, 1);
}

#[tokio::test]
async fn a_slow_push_does_not_mark_a_newer_revision_as_sent() {
    let (host, source, wire, _dir) = pair().await;
    let (parent, repo) = source.parent().await;
    wire.hold.store(true, Ordering::SeqCst);
    source.state.hosts.start();
    eventually(TIMEOUT, "the first push to wait at the wire", || async {
        wire.count() == 1
    })
    .await;
    let carried = wire.bodies()[0]["revision"].as_i64().unwrap();
    // A newer content, read while the first push is still in flight.
    source.task_on(&parent, &repo, "Newer", test_pin()).await;
    eventually(TIMEOUT, "the source to keep a newer revision", || async {
        source.stored_fleet_revision().await > carried
    })
    .await;
    wire.release.notify_one();
    let state = eventually_some(TIMEOUT, "the newer content on the host", || async {
        let state = states(&host).await.into_iter().next()?.state;
        state
            .tasks
            .iter()
            .any(|t| t.title == "Newer")
            .then_some(state)
    })
    .await;
    assert!(state.revision > carried as u64);
}

#[tokio::test]
async fn a_host_that_returns_to_ready_gets_a_push_for_that_ready() {
    let (host, source, wire, _dir) = pair().await;
    let _ = source.parent().await;
    source.state.hosts.start();
    let _ = state_of_source(&host).await;
    let before = wire.count();
    let status = async || {
        let hosts: Vec<HostDto> = source.get("/v1/hosts").await;
        hosts[1].status
    };
    // The host goes down and comes back at the same endpoint, at once after
    // the first push.
    wire.health_off.store(true, Ordering::SeqCst);
    source.state.hosts.reconnect("far").await.unwrap();
    eventually(TIMEOUT, "the host down", || async {
        status().await == HostStatus::Down
    })
    .await;
    wire.health_off.store(false, Ordering::SeqCst);
    eventually(TIMEOUT, "the host ready again", || async {
        status().await == HostStatus::Ready
    })
    .await;
    eventually(TIMEOUT, "a push for the new ready", || async {
        wire.count() > before
    })
    .await;
}

#[tokio::test]
async fn an_edit_of_a_field_outside_the_state_does_not_reorder_or_push() {
    let (host, source, wire, _dir) = pair().await;
    let (parent, repo) = source.parent().await;
    let older = source.task_on(&parent, &repo, "Older", test_pin()).await;
    let _ = source.task_on(&parent, &repo, "Newer", test_pin()).await;
    source.state.hosts.start();
    let first = eventually_some(TIMEOUT, "the host in sync in its fleet state", || async {
        let state = states(&host).await.into_iter().next()?.state;
        let far = state.hosts.iter().find(|h| h.name == "far")?;
        (far.sync_state == SyncState::InSync).then_some(state)
    })
    .await;
    let before = wire.count();
    let task_ids = async || -> Vec<String> {
        let work = source.store.fleet_work(500).await.unwrap();
        work.tasks.into_iter().map(|t| t.id).collect()
    };
    let ids_before = task_ids().await;
    // The older task gets a new `updated_at` by a description-only edit.
    source
        .store
        .update_task(
            &older.id,
            TaskUpdate {
                description: Some("edited".into()),
                ..TaskUpdate::default()
            },
        )
        .await
        .unwrap();
    // What the state reads is the same, whatever the settle window combines.
    assert_eq!(task_ids().await, ids_before);
    // A change that the state holds proves that the edit was seen.
    source.task_on(&parent, &repo, "Marker", test_pin()).await;
    let after = eventually_some(TIMEOUT, "the marker on the host", || async {
        let state = states(&host).await.into_iter().next()?.state;
        state
            .tasks
            .iter()
            .any(|t| t.title == "Marker")
            .then_some(state)
    })
    .await;
    assert_eq!(wire.count(), before + 1);
    let ids = |s: &FleetStateDto| s.tasks.iter().map(|t| t.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&after)[..3], ids(&first)[..]);
}

#[tokio::test]
async fn an_edit_of_an_excluded_task_does_not_move_it_into_the_state() {
    let (_host, source, _wire, _dir) = pair().await;
    let (parent, repo) = source.parent().await;
    let oldest = source.task_on(&parent, &repo, "Oldest", test_pin()).await;
    for _ in 0..100 {
        source.parent_on(&repo, test_pin()).await;
    }
    let ids = async || -> Vec<String> {
        let work = source.store.fleet_work(100).await.unwrap();
        work.tasks.into_iter().map(|t| t.id).collect()
    };
    let before = ids().await;
    assert_eq!(before.len(), 100);
    assert!(!before.contains(&oldest.id));
    // A description-only edit gives the oldest task the newest `updated_at`.
    source
        .store
        .update_task(
            &oldest.id,
            TaskUpdate {
                description: Some("edited".into()),
                ..TaskUpdate::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(ids().await, before);
    // A move to another status is a change of the state.
    source
        .store
        .transition_task(
            &oldest.id,
            TaskStatus::Ready,
            ariadne_core::Actor::Daemon,
            None,
            None,
        )
        .await
        .unwrap();
    assert!(ids().await.contains(&oldest.id));
}

#[tokio::test]
async fn an_edit_of_an_excluded_mirrored_task_does_not_move_it_into_the_state() {
    let (_host, source, _wire, _dir) = pair().await;
    let (parent, repo) = source.parent().await;
    source
        .mirrored_task(
            "m1",
            &parent.id,
            &repo.id,
            "2020-01-01T00:00:00.000Z",
            "in_progress",
        )
        .await;
    source
        .mirrored_task(
            "m2",
            &parent.id,
            &repo.id,
            "2020-01-02T00:00:00.000Z",
            "in_progress",
        )
        .await;
    source
        .mirrored_task(
            "m3",
            &parent.id,
            &repo.id,
            "2020-01-03T00:00:00.000Z",
            "in_progress",
        )
        .await;
    let ids = async || -> Vec<String> {
        // The parent is the newest of the three that fit.
        let work = source.store.fleet_work(3).await.unwrap();
        let ids = work.tasks.into_iter().map(|t| t.id);
        ids.filter(|id| *id != parent.id).collect()
    };
    let before = ids().await;
    assert_eq!(before, ["m2", "m3"]);
    // A description-only update gives the oldest mirror the newest
    // `updated_at`.
    source.mirrored_task_edited("m1").await;
    assert_eq!(ids().await, before);
}

#[tokio::test]
async fn a_dependency_failure_of_an_excluded_mirrored_task_moves_it_into_the_state() {
    let (_host, source, _wire, _dir) = pair().await;
    let (parent, repo) = source.parent().await;
    for (id, at, status) in [
        ("dep", "2019-01-01T00:00:00.000Z", "failed"),
        ("m1", "2020-01-01T00:00:00.000Z", "pending"),
        ("m2", "2020-01-02T00:00:00.000Z", "in_progress"),
        ("m3", "2020-01-03T00:00:00.000Z", "in_progress"),
    ] {
        source
            .mirrored_task(id, &parent.id, &repo.id, at, status)
            .await;
    }
    source.mirrored_dependency("m1", "dep").await;
    let ids = async || -> Vec<String> {
        // The parent is the newest of the three that fit.
        let work = source.store.fleet_work(3).await.unwrap();
        let ids = work.tasks.into_iter().map(|t| t.id);
        ids.filter(|id| *id != parent.id).collect()
    };
    assert_eq!(ids().await, ["m2", "m3"]);
    // The task shows as failed now: a change of the state, at its newest.
    source
        .store
        .fail_source_dependency("m1", "a dependency failed")
        .await
        .unwrap();
    assert_eq!(ids().await, ["m1", "m3"]);
}

#[tokio::test]
async fn a_removed_task_leaves_the_fleet_state() {
    let (host, source, _wire, _dir) = pair().await;
    let (parent, repo) = source.parent().await;
    let at = "2020-01-01T00:00:00.000Z";
    source
        .mirrored_task("linked", &parent.id, &repo.id, at, "in_progress")
        .await;
    source
        .mirrored_task("alone", "", &repo.id, at, "in_progress")
        .await;
    source.state.hosts.start();
    let has = async |id: &str| {
        let state = states(&host).await.into_iter().next();
        state.is_some_and(|s| s.state.tasks.iter().any(|t| t.id == id))
    };
    eventually(TIMEOUT, "both tasks on the host", || async {
        has("linked").await && has("alone").await
    })
    .await;
    // The worker rejected the creation: the reservation is removed.
    source
        .store
        .remove_source_task_reference("linked")
        .await
        .unwrap();
    eventually(TIMEOUT, "the linked task to leave", || async {
        !has("linked").await
    })
    .await;
    source
        .store
        .remove_source_task_reference("alone")
        .await
        .unwrap();
    eventually(TIMEOUT, "the task with no parent to leave", || async {
        !has("alone").await
    })
    .await;
}

#[tokio::test]
async fn a_reserved_task_is_pushed_while_its_worker_has_not_answered() {
    let (host, source, _wire, _dir) = pair().await;
    let _ = source.parent().await;
    source.state.hosts.start();
    let _ = state_of_source(&host).await;
    // The reservation is written before the request to the worker. The
    // worker's answer is lost, so the reservation stays as it is.
    let at = chrono::Utc::now().to_rfc3339();
    let cache = json!({"id": "reserved", "title": "Reserved", "description": "d",
        "status": "pending", "created_at": at, "updated_at": at});
    source
        .store
        .reserve_source_task(
            ariadne_store::SourceTaskReference {
                id: "reserved".into(),
                repo_id: "repo".into(),
                base_branch: None,
                landing: "merge".into(),
                host: "far".into(),
                worker_id: "w".into(),
                request: Some("{}".into()),
                cache: cache.to_string(),
                stale: 1,
                cancel_requested: 0,
                retry_requested: 0,
                dependency_failure: None,
                failure_operation_id: None,
                failure_revision: None,
                authorization_revision: None,
                progress_id: None,
                progress_at: None,
                created_at: at.clone(),
                updated_at: at,
                move_id: String::new(),
                start_step: None,
                moving: None,
                move_plan: None,
                move_waits: 0,
                ..Default::default()
            },
            &[],
        )
        .await
        .unwrap();
    let state = eventually_some(TIMEOUT, "the reserved task on the host", || async {
        let state = states(&host).await.into_iter().next()?.state;
        state
            .tasks
            .iter()
            .any(|t| t.id == "reserved")
            .then_some(state)
    })
    .await;
    let task = state.tasks.iter().find(|t| t.id == "reserved").unwrap();
    assert_eq!(
        (task.title.as_str(), task.host.as_str()),
        ("Reserved", "far")
    );
    assert!(task.parent_id.is_none());
}

/// A source on a bus that buffers two events, with its host in sync, and
/// the host behind its wire.
async fn lagging_pair(host_check: Duration) -> (Harness, Harness, Wire, tempfile::TempDir) {
    // A settle far inside the quiet listen: a push that a lag causes would
    // come within it.
    let host = harness().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let wire = Wire::default();
    serve(&host, listener, &wire);
    let (source, dir) = source_on_bus(
        &format!("http://{address}"),
        Some(2),
        host_check,
        QUIET / 10,
    )
    .await;
    (host, source, wire, dir)
}

/// Events that no fleet state holds, more than the bus buffers, with no wait
/// between them. A test runs on one thread, so the pusher reads none of them:
/// it lags.
async fn make_the_pusher_lag(source: &Harness) {
    let far: HostDto = source.get::<Vec<HostDto>>("/v1/hosts").await.remove(1);
    for _ in 0..10 {
        source.bus.host_updated(far.clone());
    }
}

async fn until_in_sync(host: &Harness) {
    let _ = eventually_some(TIMEOUT, "the host in sync in its fleet state", || async {
        let state = states(host).await.into_iter().next()?.state;
        let far = state.hosts.iter().find(|h| h.name == "far")?;
        (far.sync_state == SyncState::InSync).then_some(state)
    })
    .await;
}

#[tokio::test]
async fn a_lag_with_no_ready_or_content_change_sends_no_push() {
    let (host, source, wire, _dir) = lagging_pair(TIMEOUT).await;
    let (parent, repo) = source.parent().await;
    source.state.hosts.start();
    until_in_sync(&host).await;
    make_the_pusher_lag(&source).await;
    // The sync state of the host can still move on its own, and that is a
    // change of the content with a new revision. A push of the same revision
    // twice is the one a lag must not cause.
    assert_quiet(async || {
        let revisions: Vec<i64> = wire
            .bodies()
            .iter()
            .map(|b| b["revision"].as_i64().unwrap())
            .collect();
        assert!(
            revisions.windows(2).all(|w| w[0] < w[1]),
            "a revision was pushed twice: {revisions:?}"
        );
    })
    .await;
    let before = wire.count();
    // A change of the content still goes out.
    source
        .task_on(&parent, &repo, "After the lag", test_pin())
        .await;
    eventually(TIMEOUT, "the change on the host", || async {
        states(&host).await[0]
            .state
            .tasks
            .iter()
            .any(|t| t.title == "After the lag")
    })
    .await;
    assert!(wire.count() > before);
}

#[tokio::test]
async fn a_host_that_stays_unsupported_through_a_lag_is_not_asked_again() {
    let (_host, source, wire, _dir) = lagging_pair(TIMEOUT).await;
    wire.not_found.store(true, Ordering::SeqCst);
    let _ = source.parent().await;
    source.state.hosts.start();
    // The fleet push and the host sync each read the protocol once.
    let reads = || wire.protocol_reads.load(Ordering::SeqCst);
    eventually(TIMEOUT, "the refused push", || async {
        wire.count() == 1 && reads() == 2
    })
    .await;
    make_the_pusher_lag(&source).await;
    assert_quiet(async || {
        assert_eq!(wire.count(), 1);
        assert_eq!(reads(), 2);
    })
    .await;
}

#[tokio::test]
async fn a_reconnect_that_the_pusher_missed_in_a_lag_gets_a_push() {
    let (host, source, wire, _dir) = lagging_pair(RUNS_OUT / 10).await;
    let _ = source.parent().await;
    source.state.hosts.start();
    until_in_sync(&host).await;
    let before = wire.count();
    // Events keep coming, more than the bus buffers, while the host goes down
    // and returns at the same endpoint: the pusher lags, and may lose the
    // events of the leaving.
    let stop = Arc::new(AtomicBool::new(false));
    let flood = {
        let (bus, stop) = (source.bus.clone(), stop.clone());
        let far: HostDto = source.get::<Vec<HostDto>>("/v1/hosts").await.remove(1);
        tokio::spawn(async move {
            while !stop.load(Ordering::SeqCst) {
                for _ in 0..5 {
                    bus.host_updated(far.clone());
                }
                tokio::task::yield_now().await;
            }
        })
    };
    let status = async || {
        let hosts: Vec<HostDto> = source.get("/v1/hosts").await;
        hosts[1].status
    };
    wire.health_off.store(true, Ordering::SeqCst);
    source.state.hosts.reconnect("far").await.unwrap();
    eventually(TIMEOUT, "the host down", || async {
        status().await == HostStatus::Down
    })
    .await;
    wire.health_off.store(false, Ordering::SeqCst);
    eventually(TIMEOUT, "the host ready again", || async {
        status().await == HostStatus::Ready
    })
    .await;
    eventually(TIMEOUT, "a push for the new ready", || async {
        wire.count() > before
    })
    .await;
    stop.store(true, Ordering::SeqCst);
    flood.await.unwrap();
}
