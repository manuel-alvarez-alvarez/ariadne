//! Integration tests for the domain-event bus, the SSE stream and CORS.
//!
//! No external binaries needed: the scheduler test only asserts on the
//! transition it makes before it reaches out to git or an agent.

use crate::common;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};

use ariadne_api::error::ErrorBody;
use ariadne_api::events::AgentEventDto;
use ariadne_api::sessions::SessionDto;
use ariadne_api::stream::{DeletedDto, DomainEvent};
use ariadne_api::tasks::TaskDto;
use ariadne_api::usage::TokenUsageDto;
use ariadne_core::{Actor, AttentionReason, SessionStatus, TaskStatus};
use ariadne_daemon::bus::{BusEvent, EventBus};
use ariadne_daemon::http::{self, AppState};
use ariadne_daemon::scheduler::{self, SchedEvent};
use ariadne_store::{AgentSession, EventFilter, NewAgentEvent};

use common::{
    Cast, Harness, TIMEOUT, expect_sse, get, harness, next_event, next_sse_message, post_json,
};

/// Hand a task to the agent of its first column, which is the state a live
/// column agent's session is actually in.
///
/// Attention belongs to an agent somebody is waiting on, and nobody is waiting
/// on the agent of a task that has not been started: the ingestion withholds
/// the flag there, so the tests that assert on one start the work first.
async fn hand_to_develop(h: &Harness, cast: &Cast) {
    h.advance(&cast.task, TaskStatus::InProgress).await;
}

/// A permission request as the runtime reports it: the call the agent asks
/// about and the options it offers — what a session waiting on an approval
/// reports, whoever it belongs to.
fn permission_request() -> serde_json::Value {
    serde_json::json!({
        "session_id": "stub-session",
        "tool_name": "Bash",
        "tool_input": {"command": "touch /tmp/probe"},
        "waiting": true,
        "options": [{"optionId": "yes", "name": "Allow", "kind": "allow_once"}],
    })
}

/// How many events of `kind` this session has reported.
async fn recorded(h: &Harness, session: &ariadne_store::AgentSession, kind: &str) -> usize {
    h.store
        .list_events(EventFilter {
            session_id: Some(session.id.clone()),
            limit: 50,
            ..Default::default()
        })
        .await
        .unwrap()
        .iter()
        .filter(|e| e.kind == kind)
        .count()
}

#[tokio::test]
async fn http_mutation_emits_a_fat_event() {
    let h = harness().await;
    let mut rx = h.bus.subscribe();

    let (status, _) = h
        .send(post_json(
            "/v1/skills",
            serde_json::json!({
                "name": "api-design",
                "document": "---\nname: api-design\ndescription: shape an API\n---\n",
            }),
        ))
        .await;
    assert_eq!(status, StatusCode::CREATED);

    let event = next_event(&mut rx, |e| e.event.kind() == "skill_created").await;
    let DomainEvent::SkillCreated(skill) = event.event else {
        unreachable!("matched on kind above");
    };
    // Fat payload: the whole DTO, not just a name to refetch.
    assert_eq!(skill.name, "api-design");
    assert_eq!(skill.summary, "shape an API");
    assert!(!skill.builtin);
}

#[tokio::test]
async fn http_transition_emits_task_updated_with_its_transition() {
    let h = harness().await;
    let cast = h.active_cast().await;
    let mut rx = h.bus.subscribe();

    let (status, _) = h
        .send(post_json(
            &format!("/v1/tasks/{}/cancel", cast.task.id),
            serde_json::json!({}),
        ))
        .await;
    assert_eq!(status, StatusCode::OK);

    // The seeding can still tell the parent of its subtask's create.
    let event = next_event(&mut rx, |e| {
        e.event.kind() == "task_updated" && e.task_id.as_deref() == Some(&cast.task.id)
    })
    .await;
    let DomainEvent::TaskUpdated(updated) = event.event else {
        unreachable!("matched on kind above");
    };
    assert_eq!(updated.task.status, TaskStatus::Cancelled);
    let transition = updated
        .transition
        .expect("status change carries its audit row");
    assert_eq!(transition.from_status, "pending");
    assert_eq!(transition.to_status, "cancelled");
    assert_eq!(transition.actor, "user");
}

/// The life of a task and of its subtask, from the create to the delete, in
/// events that name no goal and no plan document.
#[tokio::test]
async fn no_event_names_a_goal() {
    let h = harness().await;
    let mut rx = h.bus.subscribe();
    let cast = h.active_cast().await;
    let session = h.agent_session(&cast, "develop").await;
    h.reports(&session, "user_prompt_submit").await;
    h.cancel(&cast.parent.id).await;
    h.store
        .set_session_status(&session.id, SessionStatus::Exited)
        .await
        .unwrap();
    let uri = format!("/v1/tasks/{}", cast.parent.id);
    let delete = axum::http::Request::delete(uri)
        .body(Body::empty())
        .unwrap();
    let (status, _) = h.send(delete).await;
    assert!(status.is_success(), "{status}");

    let mut kinds = std::collections::BTreeSet::new();
    loop {
        let sent = next_event(&mut rx, |_| true).await.event;
        let kind = sent.kind();
        kinds.insert(kind);
        let text = format!("{kind} {}", serde_json::to_string(&sent).unwrap());
        assert!(!text.contains("goal"), "{text}");
        assert!(!text.contains("plan_document"), "{text}");
        if kind == "task_deleted" && text.contains(&cast.parent.id) {
            break;
        }
    }
    for kind in [
        "task_created",
        "task_updated",
        "session_created",
        "agent_event",
    ] {
        assert!(kinds.contains(kind), "{kind} is not in {kinds:?}");
    }
}

#[tokio::test]
async fn scheduler_transition_emits_task_updated_without_http() {
    let h = harness().await;
    let cast = h.active_cast().await;
    let mut rx = h.bus.subscribe();

    // No HTTP involved: the scheduler reconciles the task on its own and
    // finds its (empty) dependency set finished.
    // No sleep inhibition: a test has no business touching power management.
    let sched = scheduler::start(h.store.clone(), h.launcher.clone(), false, h.timeouts);
    sched
        .send(SchedEvent::TaskChanged(cast.task.id.clone()))
        .unwrap();

    let event = next_event(
        &mut rx,
        |e| matches!(&e.event, DomainEvent::TaskUpdated(u) if u.task.status == TaskStatus::Ready),
    )
    .await;
    let DomainEvent::TaskUpdated(updated) = event.event else {
        unreachable!("matched on the variant above");
    };
    assert_eq!(updated.task.id, cast.task.id);
    let transition = updated
        .transition
        .expect("status change carries its audit row");
    assert_eq!(transition.to_status, "ready");
    assert_eq!(transition.actor, "daemon");
}

/// A browser's `EventSource` never surfaces the comment the other streams
/// keep alive with, so this one opens by saying, in a frame a client can see,
/// that the daemon is there and which daemon it is.
#[tokio::test]
async fn sse_stream_opens_with_a_heartbeat() {
    let h = harness().await;
    let mut body = h.stream(get("/v1/events/stream")).await;

    let beat = expect_sse(&mut body, "heartbeat").await;
    assert_eq!(
        beat["version"],
        env!("CARGO_PKG_VERSION"),
        "the heartbeat carries the version /v1/version reports: {beat}"
    );
    let started_at = beat["started_at"]
        .as_str()
        .unwrap_or_else(|| panic!("the heartbeat carries a start time: {beat}"));
    chrono::DateTime::parse_from_rfc3339(started_at)
        .unwrap_or_else(|e| panic!("started_at is RFC 3339: {started_at:?} ({e})"));

    // And the domain events still follow it.
    h.bus.publish(BusEvent {
        event: DomainEvent::SkillDeleted(DeletedDto {
            id: "skill-gone".into(),
        }),
        task_id: None,
        recorded: None,
    });
    let payload = expect_sse(&mut body, "skill_deleted").await;
    assert_eq!(payload["id"], "skill-gone");
}

#[tokio::test]
async fn sse_stream_frames_events_and_honours_its_filters() {
    let h = harness().await;
    let cast = h.active_cast().await;

    let response = h
        .response(get(&format!("/v1/events/stream?tree={}", cast.parent.id)))
        .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()),
        Some("text/event-stream")
    );
    let mut body = response.into_body();
    // Every connection opens with a heartbeat; the domain events follow it.
    expect_sse(&mut body, "heartbeat").await;

    // Out of scope for this tree: must not reach the stream.
    h.store
        .set_skill_document("coding", "---\nname: coding\ndescription: ours\n---\n")
        .await
        .unwrap();
    // In scope: a task transition.
    h.store
        .transition_task(&cast.task.id, TaskStatus::Ready, Actor::Daemon, None, None)
        .await
        .unwrap();

    // The event of the parent is in scope too.
    let message = loop {
        let message = next_sse_message(&mut body).await;
        if message.contains(&format!("\"id\":\"{}\"", cast.task.id)) {
            break message;
        }
    };
    let mut lines = message.trim_end().lines();
    let id = lines.next().unwrap();
    assert!(id.starts_with("id: "), "first line is the event id: {id:?}");
    let event_id = id.trim_start_matches("id: ");
    assert!(
        event_id.len() == 26 && event_id.chars().all(|c| c.is_ascii_alphanumeric()),
        "event id is a ULID: {id:?}"
    );
    assert_eq!(lines.next(), Some("event: task_updated"));
    let data = lines.next().unwrap().strip_prefix("data: ").unwrap();
    let payload: serde_json::Value = serde_json::from_str(data).unwrap();
    assert_eq!(payload["task"]["id"], cast.task.id);
    assert_eq!(payload["task"]["status"], "ready");
    assert_eq!(payload["transition"]["to_status"], "ready");

    // The `task` filter is the narrower one, and the event of the parent
    // is of another task, so it drops that too.
    let mut body = h
        .stream(get(&format!("/v1/events/stream?task={}", cast.task.id)))
        .await;
    expect_sse(&mut body, "heartbeat").await;
    h.store
        .set_task_wait(&cast.parent.id, Some("Waiting: a test"))
        .await
        .unwrap();
    h.store
        .set_task_worktree(&cast.task.id, Some("/tmp/wt"))
        .await
        .unwrap();

    let message = next_sse_message(&mut body).await;
    assert!(
        message.contains("event: task_updated"),
        "the event of the parent must be filtered out, got: {message:?}"
    );
    let data = message
        .lines()
        .find_map(|l| l.strip_prefix("data: "))
        .unwrap();
    let payload: serde_json::Value = serde_json::from_str(data).unwrap();
    assert_eq!(payload["task"]["worktree_path"], "/tmp/wt");
}

/// A client that falls behind must be told, not left silently stale: it gets
/// a final `resync` event and the connection is closed, which is what drives
/// an `EventSource` to reconnect and refetch.
#[tokio::test]
async fn sse_stream_signals_resync_and_closes_when_a_client_lags() {
    let h = harness().await;
    // A tiny bus, so a handful of unread events overflows this subscriber.
    let bus = EventBus::with_capacity(2);
    let router = http::router(AppState {
        events: bus.clone(),
        ..h.state.clone()
    });

    let response = tower::ServiceExt::oneshot(router, get("/v1/events/stream"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let mut body = response.into_body();

    // Nothing reads the body yet, so these pile up in the subscriber's buffer.
    for i in 0..8 {
        bus.publish(BusEvent {
            event: DomainEvent::SkillDeleted(DeletedDto {
                id: format!("skill-{i}"),
            }),
            task_id: None,
            recorded: None,
        });
    }

    // Past the opening heartbeat is what the connection has to say about the
    // events it lost.
    let beat = next_sse_message(&mut body).await;
    assert!(
        beat.contains("event: heartbeat"),
        "a connection opens with a heartbeat, got: {beat:?}"
    );
    let message = next_sse_message(&mut body).await;
    assert!(
        message.contains("event: resync"),
        "a lagged client is told to resync, got: {message:?}"
    );
    let data = message
        .lines()
        .find_map(|l| l.strip_prefix("data: "))
        .expect("resync carries a payload");
    let payload: serde_json::Value = serde_json::from_str(data).unwrap();
    assert!(
        payload["missed"].as_u64().is_some_and(|n| n > 0),
        "resync reports how many events were lost: {payload}"
    );

    // ...and the stream ends, rather than carrying on with a hole in it.
    let end = tokio::time::timeout(TIMEOUT, http_body_util::BodyExt::frame(&mut body))
        .await
        .expect("stream must close after resync, not hang");
    assert!(end.is_none(), "no frames follow the resync event");
    assert_eq!(
        h.metric("ariadne.events.stream.resyncs", &[]).await,
        1.0,
        "the resync is counted (035)"
    );
}

#[tokio::test]
async fn cors_allows_preflight_and_cross_origin_calls() {
    let h = harness().await;
    let app = http::tcp_router(h.state.clone(), &["https://console.example".into()]);

    let preflight = Request::builder()
        .method(Method::OPTIONS)
        .uri("/v1/skills")
        .header(header::HOST, "localhost:7676")
        .header(header::ORIGIN, "tauri://localhost")
        .header(header::ACCESS_CONTROL_REQUEST_METHOD, "PATCH")
        .header(header::ACCESS_CONTROL_REQUEST_HEADERS, "content-type")
        .body(Body::empty())
        .unwrap();
    let response = tower::ServiceExt::oneshot(app.clone(), preflight)
        .await
        .unwrap();
    assert!(
        response.status().is_success(),
        "preflight rejected: {}",
        response.status()
    );
    let headers = response.headers().clone();
    assert_eq!(
        headers.get(header::ACCESS_CONTROL_ALLOW_ORIGIN).unwrap(),
        "tauri://localhost"
    );
    assert!(headers.contains_key(header::ACCESS_CONTROL_ALLOW_METHODS));
    assert!(headers.contains_key(header::ACCESS_CONTROL_ALLOW_HEADERS));

    // The actual cross-origin request, from a dev-server origin this time.
    let mut request = get("/v1/events/stream");
    request
        .headers_mut()
        .insert(header::HOST, "127.0.0.1:7676".parse().unwrap());
    request
        .headers_mut()
        .insert(header::ORIGIN, "http://localhost:1420".parse().unwrap());
    let response = tower::ServiceExt::oneshot(app.clone(), request)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .unwrap(),
        "http://localhost:1420"
    );

    for origin in ["http://tauri.localhost", "http://127.0.0.1:1420"] {
        let request = Request::builder()
            .uri("/v1/health")
            .header(header::HOST, "localhost")
            .header(header::ORIGIN, origin)
            .body(Body::empty())
            .unwrap();
        let response = tower::ServiceExt::oneshot(app.clone(), request)
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{origin}");
        assert_eq!(
            response
                .headers()
                .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .unwrap(),
            origin
        );
    }

    let configured = Request::builder()
        .uri("/v1/health")
        .header(header::HOST, "[::1]:7676")
        .header(header::ORIGIN, "https://console.example")
        .body(Body::empty())
        .unwrap();
    let response = tower::ServiceExt::oneshot(app.clone(), configured)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .unwrap(),
        "https://console.example"
    );

    let refused_origin = Request::builder()
        .uri("/v1/events/stream")
        .header(header::HOST, "localhost")
        .header(header::ORIGIN, "https://evil.example")
        .body(Body::empty())
        .unwrap();
    let response = tower::ServiceExt::oneshot(app.clone(), refused_origin)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(
        !response
            .headers()
            .contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN)
    );
    let body = http_body_util::BodyExt::collect(response.into_body())
        .await
        .unwrap()
        .to_bytes();
    let error: ErrorBody = serde_json::from_slice(&body).unwrap();
    assert_eq!(error.error.code, "forbidden");

    let refused_stream_host = Request::builder()
        .uri("/v1/events/stream")
        .header(header::HOST, "attacker.example")
        .header(header::ORIGIN, "tauri://localhost")
        .body(Body::empty())
        .unwrap();
    let response = tower::ServiceExt::oneshot(app.clone(), refused_stream_host)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let body = http_body_util::BodyExt::collect(response.into_body())
        .await
        .unwrap()
        .to_bytes();
    let error: ErrorBody = serde_json::from_slice(&body).unwrap();
    assert_eq!(error.error.code, "forbidden");

    let refused_terminal_origin = Request::builder()
        .uri("/v1/sessions/missing/console/terminal")
        .header(header::HOST, "localhost")
        .header(header::UPGRADE, "websocket")
        .header(header::ORIGIN, "https://evil.example")
        .body(Body::empty())
        .unwrap();
    let response = tower::ServiceExt::oneshot(app.clone(), refused_terminal_origin)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    let refused_host = Request::builder()
        .uri("/v1/sessions/missing/console/terminal")
        .header(header::HOST, "attacker.example")
        .header(header::UPGRADE, "websocket")
        .header(header::ORIGIN, "tauri://localhost")
        .body(Body::empty())
        .unwrap();
    let response = tower::ServiceExt::oneshot(app.clone(), refused_host)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let body = http_body_util::BodyExt::collect(response.into_body())
        .await
        .unwrap()
        .to_bytes();
    let error: ErrorBody = serde_json::from_slice(&body).unwrap();
    assert_eq!(error.error.code, "forbidden");

    let refused_preflight = Request::builder()
        .method(Method::OPTIONS)
        .uri("/v1/skills")
        .header(header::HOST, "localhost")
        .header(header::ORIGIN, "https://evil.example")
        .header(header::ACCESS_CONTROL_REQUEST_METHOD, "POST")
        .body(Body::empty())
        .unwrap();
    let response = tower::ServiceExt::oneshot(app.clone(), refused_preflight)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(
        !response
            .headers()
            .contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN)
    );

    let no_origin = Request::builder()
        .uri("/v1/health")
        .header(header::HOST, "localhost")
        .body(Body::empty())
        .unwrap();
    let response = tower::ServiceExt::oneshot(app, no_origin).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn the_real_socket_client_can_reach_the_socket_router() {
    let h = harness().await;
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    let path = dir.path().join("daemon.sock");
    let listener = tokio::net::UnixListener::bind(&path).unwrap();
    let app = http::socket_router(h.state.clone(), &[]);
    let mut tasks = tokio::task::JoinSet::new();
    tasks.spawn(async move { axum::serve(listener, app).await.unwrap() });
    let result = ariadne_client::Client::unix(&path).health().await;
    tasks.shutdown().await;
    assert!(result.is_ok(), "{result:?}");
}

/// An SSH forward puts a worker's socket on a loopback port, where the
/// desktop app calls it from its own origin: the socket answers that origin
/// with CORS and refuses any other origin or a non-loopback DNS Host.
/// The CLI's socket client uses an encoded socket path.
#[tokio::test]
async fn the_socket_allows_the_app_origin_and_refuses_another() {
    let h = harness().await;
    let app = http::socket_router(h.state.clone(), &[]);
    let socket_host = "2f746d702f61726961646e652e736f636b:0";

    let request = Request::builder()
        .uri("/v1/attention")
        .header(header::HOST, "127.0.0.1:57222")
        .header(header::ORIGIN, "tauri://localhost")
        .body(Body::empty())
        .unwrap();
    let response = tower::ServiceExt::oneshot(app.clone(), request)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .unwrap(),
        "tauri://localhost"
    );

    let preflight = Request::builder()
        .method(Method::OPTIONS)
        .uri("/v1/skills")
        .header(header::HOST, "127.0.0.1:57222")
        .header(header::ORIGIN, "tauri://localhost")
        .header(header::ACCESS_CONTROL_REQUEST_METHOD, "PATCH")
        .header(header::ACCESS_CONTROL_REQUEST_HEADERS, "content-type")
        .body(Body::empty())
        .unwrap();
    let response = tower::ServiceExt::oneshot(app.clone(), preflight)
        .await
        .unwrap();
    assert!(response.status().is_success(), "{}", response.status());
    assert!(
        response
            .headers()
            .contains_key(header::ACCESS_CONTROL_ALLOW_METHODS)
    );

    let refused = Request::builder()
        .method(Method::POST)
        .uri("/v1/tasks")
        .header(header::HOST, "127.0.0.1:57222")
        .header(header::ORIGIN, "https://evil.example")
        .header(header::CONTENT_TYPE, "text/plain")
        .body(Body::from("{}"))
        .unwrap();
    let response = tower::ServiceExt::oneshot(app.clone(), refused)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(
        !response
            .headers()
            .contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN)
    );
    let body = http_body_util::BodyExt::collect(response.into_body())
        .await
        .unwrap()
        .to_bytes();
    let error: ErrorBody = serde_json::from_slice(&body).unwrap();
    assert_eq!(error.error.code, "forbidden");

    let cli = Request::builder()
        .uri("/v1/health")
        .header(header::HOST, socket_host)
        .body(Body::empty())
        .unwrap();
    let response = tower::ServiceExt::oneshot(app.clone(), cli).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    for host in [
        "attacker.example:57222",
        "deadbeef",
        "2f746d70.attacker.example",
    ] {
        let request = Request::builder()
            .uri("/v1/attention")
            .header(header::HOST, host)
            .body(Body::empty())
            .unwrap();
        let response = tower::ServiceExt::oneshot(app.clone(), request)
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{host}");
    }
}

/// The launcher writes session rows through the same store, so its spawns
/// reach the bus without knowing about it.
#[tokio::test]
async fn launcher_session_writes_emit_session_events() {
    let h = harness().await;
    let cast = h.active_cast().await;
    let mut rx = h.bus.subscribe();

    let session = h.agent_session(&cast, "develop").await;

    let event = next_event(&mut rx, |e| e.event.kind() == "session_created").await;
    assert_eq!(event.task_id.as_deref(), Some(cast.task.id.as_str()));

    h.set_status(&session, SessionStatus::Exited).await;
    let event = next_event(&mut rx, |e| e.event.kind() == "session_updated").await;
    let DomainEvent::SessionUpdated(dto) = event.event else {
        unreachable!("matched on kind above");
    };
    assert_eq!(dto.id, session.id);
    assert_eq!(dto.status, SessionStatus::Exited);
    assert!(dto.ended_at.is_some());
}

/// A relaunch starts a new agent under the same session row, and the agent it
/// replaced still has its exit to report: for a moment the daemon hears from
/// two processes under one session, on a resumed conversation even under one
/// internal id. The launch each of them reports is the only thing that says
/// which is the agent running.
///
/// So the dead one's word moves nothing. Believed, its `session_end` retires
/// a session whose agent is working — and the task then spends its spawn
/// budget replacing an agent it already has. Its events are recorded all the
/// same, it is simply no longer news about the agent — all but its end, which
/// every console closes on while the session has not ended.
#[tokio::test]
async fn an_event_from_a_launch_the_session_has_moved_past_changes_nothing() {
    let h = harness().await;
    let cast = h.active_cast().await;
    hand_to_develop(&h, &cast).await;
    let session = h.agent_session(&cast, "develop").await;
    h.store
        .set_session_launch(&session.id, "01launchtwoxxxxxxxxxxxxxxx")
        .await
        .unwrap();
    h.set_status(&session, SessionStatus::Running).await;

    // The agent that was killed, still going through its exit: a question it
    // will never be answered on, and the end of a process nobody is watching.
    h.ingest_from(
        &session,
        "01launchonexxxxxxxxxxxxxxx",
        "permission_request",
        permission_request(),
    )
    .await;
    assert_eq!(h.attention(&session).await, None);
    h.ingest_from(
        &session,
        "01launchonexxxxxxxxxxxxxxx",
        "session_end",
        serde_json::json!({}),
    )
    .await;
    assert_eq!(h.session_status(&session).await, SessionStatus::Running);
    assert_eq!(
        recorded(&h, &session, "permission_request").await,
        1,
        "the event still landed"
    );
    assert_eq!(
        recorded(&h, &session, "session_end").await,
        0,
        "the end of a replaced agent is not the session's"
    );

    // The agent that is actually running, saying the same words.
    h.ingest_from(
        &session,
        "01launchtwoxxxxxxxxxxxxxxx",
        "session_end",
        serde_json::json!({}),
    )
    .await;
    assert_eq!(h.session_status(&session).await, SessionStatus::Exited);
    assert_eq!(recorded(&h, &session, "session_end").await, 1);
}

/// A session put back to `starting` for a relaunch has moved past the launch
/// it had, in that same write. The agent of that launch can still report —
/// one still up until the relaunch takes it down, or one killed a moment ago
/// and going through its exit — and a report believed in the window before
/// the new launch names itself would move a row that is starting again:
/// `exited` under an agent about to be replaced, and the relaunch that put it
/// back on its feet then finds a row no longer starting to put `running`.
#[tokio::test]
async fn a_session_put_back_to_starting_has_moved_past_its_last_launch() {
    let h = harness().await;
    let cast = h.active_cast().await;
    hand_to_develop(&h, &cast).await;
    let session = h.agent_session(&cast, "develop").await;
    h.store
        .set_session_launch(&session.id, "01launchonexxxxxxxxxxxxxxx")
        .await
        .unwrap();
    h.set_status(&session, SessionStatus::Running).await;

    let restarted = h.store.restart_session(&session.id, None).await.unwrap();
    assert_eq!(restarted.status(), SessionStatus::Starting);

    // The old agent's exit, still on its way: neither is the row's any more.
    h.ingest_from(
        &session,
        "01launchonexxxxxxxxxxxxxxx",
        "session_end",
        serde_json::json!({}),
    )
    .await;
    assert_eq!(h.session_status(&session).await, SessionStatus::Starting);
    assert_eq!(recorded(&h, &session, "session_end").await, 0);
}

/// What an event moves lands in one order, with the status last: a row a
/// concurrent reader sees at the new status already carries everything that
/// status implies. A row read as `idle` already carries the clock the turn
/// that just ended stamped, so the watchdog measures the silence from the
/// agent's own report rather than from the one before it.
#[tokio::test]
async fn an_events_status_is_the_last_thing_it_moves() {
    let h = harness().await;
    let cast = h.active_cast().await;
    let session = h.agent_session(&cast, "develop").await;
    h.set_status(&session, SessionStatus::Running).await;
    assert_eq!(
        h.store
            .get_session(&session.id)
            .await
            .unwrap()
            .last_activity_at,
        None,
        "nothing has stamped the clock yet"
    );
    let mut rx = h.bus.subscribe();

    h.ingest(
        &session,
        "stop",
        serde_json::json!({"stop_reason": "end_turn"}),
    )
    .await;

    let event = next_event(&mut rx, |e| {
        matches!(&e.event, DomainEvent::SessionUpdated(s) if s.id == session.id && s.status == SessionStatus::Idle)
    })
    .await;
    let DomainEvent::SessionUpdated(idle) = event.event else {
        unreachable!("matched above");
    };
    assert!(
        idle.last_activity_at.is_some(),
        "the row went idle before the event stamped its clock"
    );
}

/// The summary the daemon builds from a payload is never stored — it is
/// built when the DTO is built — so both surfaces that hand one out have to
/// agree: the recorded snapshot `GET /v1/events` answers, and the live event
/// the SSE stream carries for the same report.
#[tokio::test]
async fn an_events_summary_reaches_the_snapshot_and_the_stream_alike() {
    let h = harness().await;
    let cast = h.active_cast().await;
    // Synced on the bus directly, so the session's own `session_created`
    // reaches the daemon's async relay before the SSE stream subscribes —
    // otherwise it can still be in flight once the stream opens.
    let mut sync = h.bus.subscribe();
    let session = h.agent_session(&cast, "develop").await;
    next_event(
        &mut sync,
        |e| matches!(&e.event, DomainEvent::SessionCreated(s) if s.id == session.id),
    )
    .await;
    drop(sync);

    let mut body = h.stream(get("/v1/events/stream")).await;
    expect_sse(&mut body, "heartbeat").await;

    h.ingest(
        &session,
        "pre_tool_use",
        serde_json::json!({
            "cwd": "/tmp/wt",
            "tool_name": "Bash",
            "tool_input": {"command": "cargo nextest run"},
        }),
    )
    .await;

    let events: Vec<AgentEventDto> = h.get(&format!("/v1/events?session={}", session.id)).await;
    let recorded = events
        .iter()
        .find(|e| e.kind == "pre_tool_use")
        .expect("the tool call was recorded");
    assert_eq!(recorded.summary, "Bash: cargo nextest run");

    let live = expect_sse(&mut body, "agent_event").await;
    assert_eq!(live["summary"], "Bash: cargo nextest run");
}

/// The payload of the tool call the next three tests report.
fn tool_call_payload() -> serde_json::Value {
    serde_json::json!({
        "cwd": "/tmp/wt",
        "tool_name": "Bash",
        "tool_input": {"command": "cargo nextest run"},
    })
}

/// A session of a task, made after the bus has relayed its `session_created`,
/// so a stream opened next sees nothing of it.
async fn a_session_to_report_on(h: &Harness) -> AgentSession {
    let cast = h.active_cast().await;
    let mut sync = h.bus.subscribe();
    let session = h.agent_session(&cast, "develop").await;
    next_event(
        &mut sync,
        |e| matches!(&e.event, DomainEvent::SessionCreated(s) if s.id == session.id),
    )
    .await;
    session
}

/// The domain stream's frame for an agent event says what happened and to
/// whom, and carries no payload: a payload reaches 1 MB, and no client reads
/// one off this stream.
#[tokio::test]
async fn a_domain_stream_frame_for_an_agent_event_carries_no_payload() {
    let h = harness().await;
    let session = a_session_to_report_on(&h).await;
    let mut body = h.stream(get("/v1/events/stream")).await;
    expect_sse(&mut body, "heartbeat").await;

    h.ingest(&session, "pre_tool_use", tool_call_payload())
        .await;

    let frame = expect_sse(&mut body, "agent_event").await;
    let recorded: Vec<AgentEventDto> = h.get(&format!("/v1/events?session={}", session.id)).await;
    let recorded = recorded.iter().find(|e| e.kind == "pre_tool_use").unwrap();
    assert_eq!(
        frame,
        serde_json::json!({
            "id": recorded.id,
            "session_id": session.id,
            "task_id": recorded.task_id,
            "kind": "pre_tool_use",
            "summary": "Bash: cargo nextest run",
            "created_at": recorded.created_at,
        })
    );
}

/// `GET /v1/events` is where a client reads what an agent event carried.
#[tokio::test]
async fn the_events_listing_still_carries_the_whole_payload() {
    let h = harness().await;
    let session = a_session_to_report_on(&h).await;

    h.ingest(&session, "pre_tool_use", tool_call_payload())
        .await;

    let recorded: Vec<serde_json::Value> =
        h.get(&format!("/v1/events?session={}", session.id)).await;
    let call = recorded
        .iter()
        .find(|e| e["kind"] == "pre_tool_use")
        .unwrap();
    assert_eq!(call["payload"], tool_call_payload());
}

/// One recorded event, and its id. Written straight to the store, which is
/// where the runtime's ingestion puts one, so a test that only reads the
/// listing needs no agent behind it.
async fn record(h: &Harness, session_id: Option<&str>, task_id: Option<&str>) -> String {
    h.store
        .create_event(NewAgentEvent {
            session_id: session_id.map(str::to_string),
            task_id: task_id.map(str::to_string),
            kind: "stop".into(),
            payload: serde_json::json!({}),
        })
        .await
        .unwrap()
        .id
}

/// `count` events of one session, and their ids in the order they were
/// recorded.
async fn record_many(h: &Harness, session_id: &str, count: usize) -> Vec<String> {
    let mut ids = Vec::with_capacity(count);
    for _ in 0..count {
        ids.push(record(h, Some(session_id), None).await);
    }
    ids
}

/// The ids of a page, in the order it answered them.
fn ids(events: &[AgentEventDto]) -> Vec<String> {
    events.iter().map(|e| e.id.clone()).collect()
}

/// `order=desc` answers the events recorded last, newest first. A database
/// that has been recording for months holds far more than one page, and the
/// only page worth opening on is the one at its end.
#[tokio::test]
async fn the_newest_page_is_the_events_recorded_last() {
    let h = harness().await;
    let session = h.lone_session("newest").await;
    let recorded = record_many(&h, &session.id, 201).await;

    let page: Vec<AgentEventDto> = h.get("/v1/events?order=desc&limit=200").await;

    let expected: Vec<String> = recorded.iter().rev().take(200).cloned().collect();
    assert_eq!(ids(&page), expected);
}

/// A page that asks for no order is the oldest events, oldest first. The
/// desktop app sweeps the listing forward with `after` from the beginning, so
/// the ascending page is what it depends on and what the new order must not
/// move.
#[tokio::test]
async fn a_page_with_no_order_is_the_oldest_events_oldest_first() {
    let h = harness().await;
    let session = h.lone_session("oldest").await;
    let recorded = record_many(&h, &session.id, 201).await;

    let page: Vec<AgentEventDto> = h.get("/v1/events?limit=200").await;

    let expected: Vec<String> = recorded.iter().take(200).cloned().collect();
    assert_eq!(ids(&page), expected);
}

/// `before` is where a descending page goes on from: the id under the last
/// row answered takes the reader one page further back.
#[tokio::test]
async fn a_before_page_walks_back_from_the_newest_page() {
    let h = harness().await;
    let session = h.lone_session("before").await;
    let recorded = record_many(&h, &session.id, 5).await;

    let newest: Vec<AgentEventDto> = h.get("/v1/events?order=desc&limit=2").await;
    assert_eq!(ids(&newest), [recorded[4].clone(), recorded[3].clone()]);

    let older: Vec<AgentEventDto> = h
        .get(&format!(
            "/v1/events?order=desc&limit=2&before={}",
            recorded[3]
        ))
        .await;
    assert_eq!(ids(&older), [recorded[2].clone(), recorded[1].clone()]);
}

/// An event carries no tree of its own, so `tree` reaches it through its
/// task: that of the session that reported it, or the one it was on where
/// nothing reported it.
#[tokio::test]
async fn the_events_of_a_tree_are_what_its_sessions_and_its_tasks_reported() {
    let h = harness().await;
    let cast = h.cast().await;
    let session = h.agent_session(&cast, "develop").await;

    let by_session = record(&h, Some(&session.id), Some(&cast.task.id)).await;
    let by_task = record(&h, None, Some(&cast.task.id)).await;
    // Another tree's, which the page of this one must not carry.
    let elsewhere = h.lone_session("elsewhere").await;
    record(&h, Some(&elsewhere.id), elsewhere.task_id.as_deref()).await;

    let page: Vec<AgentEventDto> = h.get(&format!("/v1/events?tree={}", cast.parent.id)).await;

    assert_eq!(ids(&page), [by_session, by_task]);
}

/// Attention rides the same ingestion path as liveness: an agent that reports
/// an error needs the user, and one that goes back to work does not — while
/// going idle takes down only what it disproves, which is the failed turn it
/// recovered from. Every change reaches the bus as a `session_updated`.
#[tokio::test]
async fn ingested_events_raise_and_clear_session_attention() {
    let h = harness().await;
    let cast = h.active_cast().await;
    hand_to_develop(&h, &cast).await;
    let session = h.agent_session(&cast, "develop").await;
    let mut rx = h.bus.subscribe();

    // A failed turn: attention is raised, the lifecycle status is untouched.
    h.ingest(&session, "session.error", serde_json::json!({}))
        .await;
    let flagged = h.store.get_session(&session.id).await.unwrap();
    assert_eq!(
        flagged.attention_reason(),
        Some(AttentionReason::AgentError)
    );
    assert!(flagged.attention_since.is_some());
    assert_eq!(flagged.status(), SessionStatus::Starting);

    // ...and the flag is on the bus, not just in the database.
    let event = next_event(&mut rx, |e| {
        matches!(&e.event, DomainEvent::SessionUpdated(s)
            if s.attention_reason == Some(AttentionReason::AgentError))
    })
    .await;
    assert_eq!(event.task_id.as_deref(), Some(cast.task.id.as_str()));

    // A turn that ends on idle rather than on another error has recovered:
    // the error goes, and the session is nobody's business again.
    h.ingest(&session, "stop", serde_json::json!({})).await;
    assert_eq!(h.attention(&session).await, None);

    // Back to work, with the error raised again: the agent needs nobody now.
    h.raise(&session, AttentionReason::AgentError).await;
    h.ingest(&session, "pre_tool_use", serde_json::json!({}))
        .await;
    let cleared = h.store.get_session(&session.id).await.unwrap();
    assert_eq!(cleared.attention_reason(), None);
    assert_eq!(cleared.attention_since, None);
    assert_eq!(cleared.status(), SessionStatus::Running);
    next_event(&mut rx, |e| {
        matches!(&e.event, DomainEvent::SessionUpdated(s)
            if s.id == session.id && s.attention_reason.is_none())
    })
    .await;

    // A session that ended needing attention keeps the reason: a stray event
    // arriving afterwards resurrects neither its status nor its flag.
    h.set_status(&session, SessionStatus::Exited).await;
    h.raise(&session, AttentionReason::Disconnected).await;
    h.ingest(&session, "pre_tool_use", serde_json::json!({}))
        .await;
    let ended = h.store.get_session(&session.id).await.unwrap();
    assert_eq!(
        ended.attention_reason(),
        Some(AttentionReason::Disconnected)
    );
    assert_eq!(ended.status(), SessionStatus::Exited);

    // Nor does a late request: an approval asked for by a session already
    // recorded as ended has no agent left to hear the answer, so it neither
    // goes up nor writes over the reason the session ended with.
    h.ingest(&session, "permission_request", permission_request())
        .await;
    assert_eq!(
        h.attention(&session).await,
        Some(AttentionReason::Disconnected)
    );
}

/// A session that says it went idle is not a silent one, and one that says it
/// after a failed turn has recovered from it: those two flags come down, and
/// the task's stall column with them.
///
/// Nothing else does. Going idle is exactly when a permission request is
/// waiting, so a prompt survives it, and `waiting_user` was never the agent's
/// to take down.
#[tokio::test]
async fn an_idle_report_clears_the_stall_and_the_error_and_nothing_else() {
    let h = harness().await;
    let cast = h.active_cast().await;
    hand_to_develop(&h, &cast).await;
    let stalled = async || h.store.get_task(&cast.task.id).await.unwrap().is_stalled();
    let session = h.agent_session(&cast, "develop").await;

    // A stalled agent that answers its nudge: the `stop` ending the turn is
    // the agent reporting, which is the one thing the flag denied.
    h.raise(&session, AttentionReason::Stalled).await;
    assert!(stalled().await, "the task says what its agent's flag says");
    h.ingest(&session, "stop", serde_json::json!({})).await;
    assert_eq!(h.attention(&session).await, None);
    assert!(!stalled().await, "and follows it back down");

    // A turn that failed and then ended on idle is a turn that recovered.
    h.raise(&session, AttentionReason::AgentError).await;
    h.ingest(&session, "stop", serde_json::json!({})).await;
    assert_eq!(h.attention(&session).await, None);

    // The request the user still has to answer stands through the idle it is
    // waiting in...
    h.raise(&session, AttentionReason::WaitingPermission).await;
    h.ingest(&session, "stop", serde_json::json!({})).await;
    assert_eq!(
        h.attention(&session).await,
        Some(AttentionReason::WaitingPermission)
    );

    // ...and so does what the daemon raised for the user, which no event of
    // the agent's has ever been allowed to clear.
    h.store.clear_session_attention(&session.id).await.unwrap();
    h.raise(&session, AttentionReason::WaitingUser).await;
    h.ingest(&session, "stop", serde_json::json!({})).await;
    assert_eq!(
        h.attention(&session).await,
        Some(AttentionReason::WaitingUser)
    );
}

/// A permission request is the one signal that an agent is blocked on the
/// user: it raises the wait without reading as liveness, keeps the internal
/// id the session already reported, and comes down when the answer hands
/// control back — whichever way it went.
#[tokio::test]
async fn a_permission_request_flags_the_session_as_blocked() {
    let h = harness().await;
    let cast = h.active_cast().await;
    hand_to_develop(&h, &cast).await;
    let session = h.agent_session(&cast, "develop").await;

    // Working, so the internal id is already known and the flag is down.
    h.ingest(
        &session,
        "session_start",
        serde_json::json!({"session_id": "stub-session"}),
    )
    .await;
    let running = h.store.get_session(&session.id).await.unwrap();
    assert_eq!(running.status(), SessionStatus::Running);
    assert_eq!(running.internal_session_id.as_deref(), Some("stub-session"));

    // The request goes up: flagged, and the status is left where it was.
    h.ingest(&session, "permission_request", permission_request())
        .await;
    let flagged = h.store.get_session(&session.id).await.unwrap();
    assert_eq!(
        flagged.attention_reason(),
        Some(AttentionReason::WaitingPermission)
    );
    assert_eq!(flagged.status(), SessionStatus::Running);
    assert!(flagged.last_activity_at.is_some());

    // The user answered — rejected, here, which still hands control back.
    h.ingest(
        &session,
        "permission.replied",
        serde_json::json!({"session_id": "stub-session", "option_id": null}),
    )
    .await;
    let cleared = h.store.get_session(&session.id).await.unwrap();
    assert_eq!(cleared.attention_reason(), None);
    assert_eq!(cleared.status(), SessionStatus::Running);

    // An error while a request is up must not be traded for the wait, and
    // neither may clear the other: the flag stands until real work resumes.
    h.ingest(&session, "permission_request", permission_request())
        .await;
    h.ingest(&session, "session.error", serde_json::json!({}))
        .await;
    let errored = h.store.get_session(&session.id).await.unwrap();
    assert_eq!(
        errored.attention_reason(),
        Some(AttentionReason::AgentError)
    );
    assert_eq!(errored.status(), SessionStatus::Running);
}

/// Attention says a human must act, so it is only raised on an agent somebody
/// is still waiting on. The agent of a column the task has moved past is
/// finished with it until the task comes back, and a dialog it puts up
/// meanwhile is nobody's to answer — the event is still recorded, and the
/// status still follows it.
#[tokio::test]
async fn the_agent_of_a_column_the_task_has_left_raises_no_attention() {
    let h = harness().await;
    let cast = h.active_cast().await;
    hand_to_develop(&h, &cast).await;
    let session = h.agent_session(&cast, "develop").await;

    // The task is in its column: the prompt is raised.
    h.ingest(&session, "permission_request", permission_request())
        .await;
    assert_eq!(
        h.attention(&session).await,
        Some(AttentionReason::WaitingPermission)
    );
    // Back at work, so the flag comes down of its own accord...
    h.ingest(
        &session,
        "pre_tool_use",
        serde_json::json!({"tool_name": "Bash"}),
    )
    .await;

    // ...and once the task has moved on to the next column, the same prompt
    // raises nothing.
    h.advance_to(&cast.task, "review").await;
    h.ingest(&session, "permission_request", permission_request())
        .await;
    let quiet = h.store.get_session(&session.id).await.unwrap();
    assert_eq!(
        quiet.attention_reason(),
        None,
        "the agent of a column the task has left is not an agent anybody is waiting on"
    );
    assert_eq!(
        quiet.status(),
        SessionStatus::Running,
        "withholding the flag changes nothing else about the ingestion"
    );
    assert_eq!(
        recorded(&h, &session, "permission_request").await,
        2,
        "the event itself is recorded either way"
    );
}

/// Same for an orchestrator: it is the agent the user talks to about work
/// already running, so a permission it asks for is the user's to answer for
/// as long as its task runs, and nobody's afterwards.
#[tokio::test]
async fn an_orchestrator_of_a_finished_task_raises_no_attention() {
    let h = harness().await;
    let cast = h.active_cast().await;
    let session = h.orchestrator_session(&cast.parent).await;

    h.ingest(&session, "permission_request", permission_request())
        .await;
    assert_eq!(
        h.attention(&session).await,
        Some(AttentionReason::WaitingPermission),
        "the task is under way, so its orchestrator is still owed an answer"
    );

    h.store.clear_session_attention(&session.id).await.unwrap();
    h.store
        .transition_task(
            &cast.parent.id,
            TaskStatus::Finished,
            Actor::Daemon,
            None,
            None,
        )
        .await
        .unwrap();
    h.ingest(&session, "permission_request", permission_request())
        .await;
    assert_eq!(
        h.attention(&session).await,
        None,
        "the task is over, so nothing its orchestrator asks for is owed"
    );
}

// -- token usage ------------------------------------------------------------

fn tokens(input_tokens: u64, cached_input_tokens: u64, output_tokens: u64) -> TokenUsageDto {
    TokenUsageDto {
        input_tokens,
        cached_input_tokens,
        output_tokens,
        ..TokenUsageDto::default()
    }
}

/// An event carrying the totals of one transcript in its `ariadne_usage`.
fn reports(source: &str, usage: TokenUsageDto) -> serde_json::Value {
    serde_json::json!({
        "ariadne_usage": {
            "source": source,
            "input_tokens": usage.input_tokens,
            "cached_input_tokens": usage.cached_input_tokens,
            "output_tokens": usage.output_tokens,
        },
    })
}

/// Everything an agent reports lands on its own session, rolls up to the task
/// and to the tree of its parent, and every watcher of the three hears it: a report is the
/// whole of one transcript, so a second one under the same source replaces it
/// and only a second source adds. On the task, every agent is
/// named by its column.
#[tokio::test]
async fn reported_usage_rolls_up_to_the_task_and_its_parent() {
    let h = harness().await;
    let cast = h.active_cast().await;
    let develop = h.agent_session(&cast, "develop").await;
    let review = h.agent_session(&cast, "review").await;
    let orchestrator = h.orchestrator_session(&cast.parent).await;
    let mut rx = h.bus.subscribe();

    h.ingest(&develop, "stop", reports("/x.jsonl", tokens(100, 80, 10)))
        .await;

    // The rollup rides in all three fat events, since all three are read with
    // it: a client holding a task would otherwise never hear its figures move.
    next_event(&mut rx, |e| {
        matches!(&e.event, DomainEvent::SessionUpdated(s)
                 if s.id == develop.id && s.usage == tokens(100, 80, 10))
    })
    .await;
    next_event(&mut rx, |e| {
        matches!(&e.event, DomainEvent::TaskUpdated(u)
                 if u.task.id == cast.task.id && u.task.usage.total == tokens(100, 80, 10))
    })
    .await;
    next_event(&mut rx, |e| {
        matches!(&e.event, DomainEvent::TaskUpdated(u)
                 if u.task.id == cast.parent.id && u.task.tree_usage == tokens(100, 80, 10))
    })
    .await;

    // The same transcript, further along: the session stands at the second
    // figures, not at the sum of both.
    h.ingest(&develop, "stop", reports("/x.jsonl", tokens(150, 120, 30)))
        .await;
    let session: SessionDto = h.get(&format!("/v1/sessions/{}", develop.id)).await;
    assert_eq!(session.usage, tokens(150, 120, 30));

    // A resumed agent writes a transcript of its own, and that one adds.
    h.ingest(&develop, "stop", reports("/y.jsonl", tokens(10, 0, 5)))
        .await;
    let session: SessionDto = h.get(&format!("/v1/sessions/{}", develop.id)).await;
    assert_eq!(session.usage, tokens(160, 120, 35));

    h.ingest(&review, "stop", reports("/r.jsonl", tokens(20, 10, 4)))
        .await;
    h.ingest(
        &orchestrator,
        "stop",
        reports("/p.jsonl", tokens(40, 30, 8)),
    )
    .await;

    let task: TaskDto = h.get(&format!("/v1/tasks/{}", cast.task.id)).await;
    let agents = &task.usage.agents;
    assert_eq!(
        agents.iter().map(|a| a.step.as_deref()).collect::<Vec<_>>(),
        [Some("develop"), Some("review")],
        "one entry per agent with a session, in column order: {agents:?}"
    );
    assert_eq!(agents[0].agent_id, cast.develop().id);
    assert_eq!(
        agents[0].skills,
        vec!["coding".to_string(), "merge".to_string()]
    );
    assert_eq!(agents[0].usage, tokens(160, 120, 35));
    assert_eq!(agents[1].agent_id, cast.review().id);
    assert_eq!(agents[1].skills, vec!["code-review".to_string()]);
    assert_eq!(agents[1].usage, tokens(20, 10, 4));
    assert_eq!(
        task.usage.total,
        tokens(180, 130, 39),
        "the total is its agents' and nothing else is on the task"
    );

    let parent: TaskDto = h.get(&format!("/v1/tasks/{}", cast.parent.id)).await;
    assert_eq!(
        parent.usage.total,
        tokens(40, 30, 8),
        "the figures of the parent are those of its own orchestrator"
    );
    assert_eq!(
        parent.tree_usage,
        tokens(220, 160, 47),
        "every session of the tree, the orchestrator's included"
    );
}

/// A session nobody has reported for reads as zeros rather than as nothing,
/// and so do the task and the tree above it.
#[tokio::test]
async fn a_session_that_has_reported_nothing_reads_as_zeros() {
    let h = harness().await;
    let cast = h.active_cast().await;
    let develop = h.agent_session(&cast, "develop").await;

    let session: SessionDto = h.get(&format!("/v1/sessions/{}", develop.id)).await;
    assert_eq!(session.usage, tokens(0, 0, 0));
    let task: TaskDto = h.get(&format!("/v1/tasks/{}", cast.task.id)).await;
    assert_eq!(task.usage.total, tokens(0, 0, 0));
    assert_eq!(
        task.usage
            .agents
            .iter()
            .map(|a| (a.step.as_deref(), a.usage))
            .collect::<Vec<_>>(),
        [(Some("develop"), tokens(0, 0, 0))],
        "an agent with a session that has reported nothing is listed with zeros"
    );
    let parent: TaskDto = h.get(&format!("/v1/tasks/{}", cast.parent.id)).await;
    assert_eq!(parent.tree_usage, tokens(0, 0, 0));
}

/// Figures nobody can read are dropped on their own: the event they came on
/// is recorded like any other, and everything else it carries still happens.
#[tokio::test]
async fn a_malformed_report_is_dropped_and_its_event_still_lands() {
    let h = harness().await;
    let cast = h.active_cast().await;
    let develop = h.agent_session(&cast, "develop").await;

    h.ingest(
        &develop,
        "stop",
        serde_json::json!({
            "ariadne_usage": {"source": "/x.jsonl", "input_tokens": -5, "output_tokens": 1},
        }),
    )
    .await;

    let session: SessionDto = h.get(&format!("/v1/sessions/{}", develop.id)).await;
    assert_eq!(session.usage, tokens(0, 0, 0));
    assert_eq!(
        session.status,
        SessionStatus::Idle,
        "the event still moved the status it was sent for"
    );
    let events = h
        .store
        .list_events(EventFilter {
            session_id: Some(develop.id.clone()),
            limit: 50,
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(events.len(), 1, "the event is recorded, payload and all");
    assert_eq!(events[0].kind, "stop");
}

/// A running call's stored progress and the end the daemon stores for a
/// call a turn left open are no word from the agent's turn: neither stamps
/// the activity clock, moves the status or clears attention (acp-runtime, "No
/// activity stamp from progress or abandonment"). A tool call's opening still
/// stamps it.
#[tokio::test]
async fn stored_tool_progress_and_an_abandoned_call_leave_the_activity_clock() {
    let h = harness().await;
    let cast = h.active_cast().await;
    let session = h.agent_session(&cast, "develop").await;
    h.set_status(&session, SessionStatus::Running).await;
    h.store
        .set_session_attention(&session.id, AttentionReason::Stalled)
        .await
        .unwrap();

    for kind in ["tool_call_update", "tool_call_abandoned"] {
        h.ingest(
            &session,
            kind,
            serde_json::json!({"session_id": "agent-1", "tool_call_id": "call-1",
                               "reason": "cancelled", "acp": {"title": "Bash"}}),
        )
        .await;
    }
    let row = h.store.get_session(&session.id).await.unwrap();
    assert_eq!(row.last_activity_at, None);
    assert_eq!(row.status(), SessionStatus::Running);
    assert_eq!(row.attention_reason(), Some(AttentionReason::Stalled));

    h.ingest(
        &session,
        "pre_tool_use",
        serde_json::json!({"session_id": "agent-1", "tool_name": "Bash"}),
    )
    .await;
    let row = h.store.get_session(&session.id).await.unwrap();
    assert!(row.last_activity_at.is_some());
}

/// The start and the end of a wait each publish the whole task
/// (http-api-event-stream-and-usage, "Event of a wait and of a member").
#[tokio::test]
async fn a_wait_is_in_the_task_event() {
    let h = harness().await;
    let (task, agent) = crate::workflow_steps::gated_task(&h, "approved").await;
    let mut rx = h.bus.subscribe();
    h.complete_step(&task, &agent, "Ready.").await;
    // The setup of the task can still be on its way to the bus.
    let moved_by = |actor: &'static str, reason: &'static str| {
        move |e: &BusEvent| match &e.event {
            DomainEvent::TaskUpdated(updated) => updated
                .transition
                .as_ref()
                .is_some_and(|t| t.actor == actor && t.reason.as_deref() == Some(reason)),
            _ => false,
        }
    };
    let event = next_event(&mut rx, moved_by("agent", "Ready.")).await;
    let DomainEvent::TaskUpdated(started) = event.event else {
        unreachable!("matched on kind above");
    };
    assert_eq!(started.task.wait, Some(ariadne_core::TaskWait::Approval));
    assert_eq!(started.task.reason.as_deref(), Some("Ready."));

    crate::approvals::approve(&h, &task, serde_json::json!({})).await;
    let event = next_event(&mut rx, moved_by("user", "Ready.")).await;
    let DomainEvent::TaskUpdated(ended) = event.event else {
        unreachable!("matched on kind above");
    };
    assert_eq!(ended.task.wait, None);
    assert_eq!(ended.task.status, TaskStatus::Finished);
}

/// A stream with `tree` carries the events of the task and of each subtask,
/// one created after the stream opened too, and each carries its `parent_id`.
/// `task` with `tree` is refused (http-api-event-stream-and-usage, "Tree
/// filter", "Events of a subtask").
#[tokio::test]
async fn a_tree_stream_has_its_subtasks() {
    use crate::subtasks::{APPROVED_FAN, fanned, subtask, task_on};

    let h = harness().scheduler().await;
    let (task, plan) = fanned(&h).await;
    let refused = h
        .error(
            get(&format!(
                "/v1/events/stream?task={}&tree={}",
                task.id, task.id
            )),
            StatusCode::BAD_REQUEST,
        )
        .await;
    for filter in ["task", "tree"] {
        assert!(refused.error.message.contains(filter), "{refused:?}");
    }

    let mut body = h
        .stream(get(&format!("/v1/events/stream?tree={}", task.id)))
        .await;
    expect_sse(&mut body, "heartbeat").await;
    // A task of another tree is not in the stream: the next event is the
    // subtask.
    task_on(&h, "approved-fan", APPROVED_FAN, &["plan", "validate"]).await;
    let item = subtask(&h, &task, &plan, "Write the store").await;
    // The sessions of the tree are in the stream too, so read to the event
    // of the task.
    let created = loop {
        let (name, payload) = common::parse_sse(&next_sse_message(&mut body).await);
        assert_ne!(name, "task_updated", "an event of a task came first");
        if name == "task_created" {
            break payload;
        }
    };
    assert_eq!(created["id"], item.id);
    assert_eq!(created["parent_id"], task.id);
    // The parent is told at each change of a subtask.
    let updated = loop {
        let (name, payload) = common::parse_sse(&next_sse_message(&mut body).await);
        assert_ne!(
            name, "task_created",
            "a task of another tree is in the stream"
        );
        if name == "task_updated" {
            break payload;
        }
    };
    assert_eq!(updated["task"]["id"], task.id);
}
