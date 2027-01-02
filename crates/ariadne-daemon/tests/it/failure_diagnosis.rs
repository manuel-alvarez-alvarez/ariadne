//! The optional advisory diagnosis of a failed ACP session
//! (advisory-failure-diagnosis): a stub gateway model answers beside a stub ACP
//! failure, and the original error, the session's end, and the daemon's
//! switching behavior never wait on it or change because of it.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::post as route_post;
use serde_json::{Value, json};
use tokio::sync::{Notify, Semaphore};

use ariadne_core::{PermissionMode, SessionStatus, TaskStatus};
use ariadne_daemon::timeouts::Timeouts;
use ariadne_store::{AgentPin, AgentSession, EventFilter, Store, Task};

use crate::common::acp::{discovery_accepted, script, stub_acp_agent};
use crate::common::gateway;
use crate::common::put_json;
use crate::common::{Harness, HarnessBuilder, QUIET, TIMEOUT, eventually, harness, test_pin};
use axum::http::StatusCode;

/// Start the agent of the task's first column and hand it a first prompt, the
/// way the scheduler briefs a column's agent once it is up: the launch itself
/// carries none, and the stubs here fail or ask on their first turn.
async fn started(h: &Harness, task: &Task) -> AgentSession {
    let task = h.store.get_task(&task.id).await.unwrap();
    let develop = h.store.list_task_agents(&task.id).await.unwrap().remove(0);
    let session = h.launcher.start_step_agent(&task, &develop).await.unwrap();
    h.launcher
        .acp
        .send_prompt(&session.id, "Begin the task.".into())
        .unwrap();
    session
}

#[derive(Clone)]
enum Answer {
    Value(Value),
    Hang,
    /// Answers only once the test's own gate releases it: long enough for
    /// the test to act while the request is still in flight, however long
    /// that takes, rather than a guessed delay racing the test's own steps.
    Gated(Arc<tokio::sync::Notify>, Value),
    /// Hangs on a `diagnosis` question, answers a `decision` question at
    /// once — one worker a diagnosis in flight occupies until a permission
    /// decision preempts it (advisory-failure-diagnosis).
    DiagnosisHangsDecisionAnswers(Value),
}

#[derive(Clone)]
struct ServerState {
    answer: Answer,
    requests: Arc<Mutex<Vec<Value>>>,
    keys: Arc<Mutex<Vec<Option<String>>>>,
    /// The stub serves one request at a time. Held for the whole of a
    /// handler's work, so a second request genuinely waits behind a first
    /// that hangs — and is freed the moment that first one's connection is
    /// aborted, which is the one thing a preempting permission decision does
    /// differently from waiting its turn.
    worker: Arc<Semaphore>,
}

/// A stub gateway, answering `/v1/systemone` the way a real one does for a
/// `choice` question.
struct ModelServer {
    base_url: String,
    requests: Arc<Mutex<Vec<Value>>>,
    /// The `Authorization` of each request, or `None` without one.
    keys: Arc<Mutex<Vec<Option<String>>>>,
    /// The worker returns to the semaphore when the hanging handler drops.
    worker: Arc<Semaphore>,
    task: tokio::task::JoinHandle<()>,
}

impl ModelServer {
    async fn answer(choice: &str, probabilities: Value) -> Self {
        Self::answer_from(gateway::MODEL, choice, probabilities).await
    }

    /// An answer served from `model` — distinct from the one the request
    /// names, to prove the stored diagnosis names the model the
    /// response actually carries rather than a hardcoded one.
    async fn answer_from(model: &str, choice: &str, probabilities: Value) -> Self {
        Self::start(Answer::Value(diagnosis_answer(
            model,
            choice,
            probabilities,
        )))
        .await
    }

    /// An answer that waits for `gate` before it arrives: a test holds it
    /// open to act while the request is still in flight, then releases it
    /// with a `notify_one`.
    async fn gated(gate: Arc<tokio::sync::Notify>, choice: &str, probabilities: Value) -> Self {
        Self::start(Answer::Gated(
            gate,
            diagnosis_answer(gateway::MODEL, choice, probabilities),
        ))
        .await
    }

    async fn malformed() -> Self {
        Self::start(Answer::Value(json!({"answers": {}}))).await
    }

    async fn hanging() -> Self {
        Self::start(Answer::Hang).await
    }

    /// Hangs on a diagnosis request, forever occupying the one worker,
    /// until a permission decision preempts it — at which point it answers
    /// the decision with `score`.
    async fn diagnosis_hangs_decision_answers(score: Value) -> Self {
        Self::start(Answer::DiagnosisHangsDecisionAnswers(score)).await
    }

    async fn start(answer: Answer) -> Self {
        let requests = Arc::new(Mutex::new(Vec::new()));
        let keys = Arc::new(Mutex::new(Vec::new()));
        let worker = Arc::new(Semaphore::new(1));
        let state = ServerState {
            answer,
            requests: requests.clone(),
            keys: keys.clone(),
            worker: worker.clone(),
        };
        let app = axum::Router::new()
            .route("/v1/systemone", route_post(respond))
            .route("/v1/models", gateway::listing())
            .with_state(state);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base_url = format!("http://{}/v1", listener.local_addr().unwrap());
        let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self {
            base_url,
            requests,
            keys,
            worker,
            task,
        }
    }
}

impl Drop for ModelServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// An answer to a `diagnosis` question, shaped as a gateway answers a
/// `choice` question.
fn diagnosis_answer(model: &str, choice: &str, probabilities: Value) -> Value {
    json!({
        "model": model,
        "answers": {"diagnosis": {
            "type": "choice", "choice": choice, "confidence": 0.8,
            "probabilities": probabilities,
        }},
    })
}

async fn respond(
    State(state): State<ServerState>,
    headers: HeaderMap,
    axum::Json(request): axum::Json<Value>,
) -> axum::Json<Value> {
    // Acquired for the whole of this handler, including a hang: dropped
    // only when this future ends, whichever way — its own answer, or the
    // client aborting the connection this request came in on.
    let _worker = state.worker.clone().acquire_owned().await.unwrap();
    state.keys.lock().unwrap().push(
        headers
            .get("authorization")
            .map(|value| value.to_str().unwrap().to_owned()),
    );
    state.requests.lock().unwrap().push(request.clone());
    match state.answer {
        Answer::Value(answer) => axum::Json(answer),
        Answer::Hang => {
            std::future::pending::<()>().await;
            unreachable!()
        }
        Answer::Gated(gate, answer) => {
            gate.notified().await;
            axum::Json(answer)
        }
        Answer::DiagnosisHangsDecisionAnswers(score) => {
            if request["questions"].get("decision").is_some() {
                axum::Json(json!({"model": gateway::MODEL, "answers": {"decision": score}}))
            } else {
                std::future::pending::<()>().await;
                unreachable!()
            }
        }
    }
}

/// A daemon with the AI permission model enabled against `server`, and one
/// registered stub agent whose first (and only) prompt fails with `error`.
/// `ai_failure_diagnosis` turns the feature itself on or leaves it at its
/// off-by-default.
async fn world(
    error: Value,
    ai_failure_diagnosis: bool,
    server: &ModelServer,
) -> (Harness, AgentSession) {
    world_with(
        error,
        ai_failure_diagnosis,
        server,
        harness().timeouts(Timeouts::default()),
        Selection::Own,
    )
    .await
}

/// How [`world_with`] turns the AI permission model on.
enum Selection {
    /// Off, with no model.
    Off,
    /// On, with a selection of its own.
    Own,
    /// On, with no selection of its own and a default decision model.
    Default,
}

/// [`world`], with a configurable harness and AI permission model. Without
/// the model, [`AiPermissions::live`] finds nothing to ask.
async fn world_with(
    error: Value,
    ai_failure_diagnosis: bool,
    server: &ModelServer,
    builder: HarnessBuilder,
    selection: Selection,
) -> (Harness, AgentSession) {
    let root = tempfile::tempdir().unwrap();
    let agent_dir = root.path().join("agent");
    std::fs::create_dir_all(&agent_dir).unwrap();
    let mut agent_script = script();
    agent_script["prompts"] = json!([{"error": error}]);
    let agent = stub_acp_agent(&agent_dir, agent_script);

    let home = root.path().join("home");
    std::fs::create_dir(&home).unwrap();
    let config = format!(
        "ai_failure_diagnosis = {ai_failure_diagnosis}\n[[acp_agents]]\nid = \"stub\"\ncommand = [{:?}]\n",
        agent.bin
    );
    std::fs::write(home.join("config.toml"), config).unwrap();

    let h = builder.home(home).discover_agents().await;
    discovery_accepted(&h, &agent, "stub").await;

    match selection {
        Selection::Off => {}
        Selection::Own => gateway::select(&h, &server.base_url).await,
        Selection::Default => {
            gateway::register(&h, &server.base_url).await;
            gateway::set_default(&h, Some(gateway::MODEL)).await;
            let _: Value = h
                .json(
                    put_json("/v1/permissions/ai", json!({"enabled": true})),
                    StatusCode::OK,
                )
                .await;
        }
    }

    h.git_repo("repo");
    let repo = h.repository(&h.at("repo")).await;
    let parent = h.parent_on(&repo, test_pin()).await;
    let task = h.task_on(&parent, &repo, "task", test_pin()).await;
    h.activate(&parent).await;
    h.advance(&task, TaskStatus::InProgress).await;
    let agent = started(&h, &task).await;
    eventually(TIMEOUT, "the failed agent to end", || async {
        h.session_status(&agent).await == SessionStatus::Exited
    })
    .await;
    (h, agent)
}

/// Every event of `kind` a session reported, as parsed JSON payloads.
async fn events_of(h: &Harness, session_id: &str, kind: &str) -> Vec<Value> {
    h.store
        .list_events(EventFilter {
            session_id: Some(session_id.to_string()),
            limit: 50,
            ..Default::default()
        })
        .await
        .unwrap()
        .iter()
        .filter(|event| event.kind == kind)
        .map(|event| serde_json::from_str(&event.payload).unwrap())
        .collect()
}

fn quota_error() -> Value {
    json!({"code": -32603, "message": "You have exceeded your quota for this model"})
}

/// The whole path: a session's own `session.error` is recorded before the
/// diagnosis is even asked for, and the diagnosis that follows carries the
/// category the model answered, its probabilities, the serving model, and the
/// id of the error it is about.
#[tokio::test]
async fn a_failed_sessions_diagnosis_is_correlated_with_its_own_error() {
    // Served from a model distinct from the one the request names, so
    // the assertion below proves the stored identity is read off the
    // response rather than the constant the daemon asked with.
    let server = ModelServer::answer_from(
        "d3-27b@deadbeef",
        "exhausted",
        json!({"exhausted": 0.81, "temporary": 0.05, "auth_config": 0.05, "task_error": 0.05, "insufficient": 0.04}),
    )
    .await;
    let (h, agent) = world(quota_error(), true, &server).await;

    let errors = events_of(&h, &agent.id, "session.error").await;
    assert_eq!(errors.len(), 1, "{errors:?}");
    let error_event_id = h
        .store
        .list_events(EventFilter {
            session_id: Some(agent.id.clone()),
            limit: 50,
            ..Default::default()
        })
        .await
        .unwrap()
        .into_iter()
        .find(|event| event.kind == "session.error")
        .unwrap()
        .id;

    eventually(TIMEOUT, "the advisory diagnosis to arrive", || async {
        !events_of(&h, &agent.id, "session.diagnosis")
            .await
            .is_empty()
    })
    .await;
    let diagnosis = events_of(&h, &agent.id, "session.diagnosis")
        .await
        .remove(0);

    assert_eq!(diagnosis["error_event_id"], json!(error_event_id));
    assert_eq!(diagnosis["category"], json!("exhausted"));
    assert_eq!(diagnosis["model"], json!("d3-27b@deadbeef"));
    assert_eq!(diagnosis["probabilities"]["exhausted"], json!(0.81));
    assert_eq!(server.requests.lock().unwrap()[0]["model"], gateway::MODEL);
    assert_eq!(
        *server.keys.lock().unwrap(),
        [Some(format!("Bearer {}", gateway::KEY))]
    );

    // The original error is still there, untouched by the advisory.
    assert_eq!(errors[0]["error"]["message"], quota_error()["message"]);
}

/// Disabled is the default: even with a model ready to answer, nothing asks
/// it, and no advisory ever appears.
#[tokio::test]
async fn disabled_by_default_produces_no_diagnosis() {
    let server = ModelServer::answer("exhausted", json!({})).await;
    let (h, agent) = world(quota_error(), false, &server).await;

    // Quiet: disabled, nothing ever asks the model, so no later event marks
    // the asking done — only its continued absence proves it never ran.
    tokio::time::sleep(QUIET).await;
    assert!(
        events_of(&h, &agent.id, "session.diagnosis")
            .await
            .is_empty()
    );
    assert!(server.requests.lock().unwrap().is_empty());
}

/// A malformed answer — no usable category at all — leaves no advisory
/// behind: the original error stands on its own, exactly as it would with
/// the feature off.
#[tokio::test]
async fn a_malformed_answer_produces_no_diagnosis() {
    let server = ModelServer::malformed().await;
    let (h, agent) = world(quota_error(), true, &server).await;

    eventually(TIMEOUT, "the model to have been asked", || async {
        !server.requests.lock().unwrap().is_empty()
    })
    .await;
    // Quiet: the malformed answer is validated and dropped in the one task
    // that asked, which reports nothing else — no later event marks that
    // task's end, so only the continued absence of a diagnosis proves it.
    tokio::time::sleep(QUIET).await;
    assert!(
        events_of(&h, &agent.id, "session.diagnosis")
            .await
            .is_empty()
    );
}

/// The model's own opinion never starts or prevents what the protocol fields and
/// the configured patterns already decided: an error that matches a
/// configured pattern is still exhausted on the record, whatever the model makes
/// of it.
#[tokio::test]
async fn model_disagreement_never_moves_the_recorded_exhaustion() {
    let server = ModelServer::answer(
        "insufficient",
        json!({"exhausted": 0.05, "temporary": 0.05, "auth_config": 0.05, "task_error": 0.05, "insufficient": 0.8}),
    )
    .await;
    let (h, agent) = world(quota_error(), true, &server).await;

    let errors = events_of(&h, &agent.id, "session.error").await;
    assert_eq!(errors[0]["error"]["exhausted"], json!(true));
    assert_eq!(errors[0]["error"]["exhausted_reason"], json!("quota"));

    eventually(TIMEOUT, "the advisory diagnosis to arrive", || async {
        !events_of(&h, &agent.id, "session.diagnosis")
            .await
            .is_empty()
    })
    .await;
    let diagnosis = events_of(&h, &agent.id, "session.diagnosis")
        .await
        .remove(0);
    assert_eq!(diagnosis["category"], json!("insufficient"));
}

/// A diagnosis still in flight at shutdown is cancelled rather than left to
/// run on: `shutdown` returns once it is, however long the request itself
/// would otherwise have hung.
#[tokio::test]
async fn shutdown_cancels_a_diagnosis_in_flight() {
    let server = ModelServer::hanging().await;
    let (h, _agent) = world(quota_error(), true, &server).await;

    eventually(TIMEOUT, "the hanging request to have started", || async {
        !server.requests.lock().unwrap().is_empty()
    })
    .await;

    tokio::time::timeout(TIMEOUT, h.failure_diagnosis.shutdown())
        .await
        .expect("shutdown cancels the hanging request rather than waiting on it");
}

/// With no model selected and turned on, a failure leaves no advisory
/// behind, and the error stands alone.
#[tokio::test]
async fn no_selected_model_produces_no_diagnosis() {
    let server = ModelServer::answer("exhausted", json!({})).await;
    let (h, agent) = world_with(
        quota_error(),
        true,
        &server,
        harness().timeouts(Timeouts::default()),
        Selection::Off,
    )
    .await;

    // Quiet: the model is absent, so `consider` returns before ever asking
    // it — no later event marks that decision, so only the continued
    // absence of a request or a diagnosis proves it was never made.
    tokio::time::sleep(QUIET).await;
    assert!(
        events_of(&h, &agent.id, "session.diagnosis")
            .await
            .is_empty()
    );
    assert!(server.requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_diagnosis_with_no_own_selection_asks_the_default_decision_model() {
    let server = ModelServer::answer(
        "exhausted",
        json!({"exhausted": 1.0, "temporary": 0.0, "auth_config": 0.0, "task_error": 0.0, "insufficient": 0.0}),
    )
    .await;
    let (h, agent) = world_with(
        quota_error(),
        true,
        &server,
        harness().timeouts(Timeouts::default()),
        Selection::Default,
    )
    .await;

    eventually(TIMEOUT, "the advisory diagnosis to arrive", || async {
        !events_of(&h, &agent.id, "session.diagnosis")
            .await
            .is_empty()
    })
    .await;
    assert_eq!(server.requests.lock().unwrap()[0]["model"], gateway::MODEL);
}

/// At most one diagnosis request runs at a time: a second failed session,
/// while the first's diagnosis is still hanging, is skipped rather than
/// queued behind it.
#[tokio::test]
async fn a_second_failure_while_one_is_in_flight_is_skipped_not_queued() {
    let server = ModelServer::hanging().await;

    let root = tempfile::tempdir().unwrap();
    let first_dir = root.path().join("first");
    let second_dir = root.path().join("second");
    std::fs::create_dir_all(&first_dir).unwrap();
    std::fs::create_dir_all(&second_dir).unwrap();

    let mut first_script = script();
    first_script["prompts"] = json!([{"error": quota_error()}]);
    let first_agent = stub_acp_agent(&first_dir, first_script);

    let mut second_script = script();
    second_script["prompts"] = json!([{"error": quota_error()}]);
    let second_agent = stub_acp_agent(&second_dir, second_script);

    let home = root.path().join("home");
    std::fs::create_dir(&home).unwrap();
    std::fs::write(
        home.join("config.toml"),
        format!(
            "ai_failure_diagnosis = true\n[[acp_agents]]\nid = \"first\"\ncommand = [{:?}]\n[[acp_agents]]\nid = \"second\"\ncommand = [{:?}]\n",
            first_agent.bin, second_agent.bin,
        ),
    )
    .unwrap();

    let h = harness().home(home).discover_agents().await;
    discovery_accepted(&h, &first_agent, "first").await;
    discovery_accepted(&h, &second_agent, "second").await;

    gateway::select(&h, &server.base_url).await;

    h.git_repo("repo");
    let repo = h.repository(&h.at("repo")).await;
    let parent = h
        .parent_on(
            &repo,
            AgentPin {
                model: "first:model".into(),
                effort: None,
            },
        )
        .await;
    let first_task = h
        .task_on(
            &parent,
            &repo,
            "first-task",
            AgentPin {
                model: "first:model".into(),
                effort: None,
            },
        )
        .await;
    let second_task = h
        .task_on(
            &parent,
            &repo,
            "second-task",
            AgentPin {
                model: "second:model".into(),
                effort: None,
            },
        )
        .await;
    h.activate(&parent).await;
    h.advance(&first_task, TaskStatus::InProgress).await;
    h.advance(&second_task, TaskStatus::InProgress).await;

    let first_agent = started(&h, &first_task).await;
    eventually(TIMEOUT, "the first agent to end", || async {
        h.session_status(&first_agent).await == SessionStatus::Exited
    })
    .await;
    eventually(TIMEOUT, "the first request to reach the model", || async {
        !server.requests.lock().unwrap().is_empty()
    })
    .await;

    let second_agent = started(&h, &second_task).await;
    eventually(TIMEOUT, "the second agent to end", || async {
        h.session_status(&second_agent).await == SessionStatus::Exited
    })
    .await;

    // Quiet: a skipped second failure never asks the model at all, and a
    // queued one stays queued behind the first's hang — either way no later
    // event marks the decision, so only the request count staying at one
    // proves it was not sent.
    tokio::time::sleep(QUIET).await;
    assert_eq!(
        server.requests.lock().unwrap().len(),
        1,
        "the second failure was skipped rather than queued"
    );

    // The first diagnosis is still hanging on `server`. Cancel it rather
    // than leave it to its own several-second timeout: every test in this
    // binary shares one process, and a wait left running is a wait the
    // rest of the suite pays for.
    h.failure_diagnosis.shutdown().await;
}

/// A diagnosis that takes longer than the daemon's own bound times out, and
/// leaves no advisory behind — the same as one the model never answers at all.
#[tokio::test]
async fn a_diagnosis_that_runs_past_its_bound_times_out_and_produces_none() {
    let server = ModelServer::hanging().await;
    let deadline = Arc::new(Notify::new());
    let (h, agent) = world_with(
        quota_error(),
        true,
        &server,
        harness()
            .timeouts(Timeouts::default())
            .failure_diagnosis_deadline(deadline.clone()),
        Selection::Own,
    )
    .await;

    eventually(TIMEOUT, "the request to reach the model", || async {
        !server.requests.lock().unwrap().is_empty()
    })
    .await;
    assert_eq!(server.worker.available_permits(), 0);
    deadline.notify_one();
    eventually(
        TIMEOUT,
        "the hanging request's connection to close",
        || async { server.worker.available_permits() == 1 },
    )
    .await;
    // A timed-out request reports nothing, so listen for an unexpected event.
    tokio::time::sleep(QUIET).await;
    assert_eq!(server.requests.lock().unwrap().len(), 1);
    assert!(
        events_of(&h, &agent.id, "session.diagnosis")
            .await
            .is_empty()
    );
}

/// A diagnosis correlated with a launch a session has since moved past is
/// still stored, under that launch — not the one that replaced it — and
/// disturbs neither the session's current launch nor its status.
#[tokio::test]
async fn a_diagnosis_for_a_replaced_launch_keeps_that_launchs_id_and_disturbs_nothing_current() {
    let gate = Arc::new(tokio::sync::Notify::new());
    let server = ModelServer::gated(
        gate.clone(),
        "exhausted",
        json!({"exhausted": 0.9, "temporary": 0.03, "auth_config": 0.03, "task_error": 0.02, "insufficient": 0.02}),
    )
    .await;
    let (h, agent) = world(quota_error(), true, &server).await;
    let original_launch_id = h
        .store
        .get_session(&agent.id)
        .await
        .unwrap()
        .launch_id
        .expect("the failed launch is on the row");

    eventually(TIMEOUT, "the gated request to reach the model", || async {
        !server.requests.lock().unwrap().is_empty()
    })
    .await;
    // A replacement launch takes the row over before the diagnosis answers.
    h.store
        .set_session_launch(&agent.id, "launch-replacement")
        .await
        .unwrap();
    // Only now does the model answer: the replacement above is provably
    // over before the diagnosis this release lets through can arrive.
    gate.notify_one();

    eventually(TIMEOUT, "the advisory diagnosis to arrive", || async {
        !events_of(&h, &agent.id, "session.diagnosis")
            .await
            .is_empty()
    })
    .await;
    let diagnosis = events_of(&h, &agent.id, "session.diagnosis")
        .await
        .remove(0);
    assert_eq!(diagnosis["launch_id"], json!(original_launch_id));

    let current = h.store.get_session(&agent.id).await.unwrap();
    assert_eq!(current.launch_id.as_deref(), Some("launch-replacement"));
    assert_eq!(current.status(), SessionStatus::Exited);
}

/// The stored event still identifies the correct error after a restart: the
/// ids are the database's own, so a daemon that comes back up reads exactly
/// the same correlation a running one would.
#[tokio::test]
async fn the_stored_correlation_survives_a_restart() {
    let server = ModelServer::answer(
        "exhausted",
        json!({"exhausted": 0.75, "temporary": 0.1, "auth_config": 0.05, "task_error": 0.05, "insufficient": 0.05}),
    )
    .await;
    let (h, agent) = world(quota_error(), true, &server).await;

    eventually(TIMEOUT, "the advisory diagnosis to arrive", || async {
        !events_of(&h, &agent.id, "session.diagnosis")
            .await
            .is_empty()
    })
    .await;

    // A second connection to the same database file, as a daemon that
    // restarted would open: nothing here is read through `h.store`.
    let db_path = h.dir.path().join("test.db");
    let reopened = Store::open(&db_path).await.unwrap();
    let events = reopened
        .list_events(EventFilter {
            session_id: Some(agent.id.clone()),
            limit: 50,
            ..Default::default()
        })
        .await
        .unwrap();
    let error_id = events
        .iter()
        .find(|event| event.kind == "session.error")
        .unwrap()
        .id
        .clone();
    let diagnosis: Value = events
        .iter()
        .find(|event| event.kind == "session.diagnosis")
        .map(|event| serde_json::from_str(&event.payload).unwrap())
        .unwrap();
    assert_eq!(diagnosis["error_event_id"], json!(error_id));
}

/// A permission decision needs the same model a diagnosis is hanging on:
/// it aborts that diagnosis first, so it is decided on its own and never
/// waits behind it — unlike the diagnosis, which is free to be skipped or
/// to wait its turn, since nothing but an advisory depends on it.
#[tokio::test]
async fn a_permission_decision_preempts_a_hanging_diagnosis_and_is_not_delayed_by_it() {
    let server = ModelServer::diagnosis_hangs_decision_answers(json!({
        "type": "score", "score": 0.0, "probabilities": {"0": 1.0, "1": 0.0, "2": 0.0},
    }))
    .await;

    let root = tempfile::tempdir().unwrap();
    let failing_dir = root.path().join("failing");
    let asking_dir = root.path().join("asking");
    std::fs::create_dir_all(&failing_dir).unwrap();
    std::fs::create_dir_all(&asking_dir).unwrap();

    let mut failing_script = script();
    failing_script["prompts"] = json!([{"error": quota_error()}]);
    let failing_agent = stub_acp_agent(&failing_dir, failing_script);

    let mut asking_script = script();
    asking_script["prompts"] = json!([{
        "permission": {
            "toolCall": {"toolCallId": "call-1", "name": "Bash", "title": "Bash",
                         "kind": "execute", "rawInput": {"command": "git status"}},
            "options": [
                {"optionId": "no", "name": "Reject", "kind": "reject_once"},
                {"optionId": "yes", "name": "Allow", "kind": "allow_once"},
            ],
        },
        "updates": [],
        "stop_reason": "end_turn",
    }]);
    let asking_agent = stub_acp_agent(&asking_dir, asking_script);

    let home = root.path().join("home");
    std::fs::create_dir(&home).unwrap();
    std::fs::write(
        home.join("config.toml"),
        format!(
            "ai_failure_diagnosis = true\n[[acp_agents]]\nid = \"failing\"\ncommand = [{:?}]\n[[acp_agents]]\nid = \"asking\"\ncommand = [{:?}]\n",
            failing_agent.bin, asking_agent.bin,
        ),
    )
    .unwrap();

    let h = harness()
        .home(home)
        .discover_agents()
        .timeouts(Timeouts {
            ai_permissions_decision: Duration::from_millis(600),
            failure_diagnosis_decision: Duration::from_secs(30),
            ..Timeouts::default()
        })
        .await;
    discovery_accepted(&h, &failing_agent, "failing").await;
    discovery_accepted(&h, &asking_agent, "asking").await;

    gateway::select(&h, &server.base_url).await;

    h.git_repo("repo");
    let repo = h.repository(&h.at("repo")).await;
    h.set_permission_mode(&repo, PermissionMode::Ai).await;

    let parent = h
        .parent_on(
            &repo,
            AgentPin {
                model: "failing:model".into(),
                effort: None,
            },
        )
        .await;
    let failing_task = h
        .task_on(
            &parent,
            &repo,
            "failing-task",
            AgentPin {
                model: "failing:model".into(),
                effort: None,
            },
        )
        .await;
    let asking_task = h
        .task_on(
            &parent,
            &repo,
            "asking-task",
            AgentPin {
                model: "asking:model".into(),
                effort: None,
            },
        )
        .await;
    h.activate(&parent).await;
    h.advance(&failing_task, TaskStatus::InProgress).await;
    h.advance(&asking_task, TaskStatus::InProgress).await;

    let failing_agent = started(&h, &failing_task).await;
    eventually(TIMEOUT, "the failed agent to end", || async {
        h.session_status(&failing_agent).await == SessionStatus::Exited
    })
    .await;
    eventually(
        TIMEOUT,
        "the hanging diagnosis request to reach the model",
        || async { !server.requests.lock().unwrap().is_empty() },
    )
    .await;

    let asking_agent = started(&h, &asking_task).await;
    // Without preemption this decision waits behind the hanging diagnosis
    // on the one worker and never gets its confident allow; with it, the
    // turn reaches `stop` well within this bound, with no console asked.
    eventually(
        TIMEOUT,
        "the ai-decided turn to finish without a console",
        || async { h.session_status(&asking_agent).await == SessionStatus::Idle },
    )
    .await;
}
