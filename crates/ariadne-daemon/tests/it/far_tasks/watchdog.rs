//! The watchdog of a worker host and the orchestrator on the source (042,
//! rules 85 to 90).

use super::posts::{
    Posting, post_from, posting, source_orchestrator, worker_posts_to_orchestrator,
};
use super::*;

use ariadne_core::Seat;
use ariadne_store::{AgentSession, NewSession};

use crate::common::get;
use crate::questions;

/// The watchdog session of the worker, with the switch on.
async fn watchdog(h: &Harness) -> AgentSession {
    h.store
        .update_watchdog_setting(Some(true), Some("stub:test-model"), None)
        .await
        .unwrap();
    h.store
        .create_session(NewSession {
            seat: Some(Seat::Watchdog),
            model: "stub:test-model".into(),
            goal_id: None,
            task_id: None,
            task_agent_id: None,
            effort: None,
            worktree_path: None,
            pull_request_id: None,
        })
        .await
        .unwrap()
}

fn as_watchdog(path: &str, session: &str, body: Value) -> axum::http::Request<axum::body::Body> {
    as_session(path, session, body)
}

/// Send text to the source until the worker takes it: the source opens its
/// stream on the worker in its own time.
async fn dog_sends(s: &Posting, dog: &AgentSession, body: &str) {
    eventually(
        TIMEOUT,
        "the worker to take the watchdog text",
        async || {
            s.p.far
                .send(as_watchdog(
                    "/v1/watchdog/source-posts",
                    &dog.id,
                    json!({"task_id": s.task.id, "body": body}),
                ))
                .await
                .0
                == StatusCode::ACCEPTED
        },
    )
    .await;
}

/// A worker agent with an open question, and the watchdog and the source
/// orchestrator that wait for it. The incident row exists.
struct Asked {
    s: Posting,
    dog: AgentSession,
    orchestrator: AgentSession,
    session: AgentSession,
    question: ariadne_api::sessions::QuestionDto,
}

async fn asked(p: Pair) -> Asked {
    p.far.agent.reprogram(questions::asking(json!({})));
    let s = posting(p).await;
    let orchestrator = source_orchestrator(&s).await;
    let dog = watchdog(&s.p.far).await;
    let column = s.task.agents[0].step.clone();
    let (status, message) =
        post_from(&s.p.local, &s.task, &orchestrator.id, &column, "Begin.").await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{message}");
    let question = questions::open_question(&s.p.far, &s.worker).await;
    // The listing of the attention items records the incident.
    let _ = s.p.far.send(get("/v1/attention")).await;
    let session = s.worker.clone();
    Asked {
        s,
        dog,
        orchestrator,
        session,
        question,
    }
}

impl Asked {
    fn route(&self) -> axum::http::Request<axum::body::Body> {
        as_watchdog(
            &format!("/v1/watchdog/questions/{}/route", self.question.id),
            &self.dog.id,
            json!({"session_id": self.session.id, "to": "orchestrator"}),
        )
    }

    /// Route the question until the worker takes it.
    async fn routed(&self) {
        eventually(TIMEOUT, "the worker to route the question", async || {
            self.s.p.far.send(self.route()).await.0 == StatusCode::OK
        })
        .await;
    }

    fn answer(&self) -> axum::http::Request<axum::body::Body> {
        as_session(
            &format!("/v1/watchdog/questions/{}/answer", self.question.id),
            &self.orchestrator.id,
            json!({
                "session_id": format!("far~{}~{}", self.s.task.id, self.session.id),
                "action": "decline",
            }),
        )
    }
}

#[tokio::test]
async fn a_worker_watchdog_text_reaches_the_source_orchestrator() {
    let s = posting(pair().await).await;
    let orchestrator = source_orchestrator(&s).await;
    let dog = watchdog(&s.p.far).await;

    dog_sends(&s, &dog, "The build loops on a lock.").await;

    eventually(TIMEOUT, "the text to reach the orchestrator", async || {
        s.p.local
            .prompted(&orchestrator)
            .contains("The build loops on a lock.")
    })
    .await;
    let prompt = s.p.local.prompted(&orchestrator);
    assert!(
        prompt.contains("Text from the watchdog of host far"),
        "{prompt}"
    );
    assert!(prompt.contains(&s.task.id), "{prompt}");
    assert!(prompt.contains(&s.task.title), "{prompt}");
    assert!(
        prompt.contains("<<<untrusted>>>The build loops on a lock.<<<end untrusted>>>"),
        "{prompt}"
    );
    assert!(prompt.contains("No reply is possible."), "{prompt}");
    assert!(
        s.p.front
            .stream_queries
            .lock()
            .unwrap()
            .iter()
            .any(|q| q.contains("link=v1") && q.contains("watchdog=v1")),
        "the source opens its link stream with watchdog=v1"
    );
}

#[tokio::test]
async fn a_worker_question_is_answered_by_the_source_orchestrator() {
    let a = asked(pair().await).await;
    a.routed().await;

    let id = format!("far~{}~{}", a.s.task.id, a.session.id);
    eventually(
        TIMEOUT,
        "the question to reach the orchestrator",
        async || {
            a.s.p
                .local
                .prompted(&a.orchestrator)
                .contains(&a.question.id)
        },
    )
    .await;
    let prompt = a.s.p.local.prompted(&a.orchestrator);
    assert!(prompt.contains(&id), "{prompt}");
    assert!(prompt.contains("answer_question"), "{prompt}");
    assert!(prompt.contains(&a.question.message), "{prompt}");

    let (status, message) = a.s.p.local.send(a.answer()).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{message:?}");

    eventually(TIMEOUT, "the incident of the worker to close", async || {
        a.s.p
            .far
            .store
            .watchdog_incidents(Some("closed"), Some("question"), 100)
            .await
            .unwrap()
            .iter()
            .any(|r| r.answered_by.as_deref() == Some("orchestrator"))
    })
    .await;
    let far = &a.s.p.far;
    let session = &a.session.id;
    eventually(TIMEOUT, "the worker agent to see its answer", async || {
        far.store
            .list_session_events(session)
            .await
            .unwrap()
            .iter()
            .any(|e| e.kind == "question.resolved")
    })
    .await;
    let events = far.store.list_session_events(session).await.unwrap();
    let resolved: Value = serde_json::from_str(
        &events
            .iter()
            .find(|e| e.kind == "question.resolved")
            .unwrap()
            .payload,
    )
    .unwrap();
    assert_eq!(resolved["closed_by"], "orchestrator");
}

#[tokio::test]
async fn an_older_source_takes_no_watchdog_text() {
    // Without `link=v1`, the source of spec 037 holds a stream with no
    // `watchdog=v1`: the stream of an older source.
    let p = pair_037().await;
    p.far.agent.reprogram(questions::asking(json!({})));
    let s = posting(p).await;
    let orchestrator = source_orchestrator(&s).await;
    let dog = watchdog(&s.p.far).await;
    worker_posts_to_orchestrator(&s, "The stream is open.").await;

    let (status, bytes) =
        s.p.far
            .send(as_watchdog(
                "/v1/watchdog/source-posts",
                &dog.id,
                json!({"task_id": s.task.id, "body": "Look at this."}),
            ))
            .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let sent: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(sent["error"]["code"], "source_too_old");
    let reason = sent["error"]["message"].as_str().unwrap();
    assert!(reason.contains("takes no watchdog text"), "{reason}");
    assert!(reason.contains("user"), "{reason}");

    let column = s.task.agents[0].step.clone();
    let (status, _) = post_from(&s.p.local, &s.task, &orchestrator.id, &column, "Begin.").await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let question = questions::open_question(&s.p.far, &s.worker).await;
    let _ = s.p.far.send(get("/v1/attention")).await;
    let (status, bytes) =
        s.p.far
            .send(as_watchdog(
                &format!("/v1/watchdog/questions/{}/route", question.id),
                &dog.id,
                json!({"session_id": s.worker.id, "to": "orchestrator"}),
            ))
            .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let routed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(routed["error"]["code"], "no_route");
    let reason = routed["error"]["message"].as_str().unwrap();
    assert!(reason.contains("takes no watchdog text"), "{reason}");
    assert!(reason.contains("user"), "{reason}");
}

#[tokio::test]
async fn an_older_worker_takes_no_answer() {
    let a = asked(pair().await).await;
    a.routed().await;
    eventually(
        TIMEOUT,
        "the question to reach the orchestrator",
        async || {
            a.s.p
                .local
                .prompted(&a.orchestrator)
                .contains(&a.question.id)
        },
    )
    .await;
    a.s.p.front.absent.lock().unwrap().push("watchdog answer");

    let (status, bytes) = a.s.p.local.send(a.answer()).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let refused: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        refused["error"]["message"],
        "Host far takes no answer. Update the host."
    );
}

#[tokio::test]
async fn a_replay_never_sends_a_watchdog_frame_again() {
    let a = asked(pair().await).await;
    a.routed().await;
    let dog = &a.dog;
    dog_sends(&a.s, dog, "Once only.").await;
    eventually(TIMEOUT, "both frames to arrive", async || {
        let prompt = a.s.p.local.prompted(&a.orchestrator);
        prompt.contains("Once only.") && prompt.contains(&a.question.id)
    })
    .await;
    let linked = a.s.p.front.links.load(Ordering::SeqCst);
    let opened = a.s.p.front.streamed.lock().unwrap().len();

    // The stream of the source closes and opens again from its cursor.
    a.s.p.front.resync();
    // The `link` frame ends the replay: the frames before it are the replay.
    eventually(TIMEOUT, "the replay to end at its link frame", async || {
        a.s.p.front.links.load(Ordering::SeqCst) > linked
    })
    .await;

    let streamed = a.s.p.front.streamed.lock().unwrap();
    let replay = streamed[opened..].join("");
    assert!(replay.contains("event: link"), "{replay}");
    assert!(!replay.contains("event: watchdog_post"), "{replay}");
    assert!(!replay.contains("event: watchdog_question"), "{replay}");
}

#[tokio::test]
async fn a_route_the_source_never_answers_becomes_the_user_item() {
    let a = asked(pair().await).await;
    a.routed().await;
    let far = &a.s.p.far;
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", far.at("test.db").display()))
        .await
        .unwrap();
    sqlx::query(
        "UPDATE watchdog_incidents SET deadline_at='2000-01-01T00:00:00Z' WHERE kind='question'",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;

    let attention: Value = far.get("/v1/attention").await;
    assert!(
        attention["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["id"] == format!("question:{}", a.question.id)),
        "{attention}"
    );
    let row = far
        .store
        .watchdog_incidents(None, Some("question"), 100)
        .await
        .unwrap()
        .remove(0);
    assert_eq!(row.disposition.as_deref(), Some("backstop"));
}
