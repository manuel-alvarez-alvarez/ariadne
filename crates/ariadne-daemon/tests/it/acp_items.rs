//! What the daemon stores of a turn, whole: each message with its content
//! blocks and identity, a running tool call's progress, a finished call's
//! input and raw output, and the end of each call a turn leaves open
//! (acp-runtime, "Runs of a turn's text", "Merge of tool call updates").
//!
//! The agent is the scriptable stub (`common::acp`). A held turn waits on
//! its `wait_for` file, so a test can read the daemon while a call is open.

use crate::common;

use axum::body::Body;
use axum::http::StatusCode;
use serde_json::{Value, json};

use ariadne_core::SessionStatus;
use ariadne_daemon::timeouts::Timeouts;

use common::acp::{StubAcpAgent, registry_home, script, stub_acp_agent};
use common::{
    Harness, RUNS_OUT, TIMEOUT, eventually, eventually_some, expect_sse, get, harness, post,
    post_json,
};

/// A session on the stub, idle after its first turn, whose second turn is
/// `turn`, started from the console.
struct Turned {
    dir: tempfile::TempDir,
    _stub: StubAcpAgent,
    h: Harness,
    session: ariadne_store::AgentSession,
}

/// The turn the stub runs second: `updates`, then a hold on the `release`
/// file where `held` asks for one.
fn second_turn(dir: &std::path::Path, updates: Value, held: bool) -> Value {
    let mut scripted = script();
    let first = scripted["prompts"][0].clone();
    let mut turn = json!({"updates": updates, "stop_reason": "end_turn"});
    if held {
        turn["wait_for"] = json!(dir.join("release").display().to_string());
    }
    scripted["prompts"] = json!([first, turn]);
    scripted
}

impl Turned {
    async fn start(updates: Value, held: bool, timeouts: Timeouts) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let stub = stub_acp_agent(dir.path(), second_turn(dir.path(), updates, held));
        let h = harness()
            .home(registry_home(&stub))
            .timeouts(timeouts)
            .await;
        h.git_repo("repo");
        let cast = h.cast_pinned("stub:test-model").await;
        let session = h.start_agent(&cast.task, "develop").await;
        eventually(TIMEOUT, "the first turn to end", || async {
            h.session_status(&session).await == SessionStatus::Idle
        })
        .await;
        Self {
            dir,
            _stub: stub,
            h,
            session,
        }
    }

    /// Start the second turn from the console.
    async fn begin(&self) {
        let (status, _) = self
            .h
            .send(post_json(
                &format!("/v1/sessions/{}/console/input", self.session.id),
                json!({"text": "go on"}),
            ))
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }

    /// Let a held turn end.
    fn release(&self) {
        std::fs::write(self.dir.path().join("release"), "go").unwrap();
    }

    /// Wait until the second turn has stored its `stop`.
    async fn ended(&self) {
        eventually(TIMEOUT, "the second turn to end", || async {
            self.stored()
                .await
                .iter()
                .filter(|e| e["kind"] == "stop")
                .count()
                == 2
        })
        .await;
    }

    /// Every stored event of the session, as `GET /v1/events` lists it.
    async fn stored(&self) -> Vec<Value> {
        self.h
            .get(&format!("/v1/events?session={}", self.session.id))
            .await
    }

    /// The detail of the second turn's call, once the turn has ended.
    async fn detail_of_the_call(&self) -> Value {
        self.begin().await;
        self.ended().await;
        let turn = self.newest_turn().await;
        let page: Value = self
            .h
            .get(&format!(
                "/v1/sessions/{}/trajectory/turns/{}/steps",
                self.session.id,
                turn["id"].as_str().unwrap()
            ))
            .await;
        let step = call_step(&page).expect("a call step");
        let detail: Value = self
            .h
            .get(&format!(
                "/v1/sessions/{}/trajectory/items/{}",
                self.session.id,
                step["id"].as_str().unwrap()
            ))
            .await;
        detail
    }

    /// The newest turn of the session's trajectory, as a client reads it.
    async fn newest_turn(&self) -> Value {
        let trajectory: Value = self
            .h
            .get(&format!("/v1/sessions/{}/trajectory", self.session.id))
            .await;
        trajectory["turns"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()
            .clone()
    }

    /// The trajectory stream of the session.
    async fn trajectory_stream(&self) -> Body {
        self.h
            .stream(get(&format!(
                "/v1/sessions/{}/trajectory/stream",
                self.session.id
            )))
            .await
    }
}

/// The timeouts of these tests: the harness's own short waits on an ending
/// agent, and `tool_progress` as given.
fn with_tool_progress(tool_progress: std::time::Duration) -> Timeouts {
    Timeouts {
        cancel_grace: RUNS_OUT,
        turn_end_grace: RUNS_OUT,
        tool_progress,
        ..Timeouts::default()
    }
}

fn chunk(kind: &str, content: Value, message_id: Option<&str>) -> Value {
    let mut update = json!({"sessionUpdate": kind, "content": content});
    if let Some(id) = message_id {
        update["messageId"] = json!(id);
    }
    update
}

fn text(text: &str) -> Value {
    json!({"type": "text", "text": text})
}

fn of_kind<'a>(events: &'a [Value], kind: &str) -> Vec<&'a Value> {
    events.iter().filter(|e| e["kind"] == kind).collect()
}

fn kinds(events: &[Value]) -> Vec<&str> {
    events.iter().map(|e| e["kind"].as_str().unwrap()).collect()
}

/// The tool call `call-9` among the steps of `turn`.
fn call_step(turn: &Value) -> Option<Value> {
    turn["steps"]
        .as_array()?
        .iter()
        .find(|step| step["type"] == "tool_call" && step["tool_call_id"] == "call-9")
        .cloned()
}

/// The kinds the second turn stored, from its prompt to its `stop`.
fn second_turn_kinds(events: &[Value]) -> Vec<&str> {
    let kinds = kinds(events);
    let prompt = kinds
        .iter()
        .rposition(|kind| *kind == "user_prompt_submit")
        .unwrap();
    kinds[prompt..].to_vec()
}

/// A stored message keeps each content block the agent sent, in order, with
/// its `messageId`, an empty or adjacent text block among them; the text
/// field keeps the text alone. A thought and a prompt carry their blocks the
/// same way.
#[tokio::test]
async fn a_stored_message_keeps_each_content_block_in_order_and_its_message_id() {
    let image = json!({"type": "image", "mimeType": "image/png", "data": "iVBORw0KGgo="});
    let t = Turned::start(
        json!([
            chunk("agent_thought_chunk", text("Let me look."), None),
            chunk("agent_message_chunk", text("Look "), Some("msg-1")),
            chunk("agent_message_chunk", text("at this:"), Some("msg-1")),
            chunk("agent_message_chunk", text(""), Some("msg-1")),
            chunk("agent_message_chunk", image.clone(), Some("msg-1")),
            chunk("agent_message_chunk", text("Done."), Some("msg-1")),
        ]),
        false,
        Timeouts::default(),
    )
    .await;
    t.begin().await;
    t.ended().await;

    let events = t.stored().await;
    let message = *of_kind(&events, "agent_message").last().unwrap();
    assert_eq!(
        message["payload"]["content"],
        json!([
            text("Look "),
            text("at this:"),
            text(""),
            image,
            text("Done.")
        ]),
        "{message}"
    );
    assert_eq!(message["payload"]["text"], "Look at this:Done.");
    assert_eq!(message["payload"]["message_id"], "msg-1");
    assert!(
        message["payload"]["item_id"]
            .as_str()
            .is_some_and(|id| !id.is_empty())
    );

    let thought = *of_kind(&events, "agent_thought").last().unwrap();
    assert_eq!(thought["payload"]["content"], json!([text("Let me look.")]));
    assert_eq!(thought["payload"]["text"], "Let me look.");
    assert!(thought["payload"].get("message_id").is_none(), "{thought}");
    assert_ne!(thought["payload"]["item_id"], message["payload"]["item_id"]);

    let prompt = *of_kind(&events, "user_prompt_submit").last().unwrap();
    assert_eq!(prompt["payload"]["content"], json!([text("go on")]));
    assert_eq!(prompt["payload"]["text"], "go on");
    assert!(
        prompt["payload"]["item_id"]
            .as_str()
            .is_some_and(|id| !id.is_empty())
    );
}

/// A content block larger than 1 MB is stored as its type, MIME type and
/// size alone.
#[tokio::test]
async fn a_content_block_over_one_megabyte_is_stored_as_a_placeholder() {
    let data = "A".repeat(1_100_000);
    let t = Turned::start(
        json!([
            chunk("agent_message_chunk", text("Here:"), None),
            chunk(
                "agent_message_chunk",
                json!({"type": "image", "mimeType": "image/png", "data": data}),
                None,
            ),
        ]),
        false,
        Timeouts::default(),
    )
    .await;
    t.begin().await;
    t.ended().await;

    let events = t.stored().await;
    let message = *of_kind(&events, "agent_message").last().unwrap();
    assert_eq!(
        message["payload"]["content"],
        json!([
            text("Here:"),
            {"type": "image", "mime_type": "image/png", "size": 1_100_000, "omitted": true},
        ])
    );
}

/// A running call's progress is stored once the interval since its last
/// stored event has passed, and `GET /v1/events` lists it with the call
/// merged so far.
/// A terminal reports its output in pieces and its exit at the end, each in
/// an update of its own: the call keeps the whole (acp-runtime, "Terminal
/// output of a tool call").
#[tokio::test]
async fn a_calls_terminal_output_is_kept_across_its_updates() {
    let update = |meta: Value| json!({"sessionUpdate": "tool_call_update", "toolCallId": "call-9", "_meta": meta});
    let data = |data: &str| json!({"terminal_id": "t-1", "data": data});
    let t = Turned::start(
        json!([
            {"sessionUpdate": "tool_call", "toolCallId": "call-9", "title": "make",
             "kind": "other", "status": "pending",
             "content": [{"type": "terminal", "terminalId": "t-1"}],
             "_meta": {"terminal_info": {"terminal_id": "t-1", "cwd": "/repo"}}},
            update(json!({"terminal_output_delta": data("one\n")})),
            update(json!({"terminal_output": data("two\n")})),
            update(json!({"terminal_exit": {"terminal_id": "t-1", "exit_code": null,
                                            "signal": "SIGKILL"}})),
            {"sessionUpdate": "tool_call_update", "toolCallId": "call-9", "status": "failed"},
        ]),
        false,
        Timeouts::default(),
    )
    .await;

    let detail = t.detail_of_the_call().await;

    assert_eq!(detail["detail"], json!({"type": "generic", "content": []}));
    assert_eq!(
        detail["terminal"],
        json!({"command": "make", "cwd": "/repo", "output": "one\ntwo\n",
               "exit_code": null, "signal": "SIGKILL", "truncated": false})
    );
}

/// A command keeps what its terminal printed beside the text of its content
/// (trajectory, "Command output from a terminal and content").
#[tokio::test]
async fn a_command_with_a_text_block_keeps_its_terminal_output() {
    let t = Turned::start(
        json!([
            {"sessionUpdate": "tool_call", "toolCallId": "call-9", "title": "make",
             "kind": "execute", "status": "completed",
             "content": [{"type": "terminal", "terminalId": "t-1"},
                         {"type": "content", "content": text("a note")}],
             "_meta": {"terminal_output": {"terminal_id": "t-1", "data": "built\n"}}},
        ]),
        false,
        Timeouts::default(),
    )
    .await;

    let detail = t.detail_of_the_call().await;

    assert_eq!(detail["detail"]["output"], "built\na note");
}

/// An empty terminal output is none: `rawOutput` stands (trajectory, "Output of
/// a terminal").
async fn an_empty_terminal_output_leaves_the_raw_output(kind: &str, pointer: &str) {
    let t = Turned::start(
        json!([
            {"sessionUpdate": "tool_call", "toolCallId": "call-9", "title": "make",
             "kind": kind, "status": "completed", "rawOutput": "hi\n",
             "_meta": {"terminal_output": {"terminal_id": "t-1", "data": ""}}},
        ]),
        false,
        Timeouts::default(),
    )
    .await;

    let detail = t.detail_of_the_call().await;

    assert_eq!(detail.pointer(pointer), Some(&json!("hi\n")), "{detail}");
}

#[tokio::test]
async fn a_command_with_an_empty_terminal_output_gives_its_raw_output() {
    an_empty_terminal_output_leaves_the_raw_output("execute", "/detail/output").await;
}

#[tokio::test]
async fn an_edit_with_an_empty_terminal_output_gives_its_raw_output() {
    an_empty_terminal_output_leaves_the_raw_output("edit", "/terminal/output").await;
}

/// An edit or a read that runs in a terminal gives its own detail, and its
/// terminal beside it (trajectory, "Call that runs in a terminal").
async fn a_call_gives_its_detail_and_its_terminal(kind: &str, content: Value, own: Value) {
    let mut entries = vec![json!({"type": "terminal", "terminalId": "t-1"})];
    entries.push(content);
    let t = Turned::start(
        json!([
            {"sessionUpdate": "tool_call", "toolCallId": "call-9", "title": "make",
             "kind": kind, "status": "completed", "content": entries,
             "rawInput": {"path": "a.txt"},
             "_meta": {"terminal_output": {"terminal_id": "t-1", "data": "built\n"},
                       "terminal_exit": {"terminal_id": "t-1", "exit_code": 2}}},
        ]),
        false,
        Timeouts::default(),
    )
    .await;

    let detail = t.detail_of_the_call().await;

    assert_eq!(detail["detail"]["type"], own["type"]);
    assert_eq!(detail["detail"].get("text"), own.get("text"));
    assert_eq!(
        detail["terminal"],
        json!({"command": "make", "cwd": null, "output": "built\n", "exit_code": 2,
               "truncated": false})
    );
}

#[tokio::test]
async fn an_edit_in_a_terminal_gives_its_diff_and_its_terminal() {
    a_call_gives_its_detail_and_its_terminal(
        "edit",
        json!({"type": "diff", "path": "a.txt", "oldText": "a\n", "newText": "b\n"}),
        json!({"type": "diff"}),
    )
    .await;
}

#[tokio::test]
async fn a_read_in_a_terminal_gives_its_file_and_its_terminal() {
    a_call_gives_its_detail_and_its_terminal(
        "read",
        json!({"type": "content", "content": text("the file")}),
        json!({"type": "file", "text": "the file"}),
    )
    .await;
}

/// A call that opens with more output than the block limit is stored cut
/// (acp-runtime, "Limit of the output that a call opens with").
#[tokio::test]
async fn a_call_that_opens_with_output_over_one_megabyte_is_stored_cut() {
    let t = Turned::start(
        json!([
            {"sessionUpdate": "tool_call", "toolCallId": "call-9", "title": "make",
             "kind": "execute", "status": "completed",
             "content": [{"type": "terminal", "terminalId": "t-1"}],
             "_meta": {"terminal_output": {"terminal_id": "t-1",
                                           "data": format!("{}end", "a".repeat(1100 * 1024))}}},
        ]),
        false,
        Timeouts::default(),
    )
    .await;

    t.begin().await;
    t.ended().await;

    let events = t.stored().await;
    let output = &of_kind(&events, "pre_tool_use")
        .into_iter()
        .find(|event| event["payload"]["acp"]["toolCallId"] == "call-9")
        .expect("the opener")["payload"]["acp"]["_meta"]["terminal_output"];
    assert_eq!(output["data"].as_str().unwrap().len(), 1024 * 1024);
    assert_eq!(output["truncated"], true);
}

/// Output over the block limit keeps its end, and says that it was cut
/// (acp-runtime, "Cut mark of a terminal output").
#[tokio::test]
async fn terminal_output_over_one_megabyte_keeps_its_end() {
    let piece = |text: String| {
        json!({"sessionUpdate": "tool_call_update", "toolCallId": "call-9",
               "_meta": {"terminal_output_delta": {"terminal_id": "t-1", "data": text}}})
    };
    let t = Turned::start(
        json!([
            {"sessionUpdate": "tool_call", "toolCallId": "call-9", "title": "make",
             "kind": "execute", "status": "pending",
             "content": [{"type": "terminal", "terminalId": "t-1"}]},
            piece("a".repeat(700 * 1024)),
            piece(format!("{}end", "b".repeat(700 * 1024))),
            {"sessionUpdate": "tool_call_update", "toolCallId": "call-9", "status": "completed"},
        ]),
        false,
        Timeouts::default(),
    )
    .await;

    let detail = t.detail_of_the_call().await["detail"].clone();
    let output = detail["output"].as_str().unwrap();

    assert_eq!(detail["truncated"], true);
    assert_eq!(output.len(), 1024 * 1024);
    assert!(output.starts_with('a') && output.ends_with("bend"));
}

#[tokio::test]
async fn a_running_calls_progress_is_stored_once_its_interval_has_passed() {
    let t = Turned::start(
        json!([
            {"sessionUpdate": "tool_call", "toolCallId": "call-9", "title": "Bash",
             "kind": "execute", "status": "pending", "rawInput": {"command": "cargo build"}},
            {"sessionUpdate": "tool_call_update", "toolCallId": "call-9", "status": "in_progress"},
            {"sessionUpdate": "tool_call_update", "toolCallId": "call-9",
             "content": [{"type": "content", "content": text("Compiling")}]},
            {"sessionUpdate": "tool_call_update", "toolCallId": "call-9", "status": "completed"},
        ]),
        false,
        with_tool_progress(std::time::Duration::ZERO),
    )
    .await;
    t.begin().await;
    t.ended().await;

    let events = t.stored().await;
    assert_eq!(
        second_turn_kinds(&events),
        [
            "user_prompt_submit",
            "pre_tool_use",
            "tool_call_update",
            "tool_call_update",
            "post_tool_use",
            "stop"
        ]
    );
    let progress = of_kind(&events, "tool_call_update");
    assert_eq!(progress[0]["payload"]["tool_call_id"], "call-9");
    assert_eq!(progress[0]["payload"]["session_id"], "stub-session");
    assert_eq!(progress[0]["payload"]["acp"]["status"], "in_progress");
    assert_eq!(progress[0]["payload"]["acp"]["title"], "Bash");
    let later = &progress[1]["payload"]["acp"];
    assert_eq!(later["status"], "in_progress");
    assert_eq!(later["content"][0]["content"]["text"], "Compiling");
}

/// Inside the interval a running call's progress is not stored: the turn
/// holds its prompt, the call's two events and its stop, and nothing between.
#[tokio::test]
async fn a_running_calls_progress_inside_its_interval_is_not_stored() {
    let t = Turned::start(
        json!([
            {"sessionUpdate": "tool_call", "toolCallId": "call-9", "title": "Bash",
             "kind": "execute", "status": "pending", "rawInput": {"command": "cargo build"}},
            {"sessionUpdate": "tool_call_update", "toolCallId": "call-9", "status": "in_progress"},
            {"sessionUpdate": "tool_call_update", "toolCallId": "call-9", "status": "completed"},
        ]),
        false,
        with_tool_progress(TIMEOUT),
    )
    .await;
    t.begin().await;
    t.ended().await;
    let events = t.stored().await;
    assert_eq!(
        second_turn_kinds(&events),
        [
            "user_prompt_submit",
            "pre_tool_use",
            "post_tool_use",
            "stop"
        ]
    );
}

/// The interval starts again at each stored update: right after one is
/// stored, the next update goes live alone, and a later one is stored once a
/// whole interval has passed. The stub sends one update each time the test
/// asks, until a second one is stored.
#[tokio::test]
async fn the_interval_starts_again_at_each_stored_update() {
    let trigger = tempfile::tempdir().unwrap();
    let file = trigger.path().join("next");
    let progress: Vec<Value> = (0..2000)
        .map(|n| {
            json!({"sessionUpdate": "tool_call_update", "toolCallId": "call-9",
                   "status": "in_progress",
                   "content": [{"type": "content", "content": text(&format!("step {n}"))}]})
        })
        .collect();
    let dir = tempfile::tempdir().unwrap();
    let mut scripted = second_turn(
        dir.path(),
        json!([{"sessionUpdate": "tool_call", "toolCallId": "call-9", "title": "Bash",
                "status": "pending", "rawInput": {"command": "cargo build"}}]),
        true,
    );
    scripted["prompts"][1]["updates_on_trigger"] =
        json!({"file": file.display().to_string(), "updates": progress});
    let stub = stub_acp_agent(dir.path(), scripted);
    let h = harness()
        .home(registry_home(&stub))
        .timeouts(with_tool_progress(RUNS_OUT))
        .await;
    h.git_repo("repo");
    let cast = h.cast_pinned("stub:test-model").await;
    let session = h.start_agent(&cast.task, "develop").await;
    eventually(TIMEOUT, "the first turn to end", || async {
        h.session_status(&session).await == SessionStatus::Idle
    })
    .await;
    let t = Turned {
        dir,
        _stub: stub,
        h,
        session,
    };
    t.begin().await;
    let steps = |events: &[Value]| -> Vec<u64> {
        of_kind(events, "tool_call_update")
            .iter()
            .map(|e| {
                let text = e["payload"]["acp"]["content"][0]["content"]["text"]
                    .as_str()
                    .unwrap();
                text.trim_start_matches("step ").parse().unwrap()
            })
            .collect()
    };
    eventually(TIMEOUT, "two stored updates", || async {
        if !file.exists() {
            std::fs::write(&file, "1").unwrap();
        }
        steps(&t.stored().await).len() >= 2
    })
    .await;

    let stored = steps(&t.stored().await);
    assert_eq!(stored.len(), 2, "{stored:?}");
    assert!(
        stored[1] > stored[0] + 1,
        "the update after a stored one is inside the new interval: {stored:?}"
    );
    t.release();
    t.ended().await;
}

/// A turn that ends with calls still open stores one `tool_call_abandoned`
/// for each, in the order they opened, before its `stop`. Neither moves the
/// session off the idle its `stop` set.
#[tokio::test]
async fn a_turn_that_ends_with_open_calls_abandons_each() {
    let t = Turned::start(
        json!([
            {"sessionUpdate": "tool_call", "toolCallId": "call-8", "title": "Bash",
             "status": "pending", "rawInput": {"command": "ls"}},
            {"sessionUpdate": "tool_call", "toolCallId": "call-9", "title": "Read",
             "status": "pending", "rawInput": {"path": "README.md"}},
            {"sessionUpdate": "tool_call_update", "toolCallId": "call-8", "status": "in_progress"},
        ]),
        false,
        Timeouts::default(),
    )
    .await;
    t.begin().await;
    t.ended().await;

    let events = t.stored().await;
    assert_eq!(
        second_turn_kinds(&events),
        [
            "user_prompt_submit",
            "pre_tool_use",
            "pre_tool_use",
            "tool_call_abandoned",
            "tool_call_abandoned",
            "stop"
        ]
    );
    let abandoned = of_kind(&events, "tool_call_abandoned");
    assert_eq!(abandoned[0]["payload"]["tool_call_id"], "call-8");
    assert_eq!(abandoned[0]["payload"]["reason"], "turn_ended");
    assert_eq!(abandoned[0]["payload"]["session_id"], "stub-session");
    assert_eq!(abandoned[0]["payload"]["acp"]["status"], "in_progress");
    assert_eq!(abandoned[0]["payload"]["acp"]["title"], "Bash");
    assert_eq!(abandoned[1]["payload"]["tool_call_id"], "call-9");
    assert_eq!(abandoned[1]["payload"]["reason"], "turn_ended");
    eventually(TIMEOUT, "the session to go idle on its stop", || async {
        t.h.session_status(&t.session).await == SessionStatus::Idle
    })
    .await;
}

/// A cancelled turn abandons its open call as `cancelled`.
#[tokio::test]
async fn a_cancelled_turn_abandons_its_open_call_as_cancelled() {
    let t = Turned::start(
        json!([
            {"sessionUpdate": "tool_call", "toolCallId": "call-9", "title": "Bash",
             "status": "pending", "rawInput": {"command": "sleep 60"}},
        ]),
        true,
        Timeouts::default(),
    )
    .await;
    t.begin().await;
    eventually(TIMEOUT, "the call to open", || async {
        of_kind(&t.stored().await, "pre_tool_use").len() == 2
    })
    .await;

    let (status, _) =
        t.h.send(post(&format!(
            "/v1/sessions/{}/console/cancel",
            t.session.id
        )))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    t.ended().await;

    let events = t.stored().await;
    assert_eq!(
        second_turn_kinds(&events),
        [
            "user_prompt_submit",
            "pre_tool_use",
            "tool_call_abandoned",
            "stop"
        ]
    );
    let abandoned = of_kind(&events, "tool_call_abandoned")[0];
    assert_eq!(abandoned["payload"]["tool_call_id"], "call-9");
    assert_eq!(abandoned["payload"]["reason"], "cancelled");
    assert_eq!(
        abandoned["payload"]["acp"]["rawInput"]["command"],
        "sleep 60"
    );
}

/// An agent that ends mid-turn abandons its open call as `session_ended`,
/// before the session ends on the record.
#[tokio::test]
async fn an_agent_that_ends_mid_call_abandons_it_as_session_ended() {
    let mut scripted = script();
    scripted["prompts"] = json!([{
        "updates": [
            {"sessionUpdate": "tool_call", "toolCallId": "call-9", "title": "Bash",
             "status": "pending", "rawInput": {"command": "ls"}},
        ],
        "exit": 1,
    }]);
    let dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(dir.path(), scripted);
    let h = harness().home(registry_home(&stub)).await;
    h.git_repo("repo");
    let cast = h.cast_pinned("stub:test-model").await;
    let session = h.start_agent(&cast.task, "develop").await;
    eventually(TIMEOUT, "the session to retire", || async {
        h.session_status(&session).await == SessionStatus::Exited
    })
    .await;

    let events: Vec<Value> = h.get(&format!("/v1/events?session={}", session.id)).await;
    let kinds = kinds(&events);
    let at = |kind: &str| kinds.iter().position(|k| *k == kind);
    assert!(at("pre_tool_use") < at("tool_call_abandoned"), "{kinds:?}");
    assert!(at("tool_call_abandoned") < at("session_end"), "{kinds:?}");
    let abandoned = of_kind(&events, "tool_call_abandoned");
    assert_eq!(abandoned.len(), 1, "{kinds:?}");
    assert_eq!(abandoned[0]["payload"]["tool_call_id"], "call-9");
    assert_eq!(abandoned[0]["payload"]["reason"], "session_ended");
}

/// A turn whose response reports a model limit failed: it ends the
/// session, so its open call is abandoned as `session_ended`, not as a turn
/// that ended.
#[tokio::test]
async fn a_limit_response_abandons_its_open_call_as_session_ended() {
    let mut scripted = script();
    scripted["prompts"] = json!([{
        "updates": [
            {"sessionUpdate": "tool_call", "toolCallId": "call-9", "title": "Bash",
             "status": "pending", "rawInput": {"command": "ls"}},
        ],
        "meta": {"jetbrains": {"air": {"sessionFailure": {"category": "limit"}}}},
    }]);
    let dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(dir.path(), scripted);
    let h = harness().home(registry_home(&stub)).await;
    h.git_repo("repo");
    let cast = h.cast_pinned("stub:test-model").await;
    let session = h.start_agent(&cast.task, "develop").await;
    eventually(TIMEOUT, "the session to retire", || async {
        h.session_status(&session).await == SessionStatus::Exited
    })
    .await;

    let events: Vec<Value> = h.get(&format!("/v1/events?session={}", session.id)).await;
    let abandoned = of_kind(&events, "tool_call_abandoned");
    assert_eq!(abandoned.len(), 1, "{:?}", kinds(&events));
    assert_eq!(abandoned[0]["payload"]["tool_call_id"], "call-9");
    assert_eq!(abandoned[0]["payload"]["reason"], "session_ended");
}

/// A call that opens already ended is never open: no snapshot shows it, and
/// the turn's end abandons nothing.
#[tokio::test]
async fn a_call_that_opens_already_ended_is_never_abandoned() {
    let t = Turned::start(
        json!([
            {"sessionUpdate": "tool_call", "toolCallId": "call-9", "title": "Read",
             "status": "completed", "rawInput": {"path": "README.md"}},
        ]),
        false,
        Timeouts::default(),
    )
    .await;
    t.begin().await;
    t.ended().await;

    let events = t.stored().await;
    assert_eq!(
        second_turn_kinds(&events),
        ["user_prompt_submit", "pre_tool_use", "stop"]
    );
}

/// A call whose opener the store refused is kept for its updates, out of
/// the trajectory, until one of them is stored: that update carries the call
/// merged from its opening, the call shows open from then, and its end keeps
/// the input the opening gave and the raw output the end gave.
#[tokio::test]
async fn a_call_whose_opener_the_store_refused_opens_at_its_first_stored_update() {
    let trigger = tempfile::tempdir().unwrap();
    let file = trigger.path().join("next");
    let dir = tempfile::tempdir().unwrap();
    let mut scripted = second_turn(
        dir.path(),
        json!([{"sessionUpdate": "tool_call", "toolCallId": "call-9", "title": "Bash",
                "kind": "execute", "status": "pending", "rawInput": {"command": "ls"}}]),
        true,
    );
    scripted["prompts"][1]["updates_on_trigger"] = json!({
        "file": file.display().to_string(),
        "updates": [
            {"sessionUpdate": "tool_call_update", "toolCallId": "call-9", "status": "in_progress"},
            {"sessionUpdate": "tool_call_update", "toolCallId": "call-9", "status": "completed",
             "rawOutput": {"stdout": "README.md\n"}},
        ],
    });
    let stub = stub_acp_agent(dir.path(), scripted);
    let h = harness().home(registry_home(&stub)).await;
    h.git_repo("repo");
    let cast = h.cast_pinned("stub:test-model").await;
    let session = h.start_agent(&cast.task, "develop").await;
    eventually(TIMEOUT, "the first turn to end", || async {
        h.session_status(&session).await == SessionStatus::Idle
    })
    .await;
    let t = Turned {
        dir,
        _stub: stub,
        h,
        session,
    };
    t.h.reject_events_of_kind("pre_tool_use").await;
    t.begin().await;
    let reached = t.dir.path().join("release.reached");
    eventually(TIMEOUT, "the held turn", || async { reached.exists() }).await;

    std::fs::write(&file, "1").unwrap();
    let progress = eventually_some(TIMEOUT, "the progress to be stored", || async {
        of_kind(&t.stored().await, "tool_call_update")
            .first()
            .map(|e| (*e).clone())
    })
    .await;
    assert_eq!(progress["payload"]["acp"]["status"], "in_progress");
    assert_eq!(progress["payload"]["acp"]["title"], "Bash");
    assert_eq!(
        progress["payload"]["acp"]["rawInput"],
        json!({"command": "ls"})
    );
    // The trajectory shows the call open from then, as the progress says.
    let open = eventually_some(TIMEOUT, "the call open in the trajectory", || async {
        call_step(&t.newest_turn().await)
    })
    .await;
    assert_eq!(open["status"], "running");
    assert_eq!(open["title"], "Bash");

    std::fs::write(&file, "1").unwrap();
    let done = eventually_some(TIMEOUT, "the call's end", || async {
        of_kind(&t.stored().await, "post_tool_use")
            .iter()
            .find(|e| e["payload"]["acp"]["toolCallId"] == "call-9")
            .map(|e| (*e).clone())
    })
    .await;
    assert_eq!(done["payload"]["tool_input"], json!({"command": "ls"}));
    assert_eq!(
        done["payload"]["acp"]["rawOutput"],
        json!({"stdout": "README.md\n"})
    );
    assert_eq!(done["payload"]["acp"]["kind"], "execute");
    // A trajectory read after the end still shows the call's result: the
    // stored progress is the opener the end pairs with.
    eventually(TIMEOUT, "the call completed in the trajectory", || async {
        call_step(&t.newest_turn().await).is_some_and(|step| step["status"] == "completed")
    })
    .await;
    t.release();
    t.ended().await;
    assert!(of_kind(&t.stored().await, "tool_call_abandoned").is_empty());
}

/// Progress whose insert the store refuses still reaches a trajectory
/// stream that is open, and nothing of it is stored.
#[tokio::test]
async fn a_running_calls_progress_the_store_refused_still_goes_live() {
    let t = Turned::start(
        json!([
            {"sessionUpdate": "tool_call", "toolCallId": "call-9", "title": "Bash",
             "kind": "execute", "status": "pending", "rawInput": {"command": "ls"}},
            {"sessionUpdate": "tool_call_update", "toolCallId": "call-9", "status": "in_progress"},
            {"sessionUpdate": "tool_call_update", "toolCallId": "call-9", "status": "completed"},
        ]),
        true,
        with_tool_progress(std::time::Duration::ZERO),
    )
    .await;
    t.h.reject_events_of_kind("tool_call_update").await;
    let mut body = t.trajectory_stream().await;
    expect_sse(&mut body, "snapshot").await;
    t.begin().await;

    // The turn is held on the call, so the only word of it is the progress.
    let running = loop {
        let update = expect_sse(&mut body, "update").await;
        let step = update["ops"].as_array().unwrap().iter().find(|op| {
            op["op"] == "item_upsert"
                && op["step"]["tool_call_id"] == "call-9"
                && op["step"]["status"] == "running"
        });
        if let Some(op) = step {
            break op.clone();
        }
    };
    assert_eq!(running["step"]["title"], "Bash");
    t.release();
    t.ended().await;
    assert!(of_kind(&t.stored().await, "tool_call_update").is_empty());
}
