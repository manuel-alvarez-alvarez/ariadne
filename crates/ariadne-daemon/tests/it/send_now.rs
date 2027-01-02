//! Console input with `delivery: "now"` (acp-runtime, "Input sent now during a
//! turn"): a running turn takes it where the agent steers, and elsewhere the
//! turn is cancelled and the message is the next prompt.
//!
//! The agent is the scriptable stub (`common::acp`).

use std::path::PathBuf;

use axum::body::Body;
use axum::http::StatusCode;
use serde_json::{Value, json};

use ariadne_core::{PermissionMode, SessionStatus};
use ariadne_daemon::acp::AcpRuntime;
use ariadne_daemon::timeouts::Timeouts;
use ariadne_store::AgentSession;

use crate::common::acp::{StubAcpAgent, registry_home, script, stub_acp_agent};
use crate::common::{
    Harness, RUNS_OUT, RelayCleanup, TIMEOUT, as_session, delete, eventually, eventually_some,
    expect_sse, get, harness, post_json,
};

/// A session whose first turn the stub holds open until [`Held::finish`].
pub(crate) struct Held {
    _dir: tempfile::TempDir,
    _relay: Option<RelayCleanup>,
    pub(crate) stub: StubAcpAgent,
    pub(crate) h: Harness,
    pub(crate) session: AgentSession,
    finish: PathBuf,
}

pub(crate) fn chunk(kind: &str, text: &str) -> Value {
    json!({"sessionUpdate": kind, "content": {"type": "text", "text": text}})
}

/// A script of a steering agent that gives each message `steers` in order.
pub(crate) fn steering(steers: Value) -> Value {
    let mut scripted = script();
    scripted["initialize_meta"] = json!({"steering": {"supported": true}});
    scripted["steers"] = steers;
    scripted
}

impl Held {
    pub(crate) async fn start(scripted: Value) -> Self {
        Self::start_on(scripted, Timeouts::default(), None).await
    }

    async fn start_with(scripted: Value, extra: Value) -> Self {
        Self::launch(scripted, extra, Timeouts::default(), None).await
    }

    async fn start_on(scripted: Value, timeouts: Timeouts, place: Option<&str>) -> Self {
        Self::launch(scripted, json!({}), timeouts, place).await
    }

    /// Start with the keys of `extra` added to the turn that is held open.
    async fn launch(
        mut scripted: Value,
        extra: Value,
        timeouts: Timeouts,
        place: Option<&str>,
    ) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let finish = dir.path().join("finish");
        let mut first = json!({
            "updates": [chunk("agent_message_chunk", "Working.")],
            "wait_for": finish,
            "stop_reason": "end_turn",
        });
        first
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        match scripted["prompts"].as_array_mut() {
            Some(prompts) => prompts.insert(0, first),
            None => scripted["prompts"] = json!([first]),
        }
        let stub = stub_acp_agent(dir.path(), scripted);
        let mut builder = harness().home(registry_home(&stub)).timeouts(timeouts);
        if let Some(place) = place {
            builder = builder.session_place(place);
        }
        let h = builder.await;
        let relay = place.map(|_| RelayCleanup(h.launcher.cfg.root.clone()));
        h.git_repo("repo");
        let cast = h.cast_pinned("stub:test-model").await;
        let session = h.start_agent(&cast.task, "develop").await;
        let held = Self {
            _dir: dir,
            _relay: relay,
            stub,
            h,
            session,
            finish,
        };
        eventually(TIMEOUT, "the first turn to be held open", || async {
            held.steps()
                .await
                .iter()
                .any(|step| said(step) == "Working.")
        })
        .await;
        held
    }

    async fn input(&self, body: Value) {
        let uri = format!("/v1/sessions/{}/console/input", self.session.id);
        let (status, answer) = self.h.send(post_json(&uri, body)).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{answer:?}");
    }

    pub(crate) async fn queue(&self, text: &str) {
        self.input(json!({"text": text})).await;
    }

    async fn now(&self, text: &str) {
        self.input(json!({"text": text, "delivery": "now"})).await;
    }

    pub(crate) async fn steers(&self, count: usize) {
        eventually(TIMEOUT, "the steering requests", || async {
            self.stub.calls_of("_session/steering").len() == count
        })
        .await;
    }

    /// Start on a relay, which a daemon restart leaves up.
    pub(crate) async fn start_on_relay(mut scripted: Value, timeouts: Timeouts) -> Self {
        scripted["relay_parent"] = json!(true);
        Self::start_on(scripted, timeouts, Some("tmux")).await
    }

    /// Restart the daemon's side of the relay, and give the new one.
    pub(crate) async fn restart(&self) -> AcpRuntime {
        self.h.launcher.acp.detach_relays().await;
        let runtime = AcpRuntime::with_transcripts(
            self.h.store.clone(),
            self.h.timeouts,
            self.h.transcript_homes(),
        )
        .with_places(
            self.h.launcher.cfg.root.clone(),
            env!("CARGO_BIN_EXE_ariadned").into(),
            Some("none".into()),
        );
        assert_eq!(runtime.reconnect_relays().await.unwrap(), 1);
        runtime
    }

    pub(crate) fn finish(&self) {
        std::fs::write(&self.finish, "go").unwrap();
    }

    /// Every prompt after the first, once there are `count` and all ended.
    pub(crate) async fn later_prompts(&self, count: usize) -> Vec<String> {
        eventually(TIMEOUT, "the later prompts to end", || async {
            self.stub.prompts_for(&self.session.id).len() == count + 1
                && self.h.session_status(&self.session).await == SessionStatus::Idle
        })
        .await;
        self.stub.prompts_for(&self.session.id)[1..].to_vec()
    }

    pub(crate) async fn trajectory(&self) -> Value {
        self.h
            .get(&format!("/v1/sessions/{}/trajectory", self.session.id))
            .await
    }

    async fn send_now(&self) -> Value {
        self.trajectory().await["session"]["send_now"].clone()
    }

    /// The steps of the first turn, oldest first, whether it still runs.
    pub(crate) async fn steps(&self) -> Vec<Value> {
        let trajectory = self.trajectory().await;
        let Some(turn) = trajectory["turns"][0]["id"].as_str() else {
            return Vec::new();
        };
        let page: Value = self
            .h
            .get(&format!(
                "/v1/sessions/{}/trajectory/turns/{turn}/steps",
                self.session.id
            ))
            .await;
        let running = trajectory["turns"][0]["steps"].as_array().unwrap();
        match running.is_empty() {
            true => page["steps"].as_array().unwrap().clone(),
            false => running.clone(),
        }
    }

    /// The text of each message and notice of the first turn, with who said
    /// it. The lifecycle notes of the session are left out.
    async fn told(&self) -> Vec<(String, String)> {
        self.steps()
            .await
            .iter()
            .filter(|step| step["type"] != "note" || step["origin"] == "notice")
            .map(|step| {
                let who = match step["type"].as_str().unwrap() {
                    "message" => step["source"].as_str().unwrap_or("agent"),
                    other => other,
                };
                (who.to_string(), said(step))
            })
            .collect()
    }

    pub(crate) async fn stored(&self, kind: &str) -> Vec<Value> {
        self.h
            .store
            .list_session_events(&self.session.id)
            .await
            .unwrap()
            .iter()
            .filter(|event| event.kind == kind)
            .map(|event| serde_json::from_str(&event.payload).unwrap())
            .collect()
    }
}

fn said(step: &Value) -> String {
    step["content"][0]["text"]
        .as_str()
        .or(step["text"].as_str())
        .unwrap_or_default()
        .to_string()
}

fn pairs(told: &[(&str, &str)]) -> Vec<(String, String)> {
    told.iter()
        .map(|(who, text)| (who.to_string(), text.to_string()))
        .collect()
}

const NOT_TAKEN: &str =
    "The agent did not take the message in its turn · The message is first in the queue.";

/// The message goes out as `_session/steering`, and the turn that takes it
/// shows it once, between what the agent said before and after, though the
/// agent echoes it too. It is not the turn's answer.
#[tokio::test]
async fn a_steering_agent_takes_the_message_into_its_turn() {
    let held = Held::start(steering(json!([
        {"before": [chunk("user_message_chunk", "use tabs")],
         "result": {"outcome": "injected"},
         "after": [chunk("agent_message_chunk", "Tabs it is.")]},
        {"result": {"outcome": "startedNewTurn"}},
    ])))
    .await;
    assert_eq!(held.send_now().await, "steer");

    held.now("use tabs").await;
    held.now("and no semicolons").await;
    held.steers(2).await;
    assert_eq!(
        held.stub.calls_of("_session/steering")[0],
        json!({
            "sessionId": "stub-session",
            "prompt": [{"type": "text", "text": "use tabs"}],
            "_meta": {"steering": {"idleBehavior": "promptRequired"}},
        })
    );
    let told = pairs(&[
        ("agent", "Working."),
        ("console", "use tabs"),
        ("agent", "Tabs it is."),
        ("console", "and no semicolons"),
    ]);
    eventually(TIMEOUT, "both messages in the running turn", || async {
        held.told().await == told
    })
    .await;

    held.finish();
    assert!(held.later_prompts(0).await.is_empty());
    assert_eq!(held.told().await, told, "a read of the ended turn agrees");
    assert_eq!(queued(&held).await, Vec::<String>::new());
    let turns = held.trajectory().await["turns"].clone();
    assert_eq!(turns.as_array().unwrap().len(), 1, "{turns}");
    assert_eq!(turns[0]["state"], "completed");
    assert_eq!(turns[0]["answer"][0]["text"], "Tabs it is.");
    assert!(held.stub.calls_of("session/cancel").is_empty());
}

/// `promptRequired` makes the message the next prompt, with no notice.
#[tokio::test]
async fn a_message_that_needs_a_prompt_is_sent_as_the_next_one() {
    let held = Held::start(steering(json!([
        {"result": {"outcome": "promptRequired", "reason": "noRunningTurn"}},
    ])))
    .await;
    held.queue("queued").await;
    held.now("now").await;
    held.steers(1).await;
    held.finish();

    assert_eq!(held.later_prompts(2).await, ["now", "queued"]);
    assert!(held.stored("notice").await.is_empty());
    assert!(held.stored("user_message").await.is_empty());
}

/// `failed`, an outcome the daemon does not know and an error each leave the
/// message before the queue and a notice in the turn.
#[tokio::test]
async fn a_message_the_agent_refuses_heads_the_queue_with_a_notice() {
    let held = Held::start(steering(json!([
        {"result": {"outcome": "failed"}},
        {"result": {"outcome": "later"}},
        {"error": {"code": -32603, "message": "broken"}},
    ])))
    .await;
    held.queue("queued").await;
    for text in ["one", "two", "three"] {
        held.now(text).await;
    }
    held.steers(3).await;
    let told = pairs(&[
        ("agent", "Working."),
        ("note", NOT_TAKEN),
        ("note", NOT_TAKEN),
        ("note", NOT_TAKEN),
    ]);
    eventually(TIMEOUT, "a notice for each message", || async {
        held.told().await == told
    })
    .await;
    assert_eq!(held.stored("notice").await[0]["severity"], "warning");
    held.finish();

    assert_eq!(
        held.later_prompts(4).await,
        ["one", "two", "three", "queued"]
    );
    assert!(held.stub.calls_of("session/cancel").is_empty());
    assert_eq!(held.send_now().await, "steer");
}

/// `-32601` turns steering off for the session and interrupts the turn.
#[tokio::test]
async fn an_agent_that_does_not_know_steering_is_interrupted_from_then_on() {
    let held = Held::start(steering(json!([
        {"error": {"code": -32601, "message": "unknown method"}},
    ])))
    .await;
    held.queue("queued").await;
    held.now("now").await;

    assert_eq!(held.later_prompts(2).await, ["now", "queued"]);
    assert_eq!(held.stub.calls_of("session/cancel").len(), 1);
    assert_eq!(held.stub.calls_of("_session/steering").len(), 1);
    assert_eq!(held.stored("stop").await[0]["stop_reason"], "cancelled");
    assert!(held.stored("notice").await.is_empty());
    assert_eq!(held.send_now().await, "interrupt");
}

/// An agent that never said it steers has its turn cancelled, and the
/// messages sent now go out in order before each queued one.
#[tokio::test]
async fn an_agent_without_steering_is_interrupted() {
    let held = Held::start(script()).await;
    assert_eq!(held.send_now().await, "interrupt");
    held.queue("first queued").await;
    held.queue("second queued").await;
    held.now("now").await;

    assert_eq!(
        held.later_prompts(3).await,
        ["now", "first queued", "second queued"]
    );
    assert_eq!(held.stub.calls_of("session/cancel").len(), 1);
    assert!(held.stub.calls_of("_session/steering").is_empty());
    assert_eq!(held.stored("stop").await[0]["stop_reason"], "cancelled");
}

/// Between turns there is no turn to steer or cancel.
#[tokio::test]
async fn a_message_sent_now_between_turns_is_a_normal_prompt() {
    let held = Held::start(steering(json!([]))).await;
    held.finish();
    held.later_prompts(0).await;
    held.now("next").await;

    assert_eq!(held.later_prompts(1).await, ["next"]);
    assert!(held.stub.calls_of("_session/steering").is_empty());
    assert!(held.stub.calls_of("session/cancel").is_empty());
}

/// Input that does not ask for now, and what the daemon says itself, wait
/// for the turn of a steering agent.
#[tokio::test]
async fn queued_input_and_daemon_prompts_never_steer() {
    let held = Held::start(steering(json!([]))).await;
    held.queue("no delivery").await;
    held.input(json!({"text": "queue", "delivery": "queue"}))
        .await;
    held.h
        .launcher
        .acp
        .send_prompt(&held.session.id, "from the scheduler".into())
        .unwrap();
    let task = held.session.task_id.clone().unwrap();
    let subtask = held.h.store.get_task(&task).await.unwrap();
    let parent = held.h.store.parent_of(&subtask).await.unwrap().unwrap();
    let orchestrator = held.h.orchestrator_session(&parent).await;
    let (status, body) = held
        .h
        .send(as_session(
            &format!("/v1/tasks/{task}/posts"),
            &orchestrator.id,
            json!({"to": "develop", "body": "a post"}),
        ))
        .await;
    assert!(status.is_success(), "{body:?}");
    held.finish();

    let prompts = held.later_prompts(4).await;
    assert_eq!(prompts[..3], ["no delivery", "queue", "from the scheduler"]);
    assert!(prompts[3].contains("a post"), "{prompts:?}");
    assert!(held.stub.calls_of("_session/steering").is_empty());
    assert!(held.stub.calls_of("session/cancel").is_empty());
}

/// A pending permission takes the text, whatever its delivery.
#[tokio::test]
async fn text_sent_now_answers_a_pending_permission() {
    let dir = tempfile::tempdir().unwrap();
    let mut scripted = steering(json!([]));
    scripted["prompts"] = json!([{"permission": {
        "toolCall": {"toolCallId": "write", "title": "Write", "kind": "write"},
        "options": [{"optionId": "no", "name": "Reject", "kind": "reject_once"},
                    {"optionId": "yes", "name": "Allow", "kind": "allow_once"}],
    }, "updates": []}]);
    let stub = stub_acp_agent(dir.path(), scripted);
    let h = harness().home(registry_home(&stub)).await;
    h.git_repo("repo");
    let cast = h.cast_pinned("stub:test-model").await;
    h.set_permission_mode(&cast.repo, PermissionMode::Ask).await;
    let session = h.start_agent(&cast.task, "develop").await;
    eventually(TIMEOUT, "the permission to wait", || async {
        h.launcher.acp.permission_pending(&session.id)
    })
    .await;

    let uri = format!("/v1/sessions/{}/console/input", session.id);
    let (status, _) = h
        .send(post_json(&uri, json!({"text": "yes", "delivery": "now"})))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let answer = eventually_some(TIMEOUT, "the permission answer", || async {
        stub.messages()
            .into_iter()
            .find(|message| message["id"] == "permission-1")
    })
    .await;
    assert_eq!(answer["result"]["outcome"]["optionId"], "yes");
    assert!(stub.calls_of("_session/steering").is_empty());
    assert!(stub.calls_of("session/cancel").is_empty());
}

/// An agent that never answers cannot hold the prompts after its turn.
#[tokio::test]
async fn a_message_with_no_answer_heads_the_queue_after_the_turn() {
    let timeouts = Timeouts {
        steering_answer: RUNS_OUT,
        ..Timeouts::default()
    };
    let held = Held::start_on(steering(json!([{}])), timeouts, None).await;
    held.queue("queued").await;
    held.now("now").await;
    held.steers(1).await;
    held.finish();

    assert_eq!(held.later_prompts(2).await, ["now", "queued"]);
    assert_eq!(held.stored("notice").await.len(), 1);
}

/// A second message sent now, still behind the first when their turn ends,
/// is a later prompt. It neither steers nor cancels the turn of the first.
#[tokio::test]
async fn a_message_left_when_its_turn_ends_leaves_the_next_turn_alone() {
    for answer in [
        json!({"error": {"code": -32601, "message": "unknown method"}}),
        json!({"result": {"outcome": "promptRequired"}}),
        json!({"result": {"outcome": "failed"}}),
    ] {
        let files = tempfile::tempdir().unwrap();
        let second = files.path().join("second");
        let mut steer = answer.clone();
        steer["answer_at"] = json!("turn_end");
        let mut scripted = steering(json!([steer]));
        scripted["prompts"] = json!([{"wait_for": second}]);
        let held = Held::start(scripted).await;
        held.queue("queued").await;
        held.now("first").await;
        held.steers(1).await;
        held.now("second").await;
        held.finish();
        eventually(TIMEOUT, "the second turn to be held open", || async {
            files.path().join("second.reached").exists()
        })
        .await;
        std::fs::write(&second, "go").unwrap();

        assert_eq!(
            held.later_prompts(3).await,
            ["first", "second", "queued"],
            "{answer}"
        );
        assert_eq!(held.stub.calls_of("_session/steering").len(), 1, "{answer}");
        assert!(held.stub.calls_of("session/cancel").is_empty(), "{answer}");
        let stops = held.stored("stop").await;
        assert!(
            stops.iter().all(|stop| stop["stop_reason"] == "end_turn"),
            "{answer}: {stops:?}"
        );
    }
}

/// A prompt that login blocks ends the turn for the messages sent into it.
/// They go out in order after the prompt that is tried again.
#[tokio::test]
async fn a_login_wait_keeps_the_messages_sent_now() {
    let scripted = steering(json!([
        {"result": {"outcome": "promptRequired"}, "answer_at": "turn_end"},
    ]));
    let held = Held::start_with(
        scripted,
        json!({"end_error": {"code": -32000, "message": "log in"}}),
    )
    .await;
    held.queue("queued").await;
    held.now("first").await;
    held.steers(1).await;
    held.now("second").await;
    held.finish();
    eventually(TIMEOUT, "the login wait", || async {
        held.trajectory().await["session"]["login"].is_object()
    })
    .await;
    let login = format!("/v1/sessions/{}/console/login", held.session.id);
    let retry = post_json(&login, json!({"method_id": null}));
    assert!(held.h.response(retry).await.status().is_success());

    let prompts = held.later_prompts(4).await;
    assert_eq!(prompts[0], held.stub.prompts_for(&held.session.id)[0]);
    assert_eq!(prompts[1..], ["first", "second", "queued"]);
    assert_eq!(held.stub.calls_of("_session/steering").len(), 1);
    assert!(held.stub.calls_of("session/cancel").is_empty());
}

/// A daemon that reconnects to the relay of a steered turn stores the
/// message once, in its place, and the message the turn refused is its next
/// prompt.
#[tokio::test]
async fn a_reconnect_keeps_a_steered_message_once_and_in_its_place() {
    let scripted = steering(json!([
        {"result": {"outcome": "injected"},
         "after": [chunk("agent_message_chunk", "Tabs it is.")]},
        {"result": {"outcome": "failed"}},
    ]));
    let held = Held::start_on_relay(scripted, Timeouts::default()).await;
    held.now("use tabs").await;
    held.now("refused").await;
    let told = pairs(&[
        ("agent", "Working."),
        ("console", "use tabs"),
        ("agent", "Tabs it is."),
        ("note", NOT_TAKEN),
    ]);
    eventually(TIMEOUT, "the messages before the restart", || async {
        held.told().await == told
    })
    .await;

    let runtime = held.restart().await;
    held.finish();

    assert_eq!(held.later_prompts(1).await, ["refused"]);
    assert_eq!(held.told().await, told);
    assert_eq!(held.stub.calls_of("_session/steering").len(), 2);
    runtime.kill_and_wait(&held.session.id).await;
}

/// A message that went out as the next prompt is not sent again by a daemon
/// that reconnects during that prompt, whether the agent answered after the
/// turn or after the wait for its answer.
#[tokio::test]
async fn a_reconnect_does_not_send_a_message_of_an_earlier_turn_again() {
    for (at, steering_answer, outcome) in [
        ("turn_end", TIMEOUT, "promptRequired"),
        ("next_turn", RUNS_OUT, "failed"),
    ] {
        let files = tempfile::tempdir().unwrap();
        let second = files.path().join("second");
        let mut scripted = steering(json!([
            {"result": {"outcome": outcome}, "answer_at": at},
        ]));
        let replayed = files.path().join("replayed");
        scripted["prompts"] = json!([{
            "wait_for": second,
            "updates_when": {"file": replayed,
                             "updates": [{"sessionUpdate": "plan", "entries": [
                                 {"content": "Read", "status": "pending"}]}]},
        }]);
        let timeouts = Timeouts {
            steering_answer,
            ..Timeouts::default()
        };
        let held = Held::start_on_relay(scripted, timeouts).await;
        held.now("now").await;
        held.steers(1).await;
        held.finish();
        eventually(TIMEOUT, "the second turn to be held open", || async {
            files.path().join("second.reached").exists()
        })
        .await;

        let runtime = held.restart().await;
        // The new daemon reads this after every frame it replays.
        std::fs::write(&replayed, "go").unwrap();
        eventually(TIMEOUT, "the replay to end", || async {
            held.stored("plan").await.len() == 1
        })
        .await;
        runtime
            .send_prompt(&held.session.id, "last".into())
            .unwrap();
        std::fs::write(&second, "go").unwrap();
        assert_eq!(held.later_prompts(2).await, ["now", "last"], "{at}");
        runtime.kill_and_wait(&held.session.id).await;
    }
}

/// `-32601` that comes in after a reconnect interrupts the turn too.
#[tokio::test]
async fn a_reconnect_interrupts_an_agent_that_does_not_know_steering() {
    let files = tempfile::tempdir().unwrap();
    let answer = files.path().join("answer");
    let held = Held::start_on_relay(
        steering(json!([
            {"error": {"code": -32601, "message": "unknown method"}, "wait_for": answer},
        ])),
        Timeouts::default(),
    )
    .await;
    held.now("now").await;
    held.steers(1).await;
    let runtime = held.restart().await;
    std::fs::write(&answer, "go").unwrap();

    assert_eq!(held.later_prompts(1).await, ["now"]);
    assert_eq!(held.stub.calls_of("session/cancel").len(), 1);
    assert_eq!(held.stub.calls_of("_session/steering").len(), 1);
    assert!(held.stored("notice").await.is_empty());
    assert_eq!(held.send_now().await, "interrupt");
    runtime.kill_and_wait(&held.session.id).await;
}

/// A message the agent never answers survives the reconnect.
#[tokio::test]
async fn a_reconnect_keeps_a_message_with_no_answer() {
    let timeouts = Timeouts {
        steering_answer: RUNS_OUT,
        ..Timeouts::default()
    };
    let held = Held::start_on_relay(steering(json!([{}])), timeouts).await;
    held.now("now").await;
    held.steers(1).await;
    let runtime = held.restart().await;
    held.finish();

    assert_eq!(held.later_prompts(1).await, ["now"]);
    assert_eq!(held.stored("notice").await.len(), 1);
    runtime.kill_and_wait(&held.session.id).await;
}

/// A message refused after the reconnect goes before a prompt that was queued
/// first.
#[tokio::test]
async fn a_reconnect_keeps_a_refused_message_before_the_queue() {
    let files = tempfile::tempdir().unwrap();
    let answer = files.path().join("answer");
    let held = Held::start_on_relay(
        steering(json!([{"result": {"outcome": "failed"}, "wait_for": answer}])),
        Timeouts::default(),
    )
    .await;
    held.now("refused").await;
    held.steers(1).await;
    let runtime = held.restart().await;
    runtime
        .send_prompt(&held.session.id, "from the scheduler".into())
        .unwrap();
    std::fs::write(&answer, "go").unwrap();
    held.finish();

    assert_eq!(
        held.later_prompts(2).await,
        ["refused", "from the scheduler"]
    );
    assert_eq!(held.stored("notice").await.len(), 1);
    runtime.kill_and_wait(&held.session.id).await;
}

/// The queued messages that the session state lists, oldest first.
async fn queued(held: &Held) -> Vec<String> {
    held.trajectory().await["session"]["queued"]
        .as_array()
        .map(|queued| queued.iter().map(said).collect())
        .unwrap_or_default()
}

/// A client that left and comes back reads the queue from the session state,
/// and the message goes to the agent once.
#[tokio::test]
async fn a_queued_message_is_listed_until_it_goes_out_once() {
    let held = Held::start(script()).await;
    held.queue("first").await;
    held.queue("second").await;

    assert_eq!(queued(&held).await, ["first", "second"]);
    held.finish();

    assert_eq!(held.later_prompts(2).await, ["first", "second"]);
    assert_eq!(queued(&held).await, Vec::<String>::new());
}

#[tokio::test]
async fn a_queued_message_of_a_session_that_ends_is_reported_as_not_sent() {
    let held = Held::start(script()).await;
    held.queue("too late").await;

    held.h.launcher.acp.kill_and_wait(&held.session.id).await;

    let notices = held.stored("notice").await;
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(notices[0]["title"], "A queued message was not sent");
    assert_eq!(notices[0]["description"], "too late");
    assert_eq!(queued(&held).await, Vec::<String>::new());
}

/// The queue of the old daemon is gone, so the new one reports it.
#[tokio::test]
async fn a_reconnect_reports_a_queued_message_as_not_sent() {
    let held = Held::start_on_relay(script(), Timeouts::default()).await;
    held.queue("lost with the daemon").await;

    let runtime = held.restart().await;

    // Reported before the new daemon takes input, so that the report never
    // meets a message that this daemon queues.
    assert_eq!(held.stored("notice").await.len(), 1);
    assert_eq!(queued(&held).await, Vec::<String>::new());
    held.finish();
    runtime.kill_and_wait(&held.session.id).await;
}

#[tokio::test]
async fn a_message_sent_while_the_agent_starts_is_listed_and_goes_out_once() {
    let dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(dir.path(), script());
    let h = harness().home(registry_home(&stub)).await;
    h.git_repo("repo");
    let cast = h.cast_pinned("stub:test-model").await;
    // Held after discovery, which opens a session of its own.
    let socket = dir.path().join("gate");
    let gate = tokio::net::UnixListener::bind(&socket).unwrap();
    let mut held = script();
    held["new_wait_for"] = json!(socket);
    stub.reprogram(held);
    // The launch alone, with no briefing that waits behind it.
    h.advance_to(&cast.task, "develop").await;
    let task = h.store.get_task(&cast.task.id).await.unwrap();
    let agent = h.store.list_task_agents(&task.id).await.unwrap();
    let agent = agent.iter().find(|agent| agent.step == "develop").unwrap();
    let session = h.launcher.start_step_agent(&task, agent).await.unwrap();
    let (connection, _) = tokio::time::timeout(TIMEOUT, gate.accept())
        .await
        .expect("the launch opens a session")
        .unwrap();
    let uri = format!("/v1/sessions/{}/console/input", session.id);
    let (status, answer) = h.send(post_json(&uri, json!({"text": "early"}))).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{answer:?}");

    let trajectory = format!("/v1/sessions/{}/trajectory", session.id);
    let listed: Value = h.get(&trajectory).await;
    assert_eq!(listed["session"]["queued"][0]["text"], "early", "{listed}");
    drop(connection);

    eventually(TIMEOUT, "the message to go out", || async {
        !stub.prompts_for(&session.id).is_empty()
            && h.session_status(&session).await == SessionStatus::Idle
    })
    .await;
    // The first prompt of the launch, so the seat brief goes ahead of it.
    let prompts = stub.prompts_for(&session.id);
    assert_eq!(prompts.len(), 1, "{prompts:?}");
    assert!(prompts[0].ends_with("early"), "{prompts:?}");
    let after: Value = h.get(&trajectory).await;
    assert_eq!(after["session"]["queued"], json!([]));
}

/// A message the turn took is not the queued message of the same text.
#[tokio::test]
async fn a_reconnect_reports_a_queued_message_with_the_text_of_a_taken_one() {
    let held = Held::start_on_relay(
        steering(json!([{"result": {"outcome": "injected"}}])),
        Timeouts::default(),
    )
    .await;
    held.now("same").await;
    eventually(TIMEOUT, "the turn to take the message", || async {
        held.stored("user_message").await.len() == 1
    })
    .await;
    held.queue("same").await;
    assert_eq!(queued(&held).await, ["same"]);

    let runtime = held.restart().await;

    eventually(TIMEOUT, "the notice", || async {
        held.stored("notice").await.len() == 1
    })
    .await;
    assert_eq!(held.stored("notice").await[0]["description"], "same");
    assert_eq!(queued(&held).await, Vec::<String>::new());
    held.finish();
    runtime.kill_and_wait(&held.session.id).await;
}

impl Held {
    /// The queued messages of the session state, each as its id and text.
    async fn queued(&self) -> Vec<(String, String)> {
        self.trajectory().await["session"]["queued"]
            .as_array()
            .unwrap()
            .iter()
            .map(|message| {
                (
                    message["id"].as_str().unwrap().to_string(),
                    message["text"].as_str().unwrap().to_string(),
                )
            })
            .collect()
    }

    async fn queued_texts(&self) -> Vec<String> {
        self.queued().await.into_iter().map(|(_, t)| t).collect()
    }

    /// The id of the queued message `text`.
    async fn id_of(&self, text: &str) -> String {
        let queued = self.queued().await;
        let found = queued.into_iter().find(|(_, queued)| queued == text);
        found.expect("the message is queued").0
    }

    fn queue_uri(&self, id: &str) -> String {
        format!("/v1/sessions/{}/console/queue/{id}", self.session.id)
    }

    async fn remove(&self, id: &str) -> (StatusCode, Value) {
        let (status, body) = self.h.send(delete(&self.queue_uri(id))).await;
        (status, serde_json::from_slice(&body).unwrap_or_default())
    }

    async fn move_to(&self, id: &str, position: usize) -> StatusCode {
        let uri = format!("{}/move", self.queue_uri(id));
        let body = json!({"position": position});
        self.h.send(post_json(&uri, body)).await.0
    }

    async fn send_queued(&self, id: &str) -> StatusCode {
        let uri = format!("{}/send", self.queue_uri(id));
        self.h.send(post_json(&uri, json!({}))).await.0
    }
}

/// The user's messages are listed, moved and removed. A post keeps its place
/// in the queue and is not listed (acp-runtime, "No entry for daemon
/// messages").
#[tokio::test]
async fn the_queue_lists_moves_and_removes_the_users_messages_alone() {
    let held = Held::start(script()).await;
    held.queue("one").await;
    held.queue("two").await;
    held.h
        .launcher
        .acp
        .send_prompt(&held.session.id, "from the scheduler".into())
        .unwrap();
    held.queue("three").await;
    assert_eq!(held.queued_texts().await, ["one", "two", "three"]);

    let three = held.id_of("three").await;
    assert_eq!(held.move_to(&three, 0).await, StatusCode::NO_CONTENT);
    assert_eq!(held.queued_texts().await, ["three", "one", "two"]);

    let one = held.id_of("one").await;
    let (status, removed) = held.remove(&one).await;
    assert_eq!(status, StatusCode::OK, "{removed}");
    assert_eq!(removed, json!({"id": one, "text": "one"}));
    assert_eq!(held.queued_texts().await, ["three", "two"]);

    held.finish();
    // The move passes the user's messages over the scheduler's prompt, which
    // keeps the place it had behind one of them.
    assert_eq!(
        held.later_prompts(3).await,
        ["three", "from the scheduler", "two"]
    );
    assert!(held.queued().await.is_empty());
}

#[tokio::test]
async fn a_queued_message_sent_now_is_steered_into_the_turn_once() {
    let held = Held::start(steering(json!([{"result": {"outcome": "injected"}}]))).await;
    held.queue("first").await;
    held.queue("second").await;

    let second = held.id_of("second").await;
    assert_eq!(held.send_queued(&second).await, StatusCode::NO_CONTENT);

    held.steers(1).await;
    assert_eq!(held.queued_texts().await, ["first"]);
    assert_eq!(held.send_queued(&second).await, StatusCode::CONFLICT);
    held.finish();
    assert_eq!(held.later_prompts(1).await, ["first"]);
    assert_eq!(held.stub.calls_of("_session/steering").len(), 1);
}

#[tokio::test]
async fn a_queued_message_sent_now_interrupts_and_goes_out_once() {
    let held = Held::start(script()).await;
    held.queue("first").await;
    held.queue("second").await;

    let second = held.id_of("second").await;
    assert_eq!(held.send_queued(&second).await, StatusCode::NO_CONTENT);

    assert_eq!(held.later_prompts(2).await, ["second", "first"]);
    assert_eq!(held.stub.calls_of("session/cancel").len(), 1);
}

#[tokio::test]
async fn a_queued_message_sent_now_that_the_session_loses_is_reported() {
    // A steering request with no answer, so the message has not gone out.
    let held = Held::start(steering(json!([{}]))).await;
    held.queue("lost").await;
    let id = held.id_of("lost").await;
    assert_eq!(held.send_queued(&id).await, StatusCode::NO_CONTENT);
    held.steers(1).await;
    assert!(held.queued().await.is_empty());

    held.h.launcher.acp.kill_and_wait(&held.session.id).await;

    let notices = held.stored("notice").await;
    assert!(
        notices
            .iter()
            .any(|notice| notice["title"] == "A queued message was not sent"
                && notice["description"] == "lost"),
        "{notices:?}"
    );
}

#[tokio::test]
async fn a_message_sent_now_into_a_running_turn_is_not_listed() {
    // A steering request with no answer, so the message has not gone out.
    let held = Held::start(steering(json!([{}]))).await;
    held.queue("waits").await;
    held.now("steered").await;
    held.steers(1).await;

    assert_eq!(held.queued_texts().await, ["waits"]);
}

/// The steering request of the turn keeps its own entry, and not the one of a
/// queued message with its text. No console lists it.
#[tokio::test]
async fn a_reconnect_does_not_list_a_steered_message_as_queued() {
    let held = Held::start_on_relay(steering(json!([{}])), Timeouts::default()).await;
    held.queue("same").await;
    held.now("same").await;
    held.steers(1).await;

    let runtime = held.restart().await;

    assert!(held.queued().await.is_empty());
    let notices = held.stored("notice").await;
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(notices[0]["description"], "same");
    held.finish();
    runtime.kill_and_wait(&held.session.id).await;
}

/// The old daemon can end after it steers a queued message and before it
/// marks the entry.
#[tokio::test]
async fn a_reconnect_marks_the_entry_of_a_steered_message() {
    let held = Held::start_on_relay(steering(json!([{}])), Timeouts::default()).await;
    held.now("steered").await;
    held.steers(1).await;
    let launch = held.h.store.get_session(&held.session.id).await.unwrap();
    held.h
        .store
        .update_session_display_state(
            &held.session.id,
            launch.launch_id.as_deref().unwrap(),
            |state| state.queued[0].sent_now = false,
        )
        .await
        .unwrap();
    assert_eq!(held.queued_texts().await, ["steered"]);

    let runtime = held.restart().await;

    assert!(held.queued().await.is_empty());
    assert!(held.stored("notice").await.is_empty());
    held.finish();
    runtime.kill_and_wait(&held.session.id).await;
}

#[tokio::test]
async fn a_change_to_a_message_that_went_out_is_refused() {
    let held = Held::start(script()).await;
    held.queue("gone").await;
    let id = held.id_of("gone").await;
    held.finish();
    assert_eq!(held.later_prompts(1).await, ["gone"]);

    assert_eq!(held.remove(&id).await.0, StatusCode::CONFLICT);
    assert_eq!(held.move_to(&id, 0).await, StatusCode::CONFLICT);
    assert_eq!(held.send_queued(&id).await, StatusCode::CONFLICT);
}

/// A follower of the trajectory hears each change of the queue.
#[tokio::test]
async fn the_trajectory_stream_carries_each_change_of_the_queue() {
    let held = Held::start(script()).await;
    let mut body = held
        .h
        .stream(get(&format!(
            "/v1/sessions/{}/trajectory/stream",
            held.session.id
        )))
        .await;
    let snapshot = expect_sse(&mut body, "snapshot").await;
    assert_eq!(snapshot["session"]["queued"], json!([]));

    held.queue("waits").await;
    let queued = next_queue(&mut body).await;
    assert_eq!(queued[0]["text"], "waits", "{queued}");

    let id = queued[0]["id"].as_str().unwrap().to_string();
    assert_eq!(held.remove(&id).await.0, StatusCode::OK);
    assert_eq!(next_queue(&mut body).await, json!([]));
}

/// The queue of the next session patch that changes it.
async fn next_queue(body: &mut Body) -> Value {
    loop {
        let update = expect_sse(body, "update").await;
        for op in update["ops"].as_array().unwrap() {
            if op["op"] == "session_patch" {
                return op["session"]["queued"].clone();
            }
        }
    }
}
