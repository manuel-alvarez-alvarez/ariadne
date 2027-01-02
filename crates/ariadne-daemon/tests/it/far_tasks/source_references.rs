use super::*;

#[tokio::test]
async fn a_new_remote_task_is_a_worker_draft_while_it_waits() {
    let p = pair().await;
    let source_repo = forge_repository(&p.local, "source", "owner/reference").await;
    let worker_repo = forge_repository(&p.far, "worker", "owner/reference").await;
    let goal = goal_on(&p.local, &source_repo).await;
    let extra = held_body(&p.local, &goal, json!({"host":"far"})).await;
    let created: TaskDto = p
        .local
        .json(
            post_json(
                &format!("/v1/goals/{}/tasks", goal.id),
                task_body(&goal, "Worker draft", &p.model, extra),
            ),
            StatusCode::CREATED,
        )
        .await;
    let worker: TaskDto = p.far.get(&format!("/v1/tasks/{}", created.id)).await;
    assert_eq!(worker.repo_id, worker_repo.id);
    assert_eq!(worker.goal_id.as_ref(), Some(&goal.id));
    assert!(!worker.execution_context.as_ref().unwrap().authorized);
    assert_eq!(created.id, worker.id);
    assert_eq!(created.host, "far");
    assert_eq!(created.repo_id, source_repo.id);
    assert!(p.far.store.list_goals(&[]).await.unwrap().is_empty());
    assert!(
        p.local
            .store
            .list_task_agents(&created.id)
            .await
            .unwrap()
            .is_empty()
    );
    let listed = p.local.tasks(&format!("/v1/tasks?goal={}", goal.id)).await;
    assert!(listed.iter().any(|task| task.id == worker.id));
}

async fn setup() -> (Pair, GoalDto) {
    let p = pair().await;
    let repo = forge_repository(&p.local, "source", "owner/reference").await;
    forge_repository(&p.far, "worker", "owner/reference").await;
    let goal = goal_on(&p.local, &repo).await;
    (p, goal)
}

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

#[tokio::test]
async fn source_dependencies_hold_worker_authorization_until_the_plan_and_dependencies_finish() {
    let (p, goal) = setup().await;
    let first = draft(&p, &goal, "First", &[]).await;
    let second = draft(&p, &goal, "Second", &[&first.id]).await;
    let held: TaskDto = p.far.get(&format!("/v1/tasks/{}", second.id)).await;
    assert!(!held.execution_context.unwrap().authorized);
    activate(&p.local, &goal).await;
    eventually(TIMEOUT, "first draft authorization", async || {
        let task: TaskDto = p.far.get(&format!("/v1/tasks/{}", first.id)).await;
        task.execution_context.unwrap().authorized
    })
    .await;
    let held: TaskDto = p.far.get(&format!("/v1/tasks/{}", second.id)).await;
    assert!(!held.execution_context.unwrap().authorized);
    p.far
        .store
        .transition_task(&first.id, TaskStatus::InProgress, Actor::Daemon, None, None)
        .await
        .unwrap();
    p.far
        .store
        .transition_task(
            &first.id,
            TaskStatus::Finished,
            Actor::Agent,
            None,
            Some("abcdef123"),
        )
        .await
        .unwrap();
    eventually(TIMEOUT, "dependent authorization", async || {
        let task: TaskDto = p.far.get(&format!("/v1/tasks/{}", second.id)).await;
        task.execution_context.unwrap().authorized
    })
    .await;
    assert_eq!(task(&p.local, &first.id).await.status, TaskStatus::Finished);
}

#[tokio::test]
async fn source_cancellation_waits_for_worker_acknowledgment_after_reconnection() {
    let (p, goal) = setup().await;
    let source = draft(&p, &goal, "Cancel later", &[]).await;
    go_away(&p).await;
    let cancelled: TaskDto = p
        .local
        .json(
            post(&format!("/v1/tasks/{}/cancel", source.id)),
            StatusCode::OK,
        )
        .await;
    assert_eq!(cancelled.status, TaskStatus::Pending);
    eventually(TIMEOUT, "cached source progress is stale", async || {
        task(&p.local, &source.id).await.host_unreachable
    })
    .await;
    back(&p).await;
    eventually(TIMEOUT, "worker cancellation acknowledgment", async || {
        task(&p.local, &source.id).await.status == TaskStatus::Cancelled
    })
    .await;
    assert_eq!(task(&p.far, &source.id).await.status, TaskStatus::Cancelled);
}

#[tokio::test]
async fn a_finished_worker_outcome_wins_a_source_cancellation_race() {
    let (p, goal) = setup().await;
    let source = draft(&p, &goal, "Finish while disconnected", &[]).await;
    activate(&p.local, &goal).await;
    eventually(TIMEOUT, "authorization", async || {
        task(&p.far, &source.id).await.status == TaskStatus::Ready
    })
    .await;
    go_away(&p).await;
    p.local
        .json::<TaskDto>(
            post(&format!("/v1/tasks/{}/cancel", source.id)),
            StatusCode::OK,
        )
        .await;
    p.far
        .store
        .transition_task(
            &source.id,
            TaskStatus::InProgress,
            Actor::Daemon,
            None,
            None,
        )
        .await
        .unwrap();
    p.far
        .store
        .transition_task(
            &source.id,
            TaskStatus::Finished,
            Actor::Agent,
            None,
            Some("abcdef123"),
        )
        .await
        .unwrap();
    back(&p).await;
    eventually(TIMEOUT, "authoritative completion", async || {
        task(&p.local, &source.id).await.status == TaskStatus::Finished
    })
    .await;
    assert!(!task(&p.local, &source.id).await.host_unreachable);
}

#[tokio::test]
async fn source_draft_edits_advance_worker_revision_and_reject_dependency_cycles() {
    let (p, goal) = setup().await;
    let first = draft(&p, &goal, "First", &[]).await;
    let second = draft(&p, &goal, "Second", &[&first.id]).await;
    p.local
        .error(
            patch_json(
                &format!("/v1/tasks/{}", first.id),
                json!({"depends_on":[second.id]}),
            ),
            StatusCode::BAD_REQUEST,
        )
        .await;
    let edited: TaskDto = p
        .local
        .json(
            patch_json(
                &format!("/v1/tasks/{}", second.id),
                json!({"title":"Revised"}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(edited.title, "Revised");
    assert_eq!(edited.execution_context.unwrap().revision, 2);
    assert_eq!(edited.depends_on, vec![first.id]);
    assert!(task(&p.far, &second.id).await.depends_on.is_empty());
}

#[tokio::test]
async fn source_sessions_history_diffs_and_usage_resolve_the_worker_identity() {
    let (p, goal) = setup().await;
    let source = draft(&p, &goal, "Inspect worker", &[]).await;
    activate(&p.local, &goal).await;
    eventually(TIMEOUT, "worker authorization", async || {
        task(&p.far, &source.id).await.status == TaskStatus::Ready
    })
    .await;
    let worker_task = p.far.store.get_task(&source.id).await.unwrap();
    let worker_goal = p.far.store.task_goal(&worker_task).await.unwrap();
    let session = p
        .far
        .session(
            &worker_goal,
            Some(&worker_task),
            ariadne_core::Seat::Agent,
            &source.agents[0].id,
        )
        .await;
    p.far
        .store
        .upsert_session_usage(
            &session.id,
            "transcript",
            ariadne_core::TokenUsage {
                input_tokens: 20,
                cached_input_tokens: 5,
                output_tokens: 8,
                ..ariadne_core::TokenUsage::default()
            },
        )
        .await
        .unwrap();
    let projected = eventually_some(TIMEOUT, "worker session and usage at source", async || {
        let task = task(&p.local, &source.id).await;
        (task.usage.total.input_tokens == 20 && task.agents[0].session_id.is_some()).then_some(task)
    })
    .await;
    let alias = projected.agents[0].session_id.as_ref().unwrap();
    assert_eq!(alias, &format!("far~{}~{}", source.id, session.id));
    let inspected: ariadne_api::sessions::SessionDto =
        p.local.get(&format!("/v1/sessions/{alias}")).await;
    assert_eq!(inspected.id, *alias);
    assert_eq!(inspected.task_id.as_deref(), Some(source.id.as_str()));
    assert_eq!(inspected.usage.input_tokens, 20);
    let goal_read: GoalDto = p.local.get(&format!("/v1/goals/{}", goal.id)).await;
    assert_eq!(goal_read.usage.total.input_tokens, 20);
    assert_eq!(goal_read.usage.total.output_tokens, 8);
    assert_eq!(goal_read.usage.agents[0].agent_id, source.agents[0].id);
    let worker_history: Vec<Value> = p
        .far
        .get(&format!("/v1/tasks/{}/transitions", source.id))
        .await;
    let source_history: Vec<Value> = p
        .local
        .get(&format!("/v1/tasks/{}/transitions", source.id))
        .await;
    assert_eq!(source_history, worker_history);
    let repository = p
        .far
        .store
        .get_repository(&worker_task.repo_id)
        .await
        .unwrap();
    let path = std::path::Path::new(&repository.path);
    sh(path, &format!("git checkout -b {}", worker_task.branch));
    std::fs::write(path.join("reference-proof.txt"), "worker changes\n").unwrap();
    sh(path, "git add reference-proof.txt");
    sh(
        path,
        "git -c user.email=t@t -c user.name=t commit -m 'test: add worker changes'",
    );
    p.far
        .store
        .set_task_worktree(&source.id, Some(&repository.path))
        .await
        .unwrap();
    let (status, diff) = p
        .local
        .send(crate::common::get(&format!("/v1/tasks/{}/diff", source.id)))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(String::from_utf8_lossy(&diff).contains("worker changes"));
    assert!(
        p.local
            .store
            .list_task_agents(&source.id)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn deleting_a_source_goal_keeps_coordination_until_worker_cancellation_is_acknowledged() {
    let (p, goal) = setup().await;
    let source = draft(&p, &goal, "Delete while disconnected", &[]).await;
    go_away(&p).await;
    p.local
        .json::<GoalDto>(
            post(&format!("/v1/goals/{}/cancel", goal.id)),
            StatusCode::OK,
        )
        .await;
    let request = axum::http::Request::builder()
        .method("DELETE")
        .uri(format!("/v1/goals/{}", goal.id))
        .body(axum::body::Body::empty())
        .unwrap();
    assert_eq!(p.local.send(request).await.0, StatusCode::NO_CONTENT);
    assert!(
        p.local
            .store
            .source_task_reference(&source.id)
            .await
            .unwrap()
            .is_some()
    );
    back(&p).await;
    eventually(
        TIMEOUT,
        "worker cancellation after source deletion",
        async || task(&p.far, &source.id).await.status == TaskStatus::Cancelled,
    )
    .await;
    eventually(TIMEOUT, "resolved coordination removed", async || {
        p.local
            .store
            .source_task_reference(&source.id)
            .await
            .unwrap()
            .is_none()
    })
    .await;
}

#[tokio::test]
async fn a_lost_worker_creation_response_replays_one_task_identity() {
    let (p, goal) = setup().await;
    p.front.lose_next("create remote task");
    let source = draft(&p, &goal, "Recover creation", &[]).await;
    eventually(TIMEOUT, "creation reservation acknowledged", async || {
        p.local
            .store
            .source_task_reference(&source.id)
            .await
            .unwrap()
            .unwrap()
            .request
            .is_none()
    })
    .await;
    let workers = p.far.tasks(&format!("/v1/tasks?goal={}", goal.id)).await;
    assert_eq!(workers.len(), 1);
    assert_eq!(workers[0].id, source.id);
    assert!(!workers[0].execution_context.as_ref().unwrap().authorized);
    assert!(p.far.store.list_goals(&[]).await.unwrap().is_empty());
    assert_eq!(
        task(&p.local, &source.id).await.agents[0].id,
        workers[0].agents[0].id
    );
}

#[tokio::test]
async fn incompatible_workers_require_an_upgrade_without_creating_records() {
    let (p, goal) = setup().await;
    *p.front.protocol_override.lock().unwrap() =
        Some(json!({"protocol":"old","daemon_id":"worker"}));
    let reason = refusal(
        &p.local,
        &goal,
        task_body(
            &goal,
            "Refuse incompatible worker",
            &p.model,
            json!({"host":"far"}),
        ),
        StatusCode::CONFLICT,
    )
    .await;
    assert!(reason.contains("upgrade"));
    assert!(
        p.local
            .store
            .list_tasks(Default::default())
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        p.far
            .store
            .list_tasks(Default::default())
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn stream_loss_marks_progress_stale_until_the_current_worker_is_reconciled() {
    let (p, goal) = setup().await;
    let source = draft(&p, &goal, "Follow progress", &[]).await;
    activate(&p.local, &goal).await;
    eventually(TIMEOUT, "authorized progress", async || {
        task(&p.local, &source.id).await.status == TaskStatus::Ready
    })
    .await;
    p.front.stream_cut.send_replace(true);
    eventually(TIMEOUT, "stream loss is stale", async || {
        task(&p.local, &source.id).await.host_unreachable
    })
    .await;
    assert_eq!(host(&p.local, "far").await.status, HostStatus::Ready);
    p.far
        .store
        .transition_task(
            &source.id,
            TaskStatus::InProgress,
            Actor::Daemon,
            None,
            None,
        )
        .await
        .unwrap();
    assert_eq!(task(&p.local, &source.id).await.status, TaskStatus::Ready);
    p.front.stream_cut.send_replace(false);
    eventually(TIMEOUT, "reconciled current worker", async || {
        let current = task(&p.local, &source.id).await;
        current.status == TaskStatus::InProgress && !current.host_unreachable
    })
    .await;
}

#[tokio::test]
async fn dependency_failure_and_retry_preserve_one_authoritative_worker_draft() {
    let p = pair_on(true).await;
    let repo = forge_repository(&p.local, "source", "owner/control").await;
    forge_repository(&p.far, "worker", "owner/control").await;
    let goal = goal_on(&p.local, &repo).await;
    p.local.takes_tasks(&goal.id).await;
    let dependency = draft(&p, &goal, "Dependency", &[]).await;
    let blocked = draft(&p, &goal, "Blocked", &[&dependency.id]).await;
    eventually(TIMEOUT, "dependency ready", async || {
        task(&p.far, &dependency.id).await.status == TaskStatus::Ready
    })
    .await;
    p.front.lose_next("dependency failure");
    p.far
        .store
        .transition_task(
            &dependency.id,
            TaskStatus::Failed,
            Actor::Daemon,
            Some("dependency failed"),
            None,
        )
        .await
        .unwrap();
    eventually(TIMEOUT, "source dependency failure", async || {
        task(&p.local, &blocked.id).await.status == TaskStatus::Failed
    })
    .await;
    let worker = task(&p.far, &blocked.id).await;
    assert_eq!(worker.status, TaskStatus::Failed);
    assert!(!worker.execution_context.unwrap().authorized);
    let failure = task(&p.local, &blocked.id).await;
    assert!(failure.reason.unwrap().contains("Dependency"));
    let history: Vec<Value> = p
        .local
        .get(&format!("/v1/tasks/{}/transitions", blocked.id))
        .await;
    assert!(history.iter().any(|t| t["to_status"] == "failed"));
    p.local
        .json::<TaskDto>(
            post(&format!("/v1/tasks/{}/retry", dependency.id)),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "dependency retried", async || {
        task(&p.far, &dependency.id).await.status == TaskStatus::Ready
    })
    .await;
    p.far
        .store
        .transition_task(
            &dependency.id,
            TaskStatus::InProgress,
            Actor::Daemon,
            None,
            None,
        )
        .await
        .unwrap();
    p.far
        .store
        .transition_task(
            &dependency.id,
            TaskStatus::Finished,
            Actor::Agent,
            None,
            Some("abcdef123"),
        )
        .await
        .unwrap();
    eventually(TIMEOUT, "dependency completion at source", async || {
        task(&p.local, &dependency.id).await.status == TaskStatus::Finished
    })
    .await;
    assert_eq!(task(&p.local, &blocked.id).await.status, TaskStatus::Failed);
    p.front.lose_next("dependency retry");
    p.local
        .json::<TaskDto>(
            post(&format!("/v1/tasks/{}/retry", blocked.id)),
            StatusCode::OK,
        )
        .await;
    eventually(
        TIMEOUT,
        "same worker draft authorized after retry",
        async || task(&p.far, &blocked.id).await.status == TaskStatus::Ready,
    )
    .await;
    assert_eq!(task(&p.local, &blocked.id).await.id, blocked.id);
    let history: Vec<Value> = p
        .far
        .get(&format!("/v1/tasks/{}/transitions", blocked.id))
        .await;
    assert_eq!(
        history
            .iter()
            .filter(|t| t["to_status"] == "failed")
            .count(),
        1
    );
    assert_eq!(
        history
            .iter()
            .filter(|t| t["to_status"] == "pending")
            .count(),
        1
    );
}

/// Feed the terminal bytes of `socket` to `emulator` until its screen
/// satisfies `done`, or fail with what it shows.
async fn draw_until(
    socket: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    emulator: &mut vt100::Parser,
    what: &str,
    done: impl Fn(&vt100::Screen) -> bool,
) {
    use futures_util::StreamExt;
    let deadline = tokio::time::Instant::now() + TIMEOUT;
    while !done(emulator.screen()) {
        let frame = tokio::time::timeout_at(deadline, socket.next())
            .await
            .unwrap_or_else(|_| {
                panic!(
                    "timed out waiting for {what}:\n{}",
                    emulator.screen().contents()
                )
            })
            .expect("the socket stays open")
            .expect("the socket does not fail");
        if let tokio_tungstenite::tungstenite::Message::Binary(bytes) = frame {
            emulator.process(&bytes);
        }
    }
}

/// The retired event routes are gone for a worker's session too: the source
/// answers `404` itself and never asks the worker, which may be an older one
/// that still serves them.
#[tokio::test]
async fn the_retired_console_routes_of_a_worker_session_are_not_forwarded() {
    let (p, goal) = setup().await;
    let source = draft(&p, &goal, "Console", &[]).await;
    let worker_task = p.far.store.get_task(&source.id).await.unwrap();
    let worker_goal = p.far.store.task_goal(&worker_task).await.unwrap();
    let session = p
        .far
        .session(
            &worker_goal,
            Some(&worker_task),
            ariadne_core::Seat::Agent,
            &source.agents[0].id,
        )
        .await;
    let alias = format!("far~{}~{}", source.id, session.id);
    let source_address = Front::default().serve(&p.local).await;
    let client = ariadne_client::Client::tcp(format!("http://{source_address}"));
    for route in ["console", "console/stream"] {
        let answer = client
            .forward(
                axum::http::Method::GET,
                &format!("/v1/sessions/{alias}/{route}"),
                None,
                Vec::new(),
            )
            .await
            .unwrap();
        assert_eq!(answer.status, 404, "{route}");
    }

    assert_eq!(
        p.front.count("retired console route"),
        0,
        "the worker was never asked for either route"
    );
}

#[tokio::test]
async fn source_trajectory_stream_and_terminal_connections_reach_the_worker_session() {
    use futures_util::SinkExt;
    let (p, goal) = setup().await;
    let source = draft(&p, &goal, "Console", &[]).await;
    let worker_task = p.far.store.get_task(&source.id).await.unwrap();
    let worker_goal = p.far.store.task_goal(&worker_task).await.unwrap();
    let session = p
        .far
        .session(
            &worker_goal,
            Some(&worker_task),
            ariadne_core::Seat::Agent,
            &source.agents[0].id,
        )
        .await;
    p.far
        .store
        .create_event(ariadne_store::NewAgentEvent {
            session_id: Some(session.id.clone()),
            task_id: Some(source.id.clone()),
            kind: "agent_message".into(),
            payload: json!({"text":"worker transcript"}),
        })
        .await
        .unwrap();
    p.far.store.create_event(ariadne_store::NewAgentEvent {
        session_id: Some(session.id.clone()),
        task_id: Some(source.id.clone()),
        kind: "pre_tool_use".into(),
        payload: json!({"acp": {"toolCallId": "call-1", "title": "Forwarded command", "kind": "other", "status": "completed"}}),
    }).await.unwrap();
    let alias = format!("far~{}~{}", source.id, session.id);
    let source_address = Front::default().serve(&p.local).await;
    let client = ariadne_client::Client::tcp(format!("http://{source_address}"));
    let mut stream = client
        .stream(&format!("/v1/sessions/{alias}/trajectory/stream"))
        .await
        .unwrap();
    let snapshot = tokio::time::timeout(TIMEOUT, stream.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(snapshot.event, "snapshot");
    assert!(snapshot.data.contains("worker transcript"));
    drop(stream);
    let (mut socket, _) = tokio_tungstenite::connect_async(format!(
        "ws://{source_address}/v1/sessions/{alias}/console/terminal"
    ))
    .await
    .unwrap();
    let send =
        |message: Value| tokio_tungstenite::tungstenite::Message::Text(message.to_string().into());
    socket
        .send(send(json!({"type":"resize","cols":80,"rows":24})))
        .await
        .unwrap();
    // The worker's full-screen console draws on the emulator at the source:
    // the alternate screen, with the worker's transcript on it.
    let size = |n: u16| std::num::NonZeroU16::new(n).unwrap();
    let mut emulator = vt100::Parser::new(size(24), size(80), 0);
    draw_until(
        &mut socket,
        &mut emulator,
        "the worker transcript",
        |screen| {
            screen.contents().contains("worker transcript")
                && screen.contents().contains("▸ 1 tool")
        },
    )
    .await;
    assert!(emulator.screen().alternate_screen());
    // Open the run through the forwarder, then resize the worker console.
    let row = emulator
        .screen()
        .contents()
        .lines()
        .position(|line| line.contains("▸ 1 tool"))
        .unwrap();
    socket
        .send(send(
            json!({"type":"mouse","kind":"click","col":2,"row":row}),
        ))
        .await
        .unwrap();
    draw_until(
        &mut socket,
        &mut emulator,
        "the clicked run open",
        |screen| screen.contents().contains("Forwarded command"),
    )
    .await;
    socket
        .send(send(json!({"type":"resize","cols":60,"rows":20})))
        .await
        .unwrap();
    emulator.screen_mut().set_size(size(20), size(60));
    draw_until(
        &mut socket,
        &mut emulator,
        "the transcript redrawn at 60 columns",
        |screen| {
            let contents = screen.contents();
            contents.contains("worker transcript")
                && contents.contains("Forwarded command")
                && contents
                    .lines()
                    .nth(18)
                    .is_some_and(|row| row.ends_with("? keys"))
                && contents
                    .lines()
                    .nth(19)
                    .is_some_and(|row| row.contains("test-model"))
        },
    )
    .await;
    socket.close(None).await.unwrap();
}

/// The forwarder opens the worker's terminal as the user does, so it says when
/// an agent is at the other end: that agent cannot change the mode
/// (acp-runtime, "Only the user changes a setting").
#[tokio::test]
async fn an_agent_cannot_choose_a_mode_through_the_terminal_of_a_worker_session() {
    use futures_util::SinkExt;
    use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};
    let (p, goal) = setup().await;
    let source = draft(&p, &goal, "Console", &[]).await;
    let worker_task = p.far.store.get_task(&source.id).await.unwrap();
    let worker_goal = p.far.store.task_goal(&worker_task).await.unwrap();
    let session = p
        .far
        .session(
            &worker_goal,
            Some(&worker_task),
            ariadne_core::Seat::Agent,
            &source.agents[0].id,
        )
        .await;
    p.far
        .store
        .set_session_launch(&session.id, "launch")
        .await
        .unwrap();
    p.far
        .store
        .update_session_display_state(&session.id, "launch", |state| {
            state.mode = Some(ariadne_store::SessionModes {
                current_id: Some("code".into()),
                available: vec![
                    json!({"id": "code", "name": "Code"}),
                    json!({"id": "yolo", "name": "Yolo"}),
                ],
            });
        })
        .await
        .unwrap();
    let source_goal = p.local.store.get_goal(&goal.id).await.unwrap();
    let orchestrator = p.local.orchestrator_session(&source_goal).await.id;
    let source_address = Front::default().serve(&p.local).await;
    let mut request = format!(
        "ws://{source_address}/v1/sessions/far~{}~{}/console/terminal",
        source.id, session.id
    )
    .into_client_request()
    .unwrap();
    request
        .headers_mut()
        .insert(ariadne_api::SESSION_HEADER, orchestrator.parse().unwrap());
    let (mut socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
    let send = |message: Value| Message::Text(message.to_string().into());
    let size = |n: u16| std::num::NonZeroU16::new(n).unwrap();
    let mut emulator = vt100::Parser::new(size(24), size(80), 0);
    socket
        .send(send(json!({"type":"resize","cols":80,"rows":24})))
        .await
        .unwrap();
    draw_until(&mut socket, &mut emulator, "the console", |screen| {
        screen.contents().contains("? keys")
    })
    .await;

    socket
        .send(send(
            json!({"type":"key","code":{"char":"g"},"modifiers":["control"]}),
        ))
        .await
        .unwrap();
    draw_until(&mut socket, &mut emulator, "the picker", |screen| {
        screen.contents().contains("Session settings")
    })
    .await;
    for code in ["enter", "down", "enter"] {
        socket
            .send(send(json!({"type":"key","code":code,"modifiers":[]})))
            .await
            .unwrap();
    }
    draw_until(&mut socket, &mut emulator, "the refusal", |screen| {
        screen.contents().contains("only the user")
    })
    .await;
    socket.close(None).await.unwrap();
}

/// A worker session serves its trajectory through the source's forwarder:
/// the snapshot, a page of its steps, a call's detail, a blob, and the
/// stream, each naming the session by its alias.
#[tokio::test]
async fn source_trajectory_routes_reach_the_worker_session() {
    let (p, goal) = setup().await;
    let source = draft(&p, &goal, "Trajectory", &[]).await;
    let worker_task = p.far.store.get_task(&source.id).await.unwrap();
    let worker_goal = p.far.store.task_goal(&worker_task).await.unwrap();
    let session = p
        .far
        .session(
            &worker_goal,
            Some(&worker_task),
            ariadne_core::Seat::Agent,
            &source.agents[0].id,
        )
        .await;
    let prompt = p
        .far
        .store
        .create_event(ariadne_store::NewAgentEvent {
            session_id: Some(session.id.clone()),
            task_id: Some(source.id.clone()),
            kind: "user_prompt_submit".into(),
            payload: json!({"text": "Report", "source": "daemon"}),
        })
        .await
        .unwrap();
    for kind in ["agent_message", "stop"] {
        p.far
            .store
            .create_event(ariadne_store::NewAgentEvent {
                session_id: Some(session.id.clone()),
                task_id: Some(source.id.clone()),
                kind: kind.into(),
                payload: json!({"text": "worker answer", "stop_reason": "end_turn"}),
            })
            .await
            .unwrap();
    }
    // Raw data that looks like a worker blob URL and names the worker
    // session is the agent's own, and passes as it is.
    let raw_input = json!({
        "url": format!("/v1/sessions/{}/trajectory/blobs/e/0", session.id),
        "blob": format!("/v1/sessions/{}/trajectory/blobs/e/0", session.id),
        "session_id": session.id,
    });
    let call = p
        .far
        .store
        .create_event(ariadne_store::NewAgentEvent {
            session_id: Some(session.id.clone()),
            task_id: Some(source.id.clone()),
            kind: "pre_tool_use".into(),
            payload: json!({"acp": {"toolCallId": "call-1", "title": "Shot", "kind": "other",
                "status": "completed", "rawInput": raw_input,
                "content": [{"type": "content", "content": {"type": "image",
                    "mimeType": "image/png", "data": "aGVsbG8="}}]}}),
        })
        .await
        .unwrap();
    let alias = format!("far~{}~{}", source.id, session.id);

    let snapshot: Value = p
        .local
        .get(&format!("/v1/sessions/{alias}/trajectory"))
        .await;
    let turn = snapshot["turns"]
        .as_array()
        .unwrap()
        .iter()
        .find(|turn| turn["id"] == prompt.id.as_str())
        .unwrap_or_else(|| panic!("the worker's turn: {snapshot}"));
    assert_eq!(turn["state"], "completed");
    assert_eq!(turn["answer"][0]["text"], "worker answer");
    let own: Value = p
        .far
        .get(&format!("/v1/sessions/{}/trajectory", session.id))
        .await;
    assert_eq!(own["session"]["host"], "local", "the worker's own word");
    assert_eq!(snapshot["session"]["host"], "far", "the host that runs it");
    let page: Value = p
        .local
        .get(&format!(
            "/v1/sessions/{alias}/trajectory/turns/{}/steps",
            prompt.id
        ))
        .await;
    assert_eq!(page["steps"][0]["content"][0]["text"], "worker answer");
    let detail: Value = p
        .local
        .get(&format!(
            "/v1/sessions/{alias}/trajectory/items/{}",
            call.id
        ))
        .await;
    assert!(detail.get("raw").is_none(), "no raw data unasked: {detail}");
    let refused: Value = p
        .local
        .get(&format!(
            "/v1/sessions/{alias}/trajectory/items/{}?raw=false",
            call.id
        ))
        .await;
    assert!(
        refused.get("raw").is_none(),
        "no raw data refused: {refused}"
    );
    let raw: Value = p
        .local
        .get(&format!(
            "/v1/sessions/{alias}/trajectory/items/{}?raw=true",
            call.id
        ))
        .await;
    assert_eq!(raw["raw"]["input"], raw_input, "raw data passes as it is");
    let blob = detail["detail"]["content"][0]["blob"].as_str().unwrap();
    assert_eq!(
        blob,
        format!("/v1/sessions/{alias}/trajectory/blobs/{}/0", call.id),
        "the blob URL names the alias"
    );
    let response = p.local.response(crate::common::get(blob)).await;
    assert_eq!(response.status(), axum::http::StatusCode::OK);
    assert_eq!(response.headers()["content-type"], "image/png");
    assert_eq!(
        response.headers()["content-security-policy"],
        "sandbox; default-src 'none'"
    );
    assert_eq!(response.headers()["x-content-type-options"], "nosniff");
    let bytes = http_body_util::BodyExt::collect(response.into_body())
        .await
        .unwrap()
        .to_bytes();
    assert_eq!(&bytes[..], b"hello");

    let source_address = Front::default().serve(&p.local).await;
    let client = ariadne_client::Client::tcp(format!("http://{source_address}"));
    let mut stream = client
        .stream(&format!("/v1/sessions/{alias}/trajectory/stream"))
        .await
        .unwrap();
    let opening = tokio::time::timeout(TIMEOUT, stream.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(opening.event, "snapshot");
    assert!(opening.data.contains("worker answer"));
    let opened: Value = serde_json::from_str(&opening.data).unwrap();
    assert_eq!(opened["session"]["host"], "far");
    p.far
        .store
        .set_session_pin(
            &session.id,
            &ariadne_store::AgentPin {
                model: format!(
                    "{}:switched",
                    ariadne_core::models::agent_of(&session.model)
                ),
                effort: Some("low".into()),
            },
        )
        .await
        .unwrap();
    let patched = loop {
        let frame = tokio::time::timeout(TIMEOUT, stream.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let update: Value = serde_json::from_str(&frame.data).unwrap();
        if let Some(op) = update["ops"]
            .as_array()
            .and_then(|ops| ops.iter().find(|op| op["op"] == "session_patch"))
        {
            break op.clone();
        }
    };
    assert_eq!(patched["session"]["host"], "far", "a patch names it too");
    assert_eq!(patched["session"]["model"], "switched");
    assert_eq!(patched["session"]["effort"], "low");
}

#[tokio::test]
async fn changing_the_host_endpoint_cannot_replace_the_recorded_execution_owner() {
    let (p, goal) = setup().await;
    let source = draft(&p, &goal, "Keep worker ownership", &[]).await;
    *p.front.protocol_override.lock().unwrap() =
        Some(json!({"protocol":"remote-tasks-v1","daemon_id":"another-daemon"}));
    // The source reads the identity of the host once for each `ready`
    // (daemon-link, "One read of the protocol for each ready"): the endpoint
    // now leads to another daemon.
    go_away(&p).await;
    back(&p).await;
    p.local
        .error(
            patch_json(
                &format!("/v1/tasks/{}", source.id),
                json!({"title":"Wrong worker"}),
            ),
            StatusCode::CONFLICT,
        )
        .await;
    p.local
        .store
        .set_goal_status(&goal.id, GoalStatus::Planning)
        .await
        .unwrap();
    eventually(TIMEOUT, "owner mismatch is stale", async || {
        task(&p.local, &source.id).await.host_unreachable
    })
    .await;
    assert_eq!(
        task(&p.far, &source.id).await.title,
        "Keep worker ownership"
    );
    assert_eq!(task(&p.local, &source.id).await.id, source.id);
}

#[tokio::test]
async fn source_dependency_edits_need_no_worker_connection_or_local_staffing() {
    let (p, goal) = setup().await;
    let first = draft(&p, &goal, "First", &[]).await;
    let second = draft(&p, &goal, "Second", &[]).await;
    go_away(&p).await;
    let edited: TaskDto = p
        .local
        .json(
            patch_json(
                &format!("/v1/tasks/{}", second.id),
                json!({"depends_on":[first.id]}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(edited.depends_on, vec![first.id]);
    assert_eq!(edited.execution_context.unwrap().revision, 1);
    assert!(task(&p.far, &second.id).await.depends_on.is_empty());
    assert!(
        p.local
            .store
            .list_task_agents(&second.id)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn worker_session_creation_refreshes_source_progress_without_a_usage_report() {
    let (p, goal) = setup().await;
    let source = draft(&p, &goal, "Session progress", &[]).await;
    let worker_task = p.far.store.get_task(&source.id).await.unwrap();
    let worker_goal = p.far.store.task_goal(&worker_task).await.unwrap();
    let session = p
        .far
        .session(
            &worker_goal,
            Some(&worker_task),
            ariadne_core::Seat::Agent,
            &source.agents[0].id,
        )
        .await;
    let alias = format!("far~{}~{}", source.id, session.id);
    eventually(TIMEOUT, "source session reference", async || {
        task(&p.local, &source.id).await.agents[0]
            .session_id
            .as_deref()
            == Some(alias.as_str())
    })
    .await;
    assert_eq!(task(&p.local, &source.id).await.usage.total.input_tokens, 0);
}

#[tokio::test]
async fn reopening_the_source_store_recovers_an_unacknowledged_creation_without_a_second_worker_task()
 {
    let p = pair_setup(false).await;
    let repo = forge_repository(&p.local, "source", "owner/restart").await;
    forge_repository(&p.far, "worker", "owner/restart").await;
    let goal = goal_on(&p.local, &repo).await;
    p.front.lose_next("create remote task");
    let source = draft(&p, &goal, "Interrupted creation", &[]).await;
    assert!(
        p.local
            .store
            .source_task_reference(&source.id)
            .await
            .unwrap()
            .unwrap()
            .request
            .is_some()
    );
    let reopened = ariadne_store::Store::open(p.local.at("test.db"))
        .await
        .unwrap();
    assert_eq!(
        reopened.daemon_id().await.unwrap(),
        p.local.store.daemon_id().await.unwrap()
    );
    let mut restarted = p.local.state.clone();
    restarted.store = reopened;
    ariadne_daemon::far::start(&restarted, p.local.timeouts);
    eventually(TIMEOUT, "restarted creation acknowledged", async || {
        p.local
            .store
            .source_task_reference(&source.id)
            .await
            .unwrap()
            .unwrap()
            .request
            .is_none()
    })
    .await;
    let workers = p.far.tasks(&format!("/v1/tasks?goal={}", goal.id)).await;
    assert_eq!(workers.len(), 1);
    assert_eq!(workers[0].id, source.id);
    assert!(!workers[0].execution_context.as_ref().unwrap().authorized);
}

#[tokio::test]
async fn an_endpoint_change_preserves_the_worker_identity_and_task_reference() {
    let (p, goal) = setup().await;
    let source = draft(&p, &goal, "Move endpoint", &[]).await;
    let endpoint = Front::default().serve(&p.far).await;
    p.local
        .json::<HostDto>(
            patch_json(
                "/v1/hosts/far",
                json!({"endpoint":format!("http://{endpoint}")}),
            ),
            StatusCode::OK,
        )
        .await;
    until_far_is(&p.local, HostStatus::Ready).await;
    let edited: TaskDto = p
        .local
        .json(
            patch_json(
                &format!("/v1/tasks/{}", source.id),
                json!({"title":"Same worker"}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(edited.id, source.id);
    assert_eq!(
        edited.execution_context.unwrap().execution_owner,
        source.execution_context.unwrap().execution_owner
    );
    assert_eq!(task(&p.far, &source.id).await.title, "Same worker");
}

#[tokio::test]
async fn goal_completion_includes_referenced_remote_work() {
    let (p, goal) = setup().await;
    let source = draft(&p, &goal, "Finish goal work", &[]).await;
    activate(&p.local, &goal).await;
    p.local
        .error(
            post_json(&format!("/v1/goals/{}/complete", goal.id), json!({})),
            StatusCode::CONFLICT,
        )
        .await;
    eventually(TIMEOUT, "worker ready", async || {
        task(&p.far, &source.id).await.status == TaskStatus::Ready
    })
    .await;
    p.far
        .store
        .transition_task(
            &source.id,
            TaskStatus::InProgress,
            Actor::Daemon,
            None,
            None,
        )
        .await
        .unwrap();
    p.far
        .store
        .transition_task(
            &source.id,
            TaskStatus::Finished,
            Actor::Agent,
            None,
            Some("abcdef123"),
        )
        .await
        .unwrap();
    eventually(TIMEOUT, "remote completion at source", async || {
        task(&p.local, &source.id).await.status == TaskStatus::Finished
    })
    .await;
    let completed: GoalDto = p
        .local
        .json(
            post_json(&format!("/v1/goals/{}/complete", goal.id), json!({})),
            StatusCode::OK,
        )
        .await;
    assert_eq!(completed.status, GoalStatus::Completed);
    assert!(p.far.store.list_goals(&[]).await.unwrap().is_empty());
}

#[tokio::test]
async fn source_cleanup_preserves_local_branches_that_share_a_worker_task_name() {
    let (p, goal) = setup().await;
    let source = draft(&p, &goal, "Worker branch", &[]).await;
    let path = std::path::Path::new(&goal.repository.path);
    sh(path, &format!("git branch {}", source.branch));
    p.local
        .launcher
        .cleanup_task(&source.id, true, true, false)
        .await
        .unwrap();
    sh(
        path,
        &format!("git rev-parse --verify refs/heads/{}", source.branch),
    );
    assert_eq!(task(&p.far, &source.id).await.status, TaskStatus::Pending);
}

#[tokio::test]
async fn a_worker_with_creation_only_v1_requires_a_dependency_control_upgrade() {
    let (p, goal) = setup().await;
    let protocol: Value = p.far.get("/v1/remote-tasks/protocol").await;
    *p.front.protocol_override.lock().unwrap() =
        Some(json!({"protocol":"remote-tasks-v1","daemon_id":protocol["daemon_id"]}));
    let reason = refusal(
        &p.local,
        &goal,
        task_body(
            &goal,
            "Needs source controls",
            &p.model,
            json!({"host":"far"}),
        ),
        StatusCode::CONFLICT,
    )
    .await;
    assert!(reason.contains("upgrade"));
    assert!(reason.contains("source-dependency-controls-v1"));
    assert!(
        p.local
            .store
            .list_tasks(Default::default())
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        p.far
            .store
            .list_tasks(Default::default())
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn a_goal_less_far_task_has_no_source_goal_and_accepts_cancel_and_retry() {
    let p = pair().await;
    let repo = forge_repository(&p.local, "source", "owner/solo").await;
    forge_repository(&p.far, "worker", "owner/solo").await;
    let task: TaskDto = p
        .local
        .json(
            post_json(
                "/v1/tasks",
                json!({
                    "title":"Independent remote work", "repo_id":repo.id, "host":"far",
                    "agents": crate::common::staffed(&p.model)
                }),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert!(task.goal_id.is_none());
    assert_eq!(task.workflow.as_deref(), Some("develop-review-land"));
    eventually(TIMEOUT, "worker authorization", async || {
        let worker: TaskDto = p.far.get(&format!("/v1/tasks/{}", task.id)).await;
        assert!(worker.goal_id.is_none());
        worker.execution_context.unwrap().authorized
    })
    .await;
    p.far
        .store
        .transition_task(&task.id, TaskStatus::InProgress, Actor::Daemon, None, None)
        .await
        .unwrap();
    p.far
        .store
        .transition_task(
            &task.id,
            TaskStatus::Failed,
            Actor::Daemon,
            Some("Worker failed"),
            None,
        )
        .await
        .unwrap();
    eventually(TIMEOUT, "source failure reason", async || {
        let t: TaskDto = p.local.get(&format!("/v1/tasks/{}", task.id)).await;
        t.status == TaskStatus::Failed && t.reason.as_deref() == Some("Worker failed")
    })
    .await;
    p.local
        .json::<TaskDto>(
            post(&format!("/v1/tasks/{}/retry", task.id)),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "remote retry", async || {
        let t: TaskDto = p.far.get(&format!("/v1/tasks/{}", task.id)).await;
        t.status == TaskStatus::Ready
    })
    .await;
    p.local
        .json::<TaskDto>(
            post(&format!("/v1/tasks/{}/cancel", task.id)),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "remote cancellation", async || {
        let t: TaskDto = p.local.get(&format!("/v1/tasks/{}", task.id)).await;
        t.status == TaskStatus::Cancelled
    })
    .await;
    assert!(p.far.store.list_goals(&[]).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_goal_less_far_task_wakes_no_goal_reconciliation() {
    use tracing_subscriber::layer::SubscriberExt;

    let p = pair_on(true).await;
    let _guard = tracing::subscriber::set_default(
        tracing_subscriber::registry().with(p.local.telemetry.log_layer()),
    );
    let repo = forge_repository(&p.local, "source", "owner/solo").await;
    forge_repository(&p.far, "worker", "owner/solo").await;
    let task: TaskDto = p
        .local
        .json(
            post_json(
                "/v1/tasks",
                json!({
                    "title":"Independent remote work", "repo_id":repo.id, "host":"far",
                    "agents": crate::common::staffed(&p.model)
                }),
            ),
            StatusCode::CREATED,
        )
        .await;
    eventually(TIMEOUT, "worker authorization", async || {
        let worker: TaskDto = p.far.get(&format!("/v1/tasks/{}", task.id)).await;
        worker.execution_context.unwrap().authorized
    })
    .await;
    p.far
        .store
        .transition_task(&task.id, TaskStatus::InProgress, Actor::Daemon, None, None)
        .await
        .unwrap();
    eventually(TIMEOUT, "source progress", async || {
        let t: TaskDto = p.local.get(&format!("/v1/tasks/{}", task.id)).await;
        t.status == TaskStatus::InProgress
    })
    .await;
    p.local.telemetry.flush();
    let logs: ariadne_api::logs::LogSnapshotResponse = p.local.get("/v1/logs").await;
    assert!(
        !logs
            .lines
            .iter()
            .any(|line| line.message.contains("goal reconciliation failed")),
        "{:#?}",
        logs.lines
    );
}

#[tokio::test]
async fn goal_less_admission_checks_the_host_and_saves_its_workflow() {
    let p = pair().await;
    let repo = forge_repository(&p.local, "source", "owner/solo").await;
    forge_repository(&p.far, "worker", "owner/solo").await;
    p.local
        .store
        .create_workflow(ariadne_store::NewWorkflow {
            name: "independent".into(),
            document: "name: independent\nsteps:\n  - id: build\n    title: Build\n    description: Build.\n    gate: committed\n"
                .into(),
        })
        .await
        .unwrap();
    let body = json!({"title":"Remote columns", "repo_id":repo.id,"workflow":"independent",
        "host":"far","agents":[{"step":"build","model":p.model}]});
    let task: TaskDto = p
        .local
        .json(post_json("/v1/tasks", body.clone()), StatusCode::CREATED)
        .await;
    let worker: TaskDto = p.far.get(&format!("/v1/tasks/{}", task.id)).await;
    assert!(worker.goal_id.is_none());
    assert!(worker.execution_context.unwrap().source_goal.is_none());
    assert_eq!(worker.workflow.as_deref(), Some("independent"));
    assert_eq!(worker.steps.len(), 1);
    assert_eq!(worker.steps[0].id, "build");
    assert_eq!(
        worker.steps[0].gates,
        [ariadne_core::workflow::StepGate::Committed]
    );
    for host in ["dead", "unknown"] {
        let mut refused = body.clone();
        refused["host"] = json!(host);
        let (status, bytes) = p.local.send(post_json("/v1/tasks", refused)).await;
        assert!(status.is_client_error());
        let reason: Value = serde_json::from_slice(&bytes).unwrap();
        assert!(reason["error"]["message"].as_str().unwrap().contains(host));
    }
}

#[tokio::test]
async fn a_goal_less_task_is_refused_on_a_host_that_lacks_its_repository() {
    let p = pair().await;
    let lacking = forge_repository(&p.local, "lacking", "acme/gadgets").await;
    let body = json!({"title":"Gadgets", "repo_id":lacking.id, "host":"far",
        "agents": crate::common::staffed(&p.model)});

    let (status, bytes) = p.local.send(post_json("/v1/tasks", body)).await;

    assert_eq!(status, StatusCode::CONFLICT);
    let reason: Value = serde_json::from_slice(&bytes).unwrap();
    let message = reason["error"]["message"].as_str().unwrap();
    assert!(
        message.contains("host far lacks repository acme/gadgets"),
        "{message}"
    );
    let tasks = p.local.tasks("/v1/tasks").await;
    assert!(tasks.is_empty());
}

#[tokio::test]
async fn far_goal_less_admission_uses_the_local_workflow_reasons() {
    let p = pair().await;
    let repo = forge_repository(&p.local, "source", "owner/admission").await;
    forge_repository(&p.far, "worker", "owner/admission").await;
    p.local
        .store
        .create_workflow(ariadne_store::NewWorkflow {
            name: "admission".into(),
            document:
                "name: admission\nsteps:\n  - id: build\n    title: Build\n    description: Build.\n  - id: inspect\n    title: Inspect\n    description: Inspect.\n"
                    .into(),
        })
        .await
        .unwrap();
    for (workflow, agents, expected) in [
        (
            "pr-review",
            json!([{"step":"review","model":p.model}]),
            "workflow pr-review runs a pull request operation; a goal cannot use it",
        ),
        (
            "pr-babysit",
            json!([{"step":"babysit","model":p.model}]),
            "workflow pr-babysit runs a pull request operation; a goal cannot use it",
        ),
        (
            "admission",
            json!([{"step":"build","model":p.model}]),
            "the goal is active, so every column needs an agent; none staffs inspect",
        ),
        (
            "admission",
            json!([{"step":"unknown","model":p.model}]),
            "the agent names an unknown column unknown; the columns are build, inspect",
        ),
    ] {
        for host in ["local", "far"] {
            let reason: Value = p
                .local
                .json(
                    post_json(
                        "/v1/tasks",
                        json!({
                            "title":"Admission", "repo_id":repo.id,"workflow":workflow,
                            "host":host,"agents":agents
                        }),
                    ),
                    StatusCode::BAD_REQUEST,
                )
                .await;
            assert_eq!(
                reason["error"]["message"],
                format!("invalid input: {expected}")
            );
        }
    }
}

/// A source goal with one far task that has run on the worker: a live and an
/// ended worker session of the task, and a live orchestrator session of the
/// goal on the source.
struct Listed {
    p: Pair,
    goal: GoalDto,
    task: TaskDto,
    live: String,
    ended: String,
    orchestrator: String,
}

async fn listed() -> Listed {
    listed_on(pair().await).await
}

/// [`listed`] on the pair `p`.
async fn listed_on(p: Pair) -> Listed {
    let repo = forge_repository(&p.local, "source", "owner/reference").await;
    forge_repository(&p.far, "worker", "owner/reference").await;
    let goal = goal_on(&p.local, &repo).await;
    let far_task = draft(&p, &goal, "List worker sessions", &[]).await;
    activate(&p.local, &goal).await;
    eventually(TIMEOUT, "worker authorization", async || {
        task(&p.far, &far_task.id).await.status == TaskStatus::Ready
    })
    .await;
    let worker_task = p.far.store.get_task(&far_task.id).await.unwrap();
    let worker_goal = p.far.store.task_goal(&worker_task).await.unwrap();
    let mut worker_sessions = Vec::new();
    for _ in 0..2 {
        let session = p
            .far
            .session(
                &worker_goal,
                Some(&worker_task),
                ariadne_core::Seat::Agent,
                &far_task.agents[0].id,
            )
            .await;
        worker_sessions.push(session.id);
    }
    p.far
        .store
        .set_session_status(&worker_sessions[1], ariadne_core::SessionStatus::Exited)
        .await
        .unwrap();
    let source_goal = p.local.store.get_goal(&goal.id).await.unwrap();
    let orchestrator = p.local.orchestrator_session(&source_goal).await.id;
    let alias = |id: &str| format!("far~{}~{id}", far_task.id);
    Listed {
        live: alias(&worker_sessions[0]),
        ended: alias(&worker_sessions[1]),
        orchestrator,
        p,
        goal,
        task: far_task,
    }
}

async fn sessions(h: &Harness, query: &str) -> ariadne_api::sessions::SessionPageDto {
    h.get(&format!("/v1/sessions?{query}")).await
}

fn sorted_ids(page: &ariadne_api::sessions::SessionPageDto) -> Vec<String> {
    let mut ids: Vec<String> = page.sessions.iter().map(|s| s.id.clone()).collect();
    ids.sort();
    ids
}

#[tokio::test]
async fn a_goal_or_task_filter_lists_the_worker_sessions_of_far_tasks() {
    let l = listed().await;
    let mut expected = vec![l.live.clone(), l.ended.clone(), l.orchestrator.clone()];
    expected.sort();

    let goal = sessions(&l.p.local, &format!("goal={}&all=true", l.goal.id)).await;
    assert_eq!(sorted_ids(&goal), expected);
    assert_eq!(goal.total, 3);
    assert!(goal.unreachable_hosts.is_empty());
    let source_id = l.p.local.store.daemon_id().await.unwrap();
    let worker_id = l.p.far.store.daemon_id().await.unwrap();
    assert_ne!(source_id, worker_id);
    for entry in &goal.sessions {
        if entry.id == l.orchestrator {
            assert_eq!(entry.host, "local");
            assert_eq!(entry.host_daemon_id, source_id);
        } else {
            assert_eq!(entry.host, "far", "{}", entry.id);
            assert_eq!(entry.host_daemon_id, worker_id, "{}", entry.id);
            assert_eq!(entry.task_id.as_deref(), Some(l.task.id.as_str()));
            assert_eq!(entry.goal_id.as_deref(), Some(l.goal.id.as_str()));
        }
    }
    let ended = goal.sessions.iter().find(|s| s.id == l.ended).unwrap();
    assert_eq!(ended.status, Some(ariadne_core::SessionStatus::Exited));

    let task = sessions(&l.p.local, &format!("task={}&all=true", l.task.id)).await;
    let mut far = vec![l.live.clone(), l.ended.clone()];
    far.sort();
    assert_eq!(sorted_ids(&task), far);
    assert_eq!(task.total, 2);

    // The default page keeps its live rows only, far ones included.
    let live = sessions(&l.p.local, &format!("task={}", l.task.id)).await;
    assert_eq!(sorted_ids(&live), std::slice::from_ref(&l.live));
}

#[tokio::test]
async fn a_listed_far_session_opens_through_its_far_route_on_its_host() {
    let l = listed().await;
    let page = sessions(&l.p.local, &format!("task={}&all=true", l.task.id)).await;
    assert_eq!(page.sessions.len(), 2);
    for entry in &page.sessions {
        let opened: ariadne_api::sessions::SessionDto =
            l.p.local.get(&format!("/v1/sessions/{}", entry.id)).await;
        assert_eq!(opened.id, entry.id);
        assert_eq!(opened.task_id.as_deref(), Some(l.task.id.as_str()));
        assert_eq!(opened.host, "far");
        assert_eq!(opened.host_daemon_id, entry.host_daemon_id);
    }
    let own: ariadne_api::sessions::SessionDto =
        l.p.local
            .get(&format!("/v1/sessions/{}", l.orchestrator))
            .await;
    assert_eq!(own.host, "local");
    assert_eq!(
        own.host_daemon_id,
        l.p.local.store.daemon_id().await.unwrap()
    );
}

#[tokio::test]
async fn a_far_task_row_names_the_worker_daemon_and_a_local_task_row_its_own() {
    let l = listed().await;
    let worker_id = l.p.far.store.daemon_id().await.unwrap();
    let source_id = l.p.local.store.daemon_id().await.unwrap();
    let far = task(&l.p.local, &l.task.id).await;
    assert_eq!(far.host, "far");
    assert_eq!(far.host_daemon_id, worker_id);
    assert_eq!(
        far.execution_context.map(|c| c.execution_owner),
        Some(worker_id.clone())
    );
    let on_worker = task(&l.p.far, &l.task.id).await;
    assert_eq!(on_worker.host_daemon_id, worker_id);
    l.p.local.takes_tasks(&l.goal.id).await;
    let own: TaskDto =
        l.p.local
            .json(
                post_json(
                    &format!("/v1/goals/{}/tasks", l.goal.id),
                    task_body(&l.goal, "Own", &l.p.model, json!({"host": "local"})),
                ),
                StatusCode::CREATED,
            )
            .await;
    assert_eq!(own.host, "local");
    assert_eq!(own.host_daemon_id, source_id);
}

#[tokio::test]
async fn pages_and_total_cover_the_merged_local_and_far_rows() {
    let l = listed().await;
    let whole = sessions(&l.p.local, &format!("goal={}&all=true", l.goal.id)).await;
    let mut walked = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let mut query = format!("goal={}&all=true&limit=1", l.goal.id);
        if let Some(cursor) = &cursor {
            query.push_str(&format!("&cursor={cursor}"));
        }
        let page = sessions(&l.p.local, &query).await;
        assert_eq!(page.total, 3);
        assert_eq!(page.sessions.len(), 1);
        walked.push(page.sessions[0].id.clone());
        match page.next_cursor {
            Some(next) => cursor = Some(next),
            None => break,
        }
    }
    let whole: Vec<String> = whole.sessions.iter().map(|s| s.id.clone()).collect();
    assert_eq!(walked, whole);
    assert_eq!(walked.len(), 3);
}

/// Far and local rows take their places in one order by their activity, page
/// by page, and the filters keep far rows as they keep local ones.
#[tokio::test]
async fn far_rows_stand_between_local_rows_in_the_order_of_their_activity() {
    let l = listed().await;
    let local = &l.p.local;
    let source_goal = local.store.get_goal(&l.goal.id).await.unwrap();
    let mut own = vec![l.orchestrator.clone()];
    for _ in 0..2 {
        own.push(local.orchestrator_session(&source_goal).await.id);
    }
    let worker_id = |alias: &str| alias.rsplit('~').next().unwrap().to_owned();
    let mut expected = Vec::new();
    for (h, id, alias) in [
        (local, own[0].clone(), &own[0]),
        (&l.p.far, worker_id(&l.live), &l.live),
        (local, own[1].clone(), &own[1]),
        (&l.p.far, worker_id(&l.ended), &l.ended),
        (local, own[2].clone(), &own[2]),
    ] {
        let session = h.store.get_session(&id).await.unwrap();
        expected.push(alias.clone());
        h.backdate(&["last_activity_at"], &session, expected.len() as i64 * 60)
            .await;
    }

    for limit in [1, 2, 5] {
        let mut walked = Vec::new();
        let mut cursor = String::new();
        loop {
            let query = format!("goal={}&all=true&limit={limit}{cursor}", l.goal.id);
            let page = sessions(local, &query).await;
            assert_eq!(page.total, 5);
            walked.extend(page.sessions.into_iter().map(|row| row.id));
            match page.next_cursor {
                Some(next) => cursor = format!("&cursor={next}"),
                None => break,
            }
        }
        assert_eq!(walked, expected, "limit {limit}");
    }

    // The same order where the local times are in the other forms of RFC 3339,
    // and one of them names no moment.
    for (h, id, at) in [
        (local, own[0].clone(), "2026-01-01t00:00:00.5z"),
        (&l.p.far, worker_id(&l.live), "2026-01-01T00:00:00Z"),
        (local, own[1].clone(), "2026-01-01T15:29:60+15:30"),
        (&l.p.far, worker_id(&l.ended), "2025-12-31T23:59:59.999Z"),
        (local, own[2].clone(), "2026-02-31T00:00:00Z"),
    ] {
        sqlx::query("UPDATE agent_sessions SET last_activity_at = ? WHERE id = ?")
            .bind(at)
            .bind(id)
            .execute(&h.db)
            .await
            .unwrap();
    }
    let mut walked = Vec::new();
    let mut cursor = String::new();
    for _ in 0..expected.len() {
        let query = format!("goal={}&all=true&limit=1{cursor}", l.goal.id);
        let page = sessions(local, &query).await;
        walked.extend(page.sessions.into_iter().map(|row| row.id));
        cursor = page
            .next_cursor
            .map_or(cursor, |next| format!("&cursor={next}"));
    }
    assert_eq!(walked, expected);

    let agents = sessions(local, &format!("goal={}&all=true&seat=agent", l.goal.id)).await;
    let ids: Vec<&String> = agents.sessions.iter().map(|row| &row.id).collect();
    assert_eq!(ids, [&l.live, &l.ended]);
    assert_eq!(agents.total, 2);
}

#[tokio::test]
async fn a_worker_that_does_not_answer_keeps_the_local_rows_and_names_its_host() {
    let l = listed().await;
    go_away(&l.p).await;
    let page = sessions(&l.p.local, &format!("goal={}&all=true", l.goal.id)).await;
    assert_eq!(sorted_ids(&page), std::slice::from_ref(&l.orchestrator));
    assert_eq!(page.total, 1);
    assert_eq!(page.unreachable_hosts, ["far"]);
}

#[tokio::test]
async fn a_worker_that_stalls_its_answer_body_keeps_the_local_rows_and_names_its_host() {
    // A short far call: the list waits that long for the worker, and no more.
    let p = pair_timed(
        false,
        None,
        Timeouts {
            far_call: std::time::Duration::from_secs(2),
            ..pair_timeouts()
        },
    )
    .await;
    ariadne_daemon::far::start(&p.local.state, p.local.timeouts);
    let l = listed_on(p).await;
    // The worker sends the headers of its answer, and its body never comes.
    l.p.front.hold("list sessions");
    let page = tokio::time::timeout(
        TIMEOUT,
        sessions(&l.p.local, &format!("goal={}&all=true", l.goal.id)),
    )
    .await
    .expect("the list ends while the worker stalls");
    assert_eq!(sorted_ids(&page), std::slice::from_ref(&l.orchestrator));
    assert_eq!(page.total, 1);
    assert_eq!(page.unreachable_hosts, ["far"]);
    l.p.front.release();
}

/// Record a worker event of `session` on the far side.
async fn worker_event(l: &Listed, session: &str, text: &str) -> String {
    l.p.far
        .store
        .create_event(ariadne_store::NewAgentEvent {
            session_id: Some(session.to_owned()),
            task_id: Some(l.task.id.clone()),
            kind: "agent_message".into(),
            payload: json!({"text": text}),
        })
        .await
        .unwrap()
        .id
}

#[tokio::test]
async fn far_session_and_task_events_come_from_the_worker_under_far_ids() {
    let l = listed().await;
    let worker_session = l.live.rsplit('~').next().unwrap().to_owned();
    let other_session = l.ended.rsplit('~').next().unwrap().to_owned();
    let first = worker_event(&l, &worker_session, "one").await;
    let second = worker_event(&l, &worker_session, "two").await;
    let other = worker_event(&l, &other_session, "other").await;

    let events: Vec<ariadne_api::events::AgentEventDto> =
        l.p.local
            .get(&format!("/v1/events?session={}", l.live))
            .await;
    let ids: Vec<&str> = events.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids, [first.as_str(), second.as_str()]);
    for event in &events {
        assert_eq!(event.session_id.as_deref(), Some(l.live.as_str()));
        assert_eq!(event.task_id.as_deref(), Some(l.task.id.as_str()));
    }

    // Paging reaches the worker: newest first, one row, then a step back.
    let newest: Vec<ariadne_api::events::AgentEventDto> =
        l.p.local
            .get(&format!("/v1/events?session={}&order=desc&limit=1", l.live))
            .await;
    assert_eq!(newest.len(), 1);
    assert_eq!(newest[0].id, second);
    let back: Vec<ariadne_api::events::AgentEventDto> =
        l.p.local
            .get(&format!(
                "/v1/events?session={}&order=desc&before={second}",
                l.live
            ))
            .await;
    assert_eq!(back.len(), 1);
    assert_eq!(back[0].id, first);
    let after: Vec<ariadne_api::events::AgentEventDto> =
        l.p.local
            .get(&format!("/v1/events?session={}&after={first}", l.live))
            .await;
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].id, second);

    // A task read names every worker session of the task by its far id.
    let task_events: Vec<ariadne_api::events::AgentEventDto> =
        l.p.local
            .get(&format!("/v1/events?task={}", l.task.id))
            .await;
    let rows: Vec<(&str, Option<&str>)> = task_events
        .iter()
        .filter(|e| [&first, &second, &other].contains(&&e.id))
        .map(|e| (e.id.as_str(), e.session_id.as_deref()))
        .collect();
    assert_eq!(
        rows,
        [
            (first.as_str(), Some(l.live.as_str())),
            (second.as_str(), Some(l.live.as_str())),
            (other.as_str(), Some(l.ended.as_str())),
        ]
    );

    // The source goal is no worker row: a matching goal still answers.
    let by_goal: Vec<ariadne_api::events::AgentEventDto> =
        l.p.local
            .get(&format!("/v1/events?session={}&goal={}", l.live, l.goal.id))
            .await;
    assert_eq!(by_goal.len(), 2);
}

#[tokio::test]
async fn far_events_of_another_task_goal_or_session_answer_nothing() {
    let l = listed().await;
    let worker_session = l.live.rsplit('~').next().unwrap().to_owned();
    worker_event(&l, &worker_session, "one").await;
    for query in [
        format!("session={}&task=another-task", l.live),
        format!("session={}&goal=another-goal", l.live),
        format!("task={}&goal=another-goal", l.task.id),
    ] {
        let events: Vec<ariadne_api::events::AgentEventDto> =
            l.p.local.get(&format!("/v1/events?{query}")).await;
        assert!(events.is_empty(), "{query}");
    }
}

/// A `GET /v1/events` of a far session as `caller`, or as the user.
fn events_as(query: &str, caller: Option<&str>) -> axum::http::Request<axum::body::Body> {
    let mut request = axum::http::Request::builder().uri(format!("/v1/events?{query}"));
    if let Some(caller) = caller {
        request = request.header(ariadne_api::SESSION_HEADER, caller);
    }
    request.body(axum::body::Body::empty()).unwrap()
}

/// An agent session of the source on no task.
async fn source_agent(h: &Harness, goal: &str) -> ariadne_store::AgentSession {
    h.store
        .create_session(ariadne_store::NewSession {
            goal_id: Some(goal.to_owned()),
            task_id: None,
            seat: Some(ariadne_core::Seat::Agent),
            task_agent_id: None,
            model: crate::common::test_pin().model,
            effort: None,
            worktree_path: None,
            pull_request_id: None,
        })
        .await
        .unwrap()
}

#[tokio::test]
async fn far_events_keep_the_scope_of_the_source_task_and_goal() {
    let l = listed().await;
    // An agent of the source that works on no far task: a far task has no
    // row of its own on the source, so no session can name it.
    let stranger = source_agent(&l.p.local, &l.goal.id).await;
    // The orchestrator of another source goal.
    let repos: Vec<RepositoryDto> = l.p.local.get("/v1/repositories").await;
    let other_goal = goal_on(&l.p.local, &repos[0]).await;
    let other_orchestrator =
        l.p.local
            .orchestrator_session(&l.p.local.store.get_goal(&other_goal.id).await.unwrap())
            .await;
    for query in [format!("session={}", l.live), format!("task={}", l.task.id)] {
        for caller in [&stranger.id, &other_orchestrator.id] {
            l.p.local
                .error(events_as(&query, Some(caller)), StatusCode::FORBIDDEN)
                .await;
        }
        // The source orchestrator of the goal reads them.
        let _: Vec<ariadne_api::events::AgentEventDto> =
            l.p.local
                .json(events_as(&query, Some(&l.orchestrator)), StatusCode::OK)
                .await;
    }
}

#[tokio::test]
async fn a_worker_session_of_another_task_is_no_far_event_source() {
    let l = listed().await;
    let other = draft(&l.p, &l.goal, "Another task", &[]).await;
    let worker_task = l.p.far.store.get_task(&other.id).await.unwrap();
    let worker_goal = l.p.far.store.task_goal(&worker_task).await.unwrap();
    let foreign =
        l.p.far
            .session(
                &worker_goal,
                Some(&worker_task),
                ariadne_core::Seat::Agent,
                &other.agents[0].id,
            )
            .await;
    worker_event(&l, &foreign.id, "not of the task").await;
    l.p.local
        .error(
            events_as(&format!("session=far~{}~{}", l.task.id, foreign.id), None),
            StatusCode::FORBIDDEN,
        )
        .await;
}

#[tokio::test]
async fn far_events_name_a_different_worker_or_an_unreachable_one_by_error() {
    let l = listed().await;
    let query = format!("session={}", l.live);
    let by_task = format!("task={}", l.task.id);
    go_away(&l.p).await;
    for query in [&query, &by_task] {
        let error =
            l.p.local
                .error(events_as(query, None), StatusCode::CONFLICT)
                .await;
        assert!(error.error.message.contains("far"), "{query}");
    }
    back(&l.p).await;
    l.p.local
        .mirrored_task_worker(&l.task.id, "another-daemon")
        .await;
    for query in [&query, &by_task] {
        l.p.local
            .error(events_as(query, None), StatusCode::CONFLICT)
            .await;
    }
}

/// The worker sees no caller of a forwarded start, so the source refuses a
/// session itself: only the user starts an explanation (explanations). The
/// user's call reaches the worker, which has no branch of the task to explain.
#[tokio::test]
async fn only_the_user_starts_an_explanation_of_a_far_task() {
    let l = listed().await;
    let uri = format!("/v1/tasks/{}/explanations", l.task.id);
    let from_orchestrator = axum::http::Request::builder()
        .method("POST")
        .uri(&uri)
        .header(ariadne_api::SESSION_HEADER, &l.orchestrator)
        .header("content-type", "application/json")
        .body(axum::body::Body::from(r#"{"model":"stub:explain-model"}"#))
        .unwrap();
    l.p.local
        .error(from_orchestrator, StatusCode::FORBIDDEN)
        .await;
    let answer =
        l.p.local
            .error(crate::explanations::start(&uri), StatusCode::CONFLICT)
            .await;
    assert!(
        answer.error.message.contains("does not exist yet"),
        "{}",
        answer.error.message
    );
}

/// A far task whose agent runs `scripted` on the worker, and the id the source
/// gives that agent's session.
async fn agent_on_worker(scripted: Value) -> (Pair, ariadne_store::AgentSession, String) {
    let (p, goal) = setup().await;
    let source = draft(&p, &goal, "Far", &[]).await;
    activate(&p.local, &goal).await;
    eventually(TIMEOUT, "the worker draft to be authorized", async || {
        let task: TaskDto = p.far.get(&format!("/v1/tasks/{}", source.id)).await;
        task.execution_context.unwrap().authorized
    })
    .await;
    p.far.store.start_first_step(&source.id).await.unwrap();
    let far_task = p.far.store.get_task(&source.id).await.unwrap();
    let repo = p.far.store.get_repository(&far_task.repo_id).await.unwrap();
    sh(
        std::path::Path::new(&repo.path),
        &format!("git remote set-url origin {}", repo.path),
    );
    p.far.agent.reprogram(scripted);
    let agent = p
        .far
        .store
        .list_task_agents(&far_task.id)
        .await
        .unwrap()
        .remove(0);
    let session = p
        .far
        .launcher
        .start_step_agent(&far_task, &agent)
        .await
        .unwrap();
    let alias = format!("far~{}~{}", source.id, session.id);
    (p, session, alias)
}

#[tokio::test]
async fn source_console_reads_and_answers_the_worker_login() {
    let mut scripted = script();
    scripted["auth_required_at"] = json!("session/new");
    scripted["auth_methods"] = json!([{"id":"browser","name":"Browser"}]);
    let (p, _, alias) = agent_on_worker(scripted).await;
    let trajectory = format!("/v1/sessions/{alias}/trajectory");
    eventually(TIMEOUT, "the worker login on the source", || async {
        let snapshot: Value = p.local.get(&trajectory).await;
        snapshot["session"]["login"]["methods"][0]["id"] == "browser"
            && snapshot["session"]["host"] == "far"
    })
    .await;
    let address = Front::default().serve(&p.local).await;
    let client = ariadne_client::Client::tcp(format!("http://{address}"));
    let mut stream = client
        .stream(&format!("{trajectory}/stream"))
        .await
        .unwrap();
    let snapshot = tokio::time::timeout(TIMEOUT, stream.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(snapshot.event, "snapshot");
    let snapshot: Value = serde_json::from_str(&snapshot.data).unwrap();
    assert_eq!(snapshot["session"]["login"]["methods"][0]["id"], "browser");
    assert_eq!(
        p.local
            .response(post_json(
                &format!("/v1/sessions/{alias}/console/login"),
                json!({"method_id":"browser"}),
            ))
            .await
            .status(),
        StatusCode::NO_CONTENT
    );
    tokio::time::timeout(TIMEOUT, async {
        while let Some(frame) = stream.next().await {
            let frame = frame.unwrap();
            let update: Value = serde_json::from_str(&frame.data).unwrap();
            if update["ops"].as_array().into_iter().flatten().any(|op| {
                op["op"] == "session_patch" && op["session"].get("login") == Some(&Value::Null)
            }) {
                return;
            }
        }
        panic!("worker login stream closed before login cleared");
    })
    .await
    .expect("worker login clears on the source stream");
    eventually(TIMEOUT, "the worker to retry session setup", async || {
        p.far
            .agent
            .methods()
            .windows(2)
            .any(|pair| pair == ["authenticate", "session/new"])
    })
    .await;
    assert_eq!(
        p.far.agent.calls_of("authenticate")[0]["methodId"],
        "browser"
    );
}

/// The worker reads the file and lists the paths, in its own worktree. An
/// input passes the 2 MB that other forwarded calls keep to.
#[tokio::test]
async fn source_console_attaches_the_files_of_the_worker() {
    let mut scripted = script();
    scripted["capabilities"]["promptCapabilities"] =
        json!({"image": true, "embeddedContext": true});
    let (p, session, alias) = agent_on_worker(scripted).await;
    let worktree = session.worktree_path.unwrap();
    std::fs::write(format!("{worktree}/on-worker.md"), "from the worker").unwrap();
    eventually(TIMEOUT, "the capabilities on the source", async || {
        let snapshot: Value = p
            .local
            .get(&format!("/v1/sessions/{alias}/trajectory"))
            .await;
        snapshot["session"]["prompt_capabilities"]
            == json!({"image": true, "embedded_context": true})
    })
    .await;

    let found: Value = p
        .local
        .get(&format!("/v1/sessions/{alias}/console/files?query=on-w"))
        .await;
    assert_eq!(found, json!({"paths": ["on-worker.md"]}));
    let image = json!({"type": "image", "mime_type": "image/png", "data": "A".repeat(700 * 1024)});
    let (status, answer) = p
        .local
        .send(post_json(
            &format!("/v1/sessions/{alias}/console/input"),
            json!({"text": "read", "attachments":
                   [{"type": "file", "path": "on-worker.md"}, image, image, image]}),
        ))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{answer:?}");
    eventually(TIMEOUT, "the turn to end on the worker", async || {
        let events = p.far.store.list_session_events(&session.id).await.unwrap();
        events.iter().any(|event| event.kind == "stop")
    })
    .await;
    let prompt = p.far.agent.calls_of("session/prompt")[0]["prompt"].clone();
    assert_eq!(prompt[1]["resource"]["text"], "from the worker");
    assert_eq!(prompt.as_array().unwrap().len(), 5);
}

/// Give the far task a branch and a worktree on its worker, to explain in.
async fn worktree_on_worker(l: &Listed) {
    let far = &l.p.far;
    let worker_task = far.store.get_task(&l.task.id).await.unwrap();
    let worktree = far.at("explained");
    sh(
        &far.at("worker"),
        &format!(
            "git worktree add -q -b '{}' '{}'",
            worker_task.branch,
            worktree.display()
        ),
    );
    far.store
        .set_task_worktree(&l.task.id, worktree.to_str())
        .await
        .unwrap();
}

/// The worker names the explainer by its own session id, which the source
/// does not hold: the start and the read each answer the `far~` id, and that
/// id opens the session (explanations).
#[tokio::test]
async fn the_explainer_of_a_far_task_opens_by_the_session_id_the_source_answers() {
    let l = listed().await;
    let far = &l.p.far;
    worktree_on_worker(&l).await;

    let started: ariadne_api::explanations::ExplanationDto =
        l.p.local
            .json(
                crate::explanations::start(&format!("/v1/tasks/{}/explanations", l.task.id)),
                StatusCode::ACCEPTED,
            )
            .await;
    let on_worker: ariadne_api::explanations::ExplanationDto = far
        .get(&format!("/v1/tasks/{}/explanation", l.task.id))
        .await;
    let expected = format!("far~{}~{}", l.task.id, on_worker.session_id);
    assert_eq!(started.session_id, expected);
    let read: ariadne_api::explanations::ExplanationDto =
        l.p.local
            .get(&format!("/v1/tasks/{}/explanation", l.task.id))
            .await;
    assert_eq!(read.session_id, expected);
    assert_eq!(read.id, on_worker.id);

    let opened: ariadne_api::sessions::SessionDto =
        l.p.local
            .get(&format!("/v1/sessions/{}", read.session_id))
            .await;
    assert_eq!(opened.id, expected);
    assert_eq!(opened.seat, Some(ariadne_core::Seat::Explainer));
    assert_eq!(opened.task_id.as_deref(), Some(l.task.id.as_str()));
    assert_eq!(opened.host, "far");
}

/// The source passes the body of a start to the worker, whose rules hold: the
/// worker runs the picked model, refuses what it cannot run, and answers a
/// kept explanation, which the source tells of too (explanations).
#[tokio::test]
async fn the_start_of_a_far_explanation_reaches_the_worker_with_its_model() {
    let l = listed().await;
    worktree_on_worker(&l).await;
    let uri = format!("/v1/tasks/{}/explanations", l.task.id);
    let body = json!({"model": "stub:explain-model", "effort": "high"});
    let started: ariadne_api::explanations::ExplanationDto =
        l.p.local
            .json(post_json(&uri, body.clone()), StatusCode::ACCEPTED)
            .await;
    let on_worker = l.p.far.store.get_explanation(&started.id).await.unwrap();
    assert_eq!(on_worker.model, "stub:explain-model");
    assert_eq!(on_worker.effort.as_deref(), Some("high"));
    assert_eq!(started.model, on_worker.model);
    assert_eq!(started.effort, on_worker.effort);

    let gone = post_json(&uri, json!({"model": "gone:model"}));
    let refusal = l.p.local.error(gone, StatusCode::BAD_REQUEST).await;
    assert!(refusal.error.message.contains("unknown agent `gone`"));

    let steps = json!([{"title": "All", "body": "It is clearer.", "anchors": []}]);
    l.p.far
        .store
        .finish_explanation(&started.id, &steps)
        .await
        .unwrap();
    let mut events = l.p.local.bus.subscribe();
    let kept: ariadne_api::explanations::ExplanationDto =
        l.p.local.json(post_json(&uri, body), StatusCode::OK).await;
    assert_eq!(kept.id, started.id);
    assert_eq!(kept.session_id, started.session_id);
    crate::common::next_event(
        &mut events,
        |event| matches!(&event.event, DomainEvent::ExplanationUpdated(e) if e.id == kept.id),
    )
    .await;

    // The word of the worker's agent on the pick reaches the source too.
    let mut script = crate::common::acp::script();
    script["reject_config_value"] = json!("explain-model");
    l.p.far.agent.reprogram(script);
    let refused = post_json(&uri, json!({"model": "stub:explain-model"}));
    let refusal = l.p.local.error(refused, StatusCode::BAD_REQUEST).await;
    let why = refusal.error.message;
    assert!(why.contains("does not run the model"), "{why}");
}

/// A worker whose agent is slow to take the pick answers after the deadline of
/// an ordinary call to a host. The source still waits, and passes the answer
/// on (explanations).
#[tokio::test]
async fn a_far_explanation_that_starts_late_outlasts_an_ordinary_call_to_the_host() {
    let far_call = std::time::Duration::from_secs(2);
    let local = Timeouts {
        far_call,
        ..pair_timeouts()
    };
    let p = pair_timed(false, None, local).await;
    ariadne_daemon::far::start(&p.local.state, p.local.timeouts);
    let l = listed_on(p).await;
    worktree_on_worker(&l).await;
    let socket = l.p.far.at("gate");
    let gate = tokio::net::UnixListener::bind(&socket).unwrap();
    let mut script = crate::common::acp::script();
    script["new_wait_for"] = json!(socket);
    l.p.far.agent.reprogram(script);

    let uri = format!("/v1/tasks/{}/explanations", l.task.id);
    let start = l.p.local.json::<ariadne_api::explanations::ExplanationDto>(
        crate::explanations::start(&uri),
        StatusCode::ACCEPTED,
    );
    tokio::pin!(start);
    // The agent runs, so the source's call to the worker is already open.
    let held = tokio::select! {
        _ = &mut start => panic!("the start answered before its agent was ready"),
        held = tokio::time::timeout(TIMEOUT, gate.accept()) => held.unwrap().unwrap(),
    };
    let early = tokio::time::timeout(far_call, &mut start).await;
    assert!(early.is_err(), "the source ended the call: {early:?}");

    drop(held);
    let started = start.await;
    let on_worker = l.p.far.store.get_explanation(&started.id).await.unwrap();
    assert_eq!(
        started.session_id,
        format!("far~{}~{}", l.task.id, on_worker.session_id)
    );
}

/// The end of the explanation reaches the source with its steps, under the
/// `far~` id, so a client shows the walkthrough with no read (explanations).
async fn the_steps_reach_the_source(p: Pair) {
    let l = listed_on(p).await;
    worktree_on_worker(&l).await;
    let mut events = l.p.local.bus.subscribe();
    let started: ariadne_api::explanations::ExplanationDto =
        l.p.local
            .json(
                crate::explanations::start(&format!("/v1/tasks/{}/explanations", l.task.id)),
                StatusCode::ACCEPTED,
            )
            .await;
    let steps = json!([{"title": "The rename", "body": "It is clearer.", "anchors": []}]);
    l.p.far
        .store
        .finish_explanation(&started.id, &steps)
        .await
        .unwrap();
    let event = crate::common::next_event(&mut events, |event| {
        matches!(&event.event, DomainEvent::ExplanationUpdated(e)
            if e.status == ariadne_api::explanations::ExplanationStatus::Done)
    })
    .await;
    assert_eq!(event.task_id.as_ref(), Some(&l.task.id));
    assert_eq!(event.goal_id.as_ref(), Some(&l.goal.id));
    let sent = event.event.payload();
    assert_eq!(sent["id"], started.id.as_str());
    assert_eq!(sent["subject_id"], l.task.id.as_str());
    assert_eq!(sent["session_id"], started.session_id.as_str());
    assert_eq!(sent["steps"], steps);
}

#[tokio::test]
async fn the_end_of_a_far_explanation_reaches_the_source_on_the_link_stream() {
    the_steps_reach_the_source(pair().await).await;
}

#[tokio::test]
async fn the_end_of_a_far_explanation_reaches_the_source_from_an_old_host() {
    the_steps_reach_the_source(pair_037().await).await;
}

/// A goal-less task on `far` whose first step has the `approved` gate, once
/// its agent passed it on the worker and the source shows the wait.
async fn far_waiting() -> (Pair, TaskDto) {
    let p = pair().await;
    let repo = forge_repository(&p.local, "source", "owner/approval").await;
    forge_repository(&p.far, "worker", "owner/approval").await;
    p.local
        .json::<Value>(
            post_json(
                "/v1/workflows",
                json!({"name":"approval", "document":
                    "name: approval\nsteps:\n  - id: specify\n    title: Specify\n    gate: approved\n  - id: plan\n    title: Plan\n"}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let source: TaskDto = p
        .local
        .json(
            post_json(
                "/v1/tasks",
                json!({
                    "title":"Remote specification", "repo_id":repo.id, "host":"far",
                    "workflow":"approval",
                    "agents":[{"step":"specify", "model":p.model}, {"step":"plan", "model":p.model}]
                }),
            ),
            StatusCode::CREATED,
        )
        .await;
    eventually(TIMEOUT, "worker authorization", async || {
        task(&p.far, &source.id).await.status == TaskStatus::Ready
    })
    .await;
    p.far.store.start_first_step(&source.id).await.unwrap();
    far_passes(&p, &source, "The specification holds.").await;
    (p, source)
}

/// The agent of `specify` passes it on the worker, and the source shows it.
async fn far_passes(p: &Pair, source: &TaskDto, report: &str) {
    let passed = ariadne_store::PassedCompletion::default();
    p.far
        .store
        .wait_for_approval(&source.id, "specify", report, &passed)
        .await
        .unwrap();
    eventually(TIMEOUT, "the wait on the source", async || {
        let read = task(&p.local, &source.id).await;
        read.wait.is_some() && read.reason.as_deref() == Some(report)
    })
    .await;
}

async fn approvals_of(h: &Harness) -> Vec<String> {
    let list: ariadne_api::attention::AttentionListDto = h.get("/v1/attention").await;
    list.items
        .into_iter()
        .filter(|item| item.producer == ariadne_api::attention::AttentionProducer::Approval)
        .map(|item| item.affected[0].id.clone())
        .collect()
}

#[tokio::test]
async fn a_far_step_is_approved_from_the_source() {
    let (p, source) = far_waiting().await;
    assert_eq!(approvals_of(&p.local).await, [source.id.as_str()]);
    assert!(
        approvals_of(&p.far).await.is_empty(),
        "the worker raises no item for a task of another daemon"
    );

    // No agent of this daemon speaks for the user.
    let agent = p.local.lone_session("bystander").await;
    let approve = format!("/v1/tasks/{}/approve", source.id);
    p.local
        .error(
            as_session(&approve, &agent.id, json!({})),
            StatusCode::FORBIDDEN,
        )
        .await;

    let back: TaskDto = p
        .local
        .json(
            post_json(
                &format!("/v1/tasks/{}/send-back", source.id),
                json!({"note":"Name the limit."}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(back.step.as_deref(), Some("specify"));
    assert!(back.wait.is_none());
    assert!(approvals_of(&p.local).await.is_empty());
    let history = p.far.store.list_task_transitions(&source.id).await.unwrap();
    let last = history.last().unwrap();
    assert_eq!(last.actor, "user");
    assert_eq!(last.reason.as_deref(), Some("Name the limit."));

    far_passes(&p, &source, "The limit is named.").await;
    let moved: TaskDto = p
        .local
        .json(post_json(&approve, json!({})), StatusCode::OK)
        .await;
    assert_eq!(moved.step.as_deref(), Some("plan"));
    assert!(moved.wait.is_none());
    let worker = task(&p.far, &source.id).await;
    assert_eq!(worker.step.as_deref(), Some("plan"));
    let history = p.far.store.list_task_transitions(&source.id).await.unwrap();
    assert_eq!(history.last().unwrap().actor, "user");
}

#[tokio::test]
async fn an_approval_waits_for_a_ready_host() {
    let (p, source) = far_waiting().await;
    go_away(&p).await;
    for (route, body) in [
        ("approve", json!({})),
        ("send-back", json!({"note":"Again."})),
    ] {
        let refused = p
            .local
            .error(
                post_json(&format!("/v1/tasks/{}/{route}", source.id), body),
                StatusCode::CONFLICT,
            )
            .await;
        let message = refused.error.message;
        assert!(
            message.contains("far") && message.contains("down"),
            "{message}"
        );
    }
    assert_eq!(
        approvals_of(&p.local).await,
        [source.id.as_str()],
        "the item stays as the last known state"
    );
    back(&p).await;
    assert!(task(&p.far, &source.id).await.wait.is_some());
    let moved: TaskDto = p
        .local
        .json(
            post_json(&format!("/v1/tasks/{}/approve", source.id), json!({})),
            StatusCode::OK,
        )
        .await;
    assert_eq!(moved.step.as_deref(), Some("plan"));
}
