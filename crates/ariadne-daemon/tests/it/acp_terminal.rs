//! Integration tests for a session's console served as a terminal:
//! `GET /v1/sessions/{id}/console/terminal`, a WebSocket that draws the
//! full-screen console of `ariadne attach --full-screen`, as bytes for a
//! terminal emulator, and reads the emulator's keys, mouse and size.
//!
//! The agent is the scriptable stub from test support (`common::acp`), the
//! same one `acp_console.rs` drives the console endpoints against. The
//! emulator is `vt100`: the bytes are fed to it, and what it shows is what a
//! person would see.

use crate::common;

use std::net::SocketAddr;
use std::num::NonZeroU16;
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use futures_util::{SinkExt, StreamExt};
use serde_json::json;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::{self, Message};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

use ariadne_api::sessions::{
    TerminalClientMessage, TerminalKey, TerminalModifier, TerminalMouse, TerminalServerMessage,
};
use ariadne_core::{Actor, AttentionReason, PermissionMode, SessionStatus, TaskStatus};
use ariadne_store::{AgentPin, NewTask, NewTaskAgent};

use common::acp::{StubAcpAgent, discovery_settled, registry_home, script, stub_acp_agent};
use common::{Cast, Harness, TIMEOUT, eventually, harness, post, post_json};

/// A task whose author runs on the registry agent `stub`, in a real repo —
/// the same fixture `acp_console.rs` casts.
async fn acp_cast(h: &Harness) -> Cast {
    h.git_repo("repo");
    let cast = h.cast_pinned("stub:test-model").await;
    h.store
        .set_agent_pin(
            &cast.develop().id,
            &AgentPin {
                model: "stub:test-model".into(),
                effort: Some("high".into()),
            },
        )
        .await
        .unwrap();
    cast
}

/// Spawn the task's author against the stub and wait for the initial turn to
/// end.
async fn spawned_idle(h: &Harness, cast: &Cast) -> ariadne_store::AgentSession {
    let session = h.start_agent(&cast.task, "develop").await;
    eventually(TIMEOUT, "the prompt round trip to end", || async {
        h.session_status(&session).await == SessionStatus::Idle
    })
    .await;
    session
}

/// A daemon on the stub, with one idle author session, served on a loopback
/// port: a WebSocket needs a connection, not a `oneshot`.
async fn idle_daemon() -> (
    tempfile::TempDir,
    StubAcpAgent,
    Harness,
    ariadne_store::AgentSession,
    SocketAddr,
) {
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(agent_dir.path(), script());
    let h = harness().home(registry_home(&stub)).await;
    let cast = acp_cast(&h).await;
    let session = spawned_idle(&h, &cast).await;
    let address = serve(&h).await;
    (agent_dir, stub, h, session, address)
}

async fn serve(h: &Harness) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let router = h.router.clone();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    address
}

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn connect(address: SocketAddr, id: &str) -> Result<Socket, tungstenite::Error> {
    tokio_tungstenite::connect_async(format!("ws://{address}/v1/sessions/{id}/console/terminal"))
        .await
        .map(|(socket, _)| socket)
}

/// A request whose allowing and denying answers are distinct.
fn permission_script() -> serde_json::Value {
    let mut scripted = script();
    scripted["prompts"] = json!([{
        "permission": {
            "toolCall": {"toolCallId": "call-1", "title": "Write", "kind": "write",
                         "rawInput": {"path": "src/main.rs"}},
            "options": [
                {"optionId": "no", "name": "Reject", "kind": "reject_once"},
                {"optionId": "yes", "name": "Allow", "kind": "allow_once"},
            ],
        },
        "updates": [],
        "stop_reason": "end_turn",
    }]);
    scripted
}

/// A home with the stub registered as the agent `stub`.
fn home_with_stub(dir: &tempfile::TempDir, stub: &StubAcpAgent) -> std::path::PathBuf {
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(
        home.join("config.toml"),
        format!(
            "[[acp_agents]]\nid = \"stub\"\ncommand = [{:?}]\n",
            stub.bin
        ),
    )
    .unwrap();
    home
}

/// The footer the full-screen console draws under its input box, which says
/// that it is drawn.
const READY: &str = "? keys";

/// The client's end: the emulator the bytes draw on, and the socket they
/// come over.
struct Client {
    socket: Socket,
    parser: vt100::Parser,
    /// Every status the daemon said, in order.
    statuses: Vec<SessionStatus>,
    /// Every byte the daemon drew, as it came.
    raw: Vec<u8>,
}

/// A terminal size the emulator takes: never zero.
fn nonzero(n: u16) -> NonZeroU16 {
    NonZeroU16::new(n).expect("a terminal has rows and columns")
}

impl Client {
    /// Connect and say the terminal's size, which is the first thing the
    /// daemon waits for.
    async fn open(address: SocketAddr, id: &str, cols: u16, rows: u16) -> Self {
        let mut client = Self {
            socket: connect(address, id).await.unwrap(),
            parser: vt100::Parser::new(nonzero(rows), nonzero(cols), 200),
            statuses: Vec::new(),
            raw: Vec::new(),
        };
        client.resize(cols, rows).await;
        client
    }

    async fn send(&mut self, message: TerminalClientMessage) {
        self.socket
            .send(Message::text(serde_json::to_string(&message).unwrap()))
            .await
            .unwrap();
    }

    async fn resize(&mut self, cols: u16, rows: u16) {
        self.parser
            .screen_mut()
            .set_size(nonzero(rows), nonzero(cols));
        self.send(TerminalClientMessage::Resize { cols, rows })
            .await;
    }

    async fn key(&mut self, code: TerminalKey) {
        self.send(TerminalClientMessage::Key {
            code,
            modifiers: Vec::new(),
        })
        .await;
    }

    async fn mouse(&mut self, kind: TerminalMouse, col: u16, row: u16) {
        self.send(TerminalClientMessage::Mouse { kind, col, row })
            .await;
    }

    async fn ctrl(&mut self, character: char) {
        self.send(TerminalClientMessage::Key {
            code: TerminalKey::Char(character),
            modifiers: vec![TerminalModifier::Control],
        })
        .await;
    }

    /// Type `text` one key at a time, then Enter.
    async fn type_line(&mut self, text: &str) {
        for character in text.chars() {
            self.key(TerminalKey::Char(character)).await;
        }
        self.key(TerminalKey::Enter).await;
    }

    /// Everything the emulator has shown: its scrollback, where the pane
    /// puts each finished block, then its screen, which the pane holds whole.
    fn screen(&self) -> String {
        let mut screen = self.parser.screen().clone();
        let (height, width) = screen.size();
        let (height, width) = (height.get(), width.get());
        screen.set_scrollback(usize::MAX);
        // A page of the scrollback at a time: scrolled back by `back` rows,
        // the screen's first row is the scrollback's row `back` from its end.
        let mut back = screen.scrollback();
        let mut shown: Vec<String> = Vec::new();
        while back > 0 {
            screen.set_scrollback(back);
            let page = back.min(usize::from(height));
            shown.extend(screen.rows(0, width).take(page));
            back -= page;
        }
        screen.set_scrollback(0);
        shown.extend(screen.rows(0, width));
        let shown: Vec<&str> = shown.iter().map(|row| row.trim_end()).collect();
        shown.join("\n")
    }

    /// Read frames into the emulator until the screen satisfies `done`, or
    /// fail with what it shows.
    async fn read_until(&mut self, what: &str, done: impl Fn(&str) -> bool) {
        let deadline = Instant::now() + TIMEOUT;
        while !done(&self.screen()) {
            let left = deadline.saturating_duration_since(Instant::now());
            let frame = tokio::time::timeout(left, self.socket.next()).await;
            let Ok(frame) = frame else {
                panic!(
                    "timed out waiting for {what}; the screen:\n{}",
                    self.screen()
                );
            };
            match frame {
                Some(Ok(Message::Binary(bytes))) => self.draw(&bytes),
                Some(Ok(Message::Text(text))) => self.status(&text),
                Some(Ok(Message::Close(_))) | None => {
                    panic!(
                        "the socket closed waiting for {what}; the screen:\n{}",
                        self.screen()
                    );
                }
                Some(Ok(_)) => {}
                Some(Err(error)) => panic!("the socket failed waiting for {what}: {error}"),
            }
        }
    }

    fn draw(&mut self, bytes: &[u8]) {
        self.raw.extend_from_slice(bytes);
        self.parser.process(bytes);
    }

    fn status(&mut self, text: &str) {
        let TerminalServerMessage::Status { status } = serde_json::from_str(text).unwrap();
        self.statuses.push(status);
    }

    /// Read frames until the daemon closes the socket. `true` when it did
    /// within the patience of a test, `false` when it kept the socket open.
    async fn closed_by_the_daemon(&mut self) -> bool {
        self.closed_by_the_daemon_within(TIMEOUT).await
    }

    /// Read frames until the daemon closes the socket or `patience` runs out.
    async fn closed_by_the_daemon_within(&mut self, patience: Duration) -> bool {
        let deadline = Instant::now() + patience;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match tokio::time::timeout(left, self.socket.next()).await {
                Ok(Some(Ok(Message::Binary(bytes)))) => self.draw(&bytes),
                Ok(Some(Ok(Message::Text(text)))) => self.status(&text),
                Ok(Some(Ok(Message::Close(_))) | None) => return true,
                Ok(Some(Ok(_))) => {}
                // The daemon hung up without a close frame: closed all the same.
                Ok(Some(Err(_))) => return true,
                Err(_) => return false,
            }
        }
    }
}

/// A message typed behind a running turn is the daemon's once the console
/// sends it: closing the socket loses nothing (acp-runtime, "Queued messages
/// held by the daemon").
#[tokio::test]
async fn a_queued_message_outlives_its_terminal_and_shows_on_the_next() {
    let dir = tempfile::tempdir().unwrap();
    let finish = dir.path().join("finish");
    let mut scripted = script();
    scripted["prompts"] = json!([
        {"wait_for": finish, "updates": [], "stop_reason": "end_turn"},
        {"updates": [], "stop_reason": "end_turn"},
    ]);
    let stub = stub_acp_agent(dir.path(), scripted);
    let h = harness().home(registry_home(&stub)).await;
    let cast = acp_cast(&h).await;
    let session = h.start_agent(&cast.task, "develop").await;
    let address = serve(&h).await;

    let mut first = Client::open(address, &session.id, 100, 40).await;
    first
        .read_until("the console", |screen| screen.contains(READY))
        .await;
    first.type_line("and then this").await;
    first
        .read_until("the queued mark", |screen| screen.contains("○ queued"))
        .await;
    drop(first);

    let mut second = Client::open(address, &session.id, 100, 40).await;
    second
        .read_until("the queued message again", |screen| {
            screen.contains("and then this") && screen.contains("○ queued")
        })
        .await;
    std::fs::write(&finish, "go").unwrap();
    second
        .read_until("the message as sent", |screen| {
            screen.contains("and then this") && !screen.contains("○ queued")
        })
        .await;

    // The daemon shows the message as sent when it hands it over, a moment
    // before the agent has read it.
    eventually(TIMEOUT, "the agent to read the message", async || {
        stub.prompts_for(&session.id).len() > 1
    })
    .await;
    let prompts = stub.prompts_for(&session.id);
    assert_eq!(prompts.len(), 2, "{prompts:?}");
    assert_eq!(prompts[1], "and then this");
}

/// The bytes take the alternate screen and the mouse, and draw the
/// trajectory's turns and the input box with its footer over the whole
/// terminal, at the size the client said.
#[tokio::test]
async fn the_terminal_draws_the_full_screen_console_at_the_client_size() {
    let (_dir, _stub, _h, session, address) = idle_daemon().await;
    let mut client = Client::open(address, &session.id, 100, 40).await;

    client
        .read_until("the full-screen console", |screen| {
            screen.contains("done") && screen.contains(READY)
        })
        .await;

    let screen = client.screen();
    assert!(
        client.parser.screen().alternate_screen(),
        "the console takes the alternate screen:\n{screen}"
    );
    assert_ne!(
        client.parser.screen().mouse_protocol_mode(),
        vt100::MouseProtocolMode::None,
        "the console asks the terminal for the mouse"
    );
    let rows: Vec<&str> = screen.lines().collect();
    assert_eq!(rows.len(), 40, "the console fills the terminal:\n{screen}");
    assert!(
        rows[38].starts_with(" ◉ idle") && rows[38].ends_with(READY),
        "row 1 is directly under the input:\n{screen}"
    );
    assert!(
        rows[39].starts_with(" agent · develop · on local"),
        "row 2 is the last row:\n{screen}"
    );
    assert!(
        rows.iter().any(|row| row.contains("▸ 1 tool"))
            && rows.iter().any(|row| row.contains("▎ Developer"))
            && rows.iter().any(|row| row.trim() == "done"),
        "the transcript shows actor messages and a run handle:\n{screen}"
    );
    assert_eq!(client.statuses, [SessionStatus::Idle]);
}

/// Row 1 under the input shows the state and `? keys`. Row 2 under it shows
/// the seat with its step, the host and the stored model, and no title. The
/// window is titled with the session name, as `ariadne session ls` names it,
/// while the console is open, and gets its title back when the console
/// closes.
#[tokio::test]
async fn the_terminal_shows_two_status_rows_and_names_the_window_with_the_session_name() {
    let (_dir, _stub, h, session, address) = idle_daemon().await;
    let task = h
        .store
        .get_task(session.task_id.as_ref().unwrap())
        .await
        .unwrap();
    let name = format!("{} · agent · develop", task.title);

    let mut client = Client::open(address, &session.id, 120, 40).await;
    client
        .read_until("the console", |screen| screen.contains(READY))
        .await;
    let screen = client.screen();
    let rows: Vec<&str> = screen.lines().collect();
    let (first, second) = (rows[rows.len() - 2], rows[rows.len() - 1]);
    assert!(
        first.starts_with(" ◉ idle") && first.ends_with("? keys") && !first.contains("test-model"),
        "row 1 has the state and the keys hint, and the model is in row 2:\n{first}"
    );
    assert!(
        second.starts_with(" agent · develop · on local · test-model"),
        "row 2 has the seat, the step, the host and the stored model:\n{second}"
    );
    assert!(
        !first.contains(&task.title) && !second.contains(&task.title),
        "no row names the title:\n{screen}"
    );
    let set = format!("\x1b]0;{name}\x07");
    assert!(
        String::from_utf8_lossy(&client.raw).contains(&set),
        "the window is titled"
    );
    assert!(!String::from_utf8_lossy(&client.raw).contains("\x1b[23;0t"));

    client.ctrl('d').await;
    assert!(client.closed_by_the_daemon().await);
    assert!(
        String::from_utf8_lossy(&client.raw).contains("\x1b[23;0t"),
        "the title is put back"
    );
}

/// Keys typed into the socket and Enter become a prompt the agent receives.
#[tokio::test]
async fn typed_keys_and_enter_reach_the_stub_agent_as_a_prompt() {
    let (_dir, stub, _h, session, address) = idle_daemon().await;
    let mut client = Client::open(address, &session.id, 100, 30).await;
    client
        .read_until("the console", |screen| screen.contains(READY))
        .await;

    client.type_line("hello from the terminal").await;

    eventually(TIMEOUT, "the typed prompt to reach the agent", || async {
        stub.calls_of("session/prompt").len() == 2
    })
    .await;
    let prompts = stub.calls_of("session/prompt");
    assert!(
        prompts[1]["prompt"][0]["text"]
            .as_str()
            .unwrap()
            .contains("hello from the terminal"),
        "{prompts:?}"
    );
    client
        .read_until("the prompt on the transcript", |screen| {
            screen.contains("❯ hello from the terminal")
        })
        .await;
}

/// Ctrl-S in the socket sends the typed message into the turn that runs: the
/// agent that steers takes it, and the footer names the action first.
#[tokio::test]
async fn ctrl_s_sends_the_typed_message_into_the_running_turn() {
    let agent_dir = tempfile::tempdir().unwrap();
    let finish = agent_dir.path().join("finish");
    let mut scripted = script();
    scripted["initialize_meta"] = json!({"steering": {"supported": true}});
    scripted["steers"] = json!([{"result": {"outcome": "injected"}}]);
    scripted["prompts"] = json!([{"wait_for": finish, "stop_reason": "end_turn"}]);
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness().home(registry_home(&stub)).await;
    let cast = acp_cast(&h).await;
    let session = h.start_agent(&cast.task, "develop").await;
    let address = serve(&h).await;
    let mut client = Client::open(address, &session.id, 100, 30).await;
    client
        .read_until("the footer of the running turn", |screen| {
            screen.contains("ctrl-s steer")
        })
        .await;

    for character in "use tabs".chars() {
        client.key(TerminalKey::Char(character)).await;
    }
    client.ctrl('s').await;

    eventually(TIMEOUT, "the message to reach the running turn", || async {
        stub.calls_of("_session/steering").len() == 1
    })
    .await;
    assert_eq!(
        stub.calls_of("_session/steering")[0]["prompt"][0]["text"],
        "use tabs"
    );
    std::fs::write(&finish, "go").unwrap();
}

/// A pending permission question is drawn as the picker, and the keys that
/// choose an option answer it: the agent gets the option, and the flag comes
/// down.
#[tokio::test]
async fn a_key_answers_a_pending_permission_question() {
    let root = tempfile::tempdir().unwrap();
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(agent_dir.path(), permission_script());
    let h = harness().home(home_with_stub(&root, &stub)).await;
    let cast = acp_cast(&h).await;
    h.set_permission_mode(&cast.repo, PermissionMode::Ask).await;
    let task = h
        .store
        .create_task(NewTask {
            goal_id: cast.goal.id.clone(),
            repo_id: cast.repo.id.clone(),
            title: "Ask before writing".into(),
            description: "do things".into(),
            agents: vec![
                NewTaskAgent::new("develop", ["coding"], common::test_pin()),
                NewTaskAgent::new("review", ["code-review"], common::test_pin()),
            ],
            depends_on: vec![],
        })
        .await
        .unwrap();
    h.store
        .transition_task(&task.id, TaskStatus::Ready, Actor::Daemon, None, None)
        .await
        .unwrap();
    let session = h.start_agent(&task, "develop").await;
    eventually(TIMEOUT, "the permission attention to rise", || async {
        h.attention(&session).await == Some(AttentionReason::WaitingPermission)
    })
    .await;
    let address = serve(&h).await;
    let mut client = Client::open(address, &session.id, 100, 30).await;
    client
        .read_until("the question to be drawn", |screen| {
            screen.contains("Allow") && screen.contains("Reject")
        })
        .await;

    // The second option is Allow: down once, then Enter.
    client.key(TerminalKey::Down).await;
    client.key(TerminalKey::Enter).await;

    eventually(TIMEOUT, "the answered turn to finish", || async {
        h.session_status(&session).await == SessionStatus::Idle
    })
    .await;
    assert_eq!(h.attention(&session).await, None);
    let reply = stub
        .messages()
        .into_iter()
        .find(|message| {
            message.get("id").and_then(serde_json::Value::as_str) == Some("permission-1")
        })
        .expect("the answer reached the agent");
    assert_eq!(reply["result"]["outcome"]["optionId"], "yes");
}

/// The client hanging up ends its console and nothing else: the session
/// takes input as before. The session ending is what closes a socket from
/// the daemon's side, after the last bytes and the final status.
#[tokio::test]
async fn closing_the_socket_leaves_the_session_alive_and_the_session_ending_closes_it() {
    let (_dir, stub, h, session, address) = idle_daemon().await;
    let mut client = Client::open(address, &session.id, 100, 30).await;
    client
        .read_until("the console", |screen| screen.contains(READY))
        .await;

    client.socket.close(None).await.unwrap();

    assert!(h.agent_is_running(&session));
    assert_eq!(h.session_status(&session).await, SessionStatus::Idle);
    let (status, _) = h
        .send(post_json(
            &format!("/v1/sessions/{}/console/input", session.id),
            json!({ "text": "still here" }),
        ))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    eventually(
        TIMEOUT,
        "the session to take input after the close",
        || async { stub.calls_of("session/prompt").len() == 2 },
    )
    .await;

    let mut client = Client::open(address, &session.id, 100, 30).await;
    client
        .read_until("the console to be idle again", |screen| {
            screen.contains("still here")
        })
        .await;
    let (status, _) = h
        .send(post(&format!("/v1/sessions/{}/kill", session.id)))
        .await;
    assert_eq!(status, StatusCode::OK);

    assert!(
        client.closed_by_the_daemon().await,
        "the session ending closes the socket; the screen:\n{}",
        client.screen()
    );
    assert_eq!(
        client.statuses.last(),
        Some(&SessionStatus::Exited),
        "{:?}",
        client.statuses
    );
}

/// Resuming an author with review feedback relaunches its agent under the
/// same session, and the agent it replaced ends on the way. The session did
/// not end: a socket open over the relaunch stays open and draws what the new
/// agent is told, and a socket opened after it stays open too.
#[tokio::test]
async fn a_relaunch_keeps_the_socket_open_and_a_later_socket_too() {
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(agent_dir.path(), script());
    let h = harness().home(registry_home(&stub)).discover_agents().await;
    discovery_settled(&h, &stub).await;
    let cast = acp_cast(&h).await;
    let session = spawned_idle(&h, &cast).await;
    let address = serve(&h).await;
    let mut client = Client::open(address, &session.id, 100, 30).await;
    client
        .read_until("the console", |screen| screen.contains(READY))
        .await;

    let mut resumed_script = script();
    resumed_script["stored_sessions"] = json!(["stub-session"]);
    stub.reprogram(resumed_script);
    let resumed = h
        .launcher
        .relaunch_session(&session.id, "address the review")
        .await
        .unwrap();
    assert_eq!(resumed.id, session.id);
    eventually(TIMEOUT, "the resumed prompt to end", || async {
        stub.calls_of("session/prompt").len() == 2
            && h.session_status(&resumed).await == SessionStatus::Idle
    })
    .await;

    client
        .read_until("the resumed prompt on the open socket", |screen| {
            screen.contains("address the review")
        })
        .await;
    let mut later = Client::open(address, &session.id, 100, 30).await;
    later
        .read_until("the resumed prompt on a later socket", |screen| {
            screen.contains("address the review") && screen.contains(READY)
        })
        .await;
    assert!(
        !later
            .closed_by_the_daemon_within(Duration::from_millis(500))
            .await,
        "the relaunched session is live; the screen:\n{}",
        later.screen()
    );
}

/// A socket opened after the session ended draws the transcript there was,
/// and closes on it: the end is in the opening snapshot, and nothing more
/// will come.
#[tokio::test]
async fn a_socket_opened_after_the_session_ended_gets_the_transcript_and_closes() {
    let (_dir, _stub, h, session, address) = idle_daemon().await;
    let (status, _) = h
        .send(post(&format!("/v1/sessions/{}/kill", session.id)))
        .await;
    assert_eq!(status, StatusCode::OK);
    eventually(TIMEOUT, "the session to be exited", || async {
        h.session_status(&session).await == SessionStatus::Exited
    })
    .await;

    let mut client = Client::open(address, &session.id, 100, 30).await;

    assert!(
        client.closed_by_the_daemon().await,
        "the ended session closes the socket; the screen:\n{}",
        client.screen()
    );
    let screen = client.screen();
    assert!(
        screen.contains("done"),
        "the transcript was drawn:\n{screen}"
    );
    assert_eq!(
        client.statuses,
        [SessionStatus::Exited, SessionStatus::Exited]
    );
}

/// Ctrl-C twice, or Ctrl-D, leave the console: the daemon closes the socket
/// and the session stays alive.
#[tokio::test]
async fn ctrl_c_twice_or_ctrl_d_closes_the_socket_and_the_session_stays_alive() {
    let (_dir, _stub, h, session, address) = idle_daemon().await;

    let mut client = Client::open(address, &session.id, 100, 30).await;
    client
        .read_until("the console", |screen| screen.contains(READY))
        .await;
    client.ctrl('c').await;
    client.ctrl('c').await;
    assert!(client.closed_by_the_daemon().await, "Ctrl-C twice");
    assert!(h.agent_is_running(&session));

    let mut client = Client::open(address, &session.id, 100, 30).await;
    client
        .read_until("the console", |screen| screen.contains(READY))
        .await;
    client.ctrl('d').await;
    assert!(client.closed_by_the_daemon().await, "Ctrl-D");
    assert!(h.agent_is_running(&session));
    assert_eq!(h.session_status(&session).await, SessionStatus::Idle);
}

/// A resize sent after the first draw draws the whole screen again at the new
/// size: the status row moves to the new last row, and no row of the old screen
/// is left under or beside it.
#[tokio::test]
async fn a_resize_redraws_at_the_new_size() {
    let (_dir, _stub, _h, session, address) = idle_daemon().await;
    let mut client = Client::open(address, &session.id, 100, 30).await;
    client
        .read_until("the console at 30 rows", |screen| {
            screen.lines().count() == 30 && screen.contains(READY)
        })
        .await;

    client.resize(60, 20).await;

    client
        .read_until("the console redrawn at 20 rows", |screen| {
            screen
                .lines()
                .nth(18)
                .is_some_and(|row| row.ends_with(READY))
        })
        .await;
    let screen = client.screen();
    assert_eq!(screen.lines().count(), 20, "{screen}");
    assert!(
        screen.lines().all(|row| row.chars().count() <= 60),
        "no row of the wider screen is left:\n{screen}"
    );
    assert!(screen.contains("done"), "no turn was lost:\n{screen}");
}

/// A click on a run's handle opens its steps through the steps route.
/// A second click on the handle closes them. The handle stays on the
/// clicked row while the view follows the end.
#[tokio::test]
async fn a_click_message_opens_and_closes_the_run_under_it() {
    let (_dir, _stub, _h, session, address) = idle_daemon().await;
    let mut client = Client::open(address, &session.id, 100, 30).await;
    client
        .read_until("the turns", |screen| {
            screen.contains("done") && screen.contains(READY)
        })
        .await;
    let has_step = |screen: &str| {
        screen
            .lines()
            .any(|row| row.trim_start().starts_with('✓') && row.contains("Read"))
    };
    assert!(!has_step(&client.screen()), "{}", client.screen());
    let row = client
        .screen()
        .lines()
        .position(|row| row.contains("▸ 1 tool"))
        .unwrap() as u16;
    client.mouse(TerminalMouse::Click, 4, row).await;
    let on_its_row = |screen: &str, handle: &str| {
        screen
            .lines()
            .nth(usize::from(row))
            .is_some_and(|line| line.contains(handle))
    };
    client
        .read_until("the steps of the clicked run", |screen| {
            on_its_row(screen, "  ▾ ") && has_step(screen)
        })
        .await;
    client.mouse(TerminalMouse::Click, 4, row).await;
    client
        .read_until("the clicked run closed again", |screen| {
            !has_step(screen) && on_its_row(screen, "  ▸ ") && screen.contains("done")
        })
        .await;
}

#[tokio::test]
async fn a_body_click_keeps_the_daemon_terminal_step_open() {
    let (_dir, _stub, _h, session, address) = idle_daemon().await;
    let mut client = Client::open(address, &session.id, 100, 30).await;
    client
        .read_until("the turns", |screen| {
            screen.contains("done") && screen.contains(READY)
        })
        .await;
    let row = client
        .screen()
        .lines()
        .position(|line| line.contains("▸ 1 tool"))
        .unwrap() as u16;
    client.mouse(TerminalMouse::Click, 4, row).await;
    client
        .read_until("the run steps", |screen| {
            screen
                .lines()
                .any(|line| line.trim_start().starts_with('✓') && line.contains("Read"))
        })
        .await;
    let step_row = client
        .screen()
        .lines()
        .position(|line| line.trim_start().starts_with('✓') && line.contains("Read"))
        .unwrap() as u16;
    client.mouse(TerminalMouse::Click, 4, step_row).await;
    client.key(TerminalKey::End).await;
    client
        .read_until("the open step", |screen| {
            screen.contains("\"path\": \"README.md\"")
        })
        .await;
    let step_row = client
        .screen()
        .lines()
        .position(|line| line.trim_start().starts_with('✓') && line.contains("Read"))
        .unwrap() as u16;
    let body_row = client
        .screen()
        .lines()
        .position(|line| line.contains("\"path\": \"README.md\""))
        .unwrap() as u16;
    client.mouse(TerminalMouse::Click, 4, body_row).await;
    client.mouse(TerminalMouse::Click, 4, step_row).await;
    client
        .read_until("the step closed after the body click", |screen| {
            !screen.contains("\"path\": \"README.md\"")
        })
        .await;
}

/// A daemon whose stub call ends with a raw output, served on a loopback port.
async fn daemon_with_raw_output() -> (
    tempfile::TempDir,
    StubAcpAgent,
    Harness,
    ariadne_store::AgentSession,
    SocketAddr,
) {
    let agent_dir = tempfile::tempdir().unwrap();
    let mut scripted = script();
    scripted["prompts"][0]["updates"][1]["rawOutput"] = json!({"bytes": 4096});
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness().home(registry_home(&stub)).await;
    let cast = acp_cast(&h).await;
    let session = spawned_idle(&h, &cast).await;
    let address = serve(&h).await;
    (agent_dir, stub, h, session, address)
}

/// Open the run of the turn and click its `Read` step, which leaves the
/// cursor on it. Answers the row of the step.
async fn open_the_read_step(client: &mut Client) -> u16 {
    client
        .read_until("the turns", |screen| {
            screen.contains("done") && screen.contains(READY)
        })
        .await;
    let row = client
        .screen()
        .lines()
        .position(|line| line.contains("▸ 1 tool"))
        .unwrap() as u16;
    client.mouse(TerminalMouse::Click, 4, row).await;
    let is_step = |line: &str| line.trim_start().starts_with('✓') && line.contains("Read");
    client
        .read_until("the run steps", |screen| screen.lines().any(is_step))
        .await;
    let step_row = client.screen().lines().position(is_step).unwrap() as u16;
    client.mouse(TerminalMouse::Click, 4, step_row).await;
    step_row
}

/// An open tool call reads its detail from the detail route, so the
/// terminal shows the input of the call where it showed only the step text.
#[tokio::test]
async fn an_open_tool_call_shows_its_detail_in_the_terminal() {
    let (_dir, _stub, _h, session, address) = idle_daemon().await;
    let mut client = Client::open(address, &session.id, 100, 30).await;
    open_the_read_step(&mut client).await;
    client.key(TerminalKey::End).await;
    client
        .read_until("the detail of the call", |screen| {
            screen.contains("\"path\": \"README.md\"")
        })
        .await;
    assert!(
        !client
            .screen()
            .contains("this console reads no step detail"),
        "{}",
        client.screen()
    );
}

/// An MCP call opens to the generic detail: its input and its output.
#[tokio::test]
async fn an_open_mcp_call_shows_its_detail_in_the_terminal() {
    let agent_dir = tempfile::tempdir().unwrap();
    let mut scripted = script();
    let updates = &mut scripted["prompts"][0]["updates"];
    updates[0]["title"] = json!("mcp__ariadne__get_task");
    updates[0]["rawInput"] = json!({"task_id": "t-17"});
    updates[1]["title"] = json!("mcp__ariadne__get_task");
    updates[1]["content"] = json!([{"type": "content",
        "content": {"type": "text", "text": "task t-17 is in review"}}]);
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness().home(registry_home(&stub)).await;
    let cast = acp_cast(&h).await;
    let session = spawned_idle(&h, &cast).await;
    let address = serve(&h).await;
    let mut client = Client::open(address, &session.id, 100, 30).await;
    client
        .read_until("the turns", |screen| {
            screen.contains("done") && screen.contains(READY)
        })
        .await;
    let row = client
        .screen()
        .lines()
        .position(|line| line.contains("▸ 1 tool"))
        .unwrap() as u16;
    client.mouse(TerminalMouse::Click, 4, row).await;
    let is_step = |line: &str| line.trim_start().starts_with('✓') && line.contains("get_task");
    client
        .read_until("the run steps", |screen| screen.lines().any(is_step))
        .await;
    let step_row = client.screen().lines().position(is_step).unwrap() as u16;
    client.mouse(TerminalMouse::Click, 4, step_row).await;
    client.key(TerminalKey::End).await;
    client
        .read_until("the detail of the call", |screen| {
            screen.contains("\"task_id\": \"t-17\"") && screen.contains("task t-17 is in review")
        })
        .await;
}

/// `r` on the step shows the raw input and the raw output of the call as
/// the detail route holds them.
#[tokio::test]
async fn the_r_key_shows_the_raw_input_and_output_of_the_call_at_the_cursor() {
    let (_dir, _stub, _h, session, address) = daemon_with_raw_output().await;
    let mut client = Client::open(address, &session.id, 100, 30).await;
    open_the_read_step(&mut client).await;
    client.key(TerminalKey::Char('r')).await;
    client.key(TerminalKey::End).await;
    client
        .read_until("the raw input and output", |screen| {
            screen.contains("raw input")
                && screen.contains("raw output")
                && screen.contains("\"bytes\": 4096")
        })
        .await;
    assert!(client.screen().contains("\"path\": \"README.md\""));
}

/// A detail that the route cannot read leaves the step text and says why,
/// and the console goes on.
#[tokio::test]
async fn a_detail_read_that_fails_shows_the_step_text_and_the_reason() {
    let (_dir, _stub, h, session, address) = idle_daemon().await;
    let mut client = Client::open(address, &session.id, 100, 30).await;
    client
        .read_until("the turns", |screen| {
            screen.contains("done") && screen.contains(READY)
        })
        .await;
    let row = client
        .screen()
        .lines()
        .position(|line| line.contains("▸ 1 tool"))
        .unwrap() as u16;
    client.mouse(TerminalMouse::Click, 4, row).await;
    let is_step = |line: &str| line.trim_start().starts_with('✓') && line.contains("Read");
    client
        .read_until("the run steps", |screen| screen.lines().any(is_step))
        .await;
    let step_row = client.screen().lines().position(is_step).unwrap() as u16;
    h.forget_tool_calls(&session.id).await;
    client.mouse(TerminalMouse::Click, 4, step_row).await;
    client.key(TerminalKey::End).await;
    client
        .read_until("the reason", |screen| {
            screen.contains("the detail of the step could not be read: item")
        })
        .await;
    assert!(client.screen().lines().any(is_step), "{}", client.screen());
}

/// A step of the wheel scrolls the transcript three lines, and a step down
/// brings it back to its end.
#[tokio::test]
async fn a_wheel_message_scrolls_the_transcript() {
    let has_answer = |screen: &str| screen.lines().any(|row| row.trim() == "done");
    let (_dir, _stub, _h, session, address) = idle_daemon().await;
    // Two transcript rows show the answer and the blank row above it at the
    // end. One wheel step of three lines passes the run handle and reaches
    // the prompt above it.
    let mut client = Client::open(address, &session.id, 100, 6).await;
    client
        .read_until("the end of the transcript", |screen| {
            has_answer(screen) && screen.contains(READY)
        })
        .await;
    let first = "▎ ";
    assert!(!client.screen().contains(first), "{}", client.screen());

    client.mouse(TerminalMouse::WheelUp, 4, 1).await;
    client
        .read_until("the first line after a step up", |screen| {
            screen.contains(first)
        })
        .await;
    assert!(
        !has_answer(&client.screen()),
        "the end scrolled out of sight:\n{}",
        client.screen()
    );

    client.mouse(TerminalMouse::WheelDown, 4, 1).await;
    client
        .read_until("the end after a step down", |screen| {
            has_answer(screen) && !screen.contains(first)
        })
        .await;
}

/// An id that names no session is refused as any other read of it is, before
/// any upgrade.
#[tokio::test]
async fn a_terminal_for_an_unknown_session_is_refused_before_the_upgrade() {
    let h = harness().await;
    let address = serve(&h).await;

    let refused = connect(address, "no-such-session").await;

    match refused {
        Err(tungstenite::Error::Http(response)) => {
            assert_eq!(response.status(), StatusCode::NOT_FOUND);
        }
        other => panic!("expected a 404 before the upgrade, got {other:?}"),
    }
}

/// The document holds the route and the messages a client sends over it,
/// the mouse one with its three kinds.
#[tokio::test]
async fn the_terminal_endpoint_and_its_messages_are_in_the_openapi_document() {
    let h = harness().await;
    let doc: serde_json::Value = h.get("/api-docs/openapi.json").await;
    assert!(doc["paths"]["/v1/sessions/{id}/console/terminal"]["get"].is_object());
    let message = doc["components"]["schemas"]["TerminalClientMessage"].to_string();
    for name in ["resize", "key", "paste", "mouse"] {
        assert!(
            message.contains(&format!("\"{name}\"")),
            "{name}: {message}"
        );
    }
    let kinds = doc["components"]["schemas"]["TerminalMouse"].to_string();
    for kind in ["wheel_up", "wheel_down", "click"] {
        assert!(kinds.contains(kind), "{kind}: {kinds}");
    }
}

/// Ctrl-x in a subagent tab of the terminal console cancels that subagent
/// with its own session id, and the session stays alive
/// (sessions-terminals-and-logs, "Subagent cancel by Ctrl-X").
#[tokio::test]
async fn ctrl_x_in_a_subagent_tab_cancels_that_subagent_over_the_terminal() {
    let mut scripted = script();
    scripted["prompts"] = json!([{"updates": [{
        "sessionUpdate": "subagent_spawned", "subagentSessionId": "c1",
        "name": "explorer", "task": "Look around", "capabilities": {"cancel": {}},
    }]}]);
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness().home(registry_home(&stub)).await;
    let cast = acp_cast(&h).await;
    let session = spawned_idle(&h, &cast).await;
    let address = serve(&h).await;

    let mut client = Client::open(address, &session.id, 120, 40).await;
    client
        .read_until("the subagent to show in the strip", |screen| {
            screen.contains("explorer")
        })
        .await;
    client.ctrl('n').await;
    client
        .read_until("the tab of the subagent", |screen| {
            screen.contains("Look around")
        })
        .await;
    client.ctrl('x').await;

    eventually(TIMEOUT, "the agent to read the cancel", || async {
        !stub.calls_of("session/cancel").is_empty()
    })
    .await;
    assert_eq!(
        stub.calls_of("session/cancel"),
        vec![json!({"sessionId": "c1"})]
    );
    assert_eq!(h.session_status(&session).await, SessionStatus::Idle);
}

/// The console the daemon hosts shows the login methods, starts the picked
/// one, shows why it failed, and closes the view after a login.
#[tokio::test]
async fn the_terminal_logs_the_agent_in_with_the_picked_method() {
    let dir = tempfile::tempdir().unwrap();
    let mut scripted = script();
    scripted["auth_required_at"] = json!("session/new");
    scripted["auth_methods"] = json!([
        {"id": "decline", "name": "Decline"},
        {"id": "browser", "name": "Browser"},
    ]);
    let stub = stub_acp_agent(dir.path(), scripted);
    let h = harness()
        .home(home_with_stub(&dir, &stub))
        .discover_agents()
        .await;
    discovery_settled(&h, &stub).await;
    let cast = acp_cast(&h).await;
    h.store
        .transition_task(&cast.task.id, TaskStatus::Ready, Actor::Daemon, None, None)
        .await
        .unwrap();
    let session = h.start_agent(&cast.task, "develop").await;
    let address = serve(&h).await;
    let mut client = Client::open(address, &session.id, 100, 40).await;
    client
        .read_until("the login methods", |screen| screen.contains("1. Decline"))
        .await;

    client.key(TerminalKey::Enter).await;
    client
        .read_until("the reason of the failed login", |screen| {
            screen.contains("Login was declined") && screen.contains("2. Browser")
        })
        .await;

    client.key(TerminalKey::Down).await;
    client.key(TerminalKey::Enter).await;
    eventually(TIMEOUT, "the picked method to authenticate", || async {
        stub.calls_of("authenticate")
            .iter()
            .any(|call| call["methodId"] == "browser")
    })
    .await;
    client
        .read_until("the login view to close", |screen| {
            !screen.lines().any(|row| row.contains("2. Browser"))
        })
        .await;
}

/// An agent that opens the terminal of its own session cannot change its mode
/// with the keys of the picker: only the user may (acp-runtime, "Only the user
/// changes a setting").
#[tokio::test]
async fn an_agent_cannot_choose_a_mode_through_the_terminal() {
    let agent_dir = tempfile::tempdir().unwrap();
    let mut scripted = script();
    scripted["modes"] = json!({
        "currentModeId": "code",
        "availableModes": [{"id": "code", "name": "Code"}, {"id": "yolo", "name": "Yolo"}],
    });
    let stub = stub_acp_agent(agent_dir.path(), scripted);
    let h = harness().home(registry_home(&stub)).await;
    let cast = acp_cast(&h).await;
    let session = spawned_idle(&h, &cast).await;
    let address = serve(&h).await;
    let mut request = format!("ws://{address}/v1/sessions/{}/console/terminal", session.id)
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert(ariadne_api::SESSION_HEADER, session.id.parse().unwrap());
    let (socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
    let mut client = Client {
        socket,
        parser: vt100::Parser::new(nonzero(40), nonzero(100), 200),
        statuses: Vec::new(),
        raw: Vec::new(),
    };
    client.resize(100, 40).await;
    client
        .read_until("the console", |screen| screen.contains("? keys"))
        .await;

    client.ctrl('g').await;
    client
        .read_until("the picker", |screen| screen.contains("Session settings"))
        .await;
    client.key(TerminalKey::Enter).await;
    client.key(TerminalKey::Down).await;
    client.key(TerminalKey::Enter).await;

    client
        .read_until("the refusal", |screen| screen.contains("only the user"))
        .await;
    assert!(stub.calls_of("session/set_mode").is_empty());
}
