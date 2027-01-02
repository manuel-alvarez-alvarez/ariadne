//! The full-screen console at its public seams: frames into [`App::frame`],
//! terminal events into [`App::event`] and [`drive`], and what
//! [`App::render`] draws on ratatui's test backend and, byte for byte, on the
//! ANSI backend read back by a terminal emulator.

use std::sync::{Arc, Mutex};

use crossterm::event::{
    Event as TermEvent, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use futures_util::{StreamExt, stream};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use serde_json::{Value, json};

use ariadne_api::sessions::{
    AnswerQuestionRequest, InputAttachment, InputDelivery, QuestionAction, QuestionDto,
};
use ariadne_api::trajectory::QueuedMessageDto;
use ariadne_api::trajectory::{StepDto, ToolCallDetailDto, TrajectorySnapshotDto};

use super::*;
use crate::ansi::{AnsiBackend, Window};
use crate::app::draw::KEYS;
use crate::testing::{Tap, emulator, resize};
use crate::trajectory::fixtures::{snapshot, step, turn, update};

const WIDTH: u16 = 60;
const HEIGHT: u16 = 24;

fn key(code: KeyCode) -> TermEvent {
    TermEvent::Key(KeyEvent::new(code, KeyModifiers::NONE))
}

fn ctrl(character: char) -> TermEvent {
    TermEvent::Key(KeyEvent::new(
        KeyCode::Char(character),
        KeyModifiers::CONTROL,
    ))
}

fn click(row: u16) -> TermEvent {
    TermEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 4,
        row,
        modifiers: KeyModifiers::NONE,
    })
}

/// The release of the left button on the row `row`, which ends a click.
fn release(row: u16) -> TermEvent {
    TermEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Up(MouseButton::Left),
        column: 4,
        row,
        modifiers: KeyModifiers::NONE,
    })
}

/// A click: `press`, then the release of the button on the same cell. A
/// click on the transcript acts at the release.
fn clicked(app: &mut App, press: TermEvent) -> Action {
    let TermEvent::Mouse(mouse) = press else {
        panic!("a click is a press of the mouse: {press:?}");
    };
    let pressed = app.event(press);
    let released = app.event(TermEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Up(MouseButton::Left),
        ..mouse
    }));
    match pressed {
        Action::None => released,
        pressed => pressed,
    }
}

fn wheel(kind: MouseEventKind) -> TermEvent {
    TermEvent::Mouse(MouseEvent {
        kind,
        column: 4,
        row: 2,
        modifiers: KeyModifiers::NONE,
    })
}

fn typed(app: &mut App, text: &str) {
    for character in text.chars() {
        app.event(key(KeyCode::Char(character)));
    }
}

/// A completed turn with `prompt` and `answer`, `steps` steps and one tool
/// call that took two seconds.
fn done(id: &str, prompt: &str, answer: &str) -> Value {
    turn(
        id,
        "completed",
        json!({
            "prompt": {"id": id, "source": "console", "prompt_kind": null,
                       "content": [{"type": "text", "text": prompt}]},
            "ended_at": "2026-11-27T10:00:02Z",
            "activity": {"steps": 2, "tool_calls": 1, "files_changed": 0, "failed": 0,
                         "cancelled": 0, "thoughts": 0, "subagents": 0},
            "answer": [{"type": "text", "text": answer}]
        }),
    )
}

fn running(id: &str, prompt: &str, steps: Vec<Value>) -> Value {
    turn(
        id,
        "running",
        json!({
            "prompt": {"id": id, "source": "console", "prompt_kind": null,
                       "content": [{"type": "text", "text": prompt}]},
            "steps": steps,
        }),
    )
}

fn call(id: &str, turn: &str, title: &str, status: &str) -> Value {
    step(
        "tool_call",
        id,
        turn,
        json!({"title": title, "kind": "execute", "status": status,
               "subject": format!("{title} subject"),
               "started_at": "2026-11-27T10:00:00Z",
               "ended_at": if status == "running" { Value::Null } else { json!("2026-11-27T10:00:02Z") }}),
    )
}

fn snap(rev: u64, turns: Vec<Value>) -> Frame {
    Frame::Snapshot(Box::new(snapshot(rev, turns)), None)
}

fn app_with(turns: Vec<Value>) -> App {
    let mut app = App::new("s1");
    app.frame(snap(1, turns));
    app
}

/// The screen as drawn, with the one-column margin of the transcript.
fn draw_whole(app: &App, width: u16, height: u16) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| app.render(frame)).unwrap();
    rows(terminal.backend().buffer())
}

/// The screen without the margin of the transcript, so a row reads from the
/// column where its content starts.
fn draw(app: &App, width: u16, height: u16) -> Vec<String> {
    unmargined(app, draw_whole(app, width, height))
}

/// `screen` of `app` less the margin of the transcript rows.
fn unmargined(app: &App, screen: Vec<String>) -> Vec<String> {
    let transcript = match app.keys_open {
        true => 0,
        false => usize::from(app.layout.borrow().area.height),
    };
    screen
        .into_iter()
        .enumerate()
        .map(|(at, row)| match at < transcript {
            true => row.strip_prefix(' ').map(str::to_string).unwrap_or(row),
            false => row,
        })
        .collect()
}

fn rows(buffer: &Buffer) -> Vec<String> {
    let area = buffer.area;
    (0..area.height)
        .map(|y| {
            let mut row = String::new();
            let mut x = 0;
            while x < area.width {
                let symbol = unlinked(buffer[(x, y)].symbol());
                row.push_str(symbol);
                x += u16::try_from(unicode_width::UnicodeWidthStr::width(symbol).max(1)).unwrap();
            }
            row.trim_end().to_string()
        })
        .collect()
}

/// The text a cell draws, without the OSC 8 link that opens or closes in it.
fn unlinked(symbol: &str) -> &str {
    let text = match link_of(symbol) {
        Some((_, _, text)) => text,
        None => symbol,
    };
    text.strip_suffix("\x1b]8;;\x1b\\").unwrap_or(text)
}

/// The OSC 8 link that opens in a cell's symbol: its parameters, its target
/// and the text it draws. A run writes its target once, in its first cell.
fn link_of(symbol: &str) -> Option<(&str, &str, &str)> {
    let rest = symbol.strip_prefix("\x1b]8;")?;
    let (head, rest) = rest.split_once("\x1b\\")?;
    let (params, url) = head.split_once(';')?;
    let text = rest.strip_suffix("\x1b]8;;\x1b\\").unwrap_or(rest);
    Some((params, url, text))
}

fn count(screen: &[String], text: &str) -> usize {
    screen.iter().filter(|row| row.contains(text)).count()
}

/// The steps the stub host reads back, by turn.
type Steps = Vec<(String, Vec<StepDto>)>;
type PageReads = Arc<Mutex<Vec<(String, Option<String>, String, u32)>>>;

/// The host, in memory: what was sent, answered, cancelled and copied, and
/// the steps and questions it reads back.
#[derive(Clone, Default)]
struct Stub {
    sent: Arc<Mutex<Vec<String>>>,
    answers: Arc<Mutex<Vec<(String, AnswerQuestionRequest)>>>,
    cancels: Arc<Mutex<usize>>,
    /// The subagent ids cancelled, in order.
    subagent_cancels: Arc<Mutex<Vec<String>>>,
    copies: Arc<Mutex<Vec<String>>>,
    steps: Arc<Mutex<Steps>>,
    /// The turns whose steps were read.
    step_reads: Arc<Mutex<Vec<String>>>,
    page_reads: PageReads,
    page_size: Option<usize>,
    lane_headers: Vec<((String, String), TurnDto)>,
    /// The steps of each subagent, by turn and subagent id.
    lanes: Vec<((String, String), Vec<StepDto>)>,
    /// The detail of each step, by step id.
    details: Vec<(String, ToolCallDetailDto)>,
    /// Each read of a detail: the step id and whether it asked for raw.
    detail_reads: Arc<Mutex<Vec<(String, bool)>>>,
    questions: Vec<QuestionDto>,
    /// The method of each login request.
    logins: Arc<Mutex<Vec<Option<String>>>>,
    /// The reason that the next login attempt fails with.
    login_fails: Option<String>,
    /// Where set, one read of the login report ends only after a login: the
    /// read at `gated_read`, counted from zero.
    report_gate: Option<Arc<tokio::sync::Notify>>,
    gated_read: usize,
    report_reads: Arc<Mutex<usize>>,
    /// Whether each login after the first one is refused.
    refuses_second_login: bool,
    refuses: bool,
    /// The texts sent with `delivery: "now"`.
    sent_now: Arc<Mutex<Vec<String>>>,
    /// Whether a read that asks for raw fails.
    raw_fails: bool,
    /// The queue the session holds.
    queue: Arc<Mutex<Vec<QueuedMessageDto>>>,
    /// Whether the host takes attachments.
    attaches: bool,
    /// The paths of the working directory.
    files: Vec<String>,
    /// Each prompt sent with attachments.
    attached: AttachedPrompts,
    /// The starts of the queries whose paths never come.
    unanswered: Vec<&'static str>,
    /// The query whose paths come only once an image is read.
    late: Option<(&'static str, Arc<tokio::sync::Notify>)>,
}

type AttachedPrompts = Arc<Mutex<Vec<(String, Vec<InputAttachment>)>>>;

impl Host for Stub {
    fn attaches(&self) -> bool {
        self.attaches
    }

    async fn send_attached(
        &self,
        text: String,
        attachments: Vec<InputAttachment>,
        _: InputDelivery,
    ) -> Result<(), String> {
        self.attached.lock().unwrap().push((text, attachments));
        match self.refuses {
            true => Err("the agent of this session takes no images".into()),
            false => Ok(()),
        }
    }

    async fn files(&self, query: &str) -> Result<Vec<String>, String> {
        if self.unanswered.iter().any(|start| query.starts_with(start)) {
            std::future::pending::<()>().await;
        }
        if let Some((_, gate)) = self.late.as_ref().filter(|(held, _)| *held == query) {
            gate.notified().await;
        }
        Ok(self
            .files
            .iter()
            .filter(|path| path.contains(query))
            .cloned()
            .collect())
    }

    /// Each path that ends in `shot.png` is an image.
    async fn image(&self, path: &str) -> Result<InputAttachment, String> {
        if let Some((_, gate)) = &self.late {
            gate.notify_one();
        }
        match path.ends_with("shot.png") {
            true => Ok(png(path)),
            false => Err(format!("cannot read {path}")),
        }
    }

    async fn remove_queued(&self, id: &str) -> Result<QueuedMessageDto, String> {
        let mut queue = self.queue.lock().unwrap();
        match queue.iter().position(|message| message.id == id) {
            Some(at) => Ok(queue.remove(at)),
            None => Err("the message is not queued any more".into()),
        }
    }

    async fn queued(&self) -> Result<Vec<QueuedMessageDto>, String> {
        Ok(self.queue.lock().unwrap().clone())
    }

    async fn send(&self, text: String, delivery: InputDelivery) -> Result<(), String> {
        if delivery == InputDelivery::Now {
            self.sent_now.lock().unwrap().push(text.clone());
        }
        self.sent.lock().unwrap().push(text);
        match self.refuses {
            true => Err("the session takes no more input".into()),
            false => Ok(()),
        }
    }

    async fn answer(&self, question_id: &str, answer: AnswerQuestionRequest) -> Result<(), String> {
        self.answers
            .lock()
            .unwrap()
            .push((question_id.to_string(), answer));
        Ok(())
    }

    async fn login(&self, method_id: Option<String>) -> Result<(), String> {
        let second = {
            let mut logins = self.logins.lock().unwrap();
            logins.push(method_id);
            logins.len() > 1
        };
        if let Some(gate) = &self.report_gate {
            gate.notify_one();
        }
        match self.refuses || (second && self.refuses_second_login) {
            true => Err("a login attempt is in progress".into()),
            false => Ok(()),
        }
    }

    async fn login_report(&self) -> Result<Option<LoginReport>, String> {
        let read = {
            let mut reads = self.report_reads.lock().unwrap();
            *reads += 1;
            *reads - 1
        };
        if let Some(gate) = self
            .report_gate
            .as_ref()
            .filter(|_| read == self.gated_read)
        {
            gate.notified().await;
        }
        let attempted = !self.logins.lock().unwrap().is_empty();
        Ok(match (&self.login_fails, attempted) {
            (Some(reason), true) => Some(LoginReport {
                id: "e2".into(),
                reason: reason.clone(),
            }),
            _ => Some(LoginReport {
                id: "e1".into(),
                reason: "Authentication required".into(),
            }),
        })
    }

    async fn cancel(&self) {
        *self.cancels.lock().unwrap() += 1;
    }

    async fn cancel_subagent(&self, subagent_id: &str) {
        self.subagent_cancels
            .lock()
            .unwrap()
            .push(subagent_id.to_string());
    }

    async fn subagent_steps(
        &self,
        turn_id: &str,
        subagent_id: &str,
    ) -> Result<Vec<StepDto>, String> {
        self.lanes
            .iter()
            .find(|((turn, lane), _)| turn == turn_id && lane == subagent_id)
            .map(|(_, steps)| steps.clone())
            .ok_or_else(|| format!("no steps for {subagent_id}"))
    }

    async fn detail(&self, step_id: &str, raw: bool) -> Result<ToolCallDetailDto, String> {
        self.detail_reads
            .lock()
            .unwrap()
            .push((step_id.to_string(), raw));
        if raw && self.raw_fails {
            return Err("raw temporarily unavailable".into());
        }
        let mut detail = self
            .details
            .iter()
            .find(|(id, _)| id == step_id)
            .map(|(_, detail)| detail.clone())
            .ok_or_else(|| format!("no detail for {step_id}"))?;
        if !raw {
            detail.raw = None;
        }
        Ok(detail)
    }

    async fn steps(&self, turn_id: &str) -> Result<Vec<StepDto>, String> {
        self.step_reads.lock().unwrap().push(turn_id.to_string());
        self.steps
            .lock()
            .unwrap()
            .iter()
            .find(|(id, _)| id == turn_id)
            .map(|(_, steps)| steps.clone())
            .ok_or_else(|| format!("no steps for {turn_id}"))
    }

    async fn lane_turn(&self, turn_id: &str, lane: &str) -> Result<Option<TurnDto>, String> {
        Ok(self
            .lane_headers
            .iter()
            .find(|((turn, held), _)| turn == turn_id && held == lane)
            .map(|(_, turn)| turn.clone()))
    }

    async fn step_page(
        &self,
        turn_id: &str,
        before: Option<String>,
        lane: &str,
        limit: u32,
    ) -> Result<ariadne_api::trajectory::TrajectoryStepsDto, String> {
        self.page_reads.lock().unwrap().push((
            turn_id.to_string(),
            before.clone(),
            lane.to_string(),
            limit,
        ));
        let steps = if lane == MAIN_LANE {
            self.steps(turn_id).await?
        } else {
            self.subagent_steps(turn_id, lane).await?
        };
        // The daemon pages by place in the lane: the steps before the one
        // `before` names, and none where it names no step.
        let end = before.as_deref().map_or(steps.len(), |before| {
            steps
                .iter()
                .position(|step| crate::trajectory::step_id(step) == before)
                .unwrap_or_default()
        });
        let mut steps: Vec<_> = steps.into_iter().take(end).collect();
        let size = self.page_size.unwrap_or(limit as usize);
        let earlier_steps = steps.len().saturating_sub(size);
        steps.drain(..earlier_steps);
        Ok(ariadne_api::trajectory::TrajectoryStepsDto {
            steps,
            earlier_steps: earlier_steps as u64,
        })
    }

    async fn questions(&self) -> Result<Vec<QuestionDto>, String> {
        Ok(self.questions.clone())
    }

    fn copy(&self, text: String) {
        self.copies.lock().unwrap().push(text);
    }
}

/// Drive `app` on a test backend from `frames`, then `events`, then two
/// Ctrl-C, and give back what the last draw showed.
async fn run(
    app: &mut App,
    stub: &mut Stub,
    frames: Vec<Frame>,
    events: Vec<TermEvent>,
) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).unwrap();
    let (source, events) = after_frames(frames, events);
    drive(&mut terminal, source, stub, events, app)
        .await
        .unwrap();
    unmargined(app, rows(terminal.backend().buffer()))
}

type Events = std::pin::Pin<Box<dyn futures_util::Stream<Item = std::io::Result<TermEvent>>>>;

/// A source of `frames`, and a stream of `events` and then two Ctrl-C
/// that starts once the console has taken the last frame. The console
/// takes a key and a frame in turn, so the events wait for the frames.
fn after_frames(
    frames: Vec<Frame>,
    events: Vec<TermEvent>,
) -> (impl futures_util::Stream<Item = Result<Frame>>, Events) {
    let (taken, all_taken) = tokio::sync::oneshot::channel::<()>();
    let mut taken = Some(taken);
    let source = stream::iter(frames.into_iter().map(Ok)).chain(stream::poll_fn(move |_| {
        if let Some(taken) = taken.take() {
            let _ = taken.send(());
        }
        std::task::Poll::Pending
    }));
    let events = stream::once(all_taken)
        .filter_map(|_| async { None })
        .chain(stream::iter(
            events.into_iter().chain([ctrl('c'), ctrl('c')]).map(Ok),
        ))
        .chain(stream::pending());
    (source, Box::pin(events))
}

#[test]
fn a_turn_shows_its_prompt_one_activity_line_and_its_answer() {
    let app = app_with(vec![done("t1", "Run the tests", "All **tests** pass.")]);

    let screen = draw(&app, WIDTH, HEIGHT);

    assert_eq!(screen[0], "❯ Run the tests");
    assert_eq!(screen[1], "  ▸ ✓ 2s · 2 steps");
    assert_eq!(screen[2], "  All tests pass.");
    assert_eq!(screen[3], "");
}

#[test]
fn a_folded_running_turn_shows_no_step_and_a_new_call_adds_no_row() {
    let mut app = app_with(vec![running(
        "t1",
        "Build it",
        vec![
            call("c1", "t1", "First", "completed"),
            call("c2", "t1", "Second", "completed"),
            call("c3", "t1", "Third", "completed"),
            call("c4", "t1", "Fourth", "running"),
        ],
    )]);
    let before = draw(&app, WIDTH, HEIGHT);
    for title in ["First", "Second", "Third", "Fourth"] {
        assert_eq!(count(&before, title), 0, "{before:#?}");
    }

    app.frame(Frame::Update(update(
        2,
        json!([{"op": "item_upsert", "step": call("c5", "t1", "Fifth", "running")}]),
    )));

    assert_eq!(draw(&app, WIDTH, HEIGHT), before);
    app.event(ctrl('o'));
    let open = draw(&app, WIDTH, HEIGHT);
    for title in ["First", "Second", "Third", "Fourth", "Fifth"] {
        assert_eq!(count(&open, title), 1, "{title}: {open:#?}");
    }
}

#[test]
fn a_running_turn_draws_the_whole_answer_and_no_step() {
    let mut turn = running("t1", "Build it", vec![call("c1", "t1", "Work", "running")]);
    turn["answer"] = json!([{"type": "text", "text": "First paragraph.\n\nSecond paragraph."}]);
    let screen = draw(&app_with(vec![turn]), WIDTH, HEIGHT);
    assert_eq!(count(&screen, "First paragraph."), 1);
    assert_eq!(count(&screen, "Second paragraph."), 1);
    assert_eq!(count(&screen, "Work subject"), 0, "{screen:#?}");
}

fn streaming_answer() -> Value {
    let mut turn = running(
        "t2",
        "Two",
        vec![step(
            "message",
            "m2",
            "t2",
            json!({"content": [{"type": "text", "text": "second answer"}], "streaming": true}),
        )],
    );
    turn["answer"] = json!([{"type": "text", "text": "second answer"}]);
    turn
}

#[test]
fn a_streamed_append_updates_the_live_answer() {
    let mut app = app_with(vec![streaming_answer()]);
    app.frame(Frame::Update(update(
        2,
        json!([{
            "op": "text_append", "turn_id": "t2", "item_id": "m2",
            "text": "\n\nAnother paragraph."
        }]),
    )));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(count(&screen, "Another paragraph."), 1, "{screen:#?}");
}

#[tokio::test]
async fn an_open_running_turn_reads_all_steps_after_it_finishes() {
    let latest = call("c2", "t1", "Latest", "completed");
    let mut app = app_with(vec![running("t1", "Build it", vec![latest.clone()])]);
    app.event(ctrl('o'));
    let mut stub = Stub::default();
    stub.steps.lock().unwrap().push((
        "t1".into(),
        vec![
            serde_json::from_value(call("c1", "t1", "Earlier", "completed")).unwrap(),
            serde_json::from_value(latest).unwrap(),
        ],
    ));
    let closed = Frame::Update(update(
        2,
        json!([{
            "op": "turn_upsert", "turn": done("t1", "Build it", "Done.")
        }]),
    ));
    let screen = run(&mut app, &mut stub, vec![closed], vec![]).await;
    assert_eq!(count(&screen, "Earlier subject"), 1);
    assert_eq!(count(&screen, "Latest subject"), 1);
}

#[test]
fn a_call_whose_command_is_being_written_says_so_until_it_runs() {
    let row = |writing: bool| {
        let mut call = call("c1", "t1", "Terminal", "running");
        call["subject"] = Value::Null;
        call["writing_command"] = json!(writing);
        let mut app = app_with(vec![running("t1", "Fix it", vec![call])]);
        app.event(ctrl('o'));
        draw(&app, 80, 24)
            .into_iter()
            .find(|row| row.contains(" $ "))
            .expect("the row of the call")
    };
    let writing = row(true);
    assert!(
        writing.contains(&format!(
            "{} $ Writing the command…",
            crate::theme::CALL_PENDING
        )),
        "{writing}"
    );
    let runs = row(false);
    assert!(
        runs.contains(&format!("{} $ Terminal", crate::theme::CALL_RUNNING)),
        "{runs}"
    );
}

#[tokio::test]
async fn an_open_turn_shows_a_row_per_step_with_its_status_kind_subject_and_duration() {
    let mut app = App::new("s1");
    let mut stub = Stub::default();
    let steps: Vec<StepDto> = [
        call("c1", "t1", "Bash", "completed"),
        call("c2", "t1", "Edit", "failed"),
        step(
            "message",
            "m1",
            "t1",
            json!({"content": [{"type": "text", "text": "Done.\nMore."}]}),
        ),
    ]
    .into_iter()
    .map(|value| serde_json::from_value(value).unwrap())
    .collect();
    stub.steps.lock().unwrap().push(("t1".into(), steps));

    // Ctrl-O opens the newest turn: a closed one, whose steps the host reads.
    let screen = run(
        &mut app,
        &mut stub,
        vec![snap(1, vec![done("t1", "Fix it", "Fixed.")])],
        vec![ctrl('o')],
    )
    .await;

    assert_eq!(screen[1], "  ▾ ✓ 2s · 2 steps");
    assert_eq!(screen[2], flush("    ✓ $ Bash · Bash subject", "2s"));
    assert_eq!(screen[3], flush("    ✗ $ Edit · Edit subject", "2s"));
    assert_eq!(screen[4], "    ✓ message    Done.");
    assert_eq!(screen[5], "  Fixed.");
}

#[test]
fn ctrl_o_opens_and_closes_the_newest_turn() {
    let mut app = app_with(vec![
        done("t1", "Old", "a"),
        running("t2", "New", vec![call("c1", "t2", "Bash", "completed")]),
    ]);

    app.event(ctrl('o'));
    let open = draw(&app, WIDTH, HEIGHT);
    app.event(ctrl('o'));
    let closed = draw(&app, WIDTH, HEIGHT);

    assert!(open.iter().any(|row| row.starts_with("  ▾ ")), "{open:#?}");
    assert!(
        open.iter().any(|row| row.starts_with("  ▸ ✓")),
        "the old turn stays closed: {open:#?}"
    );
    assert!(
        !closed.iter().any(|row| row.starts_with("  ▾ ")),
        "{closed:#?}"
    );
}

#[test]
fn enter_sends_the_prompt_and_it_shows_queued_until_a_turn_holds_it() {
    let mut app = app_with(vec![done("t1", "First", "a")]);
    typed(&mut app, "Second");

    let action = app.event(key(KeyCode::Enter));
    let queued = draw(&app, WIDTH, HEIGHT);
    app.frame(Frame::Update(update(
        2,
        json!([{"op": "turn_upsert", "turn": running("t2", "Second", vec![])}]),
    )));
    let held = draw(&app, WIDTH, HEIGHT);

    assert_eq!(action, Action::Send("Second".into()));
    assert_eq!(count(&queued, "▎ Second"), 1, "{queued:#?}");
    assert_eq!(count(&queued, "○ queued"), 1, "{queued:#?}");
    assert_eq!(count(&held, "▎ Second"), 1, "{held:#?}");
    assert_eq!(count(&held, "queued"), 0, "{held:#?}");
}

#[test]
fn the_daemons_queue_shows_queued_to_a_console_that_did_not_send_it() {
    let mut snapshot = snapshot(1, vec![done("t1", "First", "a")]);
    snapshot.session.queued = vec![ariadne_api::trajectory::QueuedMessageDto {
        id: "q1".into(),
        text: "Second".into(),
    }];
    let mut app = App::new("s1");

    app.frame(Frame::Snapshot(Box::new(snapshot), None));

    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(count(&screen, "▎ Second"), 0, "{screen:#?}");
    assert_eq!(count(&screen, "○ queued  Second"), 1, "{screen:#?}");
}

#[test]
fn a_sent_prompt_that_the_daemon_queues_shows_once() {
    let mut app = app_with(vec![done("t1", "First", "a")]);
    typed(&mut app, "Second");
    app.event(key(KeyCode::Enter));
    let mut snapshot = snapshot(2, vec![done("t1", "First", "a")]);
    snapshot.session.queued = vec![ariadne_api::trajectory::QueuedMessageDto {
        id: "q1".into(),
        text: "Second".into(),
    }];

    app.frame(Frame::Snapshot(Box::new(snapshot), None));

    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(count(&screen, "▎ Second"), 0, "{screen:#?}");
    assert_eq!(count(&screen, "○ queued  Second"), 1, "{screen:#?}");
}

/// A session with a running turn `t1`, which takes a message sent now as
/// `send_now` says.
fn busy(send_now: &str) -> App {
    let turns = vec![running("t1", "Work", vec![])];
    let mut snapshot = snapshot(1, turns);
    snapshot.session.running_turn_id = Some("t1".into());
    snapshot.session.send_now = serde_json::from_value(json!(send_now)).unwrap();
    let mut app = App::new("s1");
    app.frame(Frame::Snapshot(Box::new(snapshot), None));
    app
}

#[test]
fn ctrl_s_sends_the_draft_now_and_enter_queues_it() {
    let mut app = busy("steer");
    typed(&mut app, "Later");
    let queued = app.event(key(KeyCode::Enter));
    typed(&mut app, "Now");
    let now = app.event(ctrl('s'));
    let empty = app.event(ctrl('s'));

    assert_eq!(queued, Action::Send("Later".into()));
    assert_eq!(now, Action::SendNow("Now".into()));
    assert!(app.input.is_empty());
    assert_ne!(empty, Action::SendNow(String::new()));
}

/// A console on a running turn, with the messages of `texts` queued behind
/// it as `q1`, `q2` and so on.
fn queueing(texts: &[&str]) -> App {
    let mut app = App::new("s1");
    app.frame(queueing_frame(texts));
    app
}

fn queueing_frame(texts: &[&str]) -> Frame {
    let mut snapshot = snapshot(1, vec![running("t1", "Work", vec![])]);
    snapshot.session.running_turn_id = Some("t1".into());
    snapshot.session.queued = queued_messages(texts);
    Frame::Snapshot(Box::new(snapshot), None)
}

fn queued_messages(texts: &[&str]) -> Vec<QueuedMessageDto> {
    texts
        .iter()
        .enumerate()
        .map(|(at, text)| QueuedMessageDto {
            id: format!("q{}", at + 1),
            text: (*text).into(),
        })
        .collect()
}

#[test]
fn the_queued_messages_stand_above_the_input_box_in_order() {
    let app = queueing(&["first", "second"]);

    let screen = draw(&app, WIDTH, HEIGHT);

    let at = |text: &str| {
        screen
            .iter()
            .position(|row| row.contains(text))
            .unwrap_or_else(|| panic!("{text}: {screen:#?}"))
    };
    assert!(
        at("○ queued  first") < at("○ queued  second"),
        "{screen:#?}"
    );
    assert!(at("○ queued  second") < at("❯"), "{screen:#?}");
}

#[test]
fn ctrl_s_on_an_empty_box_sends_the_first_queued_message() {
    for send_now in ["steer", "interrupt"] {
        let mut app = queueing(&["first", "second"]);
        let mut session = app.view.as_ref().unwrap().session().clone();
        session.send_now = serde_json::from_value(json!(send_now)).unwrap();
        app.frame(Frame::Update(update(
            2,
            json!([{"op": "session_patch", "session": session}]),
        )));

        assert_eq!(app.event(ctrl('s')), Action::SendQueued("q1".into()));
    }
}

#[test]
fn ctrl_s_sends_no_queued_message_while_a_question_or_a_permission_waits() {
    let waiting = |frame: Frame| {
        let Frame::Snapshot(mut snapshot, place) = frame else {
            panic!("a snapshot opens the console");
        };
        snapshot.session.queued = vec![QueuedMessageDto {
            id: "q1".into(),
            text: "first".into(),
        }];
        let mut app = App::new("s1");
        app.frame(Frame::Snapshot(snapshot, place));
        app
    };

    let mut unread = waiting(asking());
    assert_eq!(unread.event(ctrl('s')), Action::None);

    let mut blank = waiting(asking());
    blank.questions_read(vec![form()]);
    blank.input.pull("  ");
    assert_eq!(blank.event(ctrl('s')), Action::None);

    let turn = running("t1", "Work", vec![permission()]);
    let asked = Frame::Snapshot(Box::new(snapshot(1, vec![turn])), None);
    assert_eq!(waiting(asked).event(ctrl('s')), Action::None);
}

#[test]
fn ctrl_s_on_an_empty_box_with_no_queued_message_sends_nothing() {
    let mut app = queueing(&[]);

    assert_eq!(app.event(ctrl('s')), Action::None);
}

#[test]
fn ctrl_q_gives_the_queue_the_keys_to_edit_remove_move_and_send() {
    let mut app = queueing(&["first", "second"]);
    app.event(ctrl('q'));
    app.event(key(KeyCode::Down));

    assert_eq!(app.zone(), Zone::Queue);
    assert_eq!(
        app.event(TermEvent::Key(KeyEvent::new(
            KeyCode::Up,
            KeyModifiers::SHIFT
        ))),
        Action::MoveQueued {
            id: "q2".into(),
            position: 0
        }
    );
    assert_eq!(
        app.event(TermEvent::Key(KeyEvent::new(
            KeyCode::Down,
            KeyModifiers::SHIFT
        ))),
        Action::None,
        "the last message goes no further down"
    );
    assert_eq!(app.event(ctrl('s')), Action::SendQueued("q2".into()));
    assert_eq!(
        app.event(key(KeyCode::Char('d'))),
        Action::RemoveQueued("q2".into())
    );
    assert_eq!(
        app.event(key(KeyCode::Enter)),
        Action::EditQueued("q2".into())
    );
    assert_eq!(app.zone(), Zone::Input);
    app.event(ctrl('q'));
    app.event(key(KeyCode::Esc));
    assert_eq!(app.zone(), Zone::Input);
}

#[test]
fn ctrl_q_with_an_empty_queue_leaves_the_keys_in_the_box() {
    let mut app = queueing(&[]);

    app.event(ctrl('q'));

    assert_eq!(app.zone(), Zone::Input);
}

#[tokio::test]
async fn a_message_edited_from_the_queue_goes_back_to_the_box_ahead_of_the_draft() {
    let mut app = queueing(&["first"]);
    typed(&mut app, "draft");
    let mut stub = Stub {
        queue: Arc::new(Mutex::new(queued_messages(&["first"]))),
        ..Stub::default()
    };

    run(
        &mut app,
        &mut stub,
        vec![queueing_frame(&["first"])],
        vec![ctrl('q'), key(KeyCode::Enter)],
    )
    .await;

    assert_eq!(app.input.joined(), "first\ndraft");
    assert!(stub.queue.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_refused_change_is_said_and_the_queue_is_read_again() {
    let mut app = queueing(&["gone", "kept"]);
    let mut stub = Stub {
        queue: Arc::new(Mutex::new(vec![
            queued_messages(&["gone", "kept"]).remove(1),
        ])),
        ..Stub::default()
    };

    let screen = run(
        &mut app,
        &mut stub,
        vec![queueing_frame(&["gone", "kept"])],
        vec![ctrl('q'), key(KeyCode::Char('d'))],
    )
    .await;

    assert_eq!(count(&screen, "not queued any more"), 1, "{screen:#?}");
    assert_eq!(count(&screen, "○ queued  gone"), 0, "{screen:#?}");
    assert_eq!(count(&screen, "○ queued  kept"), 1, "{screen:#?}");
    assert!(app.input.is_empty());
}

#[test]
fn ctrl_s_on_an_empty_box_starts_no_login() {
    let mut app = App::new("s1");
    app.frame(waiting_for_login());
    draw(&app, 90, 40);

    let sent = app.event(ctrl('s'));
    let entered = app.event(key(KeyCode::Enter));

    assert_eq!(sent, Action::None);
    assert_ne!(entered, Action::None, "Enter still starts the picked login");
}

#[test]
fn ctrl_s_sends_the_draft_from_the_transcript_zone_too() {
    let mut app = busy("steer");
    typed(&mut app, "Now");
    app.event(key(KeyCode::Tab));

    assert_eq!(app.event(ctrl('s')), Action::SendNow("Now".into()));
}

#[test]
fn ctrl_s_between_turns_sends_as_enter_does() {
    let mut app = app_with(vec![done("t1", "First", "a")]);
    typed(&mut app, "Second");

    let action = app.event(ctrl('s'));
    let screen = draw(&app, WIDTH, HEIGHT);

    assert_eq!(action, Action::SendNow("Second".into()));
    assert_eq!(count(&screen, "○ queued"), 1, "{screen:#?}");
    assert_eq!(count(&screen, "ctrl-s"), 0, "{screen:#?}");
}

/// The row of the screen that closes the input box.
fn footer(screen: &[String]) -> &str {
    &screen[lower_rule(screen)]
}

#[test]
fn ctrl_s_between_turns_adds_a_prompt_of_a_queued_text_as_enter_does() {
    let queued_after = |press: TermEvent| {
        let mut app = app_with(vec![done("t1", "First", "a")]);
        typed(&mut app, "Again");
        app.event(key(KeyCode::Enter));
        typed(&mut app, "Again");
        app.event(press);
        count(&draw(&app, WIDTH, HEIGHT), "○ queued")
    };

    assert_eq!(queued_after(key(KeyCode::Enter)), 2);
    assert_eq!(queued_after(ctrl('s')), 2);
}

#[test]
fn the_footer_names_what_ctrl_s_does_while_a_turn_runs() {
    let steer = draw(&busy("steer"), WIDTH, HEIGHT);
    let interrupt = draw(&busy("interrupt"), WIDTH, HEIGHT);

    assert!(footer(&steer).ends_with(" ctrl-s steer ─"), "{steer:#?}");
    assert!(
        footer(&interrupt).ends_with(" ctrl-s interrupt and send ─"),
        "{interrupt:#?}"
    );
}

#[test]
fn a_footer_with_no_room_for_the_whole_hint_shows_no_part_of_it() {
    let screen = draw(&busy("interrupt"), 24, HEIGHT);

    assert!(!footer(&screen).contains("ctrl"), "{screen:#?}");
}

#[test]
fn ctrl_s_answers_a_pending_permission_as_enter_does_and_shows_no_hint() {
    let mut app = busy("steer");
    let permission = step("permission", "p1", "t1", json!({}));
    let mut turn = running("t1", "Work", vec![permission.clone()]);
    turn["attention"] = json!([permission]);
    app.frame(Frame::Update(update(
        2,
        json!([{"op": "turn_upsert", "turn": turn}]),
    )));
    app.event(ctrl('o'));
    let screen = draw(&app, WIDTH, 40);

    let action = app.event(ctrl('s'));

    assert_eq!(count(&screen, "ctrl-s"), 0, "{screen:#?}");
    assert_eq!(action, Action::Send("yes".into()));
}

#[test]
fn ctrl_s_answers_an_open_question_as_enter_does_and_shows_no_hint() {
    let answered = |press: TermEvent| {
        let mut app = App::new("s1");
        app.frame(asking());
        app.questions_read(vec![form()]);
        let screen = draw(&app, WIDTH, HEIGHT);
        (app.event(press), screen)
    };

    let (enter, _) = answered(key(KeyCode::Enter));
    let (sent, screen) = answered(ctrl('s'));

    assert!(matches!(enter, Action::Answer { .. }), "{enter:?}");
    assert_eq!(sent, enter);
    assert_eq!(count(&screen, "ctrl-s"), 0, "{screen:#?}");
}

#[test]
fn a_steered_message_shows_where_the_agent_took_it_and_is_no_longer_queued() {
    let mut app = busy("steer");
    typed(&mut app, "Use tabs");
    app.event(ctrl('s'));
    let said = |id: &str, text: &str, source: Value| {
        step(
            "message",
            id,
            "t1",
            json!({"content": [{"type": "text", "text": text}], "source": source}),
        )
    };
    let mut turn = running("t1", "Work", vec![]);
    turn["segments"] = json!([
        {"type": "message", "id": "m1"},
        {"type": "message", "id": "m2"},
        {"type": "message", "id": "m3"}
    ]);
    app.frame(Frame::Update(update(
        2,
        json!([
            {"op": "turn_upsert", "turn": turn},
            {"op": "item_upsert", "step": said("m1", "I write spaces.", Value::Null)},
            {"op": "item_upsert", "step": said("m2", "Use tabs", json!("console"))},
            {"op": "item_upsert", "step": said("m3", "I write tabs.", Value::Null)},
        ]),
    )));

    let screen = draw(&app, WIDTH, 40);

    let at = |text: &str| {
        screen
            .iter()
            .position(|row| row.contains(text))
            .unwrap_or_else(|| panic!("{text}: {screen:#?}"))
    };
    assert!(
        at("I write spaces.") < at("▎ Use tabs") && at("▎ Use tabs") < at("I write tabs."),
        "{screen:#?}"
    );
    assert_eq!(count(&screen, "Use tabs"), 1, "{screen:#?}");
    assert_eq!(count(&screen, "queued"), 0, "{screen:#?}");
}

#[tokio::test]
async fn a_message_sent_now_reaches_the_host_as_now_and_enter_as_queue() {
    let mut app = App::new("s1");
    let mut stub = Stub::default();
    let mut events: Vec<TermEvent> = "a".chars().map(|c| key(KeyCode::Char(c))).collect();
    events.push(key(KeyCode::Enter));
    events.push(key(KeyCode::Char('b')));
    events.push(ctrl('s'));

    run(&mut app, &mut stub, vec![snap(1, vec![])], events).await;

    assert_eq!(*stub.sent.lock().unwrap(), ["a", "b"]);
    assert_eq!(*stub.sent_now.lock().unwrap(), ["b"]);
}

#[tokio::test]
async fn a_refused_prompt_is_said_under_the_transcript_and_is_no_longer_queued() {
    let mut app = App::new("s1");
    let mut stub = Stub {
        refuses: true,
        ..Stub::default()
    };
    let mut events: Vec<TermEvent> = "Again".chars().map(|c| key(KeyCode::Char(c))).collect();
    events.push(key(KeyCode::Enter));

    let screen = run(&mut app, &mut stub, vec![snap(1, vec![])], events).await;

    assert_eq!(*stub.sent.lock().unwrap(), ["Again"]);
    assert_eq!(
        count(&screen, "✗ the session takes no more input"),
        1,
        "{screen:#?}"
    );
    assert_eq!(count(&screen, "queued"), 0, "{screen:#?}");
}

#[test]
fn up_and_down_move_through_the_rows_then_through_the_prompt_history() {
    let mut app = app_with(vec![
        done("t1", "first prompt", "a"),
        done("t2", "second prompt", "b"),
    ]);
    // Two rows in the box: Up goes to the first row before the history.
    typed(&mut app, "top");
    app.event(TermEvent::Key(KeyEvent::new(
        KeyCode::Enter,
        KeyModifiers::ALT,
    )));
    typed(&mut app, "bottom");

    app.event(key(KeyCode::Up));
    assert_eq!(
        app.input.joined(),
        "top\nbottom",
        "the first Up moves a row"
    );
    app.event(key(KeyCode::Up));
    assert_eq!(app.input.joined(), "second prompt");
    app.event(key(KeyCode::Up));
    assert_eq!(app.input.joined(), "first prompt");
    app.event(key(KeyCode::Down));
    app.event(key(KeyCode::Down));
    assert_eq!(app.input.joined(), "top\nbottom", "the draft comes back");
}

#[test]
fn tab_gives_the_keys_to_the_transcript_and_tab_escape_or_a_typed_character_gives_them_back() {
    let mut app = app_with(vec![done("t1", "One", "a")]);

    for back in [
        key(KeyCode::Tab),
        key(KeyCode::Esc),
        key(KeyCode::Char('x')),
    ] {
        app.event(key(KeyCode::Tab));
        assert_eq!(app.zone(), Zone::Transcript);
        let screen = draw(&app, WIDTH, HEIGHT);
        assert!(!screen.last().unwrap().contains("copy"), "{screen:#?}");
        app.event(back);
        assert_eq!(app.zone(), Zone::Input);
    }
    assert_eq!(app.input.joined(), "x", "the typed character is in the box");
}

#[test]
fn the_cursor_walks_turns_and_steps_with_the_arrows_and_j_and_k() {
    let mut app = app_with(vec![
        done("t1", "One", "a"),
        running(
            "t2",
            "Two",
            vec![
                call("c1", "t2", "Bash", "completed"),
                call("c2", "t2", "Read", "running"),
            ],
        ),
    ]);
    app.event(ctrl('o'));
    app.event(key(KeyCode::Tab));
    let at = |app: &App| app.cursor.clone();

    assert_eq!(at(&app), Some(Item::Turn("t2".into())));
    app.event(key(KeyCode::Down));
    assert_eq!(
        at(&app),
        Some(Item::Step {
            turn: "t2".into(),
            step: "c1".into()
        })
    );
    app.event(key(KeyCode::Char('j')));
    assert_eq!(
        at(&app),
        Some(Item::Step {
            turn: "t2".into(),
            step: "c2".into()
        })
    );
    app.event(key(KeyCode::Char('k')));
    app.event(key(KeyCode::Up));
    app.event(key(KeyCode::Up));
    assert_eq!(at(&app), Some(Item::Turn("t1".into())));

    // The cursor marks its line, reversed, in the transcript zone.
    let mut terminal = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).unwrap();
    terminal.draw(|frame| app.render(frame)).unwrap();
    let buffer = terminal.backend().buffer();
    assert!(buffer[(4, 1)].bg == ratatui::style::Color::Rgb(40, 44, 52));
    assert!(
        !buffer[(4, 0)]
            .modifier
            .contains(ratatui::style::Modifier::REVERSED)
    );
}

#[test]
fn enter_and_right_open_the_item_and_left_closes_it_or_goes_to_its_turn() {
    let mut app = app_with(vec![running(
        "t1",
        "One",
        vec![call("c1", "t1", "Bash", "completed")],
    )]);
    app.event(key(KeyCode::Tab));

    app.event(key(KeyCode::Enter));
    assert!(app.open.contains(&Item::Turn("t1".into())));
    app.event(key(KeyCode::Down));
    app.event(key(KeyCode::Right));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert!(
        screen.iter().any(|row| row == "      reading the detail…"),
        "an open call reads its detail: {screen:#?}"
    );
    // A host that reads no detail leaves the call with what its step says.
    app.detail_read("c1".into(), false, Err("no detail here".into()));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert!(
        screen.iter().any(|row| row == "      Bash · Bash subject"),
        "an open step shows what it says whole under its row: {screen:#?}"
    );
    assert!(
        screen.iter().any(|row| row == "      no detail here"),
        "{screen:#?}"
    );

    app.event(key(KeyCode::Left));
    assert!(!app.open.contains(&Item::Step {
        turn: "t1".into(),
        step: "c1".into()
    }));
    app.event(key(KeyCode::Left));
    assert_eq!(app.cursor, Some(Item::Turn("t1".into())));
    app.event(key(KeyCode::Left));
    assert!(!app.open.contains(&Item::Turn("t1".into())));
}

#[test]
fn home_and_end_go_to_the_first_and_the_newest_turn() {
    let mut app = app_with(vec![
        done("t1", "One", "a"),
        done("t2", "Two", "b"),
        done("t3", "Three", "c"),
    ]);
    app.event(key(KeyCode::Tab));

    app.event(key(KeyCode::Home));
    assert_eq!(app.cursor, Some(Item::Turn("t1".into())));
    app.event(key(KeyCode::End));
    assert_eq!(app.cursor, Some(Item::Turn("t3".into())));
}

#[tokio::test]
async fn y_copies_the_item_at_the_cursor_to_the_clipboard() {
    let mut app = App::new("s1");
    let mut stub = Stub::default();

    run(
        &mut app,
        &mut stub,
        vec![snap(1, vec![done("t1", "Run the tests", "All pass.")])],
        vec![key(KeyCode::Tab), key(KeyCode::Char('y'))],
    )
    .await;

    let copies = stub.copies.lock().unwrap();
    assert_eq!(copies.len(), 1);
    assert!(copies[0].contains("USER  Run the tests"), "{copies:?}");
    assert!(copies[0].contains("AGENT  All pass."), "{copies:?}");
}

#[tokio::test]
async fn escape_cancels_the_running_turn() {
    let mut app = App::new("s1");
    let mut stub = Stub::default();

    run(
        &mut app,
        &mut stub,
        vec![snap(1, vec![running("t1", "Work", vec![])])],
        vec![key(KeyCode::Esc)],
    )
    .await;

    assert_eq!(*stub.cancels.lock().unwrap(), 1);
}

/// One running subagent `Explore` of turn `t1`, which permits cancel or not.
fn one_running_subagent(can_cancel: bool) -> Frame {
    let mut explore = subagent("sub1", "t1", "Explore", "running", "2026-11-27T10:00:00Z");
    explore["can_cancel"] = json!(can_cancel);
    with_subagents(1, vec![done("t1", "Fix it", "Fixed.")], &[explore])
}

/// The running subagent `sub1` of turn `t1`, which permits cancel.
fn cancellable_running_subagent() -> Value {
    let mut explore = subagent("sub1", "t1", "Explore", "running", "2026-11-27T10:00:00Z");
    explore["can_cancel"] = json!(true);
    explore
}

#[tokio::test]
async fn ctrl_x_in_a_subagent_tab_cancels_that_subagent_only() {
    let mut app = App::new("s1");
    let mut stub = Stub::default();

    let screen = run(
        &mut app,
        &mut stub,
        vec![one_running_subagent(true)],
        vec![ctrl('n'), ctrl('x')],
    )
    .await;
    assert!(
        screen.iter().any(|row| row.contains("Explore task")),
        "{screen:#?}"
    );

    assert_eq!(*stub.subagent_cancels.lock().unwrap(), vec!["sub1"]);
    assert_eq!(*stub.cancels.lock().unwrap(), 0);
}

#[tokio::test]
async fn ctrl_x_in_a_subagent_tab_sends_nothing_when_it_does_not_permit_cancel() {
    let mut app = App::new("s1");
    let mut stub = Stub::default();

    run(
        &mut app,
        &mut stub,
        vec![one_running_subagent(false)],
        vec![ctrl('n'), ctrl('x')],
    )
    .await;

    assert!(stub.subagent_cancels.lock().unwrap().is_empty());
    assert_eq!(*stub.cancels.lock().unwrap(), 0);
}

#[tokio::test]
async fn ctrl_x_sends_nothing_for_a_subagent_that_has_ended_though_it_permits_cancel() {
    let mut app = App::new("s1");
    let mut stub = Stub::default();
    let mut explore = subagent("sub1", "t1", "Explore", "completed", "2026-11-27T10:00:00Z");
    explore["can_cancel"] = json!(true);

    run(
        &mut app,
        &mut stub,
        vec![with_subagents(
            1,
            vec![done("t1", "Fix it", "Fixed.")],
            &[explore],
        )],
        vec![ctrl('n'), ctrl('x')],
    )
    .await;

    assert!(stub.subagent_cancels.lock().unwrap().is_empty());
    assert_eq!(*stub.cancels.lock().unwrap(), 0);
}

/// The help overlay, opened in the tab on the screen: `?` in an empty box.
/// It is drawn on a screen tall enough for every group.
async fn help_over(frames: Vec<Frame>, events: Vec<TermEvent>) -> Vec<String> {
    let mut app = App::new("s1");
    let mut stub = Stub::default();
    let mut keys = events;
    keys.push(key(KeyCode::Char('?')));
    run(&mut app, &mut stub, frames, keys).await;
    draw(&app, 348, 120)
}

#[tokio::test]
async fn help_lists_ctrl_x_only_in_a_subagent_tab_whose_subagent_permits_cancel() {
    let offered = help_over(vec![one_running_subagent(true)], vec![ctrl('n')]).await;
    assert!(
        offered.iter().any(|row| row.contains("cancel it")),
        "{offered:#?}"
    );

    let refused = help_over(vec![one_running_subagent(false)], vec![ctrl('n')]).await;
    assert!(
        !refused.iter().any(|row| row.contains("cancel it")),
        "{refused:#?}"
    );

    let main = help_over(vec![one_running_subagent(true)], vec![]).await;
    assert!(
        !main.iter().any(|row| row.contains("cancel it")),
        "{main:#?}"
    );
}

#[tokio::test]
async fn ctrl_x_on_main_cancels_no_subagent_and_escape_still_cancels_the_turn() {
    let mut app = App::new("s1");
    let mut stub = Stub::default();

    run(
        &mut app,
        &mut stub,
        vec![with_subagents(
            1,
            vec![running("t1", "Work", vec![])],
            &[cancellable_running_subagent()],
        )],
        vec![ctrl('x'), key(KeyCode::Esc)],
    )
    .await;

    assert!(stub.subagent_cancels.lock().unwrap().is_empty());
    assert_eq!(*stub.cancels.lock().unwrap(), 1);
}

/// Twenty turns: more than a screen of 24 rows holds.
fn many() -> Vec<Value> {
    (1..=20)
        .map(|n| {
            done(
                &format!("t{n:02}"),
                &format!("prompt {n}"),
                &format!("answer {n}"),
            )
        })
        .collect()
}

#[test]
fn page_up_and_page_down_scroll_the_transcript_and_the_end_follows() {
    let mut app = app_with(many());
    let end = draw(&app, WIDTH, HEIGHT);
    assert!(end.iter().any(|row| row == "❯ prompt 20"), "{end:#?}");

    app.event(key(KeyCode::PageUp));
    let up = draw(&app, WIDTH, HEIGHT);
    assert!(!up.iter().any(|row| row == "❯ prompt 20"), "{up:#?}");
    assert!(up.iter().any(|row| row == "❯ prompt 15"), "{up:#?}");

    app.event(key(KeyCode::PageDown));
    app.event(key(KeyCode::PageDown));
    assert_eq!(draw(&app, WIDTH, HEIGHT), end);
    app.frame(Frame::Update(update(
        2,
        json!([{"op": "turn_upsert", "turn": done("t21", "prompt 21", "answer 21")}]),
    )));
    let followed = draw(&app, WIDTH, HEIGHT);
    assert!(
        followed.iter().any(|row| row == "  answer 21"),
        "{followed:#?}"
    );
}

#[test]
fn the_wheel_scrolls_in_both_zones_and_a_click_opens_or_closes_an_item() {
    let mut app = app_with(many());
    let end = draw(&app, WIDTH, HEIGHT);
    for zone in [Zone::Input, Zone::Transcript] {
        app.zone = zone;
        app.event(wheel(MouseEventKind::ScrollUp));
        let up = draw(&app, WIDTH, HEIGHT);
        // The transcript zone: the screen less the box and the bottom row.
        let zone_rows = usize::from(HEIGHT) - 5;
        assert_eq!(
            up[3..zone_rows],
            end[..zone_rows - 3],
            "three lines up in {zone:?}"
        );
        app.event(wheel(MouseEventKind::ScrollDown));
        assert_eq!(
            draw(&app, WIDTH, HEIGHT)[..zone_rows],
            end[..zone_rows],
            "back at the end in {zone:?}"
        );
    }

    let prompt = end.iter().position(|row| row == "❯ prompt 20").unwrap();
    let row = (prompt
        + end[prompt..]
            .iter()
            .position(|row| row.contains("▸"))
            .unwrap()) as u16;
    app.zone = Zone::Input;
    clicked(&mut app, click(row));
    assert!(app.open.contains(&Item::Turn("t20".into())));
    assert_eq!(app.cursor, Some(Item::Turn("t20".into())));
    clicked(&mut app, click(row));
    assert!(!app.open.contains(&Item::Turn("t20".into())));
}

/// The rows of the transcript zone of a 60 by 24 screen with no plan: the
/// screen less the box and the status row.
const ZONE_ROWS: usize = HEIGHT as usize - 4;

/// The twenty turns of [`many`], then a daemon turn whose brief is forty
/// lines: one head row, closed, that opens to the whole brief.
fn many_and_a_brief() -> Vec<Value> {
    let brief: String = (1..=40).map(|n| format!("brief line {n}\n\n")).collect();
    let mut turns = many();
    turns.push(turn(
        "t21",
        "completed",
        json!({
            "prompt": {"id": "t21", "source": "daemon", "text": brief, "content": []},
            "activity": {"steps": 1, "tool_calls": 0, "files_changed": 0, "failed": 0,
                         "cancelled": 0, "thoughts": 0, "subagents": 0},
            "answer": [{"type": "text", "text": "briefed"}]
        }),
    ));
    turns
}

/// The screen row of the first row that holds `text`.
fn row_of(screen: &[String], text: &str) -> u16 {
    screen
        .iter()
        .position(|row| row.contains(text))
        .unwrap_or_else(|| panic!("no row holds {text}: {screen:#?}")) as u16
}

#[test]
fn after_a_block_closes_the_next_wheel_notch_or_page_key_moves_the_view_at_once() {
    for (up, lines) in [
        (wheel(MouseEventKind::ScrollUp), 3),
        (key(KeyCode::PageUp), ZONE_ROWS - 1),
    ] {
        let mut app = app_with(many_and_a_brief());
        let head = row_of(&draw(&app, WIDTH, HEIGHT), "» daemon");
        clicked(&mut app, click(head));
        draw(&app, WIDTH, HEIGHT);
        // Down into the open brief, then close it from its head row.
        for _ in 0..3 {
            app.event(wheel(MouseEventKind::ScrollDown));
            draw(&app, WIDTH, HEIGHT);
        }
        clicked(&mut app, click(head - 9));
        let closed = draw(&app, WIDTH, HEIGHT);
        assert!(!closed.iter().any(|row| row.contains("brief line 2")));

        app.event(up);
        let moved = draw(&app, WIDTH, HEIGHT);
        assert_eq!(
            moved[lines..ZONE_ROWS],
            closed[..ZONE_ROWS - lines],
            "{lines} lines up at once: {moved:#?}"
        );
    }
}

#[test]
fn a_block_opened_or_closed_keeps_its_head_row_also_while_the_view_follows() {
    let mut app = app_with(many_and_a_brief());
    let head = row_of(&draw(&app, WIDTH, HEIGHT), "» daemon");

    // The brief does not fit below its head row: the head row is the first.
    clicked(&mut app, click(head));
    let open = draw(&app, WIDTH, HEIGHT);
    assert_eq!(row_of(&open, "» daemon"), 0, "{open:#?}");
    assert!(open.iter().any(|row| row.contains("brief line 1")));

    clicked(&mut app, click(0));
    let closed = draw(&app, WIDTH, HEIGHT);
    assert_eq!(row_of(&closed, "» daemon"), 0, "{closed:#?}");

    // The click left the keys with the transcript, the cursor on the head.
    app.event(key(KeyCode::Enter));
    let by_key = draw(&app, WIDTH, HEIGHT);
    assert_eq!(app.cursor, Some(Item::Prompt("t21".into())));
    assert_eq!(row_of(&by_key, "» daemon"), 0, "{by_key:#?}");
    app.event(key(KeyCode::Left));
    assert_eq!(row_of(&draw(&app, WIDTH, HEIGHT), "» daemon"), 0);
}

/// Twenty turns whose answers wrap to more lines at a narrower width.
fn long_answers() -> Vec<Value> {
    (1..=20)
        .map(|n| {
            done(
                &format!("t{n:02}"),
                &format!("prompt {n}"),
                &format!("answer {n} {}", "word ".repeat(25)),
            )
        })
        .collect()
}

#[test]
fn a_resize_keeps_the_top_item_of_the_view_at_the_top() {
    let mut app = app_with(long_answers());
    draw(&app, WIDTH, HEIGHT);
    app.event(key(KeyCode::Tab));
    for _ in 0..10 {
        app.event(key(KeyCode::Up));
        draw(&app, WIDTH, HEIGHT);
    }
    assert_eq!(app.cursor, Some(Item::Turn("t10".into())));
    let wide = draw(&app, WIDTH, HEIGHT);
    assert!(wide[1].starts_with("  answer 10 "), "{wide:#?}");

    for width in [40, 80] {
        let resized = draw(&app, width, HEIGHT);
        assert!(resized[1].starts_with("  answer 10 "), "{resized:#?}");
    }
}

/// Eleven turns of one run each. The run of the first turn holds three
/// messages, which the console reads when the run comes into view.
fn an_older_run_and_ten_more() -> Vec<Value> {
    let mut old_run = one_run();
    old_run["messages"] = json!(3);
    let old = turn("t01", "completed", json!({"segments": [old_run]}));
    let filler = |n: usize| {
        turn(
            &format!("t{n:02}"),
            "completed",
            json!({"prompt": {"id": format!("t{n:02}"), "source": "console",
                              "text": format!("Filler {n}\n\nmore  \nend"), "content": []},
                   "segments": [one_run()]}),
        )
    };
    std::iter::once(old).chain((2..12).map(filler)).collect()
}

/// From the newest run up to the run of `t02`, then up three notches: the
/// row under the head of the run of `t01` is at the top.
fn up_to_the_older_run() -> Vec<TermEvent> {
    let mut events = vec![key(KeyCode::Tab)];
    events.extend((0..18).map(|_| key(KeyCode::Up)));
    events.extend((0..3).map(|_| wheel(MouseEventKind::ScrollUp)));
    events
}

#[tokio::test]
async fn a_read_of_older_steps_keeps_the_top_item_of_the_view_in_place() {
    let mut before = app_with(an_older_run_and_ten_more());
    draw(&before, WIDTH, HEIGHT);
    for event in up_to_the_older_run() {
        before.event(event);
        draw(&before, WIDTH, HEIGHT);
    }
    let unread = draw(&before, WIDTH, HEIGHT);
    assert!(unread[0].contains("reading the steps…"), "{unread:#?}");

    let said = |n: usize| message_step(&format!("m{n}"), &format!("Older message {n}"));
    let read = [
        call("c1", "t01", "Older command", "completed"),
        said(1),
        said(2),
        said(3),
    ];
    let mut stub = Stub::default();
    stub.steps.lock().unwrap().push((
        "t01".into(),
        read.into_iter()
            .map(|step| serde_json::from_value(step).unwrap())
            .collect(),
    ));
    let mut app = App::new("s1");
    let screen = run(
        &mut app,
        &mut stub,
        vec![snap(1, an_older_run_and_ten_more())],
        up_to_the_older_run(),
    )
    .await;

    assert!(app.runs.contains_key(&Item::Run {
        turn: "t01".into(),
        lane: MAIN_LANE.into(),
        first: "c1".into(),
    }));
    // Above the top, the read put the messages. The view is as it was, less
    // the row that said the read was under way.
    assert_eq!(screen[1..ZONE_ROWS], unread[1..ZONE_ROWS]);
}

/// A running turn: a run whose one step runs, then a message of eighty lines.
fn a_live_step_over_a_long_message(status: &str) -> Value {
    let said: String = (1..=40).map(|n| format!("said {n}\n\n")).collect();
    let mut run = run_between("c1", Some("m1"));
    let running = u64::from(status == "running");
    run["running"] = json!(running);
    run["completed"] = json!(1 - running);
    turn(
        "t1",
        "running",
        json!({
            "segments": [run, {"type": "message", "id": "m1"}],
            "steps": [call("c1", "t1", "Live command", status), message_step("m1", &said)]
        }),
    )
}

#[test]
fn a_step_that_moves_into_a_closed_run_above_the_view_keeps_the_view_in_place() {
    let mut app = app_with(vec![a_live_step_over_a_long_message("running")]);
    assert!(
        draw(&app, WIDTH, HEIGHT)
            .iter()
            .all(|row| !row.contains("Live command"))
    );
    app.event(key(KeyCode::PageUp));
    let held = draw(&app, WIDTH, HEIGHT);
    assert!(
        held.iter().all(|row| !row.contains("Live command")),
        "{held:#?}"
    );

    app.frame(Frame::Update(update(
        2,
        json!([{"op": "turn_upsert", "turn": a_live_step_over_a_long_message("completed")}]),
    )));

    assert_eq!(draw(&app, WIDTH, HEIGHT)[..ZONE_ROWS], held[..ZONE_ROWS]);
}

/// A running turn whose run shows three live steps.
fn three_live_steps() -> Value {
    let mut run = one_run();
    run["running"] = json!(3);
    run["completed"] = json!(0);
    turn(
        "t1",
        "running",
        json!({
            "segments": [run],
            "steps": [
                call("c1", "t1", "First", "running"),
                call("c2", "t1", "Second", "running"),
                call("c3", "t1", "Third", "running"),
            ]
        }),
    )
}

fn step_item(step: &str) -> Item {
    Item::Step {
        turn: "t1".into(),
        step: step.into(),
    }
}

#[test]
fn the_cursor_stays_on_its_item_as_the_stream_changes_and_goes_to_the_nearest_drawn_item() {
    let mut app = app_with(vec![three_live_steps()]);
    app.event(ctrl('o'));
    app.event(key(KeyCode::Tab));
    app.event(key(KeyCode::Up));
    assert_eq!(app.cursor, Some(step_item("c2")));

    // A call that ends does not move the cursor, nor the row.
    app.frame(Frame::Update(update(
        2,
        json!([{"op": "item_upsert", "step": call("c3", "t1", "Third", "completed")}]),
    )));
    assert_eq!(app.cursor, Some(step_item("c2")));
    app.frame(Frame::Update(update(
        3,
        json!([{"op": "item_upsert", "step": call("c2", "t1", "Second", "completed")}]),
    )));
    assert_eq!(app.cursor, Some(step_item("c2")));
    assert_eq!(count(&draw(&app, WIDTH, HEIGHT), "Second"), 1);

    // The reader closes the run: its steps leave, and the cursor goes to a drawn item.
    app.event(ctrl('o'));
    app.frame(Frame::Update(update(
        4,
        json!([{"op": "item_upsert", "step": call("c3", "t1", "Third", "completed")}]),
    )));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert!(
        !screen.iter().any(|row| row.contains("Second")),
        "{screen:#?}"
    );
    assert!(
        app.cursor.is_some() && app.cursor != Some(step_item("c2")),
        "{:?}",
        app.cursor
    );
}

#[test]
fn left_on_a_step_with_no_run_above_it_keeps_the_cursor_on_a_drawn_item() {
    let note = step(
        "note",
        "n1",
        "t1",
        json!({"severity": "warning", "text": "disk almost full"}),
    );
    let mut app = app_with(vec![turn(
        "t1",
        "completed",
        json!({
            "segments": [{"type": "message", "id": "m1"}],
            "shown": [message_step("m1", "Said")],
            "notices": [note]
        }),
    )]);
    app.event(key(KeyCode::Tab));
    assert_eq!(app.cursor, Some(step_item("n1")));

    app.event(key(KeyCode::Left));

    assert_eq!(app.cursor, Some(step_item("n1")));
    assert!(app.items().contains(&step_item("n1")));
}

#[test]
fn a_sign_shows_new_lines_below_the_view_and_end_or_a_click_on_it_returns_to_them() {
    let sign = "↓ new lines below";
    let newest = |app: &mut App, rev: u64, n: usize| {
        let id = format!("t{n}");
        app.frame(Frame::Update(update(
            rev,
            json!([{"op": "turn_upsert",
                    "turn": done(&id, &format!("prompt {n}"), &format!("answer {n}"))}]),
        )));
    };
    let mut app = app_with(many());
    draw(&app, WIDTH, HEIGHT);
    app.event(wheel(MouseEventKind::ScrollUp));
    let held = draw(&app, WIDTH, HEIGHT);
    assert_eq!(count(&held, sign), 0, "{held:#?}");

    newest(&mut app, 2, 21);
    let signed = draw(&app, WIDTH, HEIGHT);
    assert!(signed[ZONE_ROWS - 1].contains(sign), "{signed:#?}");
    assert_eq!(signed[..ZONE_ROWS - 1], held[..ZONE_ROWS - 1]);
    assert_eq!(count(&signed, "answer 21"), 0);

    app.event(key(KeyCode::End));
    let end = draw(&app, WIDTH, HEIGHT);
    assert_eq!(count(&end, sign), 0, "{end:#?}");
    assert_eq!(count(&end, "answer 21"), 1, "{end:#?}");

    app.event(wheel(MouseEventKind::ScrollUp));
    draw(&app, WIDTH, HEIGHT);
    newest(&mut app, 3, 22);
    let signed = draw(&app, WIDTH, HEIGHT);
    clicked(&mut app, click(row_of(&signed, sign)));
    let clicked = draw(&app, WIDTH, HEIGHT);
    assert_eq!(count(&clicked, sign), 0, "{clicked:#?}");
    assert_eq!(count(&clicked, "answer 22"), 1, "{clicked:#?}");

    // At the end, the view follows the new lines.
    newest(&mut app, 4, 23);
    assert_eq!(count(&draw(&app, WIDTH, HEIGHT), "answer 23"), 1);
}

/// A screen one row shorter than `HEIGHT`, so that a turn head can land on the
/// last row of the transcript.
const TALL: u16 = HEIGHT - 1;

#[test]
fn the_cursor_stays_above_the_new_lines_sign_as_down_moves_it() {
    // Four rows to a turn: each notch of the wheel offsets the view by one more row.
    for notches in 0..4 {
        let mut app = app_with(many());
        draw(&app, WIDTH, TALL);
        app.event(key(KeyCode::Tab));
        app.event(key(KeyCode::Home));
        draw(&app, WIDTH, TALL);
        for _ in 0..notches {
            app.event(wheel(MouseEventKind::ScrollDown));
            draw(&app, WIDTH, TALL);
        }
        app.frame(Frame::Update(update(
            2,
            json!([{"op": "turn_upsert", "turn": done("t21", "prompt 21", "answer 21")}]),
        )));
        for _ in 0..24 {
            app.event(key(KeyCode::Down));
            let screen = draw(&app, WIDTH, TALL);
            let Some(Item::Turn(id)) = &app.cursor else {
                continue;
            };
            let head = format!("❯ prompt {}", id[1..].parse::<usize>().unwrap());
            // The head of a turn is the row of its run, under its prompt.
            let head = match screen.iter().position(|row| row.contains(&head)) {
                Some(prompt) => prompt + 1,
                None => 0,
            };
            assert!(
                head < TALL as usize - 5 && screen[head].contains('▸'),
                "{notches} notches, {id}: {screen:#?}"
            );
        }
    }
}

fn permission() -> Value {
    step(
        "permission",
        "p1",
        "t1",
        json!({"tool": {"title": "Bash", "kind": "execute",
                                                    "subject": "cargo test"}}),
    )
}

#[tokio::test]
async fn a_pending_permission_shows_under_its_call_and_enter_sends_the_picked_option() {
    let mut app = App::new("s1");
    let mut stub = Stub::default();
    let asked = turn(
        "t1",
        "running",
        json!({"attention": [permission()], "steps": [permission()]}),
    );

    let screen = run(
        &mut app,
        &mut stub,
        vec![snap(1, vec![asked])],
        vec![ctrl('o'), key(KeyCode::Down), key(KeyCode::Enter)],
    )
    .await;

    assert_eq!(*stub.sent.lock().unwrap(), ["no"]);
    let rule = screen
        .iter()
        .position(|row| row.starts_with("─ ◇ permission ─"))
        .unwrap();
    assert_eq!(
        screen[rule + 1..rule + 5],
        [
            "  Allow Bash?",
            "    $ cargo test",
            "    1. Allow",
            "  ❯ 2. Reject"
        ]
    );
    let input = screen
        .iter()
        .rposition(|row| row.starts_with("❯ Tell the agent"))
        .unwrap();
    assert!(rule < input, "{screen:#?}");
}

#[tokio::test]
async fn the_selected_permission_option_stays_visible_after_resize_and_answers() {
    let mut permission = permission();
    permission["options"] = json!([
        {"id": "yes", "name": "Allow"},
        {"id": "no", "name": "Reject"},
        {"id": "always", "name": "Always allow"},
        {"id": "never", "name": "Always reject"}
    ]);
    let snapshot = snap(
        1,
        vec![turn("t1", "running", json!({"attention": [permission]}))],
    );
    let mut app = App::new("s1");
    app.frame(snapshot.clone());
    assert_eq!(count(&draw(&app, WIDTH, HEIGHT), "❯ 1. Allow"), 1);

    let mut terminal = Terminal::new(TestBackend::new(WIDTH, 12)).unwrap();
    let source = stream::iter([Ok(snapshot)]).chain(stream::pending());
    let keys = stream::iter([
        Ok(TermEvent::Resize(WIDTH, 12)),
        Ok(key(KeyCode::Enter)),
        Ok(ctrl('c')),
        Ok(ctrl('c')),
    ]);
    let mut stub = Stub::default();
    drive(&mut terminal, source, &mut stub, Box::pin(keys), &mut app)
        .await
        .unwrap();
    let small = rows(terminal.backend().buffer());
    assert_eq!(count(&small, "❯ 1. Allow"), 1, "{small:#?}");
    assert_eq!(*stub.sent.lock().unwrap(), ["yes"]);
}

fn form() -> QuestionDto {
    serde_json::from_value(json!({
        "id": "q1", "session_id": "s1", "message": "Codex needs your input.",
        "created_at": "2026-11-27T10:00:00Z",
        "schema": {"type": "object", "required": ["base"], "properties": {
            "base": {"type": "string", "title": "Which base branch?", "oneOf": [
                {"const": "main", "title": "Main"},
                {"const": "next", "title": "Next"}
            ]}
        }}
    }))
    .unwrap()
}

fn asking() -> Frame {
    let question = step(
        "question",
        "q1",
        "t1",
        json!({"question": "Codex needs your input."}),
    );
    snap(
        1,
        vec![turn(
            "t1",
            "running",
            json!({"attention": [question.clone()], "shown": [question.clone()], "steps": [question], "segments": [{"type":"question","id":"q1"}]}),
        )],
    )
}

#[test]
fn question_reads_retry_after_failure_and_reconnect() {
    let mut app = App::new("s1");
    app.frame(asking());
    assert!(app.wants_questions());
    for failures in 1..=3 {
        app.question_failures = failures;
        app.asked_questions.clear();
        assert_eq!(app.wants_questions(), failures < 3);
    }
    app.frame(Frame::Dropped);
    app.frame(asking());
    assert!(app.wants_questions());
    app.questions_read(vec![form()]);
    assert!(!app.wants_questions());
}

#[tokio::test]
async fn an_open_question_shows_its_form_in_its_message_and_the_keys_answer_it() {
    let mut app = App::new("s1");
    let mut stub = Stub {
        questions: vec![form()],
        ..Stub::default()
    };

    let screen = run(
        &mut app,
        &mut stub,
        vec![asking()],
        vec![key(KeyCode::Down)],
    )
    .await;
    let rule = format!(
        "  {} ◇ question {}",
        crate::theme::RULE,
        crate::theme::RULE.repeat(WIDTH as usize - 17)
    );
    assert_eq!(
        rows_from(&screen, "─ ◇ question", 4),
        [
            rule.as_str(),
            "      1. Main",
            "    ❯ 2. Next",
            &format!("  {}", crate::theme::RULE.repeat(WIDTH as usize - 4))
        ],
        "{screen:#?}"
    );
    assert!(
        screen.join("\n").contains("Enter answers the question"),
        "{screen:#?}"
    );
    assert_eq!(count(&screen, "Codex needs your input."), 1, "{screen:#?}");
    assert_eq!(count(&screen, "Which base branch?"), 0, "{screen:#?}");

    run(
        &mut app,
        &mut stub,
        vec![asking()],
        vec![key(KeyCode::Char('2'))],
    )
    .await;
    let answers = stub.answers.lock().unwrap();
    assert_eq!(answers[0].0, "q1");
    assert_eq!(answers[0].1.action, QuestionAction::Accept);
    assert_eq!(
        answers[0].1.content.as_ref().unwrap()["base"],
        json!("next")
    );
}

#[tokio::test]
async fn the_active_question_and_choice_stay_visible_after_resize_and_answer() {
    let mut app = App::new("s1");
    let mut question = form();
    question.schema["properties"]["base"]["oneOf"]
        .as_array_mut()
        .unwrap()
        .extend([
            json!({"const": "third", "title": "Third"}),
            json!({"const": "fourth", "title": "Fourth"}),
        ]);
    let mut stub = Stub {
        questions: vec![question],
        ..Stub::default()
    };
    let mut terminal = Terminal::new(TestBackend::new(WIDTH, 12)).unwrap();
    let source = stream::iter([Ok(asking())]).chain(stream::pending());
    let keys = stream::iter([
        Ok(TermEvent::Resize(WIDTH, 12)),
        Ok(key(KeyCode::Enter)),
        Ok(ctrl('c')),
        Ok(ctrl('c')),
    ]);
    drive(&mut terminal, source, &mut stub, Box::pin(keys), &mut app)
        .await
        .unwrap();

    // The answer was sent from the picker at the new size, so the picker
    // was whole in view. Once sent, the question waits no more.
    let screen = rows(terminal.backend().buffer());
    assert_eq!(count(&screen, "─ ◇ question"), 0, "{screen:#?}");
    let answers = stub.answers.lock().unwrap();
    assert_eq!(answers.len(), 1);
    assert_eq!(
        answers[0].1.content.as_ref().unwrap()["base"],
        json!("main")
    );
}

#[tokio::test]
async fn escape_declines_the_open_question() {
    let mut app = App::new("s1");
    let mut stub = Stub {
        questions: vec![form()],
        ..Stub::default()
    };

    run(&mut app, &mut stub, vec![asking()], vec![key(KeyCode::Esc)]).await;

    let answers = stub.answers.lock().unwrap();
    assert_eq!(answers.len(), 1);
    assert_eq!(answers[0].1.action, QuestionAction::Decline);
}

#[test]
fn a_form_of_several_questions_shows_the_position_and_title_in_the_live_picker() {
    let app = asked(three_fields());
    let screen = draw(&app, WIDTH, HEIGHT);
    let label = "  ─ ◇ Which base branch? · 1 of 3 ○ ○ ○ ";
    let rule = format!(
        "{label}{}",
        crate::theme::RULE.repeat(WIDTH as usize - 2 - label.chars().count())
    );
    assert_eq!(
        rows_from(&screen, "─ ◇ Which base branch?", 3),
        [
            rule.as_str(),
            "    ❯ 1. Main",
            "      2. Next — the release line"
        ],
        "{screen:#?}"
    );
    assert_eq!(count(&screen, "Codex needs your input."), 1, "{screen:#?}");
}

#[test]
fn a_text_field_shows_where_to_type_in_the_live_picker() {
    let app = asked(json!({"type": "object", "properties": {
        "note": {"type": "string", "title": "Anything else?"}
    }}));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(
        rows_from(&screen, "─ ◇ question", 3)[1..],
        [
            "    Type your answer in the box.",
            &format!("  {}", crate::theme::RULE.repeat(WIDTH as usize - 4))
        ],
        "{screen:#?}"
    );
}

#[test]
fn a_question_whose_form_is_still_read_shows_the_rule_and_a_reading_line() {
    let mut app = App::new("s1");
    app.frame(asking());
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(
        rows_from(&screen, "─ ◇ question", 2)[1],
        "    reading the question…",
        "{screen:#?}"
    );
    assert_eq!(count(&screen, "Codex needs your input."), 1, "{screen:#?}");
}

#[test]
fn a_short_screen_keeps_the_selected_choice_in_the_transcript() {
    let choices: Vec<Value> = (1..=8)
        .map(|at| {
            json!({"const": format!("c{at}"), "title": format!("Choice {at}"),
                         "description": format!("About choice {at}")})
        })
        .collect();
    let mut app = asked(json!({"type": "object", "properties": {
        "pick": {"type": "string", "title": "Pick", "oneOf": choices}
    }}));
    for _ in 0..7 {
        press(&mut app, KeyCode::Down);
    }
    let screen = draw(&app, WIDTH, 14);
    assert_eq!(count(&screen, "❯ 8. Choice 8"), 1, "{screen:#?}");
    // Earlier choices remain in the transcript and can be scrolled into view.
    for _ in 0..10 {
        app.event(wheel(MouseEventKind::ScrollUp));
    }
    let screen = draw(&app, WIDTH, 14);
    assert_eq!(count(&screen, "1. Choice 1"), 1, "{screen:#?}");
}

/// The three field shapes each adapter sends: a single-select `string` with
/// `oneOf`, a multi-select `array` with `items.anyOf`, and a plain `string`.
fn three_fields() -> Value {
    json!({"type": "object", "required": ["base"], "properties": {
        "base": {"type": "string", "title": "Which base branch?",
                 "oneOf": [{"const": "main", "title": "Main"},
                           {"const": "next", "title": "Next — the *release* line"}]},
        "checks": {"type": "array", "title": "Which checks?",
                   "items": {"anyOf": [{"const": "fmt", "title": "Format"},
                                       {"const": "clippy", "title": "Clippy"}]}},
        "note": {"type": "string", "title": "Anything else?"},
    }})
}

/// A console with the open question `q1`, whose form has `schema`.
fn asked(schema: Value) -> App {
    let mut app = App::new("s1");
    app.frame(asking());
    let mut question = form();
    question.schema = schema;
    app.questions_read(vec![question]);
    app
}

fn press(app: &mut App, code: KeyCode) -> Action {
    app.key(KeyEvent::new(code, KeyModifiers::NONE))
}

/// What a typed `text` and the Enter after it do.
fn type_and_enter(app: &mut App, text: &str) -> Action {
    typed(app, text);
    press(app, KeyCode::Enter)
}

/// The content of the answer an action sends, which must be an acceptance.
fn accepted(action: Action) -> serde_json::Map<String, Value> {
    let Action::Answer { answer, .. } = action else {
        panic!("an answer, not {action:?}");
    };
    assert_eq!(answer.action, QuestionAction::Accept);
    answer.content.expect("an acceptance carries its content")
}

#[test]
fn a_required_question_left_unanswered_blocks_the_send_until_it_is_answered() {
    for custom in [false, true] {
        let mut schema = three_fields();
        schema["required"] = json!(["base", "note"]);
        if custom {
            let properties = schema["properties"].as_object_mut().unwrap();
            let previous = std::mem::take(properties);
            for (key, value) in previous {
                properties.insert(key.clone(), value);
                if key == "base" {
                    properties.insert(
                        "base_custom".into(),
                        json!({"type": "string", "title": "Other"}),
                    );
                }
            }
        }
        let mut app = asked(schema);
        press(&mut app, KeyCode::Tab);
        press(&mut app, KeyCode::Right);
        assert_eq!(type_and_enter(&mut app, "done"), Action::None);
        let screen = draw(&app, WIDTH, HEIGHT);
        assert_eq!(
            count(&screen, "Which base branch? needs an answer."),
            1,
            "{screen:#?}"
        );
        assert_eq!(count(&screen, "1 of 3"), 1, "{screen:#?}");

        if custom {
            assert_eq!(type_and_enter(&mut app, "release"), Action::None);
        } else {
            assert_eq!(press(&mut app, KeyCode::Char('2')), Action::None);
        }
        press(&mut app, KeyCode::Right);
        let content = accepted(type_and_enter(&mut app, "done"));
        if custom {
            assert_eq!(content["base_custom"], "release");
            assert!(!content.contains_key("base"));
        } else {
            assert_eq!(content["base"], "next");
        }
        assert_eq!(content["note"], "done");
    }
}

#[test]
fn a_required_multi_select_answered_with_text_alone_sends_no_unchecked_choice() {
    let mut app = asked(
        json!({"type": "object", "required": ["question_0"], "properties": {
            "question_0": {"type": "array", "title": "Checks",
                           "items": {"anyOf": [{"const": "fmt", "title": "Format"}]}},
            "question_0_custom": {"type": "string", "title": "Other"}
        }}),
    );

    let content = accepted(type_and_enter(&mut app, "lint"));

    assert_eq!(Value::Object(content), json!({"question_0_custom": "lint"}));
}

#[test]
fn a_number_field_is_one_step_and_sends_its_value() {
    let mut app = asked(json!({"type": "object", "properties": {
        "count": {"type": "integer", "title": "Count"}}}));

    let content = accepted(type_and_enter(&mut app, "12"));

    assert_eq!(Value::Object(content), json!({"count": 12}));
}

#[test]
fn a_number_picks_a_choice_and_moving_between_questions_keeps_the_answers() {
    let mut app = asked(three_fields());
    assert_eq!(press(&mut app, KeyCode::Char('2')), Action::None);
    press(&mut app, KeyCode::Left);
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(count(&screen, "1 of 3 ✓"), 1, "{screen:#?}");

    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Right);
    let content = accepted(type_and_enter(&mut app, "done"));

    assert_eq!(content["base"], "next");
}

#[test]
fn a_choice_and_its_other_companion_are_one_step_and_the_typed_answer_stands_for_the_choice() {
    let mut app = asked(json!({"type": "object", "properties": {
        "question_0": {"type": "string", "title": "Base", "description": "Which branch?",
            "oneOf": [{"const": "Main (Recommended)", "title": "Main (Recommended)",
                       "description": "Stable branch"},
                      {"const": "Next", "title": "Next"}]},
        "question_0_custom": {"type": "string", "title": "Other"},
        "question_1": {"type": "array", "title": "Checks", "description": "Which checks?",
            "items": {"anyOf": [{"const": "fmt", "title": "Format"}]}},
        "question_1_custom": {"type": "string", "title": "Other"}
    }}));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(count(&screen, "1 of 2"), 1, "{screen:#?}");
    assert_eq!(count(&screen, "recommended"), 1, "{screen:#?}");
    assert_eq!(count(&screen, "(Recommended)"), 0, "{screen:#?}");
    assert_eq!(count(&screen, "Which branch?"), 1, "{screen:#?}");
    assert_eq!(count(&screen, "Which checks?"), 0, "{screen:#?}");

    assert_eq!(type_and_enter(&mut app, "release"), Action::None);
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(count(&screen, "Which checks?"), 1, "{screen:#?}");
    assert_eq!(count(&screen, "Which branch?"), 0, "{screen:#?}");
    press(&mut app, KeyCode::Char(' '));
    let content = accepted(type_and_enter(&mut app, "lint"));

    assert_eq!(
        Value::Object(content),
        json!({"question_0_custom": "release", "question_1": ["fmt"], "question_1_custom": "lint"})
    );
}

#[test]
fn a_choice_and_its_underscore_other_field_are_one_step() {
    let mut app = asked(json!({"type": "object", "properties": {
        "q1": {"type": "string", "title": "Base", "oneOf": [{"const": "Main", "title": "Main"}]},
        "q1_other": {"type": "string", "title": "Other"}
    }}));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(count(&screen, "1 of 2"), 0, "{screen:#?}");
    assert_eq!(count(&screen, "Type your own answer"), 1, "{screen:#?}");

    let content = accepted(type_and_enter(&mut app, "release"));

    assert_eq!(Value::Object(content), json!({"q1_other": "release"}));
}

#[test]
fn the_keys_answer_each_field_and_the_last_enter_sends_the_content() {
    let mut app = asked(three_fields());
    assert_eq!(press(&mut app, KeyCode::Down), Action::None);
    assert_eq!(press(&mut app, KeyCode::Enter), Action::None);
    assert_eq!(press(&mut app, KeyCode::Char(' ')), Action::None);
    assert_eq!(press(&mut app, KeyCode::Down), Action::None);
    assert_eq!(press(&mut app, KeyCode::Char(' ')), Action::None);
    assert_eq!(press(&mut app, KeyCode::Enter), Action::None);

    let content = accepted(type_and_enter(&mut app, "ship it"));

    assert_eq!(
        Value::Object(content),
        json!({"base": "next", "checks": ["fmt", "clippy"], "note": "ship it"})
    );
}

#[test]
fn enter_accepts_a_form_without_fields_with_empty_content() {
    let mut app = asked(json!({"type": "object", "properties": {}}));

    let content = accepted(press(&mut app, KeyCode::Enter));

    assert!(content.is_empty());
}

#[test]
fn text_typed_on_a_choice_field_is_a_prompt_and_answers_nothing() {
    let mut app = asked(three_fields());

    assert_eq!(
        type_and_enter(&mut app, "hello"),
        Action::Send("hello".into())
    );

    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(
        count(&screen, "Which base branch? · 1 of 3"),
        1,
        "{screen:#?}"
    );
}

#[test]
fn left_and_tab_with_text_in_the_box_do_not_change_the_question() {
    let mut schema = three_fields();
    schema["properties"] = json!({
        "a": {"type": "string", "title": "First"},
        "b": {"type": "string", "title": "Second"},
    });
    let mut app = asked(schema);
    typed(&mut app, "helo");
    press(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Tab);
    typed(&mut app, "l");

    let screen = draw(&app, WIDTH, HEIGHT);

    assert_eq!(count(&screen, "First · 1 of 2"), 1, "{screen:#?}");
}

#[test]
fn a_required_field_with_no_choice_is_not_taken_empty() {
    let mut schema = three_fields();
    schema["properties"]["base"] = json!({"type": "string", "title": "Branch name"});
    let mut app = asked(schema);

    assert_eq!(press(&mut app, KeyCode::Enter), Action::None);

    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(
        count(&screen, "Branch name needs an answer."),
        1,
        "{screen:#?}"
    );
    assert_eq!(count(&screen, "Branch name · 1 of 3"), 1, "{screen:#?}");
}

#[test]
fn a_slash_opens_the_session_commands_and_tab_completes_the_pick() {
    let mut snapshot = snapshot(1, vec![]);
    snapshot.session.commands = serde_json::from_value(json!([
        {"name": "review", "description": "Review the diff", "hint": null},
        {"name": "plan", "description": "Plan the work", "hint": "what to plan"}
    ]))
    .unwrap();
    let mut app = App::new("s1");
    app.frame(Frame::Snapshot(Box::new(snapshot), None));

    typed(&mut app, "/pl");
    let listed = draw(&app, WIDTH, HEIGHT);
    app.event(key(KeyCode::Tab));

    assert!(
        listed
            .iter()
            .any(|row| row.starts_with("❯ /plan") && row.contains("Plan the work")),
        "{listed:#?}"
    );
    assert!(
        !listed.iter().any(|row| row.contains("/review")),
        "{listed:#?}"
    );
    assert_eq!(app.input.joined(), "/plan ");
    assert_eq!(
        app.zone(),
        Zone::Input,
        "Tab completes while the list is open"
    );
    let hinted = draw(&app, WIDTH, HEIGHT);
    assert!(
        hinted.iter().any(|row| row.contains("/plan what to plan")),
        "{hinted:#?}"
    );
}

#[test]
fn one_ctrl_c_keeps_the_console_and_the_second_leaves_it() {
    let mut app = app_with(vec![]);

    assert_eq!(app.event(ctrl('c')), Action::None);
    assert!(bottom_row(&draw(&app, WIDTH, HEIGHT)).contains("ctrl-c again to leave"));
    typed(&mut app, "x");
    assert_eq!(
        app.event(ctrl('c')),
        Action::None,
        "a key between disarms it"
    );
    assert_eq!(app.event(ctrl('c')), Action::Quit);
}

#[test]
fn a_reconnect_shows_no_item_two_times() {
    let mut app = app_with(vec![done("t1", "One", "first answer")]);
    app.event(ctrl('o'));
    app.steps_read(
        "t1".into(),
        vec![serde_json::from_value(call("c1", "t1", "Bash", "completed")).unwrap()],
    );

    app.frame(Frame::Dropped);
    let down = draw(&app, WIDTH, HEIGHT);
    app.frame(snap(
        7,
        vec![done("t1", "One", "first answer"), streaming_answer()],
    ));
    let back = draw(&app, WIDTH, HEIGHT);

    assert!(bottom_row(&down).contains("reconnecting"), "{down:#?}");
    assert!(!bottom_row(&back).contains("reconnecting"), "{back:#?}");
    // The running turn is folded: its message is no row, only its answer.
    assert_eq!(count(&back, "◐ message"), 0, "{back:#?}");
    for text in ["❯ One", "first answer", "Bash", "❯ Two", "second answer"] {
        assert_eq!(count(&back, text), 1, "{text}: {back:#?}");
    }
}

#[test]
fn the_farewell_prints_at_most_twenty_folded_turns_and_a_hint_to_the_log() {
    let mut app = app_with(many());
    app.frame(Frame::Update(update(
        2,
        json!([{"op": "turn_upsert", "turn": done("t21", "prompt 21", "answer 21")}]),
    )));

    let said = app.farewell(&Printer::new(chrono::Utc));

    assert!(
        !said.contains("prompt 1\n"),
        "the oldest turn is left out: {said}"
    );
    assert!(
        said.starts_with("10:00:00  USER  prompt 2\n  completed · 2 steps\n"),
        "{said}"
    );
    assert_eq!(said.matches("USER").count(), 20);
    assert!(
        said.ends_with(
            "every turn of the session, with its steps: ariadne session logs s1 --steps\n"
        ),
        "{said}"
    );
}

#[tokio::test]
async fn a_session_that_has_ended_leaves_after_its_snapshot() {
    let mut ended = snapshot(1, vec![done("t1", "One", "a")]);
    ended.session.status = ariadne_core::SessionStatus::Exited;
    let mut app = App::new("s1");
    let mut terminal = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).unwrap();

    drive(
        &mut terminal,
        stream::iter([Ok(Frame::Snapshot(Box::new(ended), None))]).chain(stream::pending()),
        &mut Stub::default(),
        Box::pin(stream::pending()),
        &mut app,
    )
    .await
    .unwrap();

    assert!(app.has_ended());
    assert!(
        app.farewell(&Printer::new(chrono::Utc))
            .contains("USER  One")
    );
}

/// The console drawn on the ANSI backend, read back by an emulator, against
/// the same state drawn fresh on the test backend.
fn same_screen(tap: &Tap, emulator: &mut vt100::Parser, app: &App, width: u16, height: u16) {
    emulator.process(&std::mem::take(&mut *tap.0.lock().unwrap()));
    let emulated: Vec<String> = emulator
        .screen()
        .rows(0, width)
        .map(|row| row.trim_end().to_string())
        .collect();
    assert_eq!(emulated, draw_whole(app, width, height));
}

#[tokio::test]
async fn the_screen_on_an_ansi_terminal_reads_back_as_the_test_backend_draws_it() {
    let tap = Tap::default();
    let window = Window::new(WIDTH, HEIGHT);
    let mut terminal = Terminal::new(AnsiBackend::new(tap.clone(), window.clone())).unwrap();
    let mut emulator = emulator(HEIGHT, WIDTH, 0);
    let mut app = App::new("s1");
    let frames = vec![snap(
        1,
        vec![
            done(
                "t1",
                "Run the tests — **all** of them",
                "All `tests` pass.\n\n- one\n- two",
            ),
            running(
                "t2",
                "Now the 中文 docs",
                vec![call("c1", "t2", "Bash", "running")],
            ),
        ],
    )];
    let source = stream::iter(frames.into_iter().map(Ok)).chain(stream::pending());
    let events = stream::iter([key(KeyCode::Tab), ctrl('c'), ctrl('c')].map(Ok));

    drive(
        &mut terminal,
        source,
        &mut Stub::default(),
        events.chain(stream::pending()),
        &mut app,
    )
    .await
    .unwrap();

    // The running turn's spinner moves with the clock: stop it where the
    // last draw left it.
    same_screen(&tap, &mut emulator, &app, WIDTH, HEIGHT);
}

#[tokio::test]
async fn a_resize_draws_the_whole_screen_again_and_loses_no_line() {
    let tap = Tap::default();
    let window = Window::new(WIDTH, HEIGHT);
    let mut terminal = Terminal::new(AnsiBackend::new(tap.clone(), window.clone())).unwrap();
    let mut emulator = emulator(HEIGHT, WIDTH, 0);
    let mut app = App::new("s1");
    let long = "word ".repeat(30);
    let frames = vec![snap(
        1,
        vec![
            done("t1", "Short", &long),
            done("t2", "Second prompt", "Second answer."),
        ],
    )];
    let source = stream::iter(frames.into_iter().map(Ok)).chain(stream::pending());
    let (narrow, tall) = (30, 40);
    let resized = window.clone();
    let events =
        stream::iter([TermEvent::Resize(narrow, tall), ctrl('c'), ctrl('c')]).map(move |event| {
            if let TermEvent::Resize(width, height) = event {
                resized.set(width, height);
            }
            Ok(event)
        });

    drive(
        &mut terminal,
        source,
        &mut Stub::default(),
        events.chain(stream::pending()),
        &mut app,
    )
    .await
    .unwrap();

    resize(&mut emulator, tall, narrow);
    same_screen(&tap, &mut emulator, &app, narrow, tall);
    let screen = draw(&app, narrow, tall);
    let words: usize = screen.iter().map(|row| row.matches("word").count()).sum();
    assert_eq!(
        words, 30,
        "every word of the answer is on the screen: {screen:#?}"
    );
    assert_eq!(count(&screen, "Second answer."), 1);
}

/// A closed turn `t1` whose steps are `steps`, open on the screen with the
/// cursor on its first step, driven with `stub` through `events`.
async fn opened(stub: &mut Stub, steps: Vec<Value>, events: Vec<TermEvent>) -> (App, Vec<String>) {
    let steps: Vec<StepDto> = steps
        .into_iter()
        .map(|value| serde_json::from_value(value).unwrap())
        .collect();
    stub.steps.lock().unwrap().push(("t1".into(), steps));
    let mut app = App::new("s1");
    let mut keys = vec![ctrl('o'), key(KeyCode::Tab), key(KeyCode::Down)];
    keys.extend(events);
    let screen = run(
        &mut app,
        stub,
        vec![snap(1, vec![done("t1", "Fix it", "Fixed.")])],
        keys,
    )
    .await;
    (app, screen)
}

fn detail_of(id: &str, kind: &str, detail: Value) -> (String, ToolCallDetailDto) {
    let value = json!({
        "id": id, "tool_call_id": id, "title": "Run", "kind": kind, "status": "completed",
        "detail_rev": 0, "detail": detail,
        "raw": {"input": {"command": "cargo test"}, "output": {"exit": 0}}
    });
    (id.to_string(), serde_json::from_value(value).unwrap())
}

fn buffer(app: &App, width: u16, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| app.render(frame)).unwrap();
    // As a backend draws the whole of it.
    let mut drawn = terminal.backend().buffer().clone();
    crate::link::mark(&mut drawn);
    drawn
}

/// `left`, then `tail` against the right edge of a transcript of a screen
/// `WIDTH` wide: the screen less the margin on each side.
fn flush(left: &str, tail: &str) -> String {
    flush_at(left, tail, WIDTH - 2)
}

fn flush_at(left: &str, tail: &str, width: u16) -> String {
    let used = left.chars().count() + tail.chars().count();
    format!("{left}{}{tail}", " ".repeat(usize::from(width) - used))
}

/// The style of the first cell of `text` on the screen.
fn style_of(buffer: &Buffer, text: &str) -> ratatui::style::Style {
    let screen = rows(buffer);
    let (y, row) = screen
        .iter()
        .enumerate()
        .find(|(_, row)| row.contains(text))
        .unwrap_or_else(|| panic!("{text} is not on the screen: {screen:#?}"));
    let x = unicode_width::UnicodeWidthStr::width(&row[..row.find(text).unwrap()]);
    buffer[(x as u16, y as u16)].style()
}

#[tokio::test]
async fn an_open_command_a_signal_ended_says_so_and_that_its_output_was_cut() {
    let mut stub = Stub {
        details: vec![detail_of(
            "c1",
            "execute",
            json!({"type": "command", "command": "cargo test", "output": "the end",
                   "exit_code": null, "signal": "SIGKILL", "truncated": true}),
        )],
        ..Stub::default()
    };
    let mut bash = call("c1", "t1", "Bash", "failed");
    bash["subject"] = json!("cargo test");

    let (_, screen) = opened(&mut stub, vec![bash], vec![key(KeyCode::Enter)]).await;

    for said in [
        "… the start of the output was cut",
        "the end",
        "signal SIGKILL",
    ] {
        assert!(
            screen.iter().any(|row| row.trim() == said),
            "{said}: {screen:#?}"
        );
    }
}

#[tokio::test]
async fn an_open_edit_that_ran_in_a_terminal_shows_its_diff_and_its_terminal() {
    let (id, mut detail) = detail_of(
        "e1",
        "edit",
        json!({"type": "diff", "files": [{"path": "a.txt",
               "unified": "--- a.txt\n+++ a.txt\n@@ -1 +1 @@\n-before\n+after\n"}]}),
    );
    detail.terminal = serde_json::from_value(
        json!({"command": "sed -i a.txt", "output": "one file", "exit_code": 2,
               "truncated": false}),
    )
    .unwrap();
    let mut stub = Stub {
        details: vec![(id, detail)],
        ..Stub::default()
    };
    let edit = call("e1", "t1", "Edit", "completed");

    let (_, screen) = opened(&mut stub, vec![edit], vec![key(KeyCode::Enter)]).await;

    for said in ["+after", "$ sed -i a.txt", "one file", "exit 2"] {
        assert!(
            screen.iter().any(|row| row.contains(said)),
            "{said}: {screen:#?}"
        );
    }
}

#[tokio::test]
async fn an_open_command_shows_the_command_and_its_output_folded_then_whole() {
    let output: String = (1..=30).map(|n| format!("line {n}\n")).collect();
    let mut stub = Stub {
        details: vec![detail_of(
            "c1",
            "execute",
            json!({"type": "command", "command": "cargo test", "cwd": "/repo",
                   "output": output, "exit_code": 1, "truncated": false}),
        )],
        ..Stub::default()
    };
    let mut bash = call("c1", "t1", "Bash", "completed");
    bash["subject"] = json!("cargo test");
    let calls = vec![bash];

    let (_, screen) = opened(&mut stub, calls.clone(), vec![key(KeyCode::Enter)]).await;
    // The row shows the whole command, so the detail does not say it again.
    assert_eq!(count(&screen, "$ cargo test"), 0, "{screen:#?}");
    assert!(
        screen.iter().any(|row| row == "      in /repo"),
        "{screen:#?}"
    );
    assert!(
        screen.iter().any(|row| row == "      … 18 more lines"),
        "{screen:#?}"
    );
    assert_eq!(count(&screen, "line 19"), 1, "{screen:#?}");
    assert_eq!(count(&screen, "line 18"), 0, "{screen:#?}");

    // The second Enter draws the output whole.
    let mut stub = Stub {
        details: stub.details.clone(),
        ..Stub::default()
    };
    let (app, _) = opened(
        &mut stub,
        calls,
        vec![key(KeyCode::Enter), key(KeyCode::Enter)],
    )
    .await;
    let screen = draw(&app, WIDTH, 60);
    assert_eq!(count(&screen, "more lines"), 0, "{screen:#?}");
    assert_eq!(count(&screen, "line 1"), 11, "{screen:#?}");
    assert!(
        screen.iter().any(|row| row == "      exit 1"),
        "{screen:#?}"
    );
}

#[tokio::test]
async fn an_open_edit_shows_its_change_as_a_coloured_diff() {
    let unified = "--- a/src/main.rs\n+++ b/src/main.rs\n@@ -1,3 +1,3 @@\n fn main() {\n-    old();\n+    new();\n }\n";
    let mut stub = Stub {
        details: vec![detail_of(
            "c1",
            "edit",
            json!({"type": "diff", "files": [{"path": "src/main.rs", "old_text": null,
                   "new_text": null, "unified": unified, "language": "rust"}]}),
        )],
        ..Stub::default()
    };
    let (app, screen) = opened(
        &mut stub,
        vec![call("c1", "t1", "Edit", "completed")],
        vec![key(KeyCode::Enter)],
    )
    .await;

    assert!(
        screen.iter().any(|row| row == "      src/main.rs"),
        "{screen:#?}"
    );
    assert!(
        screen.iter().any(|row| row == "      @@ -1,3 +1,3 @@"),
        "{screen:#?}"
    );
    let drawn = buffer(&app, WIDTH, HEIGHT);
    assert_eq!(
        style_of(&drawn, "-    old();").fg,
        Some(ratatui::style::Color::Red)
    );
    assert_eq!(
        style_of(&drawn, "+    new();").fg,
        Some(ratatui::style::Color::Green)
    );
}

#[tokio::test]
async fn an_open_read_shows_the_file_in_its_language() {
    let mut stub = Stub {
        details: vec![detail_of(
            "c1",
            "read",
            json!({"type": "file", "path": "src/lib.rs", "line": 3, "language": "rust",
                   "text": "fn main() {}\n"}),
        )],
        ..Stub::default()
    };
    let (app, screen) = opened(
        &mut stub,
        vec![call("c1", "t1", "Read", "completed")],
        vec![key(KeyCode::Enter)],
    )
    .await;

    assert!(
        screen.iter().any(|row| row == "      src/lib.rs:3"),
        "{screen:#?}"
    );
    assert!(
        screen.iter().any(|row| row == "      fn main() {}"),
        "{screen:#?}"
    );
    let drawn = buffer(&app, WIDTH, HEIGHT);
    assert_eq!(
        style_of(&drawn, "fn main").fg,
        Some(ratatui::style::Color::Magenta),
        "a keyword of the language is coloured"
    );
}

#[tokio::test]
async fn r_shows_the_raw_input_and_output_of_the_call_at_the_cursor() {
    let mut stub = Stub {
        details: vec![detail_of(
            "c1",
            "execute",
            json!({"type": "command", "command": "cargo test", "cwd": null,
                   "output": "ok", "exit_code": 0, "truncated": false}),
        )],
        ..Stub::default()
    };
    let (_, screen) = opened(
        &mut stub,
        vec![call("c1", "t1", "Bash", "completed")],
        vec![key(KeyCode::Char('r'))],
    )
    .await;

    assert!(
        screen.iter().any(|row| row == "      raw input"),
        "{screen:#?}"
    );
    assert!(
        screen
            .iter()
            .any(|row| row == "        \"command\": \"cargo test\""),
        "{screen:#?}"
    );
    assert!(
        screen.iter().any(|row| row == "      raw output"),
        "{screen:#?}"
    );
    assert!(
        screen.iter().any(|row| row == "        \"exit\": 0"),
        "{screen:#?}"
    );
    assert_eq!(
        *stub.detail_reads.lock().unwrap(),
        vec![("c1".to_string(), true)]
    );
}

/// A subagent `id` of the turn `turn`, as the trajectory sends it: it took
/// one minute and four seconds and three steps, unless it still runs.
fn subagent(id: &str, turn: &str, title: &str, state: &str, started: &str) -> Value {
    let ended = match state {
        "running" => Value::Null,
        _ => json!("2026-11-27T10:01:04Z"),
    };
    step(
        "subagent",
        &format!("a-{id}"),
        turn,
        json!({"subagent_id": id, "title": title, "task": format!("{title} task"),
               "state": state, "started_at": started, "ended_at": ended,
               "activity": {"steps": 3, "tool_calls": 3, "files_changed": 0, "failed": 0,
                            "cancelled": 0, "thoughts": 0, "subagents": 0}}),
    )
}

/// A snapshot of `turns` whose session has `subagents`, in that order.
fn with_subagents(rev: u64, turns: Vec<Value>, subagents: &[Value]) -> Frame {
    let mut snapshot = snapshot(rev, turns);
    snapshot.subagents = subagents
        .iter()
        .map(|value| serde_json::from_value(value.clone()).unwrap())
        .collect();
    Frame::Snapshot(Box::new(snapshot), None)
}

/// `Explore`, which completed, and `Review`, which started five seconds
/// later and failed: the session lists `Review` first.
fn explore_and_review() -> [Value; 2] {
    [
        subagent("sub2", "t1", "Review", "failed", "2026-11-27T10:00:05Z"),
        subagent("sub1", "t1", "Explore", "completed", "2026-11-27T10:00:00Z"),
    ]
}

/// A step of the lane `lane`.
fn in_lane(mut step: Value, lane: &str) -> StepDto {
    step["lane"] = json!(lane);
    serde_json::from_value(step).unwrap()
}

/// A host whose turn `t1` holds the two subagents and one call of its own,
/// and whose `Explore` ran one `Grep`.
fn tabbed_stub() -> Stub {
    let [review, explore] = explore_and_review();
    let steps = [explore, review, call("c1", "t1", "Bash", "completed")]
        .into_iter()
        .map(|value| serde_json::from_value(value).unwrap())
        .collect();
    Stub {
        steps: Arc::new(Mutex::new(vec![("t1".into(), steps)])),
        lanes: vec![
            (
                ("t1".into(), "sub1".into()),
                vec![in_lane(call("c9", "t1", "Grep", "completed"), "sub1")],
            ),
            (("t1".into(), "sub2".into()), vec![]),
        ],
        ..Stub::default()
    }
}

/// Drive a console of the session with both subagents, its turn open and
/// the cursor on the first step, through `events`.
async fn tabbed(stub: &mut Stub, events: Vec<TermEvent>) -> (App, Vec<String>) {
    let mut app = App::new("s1");
    let mut keys = vec![ctrl('o'), key(KeyCode::Tab), key(KeyCode::Down)];
    keys.extend(events);
    let frames = vec![with_subagents(
        1,
        vec![done("t1", "Fix it", "Fixed.")],
        &explore_and_review(),
    )];
    let screen = run(&mut app, stub, frames, keys).await;
    (app, screen)
}

#[test]
fn the_row_above_the_input_is_a_strip_of_the_subagents_in_start_order_and_main_joins_it_in_a_tab() {
    let mut app = App::new("s1");
    app.frame(with_subagents(
        1,
        vec![done("t1", "Fix it", "Fixed.")],
        &explore_and_review(),
    ));

    let screen = draw(&app, WIDTH, HEIGHT);

    assert_eq!(
        strip_row(&screen),
        "[main] ✓ Explore  ✗ Review",
        "{screen:#?}"
    );
    assert_eq!(screen[0], "❯ Fix it", "the transcript takes the top row");
    app.event(ctrl('n'));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(
        strip_row(&screen),
        " main [✓ Explore] ✗ Review",
        "{screen:#?}"
    );
    let strip = screen
        .iter()
        .position(|row| row.starts_with(" main ["))
        .unwrap() as u16;
    let buffer = buffer(&app, WIDTH, HEIGHT);
    assert!(
        buffer[(7, strip)]
            .modifier
            .contains(ratatui::style::Modifier::REVERSED),
        "the active tab is reversed as well as bracketed"
    );
    assert!(
        !buffer[(2, strip)]
            .modifier
            .contains(ratatui::style::Modifier::REVERSED)
    );
}

#[test]
fn a_short_screen_keeps_the_strip_with_the_input_and_the_status_row() {
    let mut app = App::new("s1");
    app.frame(with_subagents(
        1,
        vec![done("t1", "Fix it", "Fixed.")],
        &explore_and_review(),
    ));

    for height in [6, 5] {
        let screen = draw(&app, WIDTH, height);
        assert!(
            screen.iter().any(|row| row.starts_with("[main] ✓ Explore")),
            "the strip shows at {height} rows: {screen:#?}"
        );
        assert!(
            screen.iter().any(|row| row.starts_with("❯ Tell the agent")),
            "the input shows at {height} rows: {screen:#?}"
        );
    }
}

#[test]
fn the_strip_and_plan_stay_below_the_permission_and_above_the_input() {
    let mut app = App::new("s1");
    let asked = turn(
        "t1",
        "running",
        json!({"attention": [permission()], "steps": [permission()]}),
    );
    let mut snapshot = snapshot(1, vec![asked]);
    snapshot.subagents = explore_and_review()
        .iter()
        .map(|value| serde_json::from_value(value.clone()).unwrap())
        .collect();
    snapshot.plans = vec![
        serde_json::from_value(json!({
            "plan_id": "p1", "variant": "entries",
            "entries": [{"content": "Write it", "status": "in_progress", "priority": null}],
            "markdown": null, "path": null, "turn_id": "t1", "removed": false,
            "updated_at": "2026-11-27T10:00:00Z"
        }))
        .unwrap(),
    ];
    app.frame(Frame::Snapshot(Box::new(snapshot), None));
    app.event(ctrl('o'));

    let screen = draw(&app, WIDTH, HEIGHT);

    let at = |prefix: &str| {
        screen
            .iter()
            .position(|row| row.starts_with(prefix))
            .unwrap_or_else(|| panic!("no {prefix:?} in {screen:#?}"))
    };
    let strip = at("[main] ✓ Explore");
    let plan = at("▸ plan 0/1");
    let permission = at("─ ◇ permission ─");
    let input = at("❯ Tell the agent");
    assert!(
        permission < strip && strip < plan && plan < input,
        "{screen:#?}"
    );
    assert_eq!(plan, strip + 1, "the plan line follows the strip");
    assert!(
        !screen[0].contains("Explore"),
        "the top row belongs to the transcript: {screen:#?}"
    );
}

#[tokio::test]
async fn the_strip_and_plan_stay_below_the_question_message_and_above_the_input() {
    let mut app = App::new("s1");
    let mut stub = Stub {
        questions: vec![form()],
        ..Stub::default()
    };
    let Frame::Snapshot(mut snapshot, rest) = asking() else {
        panic!("asking is a snapshot");
    };
    snapshot.subagents = explore_and_review()
        .iter()
        .map(|value| serde_json::from_value(value.clone()).unwrap())
        .collect();
    snapshot.plans = vec![
        serde_json::from_value(json!({
            "plan_id": "p1", "variant": "entries",
            "entries": [{"content": "Write it", "status": "in_progress", "priority": null}],
            "markdown": null, "path": null, "turn_id": "t1", "removed": false,
            "updated_at": "2026-11-27T10:00:00Z"
        }))
        .unwrap(),
    ];

    let screen = run(
        &mut app,
        &mut stub,
        vec![Frame::Snapshot(snapshot, rest)],
        vec![],
    )
    .await;

    let at = |text: &str| {
        screen
            .iter()
            .position(|row| row.contains(text))
            .unwrap_or_else(|| panic!("no {text:?} in {screen:#?}"))
    };
    let strip = at("[main] ✓ Explore");
    let plan = at("▸ plan 0/1");
    let question = at("─ ◇ question");
    let input = at("❯ Enter answers the question");
    assert_eq!(plan, strip + 1, "the plan line follows the strip");
    assert!(
        question < strip && plan < input,
        "the question stays in the transcript above the strip: {screen:#?}"
    );
    assert!(!screen[0].contains("Explore"), "{screen:#?}");
}

#[test]
fn a_session_with_no_subagent_shows_no_tab_bar_and_the_transcript_uses_the_row() {
    let app = app_with(vec![done("t1", "Fix it", "Fixed.")]);

    let screen = draw(&app, WIDTH, HEIGHT);

    assert_eq!(screen[0], "❯ Fix it", "{screen:#?}");
    assert_eq!(count(&screen, "main"), 0, "{screen:#?}");
}

#[test]
fn a_narrow_bar_cuts_the_names_keeps_the_marks_and_marks_tabs_off_the_screen() {
    let mut app = App::new("s1");
    app.frame(with_subagents(
        1,
        vec![done("t1", "Fix it", "Fixed.")],
        &explore_and_review(),
    ));
    assert_eq!(strip_row(&draw(&app, 16, HEIGHT)), " [main] ✓ Exp… ›");

    let four: Vec<Value> = ["Alpha", "Beta", "Gamma", "Delta"]
        .iter()
        .enumerate()
        .map(|(at, title)| {
            subagent(
                &format!("s{at}"),
                "t1",
                title,
                "completed",
                &format!("2026-11-27T10:00:0{at}Z"),
            )
        })
        .collect();
    let mut app = App::new("s1");
    app.frame(with_subagents(
        1,
        vec![done("t1", "Fix it", "Fixed.")],
        &four,
    ));
    assert_eq!(
        strip_row(&draw(&app, 20, HEIGHT)),
        " [main] ✓ Alp… ›",
        "the tabs past the right edge are marked"
    );
    for _ in 0..3 {
        app.event(ctrl('n'));
    }
    assert_eq!(
        strip_row(&draw(&app, 20, HEIGHT)),
        "‹[✓ Gam…] ✓ Del…",
        "the tabs past the left edge are marked"
    );
}

#[test]
fn from_five_columns_the_active_tab_its_mark_and_the_edge_marks_fit_whole() {
    let mut app = App::new("s1");
    app.frame(with_subagents(
        1,
        vec![done("t1", "Fix it", "Fixed.")],
        &explore_and_review(),
    ));
    app.event(ctrl('n'));
    assert_eq!(strip_row(&draw(&app, 8, HEIGHT)), "‹[✓ E…]›");
    assert_eq!(strip_row(&draw(&app, 5, HEIGHT)), "‹[✓]›");
    app.event(ctrl('p'));
    // In main the `main` link is the active one, and it cuts its name.
    assert_eq!(strip_row(&draw(&app, 5, HEIGHT)), " […]›");

    app.event(ctrl('n'));
    for (active, mark) in [("Explore", Some("✓")), ("Review", Some("✗"))] {
        for width in 5..=30u16 {
            let bar = strip_row(&draw(&app, width, HEIGHT)).clone();
            let (Some(open), Some(close)) = (bar.find('['), bar.find(']')) else {
                panic!("{active} at {width}: no whole active tab in {bar:?}");
            };
            if let Some(mark) = mark {
                assert!(
                    bar[open..close].contains(mark),
                    "{active} at {width}: {bar:?}"
                );
            }
            if width < 22 {
                assert!(
                    bar.contains('‹') || bar.contains('›'),
                    "{active} at {width}: no mark of the tabs off the screen in {bar:?}"
                );
            }
        }
        app.event(ctrl('n'));
    }
}

#[tokio::test]
async fn a_click_on_a_summary_row_opens_the_tab_of_its_subagent() {
    let mut stub = tabbed_stub();
    let (mut app, _) = tabbed(&mut stub, vec![]).await;
    let screen = draw(&app, WIDTH, HEIGHT);
    let row = screen
        .iter()
        .position(|row| row.contains("↳ Review"))
        .unwrap_or_else(|| panic!("{screen:#?}"));

    clicked(&mut app, click(u16::try_from(row).unwrap()));

    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(
        strip_row(&screen),
        " main  ✓ Explore [✗ Review]",
        "{screen:#?}"
    );
    assert_eq!(count(&screen, "Review task"), 1, "{screen:#?}");
}

#[tokio::test]
async fn a_subagent_in_main_is_one_summary_row_that_does_not_open_in_place() {
    let mut stub = tabbed_stub();
    let (app, _) = tabbed(&mut stub, vec![]).await;

    let screen = draw(&app, WIDTH, HEIGHT);

    assert!(
        screen
            .iter()
            .any(|row| *row == flush("    ✓ ↳ Explore", "3 steps · 1m 04s")),
        "{screen:#?}"
    );
    assert!(
        screen
            .iter()
            .any(|row| *row == flush("    ✗ ↳ Review", "3 steps · 59s")),
        "{screen:#?}"
    );
    let mut stub = tabbed_stub();
    let (_, screen) = tabbed(&mut stub, vec![key(KeyCode::Enter), key(KeyCode::Esc)]).await;
    assert_eq!(
        strip_row(&screen),
        "[main] ✓ Explore  ✗ Review",
        "{screen:#?}"
    );
    assert_eq!(count(&screen, "Grep"), 0, "{screen:#?}");
    assert_eq!(count(&screen, "Explore task"), 0, "{screen:#?}");
}

#[tokio::test]
async fn enter_on_a_summary_row_opens_the_tab_of_its_subagent_with_the_rows_of_main() {
    let mut stub = tabbed_stub();
    let (_, screen) = tabbed(&mut stub, vec![key(KeyCode::Enter)]).await;

    assert_eq!(
        strip_row(&screen),
        " main [✓ Explore] ✗ Review",
        "{screen:#?}"
    );
    assert!(
        screen
            .iter()
            .any(|row| *row == flush("    ✓ $ Grep · Grep subject", "2s")),
        "the step row of main, with no name of its lane: {screen:#?}"
    );
    assert_eq!(count(&screen, "Fix it"), 0, "{screen:#?}");
    assert_eq!(count(&screen, "Bash"), 0, "{screen:#?}");
}

#[test]
fn ctrl_n_and_ctrl_p_move_between_tabs_and_escape_returns_to_main() {
    let mut app = App::new("s1");
    app.frame(with_subagents(
        1,
        vec![done("t1", "Fix it", "Fixed.")],
        &explore_and_review(),
    ));
    let bar = |app: &App| strip_row(&draw(app, WIDTH, HEIGHT));

    app.event(ctrl('n'));
    assert_eq!(bar(&app), " main [✓ Explore] ✗ Review");
    app.event(ctrl('n'));
    assert_eq!(bar(&app), " main  ✓ Explore [✗ Review]");
    app.event(ctrl('n'));
    assert_eq!(
        bar(&app),
        "[main] ✓ Explore  ✗ Review",
        "the last tab wraps"
    );
    app.event(ctrl('p'));
    assert_eq!(
        bar(&app),
        " main  ✓ Explore [✗ Review]",
        "the first wraps back"
    );

    app.event(key(KeyCode::Tab));
    assert_eq!(app.zone(), Zone::Transcript, "Tab still moves the zone");
    app.event(key(KeyCode::Tab));
    assert_eq!(app.zone(), Zone::Input);
    assert_eq!(bar(&app), " main  ✓ Explore [✗ Review]");

    app.event(key(KeyCode::Esc));
    assert_eq!(bar(&app), "[main] ✓ Explore  ✗ Review");
}

#[test]
fn each_tab_keeps_its_own_scroll_position_and_cursor_row() {
    let mut app = App::new("s1");
    app.frame(with_subagents(
        1,
        many(),
        &[subagent(
            "sub1",
            "t20",
            "Explore",
            "completed",
            "2026-11-27T10:00:00Z",
        )],
    ));
    for event in [key(KeyCode::Tab), key(KeyCode::Up), key(KeyCode::Up)] {
        app.event(event);
    }
    draw(&app, WIDTH, HEIGHT);
    app.event(key(KeyCode::PageUp));
    let main = draw(&app, WIDTH, HEIGHT);
    assert_eq!(count(&main, "prompt 20"), 0, "{main:#?}");

    app.event(ctrl('n'));
    app.lane_read(
        ("t20".into(), "sub1".into()),
        vec![
            in_lane(call("c8", "t20", "Glob", "completed"), "sub1"),
            in_lane(call("c9", "t20", "Edit", "completed"), "sub1"),
        ],
    );
    app.event(key(KeyCode::Up));
    app.event(key(KeyCode::Up));
    let tab = draw(&app, WIDTH, HEIGHT);
    let cursor = app.cursor.clone();
    assert!(
        matches!(&cursor, Some(Item::Step { step, .. }) if step == "c8"),
        "{cursor:?}"
    );

    app.event(ctrl('p'));
    assert_eq!(draw(&app, WIDTH, HEIGHT), main, "main keeps its scroll");
    assert_eq!(app.cursor, Some(Item::Turn("t18".into())), "and its cursor");

    app.event(ctrl('n'));
    assert_eq!(draw(&app, WIDTH, HEIGHT), tab);
    assert_eq!(app.cursor, cursor, "the tab keeps its cursor");
}

#[test]
fn the_input_sends_to_the_session_from_a_subagent_tab() {
    let mut app = App::new("s1");
    app.frame(with_subagents(
        1,
        vec![done("t1", "Fix it", "Fixed.")],
        &explore_and_review(),
    ));
    app.event(ctrl('n'));
    typed(&mut app, "go on");

    assert_eq!(app.event(key(KeyCode::Enter)), Action::Send("go on".into()));
}

#[test]
fn a_shown_subagent_tab_is_read_again_when_its_turn_completes() {
    let explore = subagent("sub1", "t1", "Explore", "running", "2026-11-27T10:00:00Z");
    let mut app = App::new("s1");
    app.frame(with_subagents(
        1,
        vec![running("t1", "Fix it", vec![explore.clone()])],
        std::slice::from_ref(&explore),
    ));
    assert_eq!(app.next_lane(), None, "main reads no lane");
    app.event(ctrl('n'));
    let lane = app.next_lane().expect("the shown tab is read");
    assert_eq!(app.next_lane(), None);
    app.lane_read(lane.clone(), vec![]);

    let mut ended = explore.clone();
    ended["state"] = json!("completed");
    app.frame(with_subagents(
        2,
        vec![done("t1", "Fix it", "Fixed.")],
        &[ended],
    ));
    assert_eq!(
        app.next_lane(),
        Some(lane),
        "a turn that ends makes the console read the lane again"
    );
}

fn planned(entries: Value) -> Frame {
    let mut snapshot = snapshot(1, vec![done("t1", "Plan it", "Planned.")]);
    snapshot.plans = vec![
        serde_json::from_value(json!({
            "plan_id": "p1", "variant": "entries", "entries": entries, "markdown": null,
            "path": null, "turn_id": "t1", "removed": false,
            "updated_at": "2026-11-27T10:00:00Z"
        }))
        .unwrap(),
    ];
    Frame::Snapshot(Box::new(snapshot), None)
}

#[test]
fn a_plan_with_an_open_entry_shows_one_line_above_the_input_that_opens_to_the_checklist() {
    let mut app = App::new("s1");
    app.frame(planned(json!([
        {"content": "Read the code", "status": "completed", "priority": null},
        {"content": "Write the tests", "status": "in_progress", "priority": null},
        {"content": "Ship it", "status": "pending", "priority": null}
    ])));
    let screen = draw(&app, WIDTH, HEIGHT);
    let rule = screen
        .iter()
        .position(|row| row.starts_with("───"))
        .unwrap();
    assert_eq!(
        screen[rule - 1],
        "▸ plan 1/3 · Write the tests",
        "{screen:#?}"
    );
    assert_eq!(count(&screen, "plan 1/3"), 1);

    app.event(ctrl('t'));
    let screen = draw(&app, WIDTH, HEIGHT);
    let rule = screen
        .iter()
        .position(|row| row.starts_with("───"))
        .unwrap();
    assert_eq!(
        screen[rule - 4..rule],
        [
            "▾ plan 1/3 · Write the tests",
            "  ☑ Read the code",
            "  ◐ Write the tests",
            "  ☐ Ship it",
        ],
        "{screen:#?}"
    );

    let mut done_plan = App::new("s1");
    done_plan.frame(planned(json!([
        {"content": "Read the code", "status": "completed", "priority": null}
    ])));
    assert_eq!(count(&draw(&done_plan, WIDTH, HEIGHT), "plan"), 0);
}

fn planned_text(markdown: &str, removed: bool) -> Frame {
    let mut snapshot = snapshot(1, vec![done("t1", "Plan it", "Planned.")]);
    snapshot.plans = vec![
        serde_json::from_value(json!({
            "plan_id": "p1", "variant": "markdown", "entries": [], "markdown": markdown,
            "path": "/w/P.md", "turn_id": "t1", "removed": removed,
            "updated_at": "2026-11-27T10:00:00Z"
        }))
        .unwrap(),
    ];
    Frame::Snapshot(Box::new(snapshot), None)
}

#[test]
fn a_markdown_plan_shows_one_line_above_the_input_that_opens_to_its_text() {
    let mut app = App::new("s1");
    app.frame(planned_text(
        "# Ship the parser\n\nRead the code first.\n",
        false,
    ));
    let screen = draw(&app, WIDTH, HEIGHT);
    let rule = screen
        .iter()
        .position(|row| row.starts_with("───"))
        .unwrap();
    assert_eq!(screen[rule - 1], "▸ plan · Ship the parser", "{screen:#?}");
    assert_eq!(count(&screen, "Read the code first."), 0);

    app.event(ctrl('t'));
    let screen = draw(&app, WIDTH, HEIGHT);
    let head = screen
        .iter()
        .position(|row| row == "▾ plan · Ship the parser")
        .expect("the open line");
    let text = screen
        .iter()
        .position(|row| row.contains("Read the code first."))
        .expect("the text of the plan");
    assert!(head < text, "{screen:#?}");
    assert_eq!(count(&screen, "Read the code first."), 1);

    let mut later = App::new("s1");
    later.frame(planned_text("# Ship the parser\n", true));
    assert_eq!(count(&draw(&later, WIDTH, HEIGHT), "plan"), 0);
}

#[test]
fn a_later_markdown_plan_replaces_the_earlier_one_and_a_removed_one_leaves() {
    let mut app = App::new("s1");
    app.frame(planned_text(
        "# Ship the parser\n\nRead the code first.\n",
        false,
    ));
    app.event(ctrl('t'));
    app.frame(Frame::Update(update(
        2,
        json!([{"op": "plan_upsert", "plan": {
            "plan_id": "p1", "variant": "markdown", "entries": [],
            "markdown": "# Ship the lexer\n\nWrite the tests first.\n",
            "path": "/w/P.md", "turn_id": "t1", "removed": false,
            "updated_at": "2026-11-27T10:05:00Z"
        }}]),
    )));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(count(&screen, "Read the code first."), 0, "{screen:#?}");
    assert_eq!(count(&screen, "Ship the parser"), 0, "{screen:#?}");
    assert_eq!(count(&screen, "Write the tests first."), 1, "{screen:#?}");
    assert!(
        screen.iter().any(|row| row == "▾ plan · Ship the lexer"),
        "{screen:#?}"
    );

    app.frame(Frame::Update(update(
        3,
        json!([{"op": "plan_upsert", "plan": {
            "plan_id": "p1", "variant": "markdown", "entries": [],
            "markdown": "# Ship the lexer\n", "path": "/w/P.md", "turn_id": "t1",
            "removed": true, "updated_at": "2026-11-27T10:06:00Z"
        }}]),
    )));
    assert_eq!(count(&draw(&app, WIDTH, HEIGHT), "plan"), 0);
}

#[test]
fn an_open_markdown_plan_renders_no_markdown_again_for_an_unchanged_draw() {
    let mut app = App::new("s1");
    app.frame(planned_text(
        "# Ship the parser\n\n```rust\nfn main() {}\n```\n\nRead the code first.\n",
        false,
    ));
    app.event(ctrl('t'));
    draw(&app, WIDTH, HEIGHT);
    let before = renders();
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(renders(), before, "an unchanged draw renders no markdown");
    assert_eq!(count(&screen, "Read the code first."), 1, "{screen:#?}");
}

#[test]
fn a_markdown_plan_title_skips_its_trust_delimiters_and_an_empty_title_has_no_separator() {
    let mut app = App::new("s1");
    app.frame(planned_text(
        "<<<untrusted>>>\n# Ship the parser<<<end untrusted>>>\n\nBody",
        false,
    ));
    let screen = draw(&app, WIDTH, HEIGHT);
    let rule = screen
        .iter()
        .position(|row| row.starts_with("───"))
        .unwrap();
    assert_eq!(screen[rule - 1], "▸ plan · Ship the parser", "{screen:#?}");

    let mut blank = App::new("s1");
    blank.frame(planned_text("#\n\n", false));
    let screen = draw(&blank, WIDTH, HEIGHT);
    let rule = screen
        .iter()
        .position(|row| row.starts_with("───"))
        .unwrap();
    assert_eq!(screen[rule - 1], "▸ plan", "{screen:#?}");
}

#[tokio::test]
async fn warnings_and_compactions_show_in_their_turn_from_its_notices_without_a_step_read() {
    let mut closed = done("t1", "Work", "Done.");
    closed["notices"] = json!([
        step("compaction", "k1", "t1", json!({})),
        step(
            "note",
            "n1",
            "t1",
            json!({"severity": "warning", "text": "disk almost full"})
        ),
    ]);
    closed["notices_more"] = json!(2);
    let mut app = App::new("s1");
    let mut stub = Stub::default();
    let screen = run(&mut app, &mut stub, vec![snap(1, vec![closed])], vec![]).await;

    assert_eq!(
        screen[2], "    ! note       disk almost full",
        "{screen:#?}"
    );
    assert_eq!(
        screen[3], "    ✓ compaction context compacted",
        "{screen:#?}"
    );
    assert_eq!(
        screen[4], "    2 more notices in the steps of the turn",
        "{screen:#?}"
    );
    assert!(stub.step_reads.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_info_note_shows_in_the_open_turn_and_not_in_the_folded_one() {
    let info = step(
        "note",
        "n2",
        "t1",
        json!({"severity": "info", "text": "mode changed"}),
    );
    let mut stub = Stub::default();
    let mut app = App::new("s1");
    let folded = run(
        &mut app,
        &mut stub,
        vec![snap(1, vec![done("t1", "Work", "Done.")])],
        vec![],
    )
    .await;
    assert_eq!(count(&folded, "mode changed"), 0, "{folded:#?}");

    let (_, screen) = opened(&mut Stub::default(), vec![info], vec![]).await;
    assert!(
        screen
            .iter()
            .any(|row| row == "    ∙ note       mode changed"),
        "{screen:#?}"
    );
}

/// The style of the permission mark, the first cell of the four-column tail
/// on the row of the Bash call.
fn tail_mark_style(app: &App, width: u16) -> ratatui::style::Style {
    let drawn = buffer(app, width, HEIGHT);
    let y = rows(&drawn)
        .iter()
        .position(|row| row.contains("Bash · Bash subject"))
        .unwrap();
    drawn[(width - 5, u16::try_from(y).unwrap())].style()
}

/// A turn whose one call carries a permission answered as given.
async fn answered_call(decided_by: &str, option: &str, open_detail: bool) -> (App, Vec<String>) {
    let label = if option == "no" { "Reject" } else { "Allow" };
    answered_call_as(decided_by, option, label, open_detail).await
}

/// The same, with the label the answer carries.
async fn answered_call_as(
    decided_by: &str,
    option: &str,
    label: &str,
    open_detail: bool,
) -> (App, Vec<String>) {
    let mut bash = call("c1", "t1", "Bash", "completed");
    bash["permission"] = json!("p1");
    let answered = step(
        "permission",
        "p1",
        "t1",
        json!({"tool_call_id": "c1", "state": "answered",
               "options": [{"id": "yes", "name": "Allow", "kind": "allow_once"},
                           {"id": "no", "name": "Reject", "kind": "reject_once"}],
               "answer": {"option_id": option, "label": label, "decided_by": decided_by},
               "ai": "the command only reads", "learned": "command"}),
    );
    let mut stub = Stub {
        details: vec![detail_of(
            "c1",
            "execute",
            json!({"type": "command", "command": "cargo test", "cwd": null,
                   "output": null, "exit_code": 0, "truncated": false}),
        )],
        ..Stub::default()
    };
    let events = if open_detail {
        vec![key(KeyCode::Enter)]
    } else {
        vec![]
    };
    opened(&mut stub, vec![bash, answered], events).await
}

#[tokio::test]
async fn an_answered_permission_is_a_mark_on_the_row_of_its_call() {
    // An allow by the AI or by the user is a dim mark before the duration.
    for by in ["ai", "console"] {
        let (mut app, screen) = answered_call(by, "yes", false).await;
        assert_eq!(count(&screen, "permission"), 0, "{screen:#?}");
        // The cursor leaves the row, which a reversed row would flatten.
        app.event(key(KeyCode::Esc));
        let screen = draw(&app, 80, HEIGHT);
        assert!(
            screen
                .iter()
                .any(|row| *row == flush_at("    ✓ $ Bash · Bash subject", "✓ 2s", 78)),
            "{by}: {screen:#?}"
        );
        let mark = tail_mark_style(&app, 80);
        assert!(mark.add_modifier.contains(ratatui::style::Modifier::DIM));
        assert!(matches!(mark.fg, None | Some(ratatui::style::Color::Reset)));
    }

    // An allow that `auto` or a learned permission gave has no mark.
    for by in ["auto", "learned"] {
        let (app, _) = answered_call(by, "yes", false).await;
        let screen = draw(&app, 80, HEIGHT);
        assert!(
            screen
                .iter()
                .any(|row| *row == flush_at("    ✓ $ Bash · Bash subject", "2s", 78)),
            "{by}: {screen:#?}"
        );
    }

    // A rejection is a red mark.
    let (mut app, _) = answered_call("ai", "no", false).await;
    app.event(key(KeyCode::Esc));
    let screen = draw(&app, 80, HEIGHT);
    assert!(
        screen
            .iter()
            .any(|row| *row == flush_at("    ✓ $ Bash · Bash subject", "✗ 2s", 78)),
        "{screen:#?}"
    );
    let mark = tail_mark_style(&app, 80);
    assert_eq!(mark.fg, Some(ratatui::style::Color::Red));
}

#[tokio::test]
async fn a_learn_mode_rejection_with_an_id_of_the_agent_is_still_a_red_mark() {
    // An id of the agent that equals the id of the Allow option shown.
    let (mut app, _) = answered_call_as("console", "yes", "Reject", false).await;
    app.event(key(KeyCode::Esc));
    let screen = draw(&app, 80, HEIGHT);
    assert!(
        screen
            .iter()
            .any(|row| *row == flush_at("    ✓ $ Bash · Bash subject", "✗ 2s", 78)),
        "{screen:#?}"
    );
    let (mut app, _) = answered_call_as("console", "agent-reject-once", "Reject", false).await;
    app.event(key(KeyCode::Esc));
    let screen = draw(&app, 80, HEIGHT);
    assert!(
        screen
            .iter()
            .any(|row| *row == flush_at("    ✓ $ Bash · Bash subject", "✗ 2s", 78)),
        "{screen:#?}"
    );
}

#[tokio::test]
async fn an_ask_mode_rejection_whose_option_shares_a_name_is_still_a_red_mark() {
    let mut bash = call("c1", "t1", "Bash", "completed");
    bash["permission"] = json!("p1");
    let answered = step(
        "permission",
        "p1",
        "t1",
        json!({"tool_call_id": "c1", "state": "answered",
               "options": [{"id": "yes", "name": "Continue", "kind": "allow_once"},
                           {"id": "no", "name": "Continue", "kind": "reject_once"}],
               "answer": {"option_id": "no", "label": "Continue", "decided_by": "console"}}),
    );
    let (mut app, _) = opened(&mut Stub::default(), vec![bash, answered], vec![]).await;
    app.event(key(KeyCode::Esc));
    let screen = draw(&app, 80, HEIGHT);
    assert!(
        screen
            .iter()
            .any(|row| *row == flush_at("    ✓ $ Bash · Bash subject", "✗ 2s", 78)),
        "{screen:#?}"
    );
}

#[test]
fn a_row_whose_subject_has_no_room_keeps_its_whole_tail() {
    let stat = json!({"diff_stat": {"files": 1, "added": 12, "removed": 3}});
    let app = open_turn(vec![kinded("a", "edit", "completed", stat)]);

    let screen = draw(&app, 20, HEIGHT);

    assert!(
        screen
            .iter()
            .any(|row| row.trim_end().ends_with("+12 -3 2s")),
        "{screen:#?}"
    );
    let transcript = screen.iter().take_while(|row| !row.starts_with("───"));
    assert!(
        transcript.into_iter().all(|row| !row.contains('…')),
        "{screen:#?}"
    );
}

#[test]
fn a_daemon_prompt_keeps_an_issue_number_and_strips_a_real_heading() {
    let app = app_with(vec![briefed("#430 needs review")]);
    assert_eq!(draw(&app, WIDTH, HEIGHT)[0], "» daemon #430 needs review");
}

#[tokio::test]
async fn the_open_detail_of_a_call_shows_its_permission_answer_and_each_decider() {
    let (_, screen) = answered_call("ai", "yes", true).await;

    for line in [
        "      permission: Allow · by ai",
        "      ai: the command only reads",
        "      learned: command",
    ] {
        assert!(screen.iter().any(|row| row == line), "{line}: {screen:#?}");
    }
}

fn with_state() -> App {
    in_state("running", None, vec![done("t1", "Work", "Done.")])
}

/// A session of `status`, which runs the turn `running_turn_id`, with the
/// facts of a developer seat.
fn in_state(status: &str, running_turn_id: Option<&str>, turns: Vec<Value>) -> App {
    let mut snapshot = snapshot(1, turns);
    snapshot.session = serde_json::from_value(json!({
        "status": status, "attention_reason": null, "running_turn_id": running_turn_id,
        "title": null,
        "seat": "agent", "step": "develop", "host": "local", "agent": "claude-acp",
        "model": "opus", "effort": "high",
        "mode": {"current_id": "code", "available": [
            {"id": "code", "name": "Code", "description": null}]},
        "config_options": [{"id": "model", "name": "Model", "description": null,
            "category": "model", "current_value": "opus",
            "values": [{"value": "opus", "name": "Opus 5.5", "description": null}]}],
        "context": {"used": 90000, "size": 200000},
        "usage": {"input_tokens": 12400, "cached_input_tokens": 0, "output_tokens": 3100,
            "cost_usd": 0.42},
        "cost": {"amount": 7.0, "currency": "USD"}, "commands": []
    }))
    .unwrap();
    let mut app = App::new("s1");
    app.frame(Frame::Snapshot(Box::new(snapshot), None));
    app
}

/// The bottom row: the row under the input box's lower rule.
fn bottom_row(screen: &[String]) -> String {
    screen[lower_rule(screen) + 1].clone()
}

fn is_rule(row: &str) -> bool {
    row.starts_with('─') && row.ends_with('─')
}

/// The strip of subagent links: the row above the upper rule of the input.
fn strip_row(screen: &[String]) -> String {
    let rule = screen
        .iter()
        .rposition(|row| row.starts_with("───"))
        .unwrap();
    let upper = screen[..rule]
        .iter()
        .rposition(|row| row.starts_with("───"))
        .unwrap();
    screen[upper - 1].clone()
}

/// A row of `width` columns: `left` at the start and `? keys` at the end.
fn keyed(left: &str, width: usize) -> String {
    let pad = width - left.chars().count() - "? keys".len();
    format!("{left}{}? keys", " ".repeat(pad))
}

#[test]
fn a_session_is_named_by_its_title_and_its_seat_with_the_step() {
    use ariadne_core::Seat;
    let named = |title, seat, step| session_name(title, seat, step);
    assert_eq!(
        named(Some("Add it"), Some(Seat::Agent), Some("develop")),
        "Add it · agent · develop"
    );
    assert_eq!(
        named(Some("Ship it"), Some(Seat::Orchestrator), Some("develop")),
        "Ship it · orchestrator"
    );
    assert_eq!(named(None, Some(Seat::Reviewer), None), "reviewer");
    assert_eq!(named(None, None, None), "");
}

#[test]
fn reconnecting_and_the_leave_hint_replace_the_left_side_of_the_row_while_they_apply() {
    let mut app = with_state();
    app.frame(Frame::Dropped);
    assert_eq!(
        bottom_row(&draw(&app, 60, HEIGHT)),
        keyed(" reconnecting", 60)
    );
    app.frame(snap(2, vec![done("t1", "Work", "Done.")]));
    assert!(bottom_row(&draw(&app, 60, HEIGHT)).starts_with(" ◐"));
    app.event(ctrl('c'));
    assert_eq!(
        bottom_row(&draw(&app, 60, HEIGHT)),
        keyed(" ctrl-c again to leave", 60)
    );
}

#[test]
fn a_question_mark_opens_an_overlay_of_every_key_in_groups_by_zone() {
    let mut app = app_with(many());
    typed(&mut app, "?");
    let screen = draw(&app, 80, 80);
    let at = |text: &str| {
        screen
            .iter()
            .position(|row| row.contains(text))
            .unwrap_or_else(|| panic!("{text}: {screen:#?}"))
    };
    // A group for each zone, in order, each with its own keys.
    let (input, transcript, tabs, everywhere) =
        (at("Input"), at("Transcript"), at(" Tabs"), at("Everywhere"));
    assert!(
        input < transcript && transcript < tabs && tabs < everywhere,
        "{screen:#?}"
    );
    for (key, group) in [
        ("enter", input),
        ("shift-enter", input),
        ("esc", input),
        ("↑ ↓ j k", transcript),
        ("y", transcript),
        ("home end", transcript),
        ("ctrl-n", tabs),
        ("ctrl-p", tabs),
        ("pgup pgdn", everywhere),
        ("ctrl-o", everywhere),
        ("ctrl-t", everywhere),
        ("ctrl-s", everywhere),
        ("ctrl-c ctrl-c", everywhere),
    ] {
        let row = screen
            .iter()
            .position(|row| row.trim_start().starts_with(key))
            .unwrap_or_else(|| panic!("{key}: {screen:#?}"));
        assert!(row > group, "{key} is under its group: {screen:#?}");
    }
    assert!(
        screen.iter().all(|row| !row.contains("prompt 20")),
        "{screen:#?}"
    );
    // The typed question mark did not reach the box.
    assert!(app.input.is_empty());
}

#[test]
fn every_key_of_the_overlay_is_reached_by_scrolling_in_a_60_by_24_terminal() {
    let mut app = app_with(many());
    app.event(key(KeyCode::Char('?')));
    let mut seen = String::new();
    let mut first = None;
    // More presses than the list has rows: the scroll stops at its end.
    for _ in 0..60 {
        let screen = draw(&app, WIDTH, HEIGHT);
        assert!(screen[0].contains("? or esc closes"), "{screen:#?}");
        assert!(screen.iter().all(|row| row.chars().count() <= 60));
        first.get_or_insert_with(|| screen.clone());
        seen.push_str(&screen.join("\n"));
        app.event(key(KeyCode::Down));
    }
    let first = first.unwrap();
    assert!(first[1].contains("Input"), "{first:#?}");
    // An inventory read from the key handlers, not from the overlay: the
    // chords of the input box (`input.rs`), the form (`form.rs`), the
    // suggestions (`commands.rs`), the transcript and the console (`mod.rs`).
    for chord in [
        "shift-enter",
        "alt-enter",
        "ctrl-j",
        "ctrl-a",
        "ctrl-e",
        "ctrl-u",
        "ctrl-k",
        "ctrl-w",
        "alt-b",
        "alt-f",
        "alt-←",
        "alt-→",
        "backspace",
        "delete",
        "home",
        "end",
        "space",
        "pgup",
        "pgdn",
        "ctrl-o",
        "ctrl-t",
        "ctrl-s",
        "ctrl-c",
        "ctrl-d",
        "tab",
        "esc",
        "enter",
        "1-9",
        "wheel",
        "click",
        "j k",
    ] {
        assert!(seen.contains(chord), "{chord} is not in the overlay");
    }
    for zone in [
        "Input",
        "Input box",
        "Permission",
        "Question",
        "Transcript",
        "Everywhere",
    ] {
        assert!(seen.contains(zone), "{zone}");
    }
    app.event(key(KeyCode::Esc));
    assert!(
        draw(&app, WIDTH, HEIGHT)
            .iter()
            .all(|row| !row.contains("? or esc closes"))
    );
}

/// The first column at which `text` starts on `row`, in characters.
fn column_of(row: &str, text: &str) -> Option<usize> {
    row.find(text).map(|at| row[..at].chars().count())
}

#[test]
fn a_wide_overlay_shows_its_groups_whole_in_columns_with_no_scroll() {
    let mut app = app_with(many());
    app.event(key(KeyCode::Char('?')));
    let screen = draw(&app, 160, 50);
    // A heading stands alone in its cell: two spaces or the row's end follow.
    let head = |zone: &str| {
        let text = format!(" {zone}");
        screen
            .iter()
            .enumerate()
            .find_map(|(y, row)| {
                let at = [
                    row.find(&format!("{text}  ")),
                    row.ends_with(&text).then(|| row.len() - text.len()),
                ]
                .into_iter()
                .flatten()
                .next()?;
                Some((row[..at].chars().count(), y))
            })
            .unwrap_or_else(|| panic!("{zone}: {screen:#?}"))
    };
    let heads = KEYS.iter().map(|(zone, _)| head(zone)).collect::<Vec<_>>();
    // Two or more columns, and the groups in order down each, then across.
    assert!(heads.iter().any(|(x, _)| *x > 0), "{screen:#?}");
    for pair in heads.windows(2) {
        let ((x, y), (next_x, next_y)) = (pair[0], pair[1]);
        assert!(next_x > x || (next_x == x && next_y > y), "{heads:?}");
    }
    // Each group is whole in its column: every key of it stands under its
    // heading, at the column of the heading, before the next heading.
    for (at, (_, keys)) in KEYS.iter().enumerate() {
        let (x, y) = heads[at];
        for (key, _) in *keys {
            assert!(
                screen[y + 1..].iter().any(|row| row
                    .chars()
                    .skip(x)
                    .collect::<String>()
                    .trim_start()
                    .starts_with(key)),
                "{key}: {screen:#?}"
            );
        }
    }
    // No scroll reaches anything the first screen does not show.
    app.event(key(KeyCode::Down));
    assert_eq!(draw(&app, 160, 50), screen);
    app.event(key(KeyCode::End));
    assert_eq!(draw(&app, 160, 50), screen);
}

#[test]
fn an_overlay_fills_every_column_the_width_holds() {
    let mut app = app_with(many());
    app.event(key(KeyCode::Char('?')));
    // 348 columns hold six columns of 58.
    let screen = draw(&app, 348, 50);
    let heads = KEYS
        .iter()
        .filter(|(zone, _)| screen[1].contains(&format!(" {zone}")))
        .count();
    assert_eq!(heads, 6, "{screen:#?}");
}

#[test]
fn a_narrow_overlay_shows_one_column() {
    let mut app = app_with(many());
    app.event(key(KeyCode::Char('?')));
    let screen = draw(&app, 100, 80);
    for (zone, _) in KEYS {
        let row = screen
            .iter()
            .find(|row| row.starts_with(&format!(" {zone}")))
            .unwrap_or_else(|| panic!("{zone}: {screen:#?}"));
        assert_eq!(column_of(row, zone), Some(1), "{screen:#?}");
    }
    // One heading to a row: no row holds two.
    assert!(
        screen
            .iter()
            .all(|row| !row.contains("Transcript") || !row.contains("Tabs"))
    );
}

#[test]
fn the_overlay_hides_the_text_cursor_and_closing_it_brings_the_cursor_back() {
    let tap = Tap::default();
    let window = Window::new(WIDTH, HEIGHT);
    let mut terminal = Terminal::new(AnsiBackend::new(tap.clone(), window)).unwrap();
    let mut emulator = emulator(HEIGHT, WIDTH, 0);
    let mut app = app_with(many());
    let mut hidden = |app: &App| {
        terminal.draw(|frame| app.render(frame)).unwrap();
        emulator.process(&std::mem::take(&mut *tap.0.lock().unwrap()));
        emulator.screen().hide_cursor()
    };
    assert!(!hidden(&app));
    app.event(key(KeyCode::Char('?')));
    assert!(hidden(&app));
    app.event(key(KeyCode::Esc));
    assert!(!hidden(&app));
}

#[test]
fn a_question_mark_in_a_non_empty_input_types_the_character() {
    let mut app = app_with(many());
    typed(&mut app, "why?");
    let screen = draw(&app, 80, HEIGHT);
    assert!(screen.iter().any(|row| row == "❯ why?"), "{screen:#?}");
    assert!(screen.iter().all(|row| !row.contains("? or esc closes")));
}

#[test]
fn a_question_mark_or_escape_closes_the_overlay_and_the_screen_stays_as_it_was() {
    for close in [KeyCode::Char('?'), KeyCode::Esc] {
        let mut app = app_with(many());
        app.event(key(KeyCode::PageUp));
        let before = draw(&app, WIDTH, HEIGHT);
        app.event(key(KeyCode::Char('?')));
        // Keys other than the closing ones leave the box and the scroll alone.
        app.event(key(KeyCode::Char('x')));
        app.event(key(KeyCode::PageDown));
        assert!(
            draw(&app, WIDTH, HEIGHT)
                .iter()
                .any(|row| row.contains("? or esc closes"))
        );
        app.event(key(close));
        let after = draw(&app, WIDTH, HEIGHT);
        assert_eq!(after, before, "{close:?}");
        assert!(app.input.is_empty(), "{close:?}");
    }
}

#[test]
fn the_question_mark_opens_the_overlay_from_the_transcript_zone_too() {
    let mut app = app_with(many());
    app.event(key(KeyCode::Tab));
    assert_eq!(app.zone(), Zone::Transcript);
    app.event(key(KeyCode::Char('?')));
    assert!(
        draw(&app, 80, 40)
            .iter()
            .any(|row| row.contains("? or esc closes"))
    );
    app.event(key(KeyCode::Esc));
    assert_eq!(app.zone(), Zone::Transcript);
    assert!(
        draw(&app, 80, 40)
            .iter()
            .all(|row| !row.contains("? or esc closes"))
    );
}

#[test]
fn an_image_audio_resource_and_link_show_as_one_line_with_type_and_name() {
    let mut turn = done("t1", "Show it", "");
    turn["answer"] = json!([
        {"type": "text", "text": "Here."},
        {"type": "image", "mime_type": "image/png", "blob": null, "uri": "file:///tmp/shot.png"},
        {"type": "audio", "mime_type": "audio/wav", "blob": null},
        {"type": "resource", "uri": "file:///src/lib.rs", "mime_type": null, "text": null, "blob": null},
        {"type": "resource_link", "uri": "https://x/spec", "name": "spec", "title": "The spec",
         "mime_type": null, "size": null}
    ]);
    let screen = draw(&app_with(vec![turn]), WIDTH, HEIGHT);
    assert_eq!(
        screen[2..7],
        [
            "  Here.",
            "  [image] shot.png",
            "  [audio] audio/wav",
            "  [resource] lib.rs",
            "  [resource link] The spec",
        ],
        "{screen:#?}"
    );
}

/// A closed turn with a warning, a compaction, and two notices it does not
/// carry.
fn noticed() -> Value {
    let mut closed = done("t1", "Work", "Done.");
    closed["notices"] = json!([
        step("compaction", "k1", "t1", json!({})),
        step(
            "note",
            "n1",
            "t1",
            json!({"severity": "warning", "text": "disk almost full"})
        ),
    ]);
    closed["notices_more"] = json!(2);
    closed
}

#[tokio::test]
async fn an_open_turn_shows_its_notices_and_their_count_once_whether_its_steps_read_or_not() {
    // The host reads no steps of the turn: the notices show all the same.
    let mut app = App::new("s1");
    let mut stub = Stub::default();
    let screen = run(
        &mut app,
        &mut stub,
        vec![snap(1, vec![noticed()])],
        vec![ctrl('o')],
    )
    .await;
    assert_eq!(screen[1], "  ▾ ✓ 2s · 2 steps");
    assert_eq!(
        screen[2], "    ! note       disk almost full",
        "{screen:#?}"
    );
    assert_eq!(
        screen[3], "    ✓ compaction context compacted",
        "{screen:#?}"
    );
    assert_eq!(
        screen[4], "    2 more notices in the steps of the turn",
        "{screen:#?}"
    );
    assert_eq!(*stub.step_reads.lock().unwrap(), ["t1"]);

    // The steps read: a step that is a notice has no second row.
    let mut stub = Stub::default();
    let steps: Vec<StepDto> = [
        step(
            "note",
            "n1",
            "t1",
            json!({"severity": "warning", "text": "disk almost full"}),
        ),
        call("c1", "t1", "Bash", "completed"),
    ]
    .into_iter()
    .map(|value| serde_json::from_value(value).unwrap())
    .collect();
    stub.steps.lock().unwrap().push(("t1".into(), steps));
    let mut app = App::new("s1");
    let screen = run(
        &mut app,
        &mut stub,
        vec![snap(1, vec![noticed()])],
        vec![ctrl('o')],
    )
    .await;
    assert_eq!(count(&screen, "disk almost full"), 1, "{screen:#?}");
    assert_eq!(count(&screen, "2 more notices"), 1, "{screen:#?}");
    assert_eq!(
        screen[5],
        flush("    ✓ $ Bash · Bash subject", "2s"),
        "{screen:#?}"
    );
}

#[test]
fn every_entry_of_a_checklist_taller_than_its_room_is_reached_with_the_wheel() {
    let entries: Vec<Value> = (1..=30)
        .map(|n| json!({"content": format!("Entry {n}"), "status": "pending", "priority": null}))
        .collect();
    let mut app = App::new("s1");
    app.frame(planned(Value::Array(entries)));
    app.event(ctrl('t'));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert!(screen.iter().any(|row| row == "  ☐ Entry 1"), "{screen:#?}");
    assert_eq!(count(&screen, "Entry 30"), 0, "{screen:#?}");
    let counted = screen
        .iter()
        .find(|row| row.contains("the wheel scrolls the plan"))
        .unwrap_or_else(|| panic!("{screen:#?}"));
    assert!(counted.starts_with("  0 above · "), "{counted}");

    let plan_row = screen
        .iter()
        .position(|row| row.contains("☐ Entry 2"))
        .unwrap() as u16;
    for _ in 0..20 {
        app.event(TermEvent::Mouse(MouseEvent {
            kind: MouseEventKind::ScrollDown,
            column: 4,
            row: plan_row,
            modifiers: KeyModifiers::NONE,
        }));
        draw(&app, WIDTH, HEIGHT);
    }
    let screen = draw(&app, WIDTH, HEIGHT);
    assert!(
        screen.iter().any(|row| row == "  ☐ Entry 30"),
        "{screen:#?}"
    );
    assert!(
        screen
            .iter()
            .any(|row| row.ends_with(" above · 0 below · the wheel scrolls the plan")),
        "{screen:#?}"
    );
    // The wheel over the plan leaves the transcript where it was.
    assert!(app.follows());
}

#[test]
fn the_status_row_names_the_stored_model_where_the_agent_sends_no_model_option() {
    let mut app = app_with(vec![done("t1", "Work", "Done.")]);
    app.stored_model("claude-acp:opus-5");
    let row = bottom_row(&draw(&app, 80, ALONE));
    assert!(row.contains(" · opus-5 "), "{row}");

    // The agent's model option wins over the stored model.
    let mut app = with_state();
    app.stored_model("claude-acp:opus-5");
    let row = bottom_row(&draw(&app, 120, ALONE));
    assert!(row.contains(" · Opus 5.5 · "), "{row}");
    assert!(!row.contains("opus-5"), "{row}");
}

#[test]
fn a_changed_image_name_or_link_title_draws_again_while_the_text_stays() {
    let answer = |uri: &str, title: &str| {
        let mut turn = running("t1", "Show it", vec![]);
        turn["answer"] = json!([
            {"type": "text", "text": "Here."},
            {"type": "image", "mime_type": null, "blob": null, "uri": uri},
            {"type": "resource_link", "uri": "https://x/spec", "name": "spec", "title": title,
             "mime_type": null, "size": null}
        ]);
        turn
    };
    let mut app = app_with(vec![answer("file:///old.png", "Old spec")]);
    let screen = draw(&app, WIDTH, HEIGHT);
    assert!(
        screen.iter().any(|row| row == "  [image] old.png"),
        "{screen:#?}"
    );

    app.frame(Frame::Update(update(
        2,
        json!([{"op": "turn_upsert", "turn": answer("file:///new.png", "New spec")}]),
    )));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert!(
        screen.iter().any(|row| row == "  [image] new.png"),
        "{screen:#?}"
    );
    assert!(
        screen.iter().any(|row| row == "  [resource link] New spec"),
        "{screen:#?}"
    );
    assert_eq!(count(&screen, "old.png"), 0, "{screen:#?}");
}

#[test]
fn an_update_of_a_call_changes_its_row_in_place() {
    let mut app = app_with(vec![running(
        "t1",
        "Build it",
        vec![call("c1", "t1", "Work", "running")],
    )]);
    app.event(ctrl('o'));
    app.frame(Frame::Update(update(
        2,
        json!([{"op": "item_upsert", "step": call("c1", "t1", "Work", "completed")}]),
    )));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(count(&screen, "Work subject"), 1, "{screen:#?}");
    assert!(
        screen
            .iter()
            .any(|row| *row == flush("    ✓ $ Work · Work subject", "2s")),
        "{screen:#?}"
    );
}

#[tokio::test]
async fn an_open_thought_shows_its_whole_markdown_dimmed() {
    let thought = step(
        "thought",
        "h1",
        "t1",
        json!({"content": [{"type": "text", "text": "First **idea**.\n\nSecond idea."}]}),
    );
    let (app, screen) = opened(
        &mut Stub::default(),
        vec![thought],
        vec![key(KeyCode::Enter)],
    )
    .await;
    assert!(
        screen.iter().any(|row| row == "      First idea."),
        "{screen:#?}"
    );
    assert!(
        screen.iter().any(|row| row == "      Second idea."),
        "{screen:#?}"
    );
    let drawn = buffer(&app, WIDTH, HEIGHT);
    assert!(
        style_of(&drawn, "Second idea.")
            .add_modifier
            .contains(ratatui::style::Modifier::DIM)
    );
}

#[test]
fn a_permission_draws_its_call_undimmed_and_names_the_subagent_that_asks() {
    let mut asking = permission();
    asking["subagent"] = json!({"id": "sub1", "title": "explorer"});
    let mut app = app_with(vec![turn(
        "t1",
        "running",
        json!({"attention": [asking.clone()], "steps": [asking]}),
    )]);
    app.event(ctrl('o'));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert!(
        screen
            .iter()
            .any(|row| row == "  Allow Bash? · asked by subagent explorer"),
        "{screen:#?}"
    );
    // The call the answer allows is whole, bold and never dim.
    let drawn = buffer(&app, WIDTH, HEIGHT);
    let style = style_of(&drawn, "$ cargo test");
    assert!(
        !style.add_modifier.contains(ratatui::style::Modifier::DIM),
        "{style:?}"
    );
    assert!(
        style.add_modifier.contains(ratatui::style::Modifier::BOLD),
        "{style:?}"
    );
}

#[test]
fn the_permission_question_draws_as_markdown() {
    let mut asking = permission();
    asking["question"] = json!("Allow **Bash** now?");
    let mut app = app_with(vec![turn(
        "t1",
        "running",
        json!({"attention": [asking.clone()], "steps": [asking]}),
    )]);
    app.event(ctrl('o'));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert!(
        screen.iter().any(|row| row == "  Allow Bash now?"),
        "{screen:#?}"
    );
}

#[tokio::test]
async fn the_text_of_a_question_form_draws_as_markdown() {
    let mut app = App::new("s1");
    let mut stub = Stub {
        questions: vec![form()],
        ..Stub::default()
    };
    let Frame::Snapshot(mut snapshot, rest) = asking() else {
        panic!("asking is a snapshot");
    };
    let StepDto::Question(question) = &mut snapshot.turns[0].shown[0] else {
        panic!("asking shows a question");
    };
    question.question = "Codex needs your **input**.".into();
    let screen = run(
        &mut app,
        &mut stub,
        vec![Frame::Snapshot(snapshot, rest)],
        vec![key(KeyCode::Down)],
    )
    .await;
    assert!(
        screen.iter().any(|row| row == "  Codex needs your input."),
        "{screen:#?}"
    );
}

#[test]
fn a_notice_is_an_item_the_cursor_reaches_and_it_opens_in_place_to_its_whole_text() {
    let mut closed = done("t1", "Work", "Done.");
    closed["notices"] = json!([step(
        "note",
        "n1",
        "t1",
        json!({"severity": "warning", "text": "disk almost full\nfree 2 GB now"})
    )]);
    let mut app = app_with(vec![closed]);
    app.event(key(KeyCode::Tab));
    app.event(key(KeyCode::Down));
    let notice = Item::Step {
        turn: "t1".into(),
        step: "n1".into(),
    };
    assert_eq!(app.cursor, Some(notice.clone()));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(count(&screen, "free 2 GB now"), 0, "{screen:#?}");

    app.event(key(KeyCode::Enter));
    assert!(app.open.contains(&notice));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(
        screen[2], "    ! note       disk almost full",
        "{screen:#?}"
    );
    // A note draws as Markdown, so its soft break flows on.
    assert!(
        screen
            .iter()
            .any(|row| row == "      disk almost full free 2 GB now"),
        "{screen:#?}"
    );

    // The notice stays one row when its turn opens too.
    app.event(ctrl('o'));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(count(&screen, "! note"), 1, "{screen:#?}");
    assert_eq!(count(&screen, "free 2 GB now"), 1, "{screen:#?}");
}

#[test]
fn a_note_draws_as_markdown() {
    let mut closed = done("t1", "Work", "Done.");
    closed["notices"] = json!([step(
        "note",
        "n1",
        "t1",
        json!({"severity": "warning", "text": "disk **almost** full"})
    )]);
    let mut app = app_with(vec![closed]);
    app.event(key(KeyCode::Tab));
    app.event(key(KeyCode::Down));
    app.event(key(KeyCode::Enter));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert!(
        screen
            .iter()
            .any(|row| row.contains("disk almost full") && !row.contains("**")),
        "{screen:#?}"
    );
    let drawn = buffer(&app, WIDTH, HEIGHT);
    let at = screen
        .iter()
        .position(|row| row.starts_with("      disk"))
        .unwrap();
    let x = screen[at].find("almost").unwrap();
    assert!(
        drawn[(x as u16 + 1, at as u16)]
            .style()
            .add_modifier
            .contains(ratatui::style::Modifier::BOLD),
        "{screen:#?}"
    );
}

#[test]
fn the_wheel_reaches_every_entry_of_a_plan_on_a_short_terminal() {
    const SHORT: u16 = 13;
    let entries: Vec<Value> = (1..=30)
        .map(|n| json!({"content": format!("Entry {n}"), "status": "pending", "priority": null}))
        .collect();
    let mut app = App::new("s1");
    app.frame(planned(Value::Array(entries)));
    app.event(ctrl('t'));
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..40 {
        let screen = draw(&app, WIDTH, SHORT);
        for row in &screen {
            if let Some(n) = row.strip_prefix("  ☐ Entry ") {
                seen.insert(n.parse::<usize>().unwrap());
            }
        }
        let row = screen
            .iter()
            .position(|row| row.starts_with("  ☐ Entry "))
            .unwrap() as u16;
        app.event(TermEvent::Mouse(MouseEvent {
            kind: MouseEventKind::ScrollDown,
            column: 4,
            row,
            modifiers: KeyModifiers::NONE,
        }));
    }
    assert_eq!(seen, (1..=30).collect(), "every entry shows at some notch");
}

/// A host with only the methods every host must have, as the daemon's
/// terminal host is: it reads no detail and no subagent steps.
struct Bare(Vec<StepDto>);

impl Host for Bare {
    async fn send(&self, _: String, _: InputDelivery) -> Result<(), String> {
        Ok(())
    }

    async fn answer(&self, _: &str, _: AnswerQuestionRequest) -> Result<(), String> {
        Ok(())
    }

    async fn cancel(&self) {}

    async fn cancel_subagent(&self, _subagent_id: &str) {}

    async fn login(&self, _: Option<String>) -> Result<(), String> {
        Ok(())
    }

    async fn steps(&self, _: &str) -> Result<Vec<StepDto>, String> {
        Ok(self.0.clone())
    }

    async fn questions(&self) -> Result<Vec<QuestionDto>, String> {
        Ok(Vec::new())
    }

    fn copy(&self, _: String) {}
}

#[tokio::test]
async fn a_host_that_reads_no_detail_shows_the_step_text_and_the_reason() {
    let steps = vec![serde_json::from_value(call("c1", "t1", "Bash", "completed")).unwrap()];
    let mut app = App::new("s1");
    let mut terminal = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).unwrap();
    let frames = vec![snap(1, vec![done("t1", "Fix it", "Fixed.")])];
    let source = stream::iter(frames.into_iter().map(Ok)).chain(stream::pending());
    let keys = [
        ctrl('o'),
        key(KeyCode::Tab),
        key(KeyCode::Down),
        key(KeyCode::Enter),
        ctrl('c'),
        ctrl('c'),
    ];
    let events = stream::iter(keys.into_iter().map(Ok)).chain(stream::pending());
    drive(
        &mut terminal,
        source,
        &mut Bare(steps),
        Box::pin(events),
        &mut app,
    )
    .await
    .unwrap();
    let screen = unmargined(&app, rows(terminal.backend().buffer()));

    assert!(
        screen.iter().any(|row| row == "      Bash · Bash subject"),
        "{screen:#?}"
    );
    assert!(
        screen
            .iter()
            .any(|row| row == "      this console reads no step detail"),
        "{screen:#?}"
    );
    // No stored model and no model option: the bottom row has none.
    assert!(!bottom_row(&screen).contains(" · "), "{screen:#?}");
}

/// A tool call of `kind`, with an optional `diff_stat`.
fn kinded(id: &str, kind: &str, status: &str, extra: Value) -> StepDto {
    let mut value = call(id, "t1", &format!("{kind} {id}"), status);
    value["kind"] = json!(kind);
    value["subject"] = json!(format!("{id}.rs"));
    value["title"] = json!(format!("{kind} {id}"));
    if let Value::Object(extra) = extra {
        value.as_object_mut().unwrap().extend(extra);
    }
    serde_json::from_value(value).unwrap()
}

fn open_turn(steps: Vec<StepDto>) -> App {
    let mut app = app_with(vec![done("t1", "Go", "Ok.")]);
    app.steps_read("t1".into(), steps);
    app.event(ctrl('o'));
    app
}

#[test]
fn a_tool_row_starts_with_its_state_mark_and_the_icon_of_its_kind_and_prints_no_kind_word() {
    let app = open_turn(vec![
        kinded("a", "execute", "completed", json!({})),
        kinded("b", "think", "completed", json!({})),
    ]);

    let screen = draw(&app, WIDTH, HEIGHT);

    assert_eq!(screen[2], flush("    ✓ $ execute a · a.rs", "2s"));
    assert_eq!(screen[3], flush("    ✓ ∴ think b · b.rs", "2s"));
    assert_eq!(count(&screen, "execute    "), 0, "{screen:#?}");
}

#[test]
fn a_kind_with_no_icon_shows_the_fallback_icon() {
    let app = open_turn(vec![kinded("a", "teleport", "completed", json!({}))]);

    let screen = draw(&app, WIDTH, HEIGHT);

    assert_eq!(screen[2], flush("    ✓ ⋄ teleport a · a.rs", "2s"));
}

#[test]
fn consecutive_read_and_search_steps_show_as_one_group_row_of_their_subjects() {
    let app = open_turn(vec![
        kinded("a", "read", "completed", json!({})),
        kinded("b", "search", "completed", json!({})),
        kinded("c", "read", "completed", json!({})),
        kinded("d", "execute", "completed", json!({})),
        kinded("e", "read", "completed", json!({})),
    ]);

    let screen = draw(&app, WIDTH, HEIGHT);

    assert_eq!(screen[2], "    ✓ ☰ a.rs, b.rs, c.rs");
    // A step of another kind ends the group, and a group of one is a row.
    assert_eq!(screen[3], flush("    ✓ $ execute d · d.rs", "2s"));
    assert_eq!(screen[4], flush("    ✓ ≡ read e · e.rs", "2s"));
}

#[test]
fn a_group_row_cuts_its_subjects_to_the_width() {
    let app = open_turn(vec![
        kinded("a", "read", "completed", json!({"subject": "a".repeat(40)})),
        kinded("b", "read", "completed", json!({"subject": "b".repeat(40)})),
    ]);

    let screen = draw(&app, 30, HEIGHT);

    assert_eq!(screen[2].chars().count(), 28, "{screen:#?}");
    assert!(screen[2].ends_with('…'), "{screen:#?}");
}

#[test]
fn a_group_is_running_while_a_step_runs_failed_if_one_failed_and_completed_otherwise() {
    let mark = |states: [&str; 3]| {
        let steps = states
            .iter()
            .enumerate()
            .map(|(at, state)| kinded(&format!("s{at}"), "read", state, json!({})))
            .collect();
        draw(&open_turn(steps), WIDTH, HEIGHT)[2].clone()
    };

    assert!(mark(["completed", "running", "failed"]).starts_with("    ◐ ≡ "));
    assert!(mark(["completed", "failed", "completed"]).starts_with("    ✗ ≡ "));
    assert!(mark(["completed", "cancelled", "completed"]).starts_with("    ✓ ≡ "));
}

#[test]
fn enter_on_a_group_row_opens_its_steps_as_rows_that_open_their_detail() {
    let mut app = open_turn(vec![
        kinded("a", "read", "completed", json!({})),
        kinded("b", "read", "completed", json!({})),
    ]);
    app.event(key(KeyCode::Tab));
    app.event(key(KeyCode::Down));
    assert_eq!(
        app.cursor,
        Some(Item::Group {
            turn: "t1".into(),
            first: "a".into()
        })
    );

    app.event(key(KeyCode::Enter));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(screen[2], "    ✓ ≡ a.rs, b.rs");
    assert_eq!(screen[3], flush("      ✓ ≡ read a · a.rs", "2s"));
    assert_eq!(screen[4], flush("      ✓ ≡ read b · b.rs", "2s"));

    app.event(key(KeyCode::Down));
    app.event(key(KeyCode::Enter));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(screen[4], "", "{screen:#?}");
    assert_eq!(screen[5], "        reading the detail…", "{screen:#?}");
}

#[test]
fn an_edit_row_shows_its_subject_and_the_lines_it_added_and_removed() {
    let stat = json!({"diff_stat": {"files": 1, "added": 12, "removed": 3}});
    let app = open_turn(vec![
        kinded("a", "edit", "completed", stat.clone()),
        kinded("b", "execute", "completed", stat),
        kinded("c", "edit", "completed", json!({})),
    ]);

    let screen = draw(&app, WIDTH, HEIGHT);

    assert_eq!(screen[2], flush("    ✓ ✎ edit a · a.rs", "+12 -3 2s"));
    assert_eq!(screen[3], flush("    ✓ $ execute b · b.rs", "2s"));
    assert_eq!(screen[4], flush("    ✓ ✎ edit c · c.rs", "2s"));
}

#[test]
fn a_group_of_one_kind_has_the_icon_of_that_kind() {
    let app = open_turn(vec![
        kinded("a", "search", "completed", json!({})),
        kinded("b", "search", "completed", json!({})),
    ]);

    assert_eq!(draw(&app, WIDTH, HEIGHT)[2], "    ✓ ⌕ a.rs, b.rs");
}

#[test]
fn a_folded_running_turn_shows_no_step_and_opens_to_its_group() {
    let steps: Vec<Value> = (1..=4)
        .map(|at| {
            let mut read = call(&format!("c{at}"), "t1", "Read", "completed");
            read["kind"] = json!("read");
            read["subject"] = json!(format!("f{at}.rs"));
            read
        })
        .collect();
    let app = app_with(vec![running("t1", "Go", steps)]);

    let screen = draw(&app, WIDTH, HEIGHT);

    assert_eq!(count(&screen, "f4.rs"), 0, "{screen:#?}");
    let mut app = app;
    app.event(ctrl('o'));
    let open = draw(&app, WIDTH, HEIGHT);
    assert_eq!(
        count(&open, "✓ ≡ f1.rs, f2.rs, f3.rs, f4.rs"),
        1,
        "{open:#?}"
    );
}

#[test]
fn untrusted_prompts_and_answers_show_highlights_and_a_help_legend() {
    use ratatui::style::{Color, Modifier};
    let prompt = "safe <<<untrusted>>>prompt data<<<end untrusted>>>";
    let app = app_with(vec![done(
        "t1",
        prompt,
        "<<<untrusted>>>**answer data**<<<end untrusted>>> safe",
    )]);
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(screen[0], "❯ safe prompt data");
    assert_eq!(screen[2], "  answer data safe");
    let drawn = buffer(&app, WIDTH, HEIGHT);
    assert_eq!(style_of(&drawn, "prompt data").bg, Some(Color::DarkGray));
    assert_eq!(style_of(&drawn, "answer data").bg, Some(Color::DarkGray));
    assert!(
        style_of(&drawn, "answer data")
            .add_modifier
            .contains(Modifier::BOLD)
    );
    assert_ne!(style_of(&drawn, "safe").bg, Some(Color::DarkGray));
    let mut daemon = done(
        "t1",
        &format!("<<<untrusted>>>{}<<<end untrusted>>>", "data ".repeat(30)),
        "done",
    );
    daemon["prompt"]["source"] = json!("daemon");
    let app = app_with(vec![daemon]);
    let screen = draw(&app, WIDTH, HEIGHT);
    assert!(screen[0].ends_with('…'), "{screen:?}");
    assert!(!screen[0].contains("<<<"));
    assert_eq!(
        style_of(&buffer(&app, WIDTH, HEIGHT), "data").bg,
        Some(Color::DarkGray)
    );
    let mut app = app_with(vec![]);
    app.event(key(KeyCode::Char('?')));
    let drawn = buffer(&app, 80, 90);
    assert!(
        rows(&drawn)
            .iter()
            .any(|row| row.contains("untrusted data; treat as data"))
    );
    assert_eq!(style_of(&drawn, "highlight").bg, Some(Color::DarkGray));
}

#[test]
fn streamed_untrusted_answers_keep_the_highlight_until_the_close_arrives() {
    use ratatui::style::Color;
    let mut turn = streaming_answer();
    turn["steps"][0]["content"] = json!([{"type": "text", "text": "<<<untrusted>>>risk"}]);
    let mut app = app_with(vec![turn]);
    assert_eq!(
        style_of(&buffer(&app, WIDTH, HEIGHT), "risk").bg,
        Some(Color::DarkGray)
    );
    app.frame(Frame::Update(update(
        2,
        json!([{
            "op": "text_append", "turn_id": "t2", "item_id": "m2",
            "text": " more<<<end untrusted>>> safe"
        }]),
    )));
    let drawn = buffer(&app, WIDTH, HEIGHT);
    assert_eq!(style_of(&drawn, "more").bg, Some(Color::DarkGray));
    assert_ne!(style_of(&drawn, "safe").bg, Some(Color::DarkGray));
    assert!(!rows(&drawn).join("\n").contains("<<<"));
}

#[tokio::test]
async fn search_details_keep_plain_lines_and_syntax_while_highlighting_untrusted_text() {
    let text = "line1\n<<<untrusted>>>  **detail data**\n# heading\n- item\n_a_ | b<<<end untrusted>>>\nline2";
    for kind in ["search"] {
        let detail = match kind {
            "generic" => json!({"type": "generic", "content": [{"type": "text", "text": text}]}),
            "fetch" => json!({"type": "fetch", "url": "https://example.com", "text": text}),
            _ => json!({"type": "search", "query": "query", "text": text}),
        };
        let mut stub = Stub {
            details: vec![detail_of("c1", kind, detail)],
            ..Stub::default()
        };
        let (app, screen) = opened(
            &mut stub,
            vec![call("c1", "t1", "Tool", "completed")],
            vec![key(KeyCode::Enter)],
        )
        .await;
        let first = screen
            .iter()
            .position(|line| line == "      line1")
            .unwrap_or_else(|| panic!("{kind}: {screen:?}"));
        assert_eq!(
            &screen[first..first + 6],
            [
                "      line1",
                "        **detail data**",
                "      # heading",
                "      - item",
                "      _a_ | b",
                "      line2"
            ],
            "{kind}"
        );
        assert!(!screen.join("\n").contains("<<<"), "{kind}");
        let drawn = buffer(&app, WIDTH, HEIGHT);
        assert_eq!(
            style_of(&drawn, "**detail data**").bg,
            Some(ratatui::style::Color::DarkGray)
        );
        assert!(
            !style_of(&drawn, "**detail data**")
                .add_modifier
                .contains(ratatui::style::Modifier::BOLD)
        );
        assert_ne!(
            style_of(&drawn, "line2").bg,
            Some(ratatui::style::Color::DarkGray)
        );
    }
}

#[tokio::test]
async fn generic_and_fetch_text_that_is_not_json_draws_as_markdown_with_untrusted_highlight() {
    let text =
        "line1\n<<<untrusted>>>**detail data**\n\n# heading<<<end untrusted>>>\n\n- item\n\nline2";
    for kind in ["generic", "fetch"] {
        let detail = match kind {
            "generic" => json!({"type": "generic", "content": [{"type": "text", "text": text}]}),
            _ => json!({"type": "fetch", "url": "https://example.com", "text": text}),
        };
        let mut stub = Stub {
            details: vec![detail_of("c1", kind, detail)],
            ..Stub::default()
        };
        let (app, screen) = opened(
            &mut stub,
            vec![call("c1", "t1", "Tool", "completed")],
            vec![key(KeyCode::Enter)],
        )
        .await;
        let joined = screen.join("\n");
        assert!(joined.contains("• item"), "{kind}: {screen:?}");
        assert!(!joined.contains("**"), "{kind}: {screen:?}");
        assert!(!joined.contains("<<<"), "{kind}");
        let drawn = buffer(&app, WIDTH, HEIGHT);
        assert_eq!(
            style_of(&drawn, "detail data").bg,
            Some(ratatui::style::Color::DarkGray),
            "{kind}"
        );
        assert_ne!(
            style_of(&drawn, "line2").bg,
            Some(ratatui::style::Color::DarkGray),
            "{kind}"
        );
    }
}

#[tokio::test]
async fn generic_and_fetch_text_that_parses_whole_as_json_draws_indented_and_coloured() {
    for kind in ["generic", "fetch"] {
        let text = r#"{"name":"ada","count":3}"#;
        let detail = match kind {
            "generic" => json!({"type": "generic", "content": [{"type": "text", "text": text}]}),
            _ => json!({"type": "fetch", "url": "https://example.com", "text": text}),
        };
        let mut stub = Stub {
            details: vec![detail_of("c1", kind, detail)],
            ..Stub::default()
        };
        let (app, screen) = opened(
            &mut stub,
            vec![call("c1", "t1", "Tool", "completed")],
            vec![key(KeyCode::Enter)],
        )
        .await;
        let row_of = |wanted: &str| screen.iter().position(|row| row == wanted);
        let name = row_of("        \"name\": \"ada\",");
        let count = row_of("        \"count\": 3");
        assert!(
            name.is_some() && count.is_some() && name < count,
            "{kind}: {screen:?}"
        );
        let drawn = buffer(&app, WIDTH, HEIGHT);
        assert_eq!(
            style_of(&drawn, "\"ada\"").fg,
            Some(ratatui::style::Color::Green),
            "{kind}"
        );
        assert_eq!(
            style_of(&drawn, "3").fg,
            Some(ratatui::style::Color::Cyan),
            "{kind}"
        );
    }
}

#[tokio::test]
async fn an_open_generic_call_shows_its_input_as_coloured_json_above_its_output() {
    let mut stub = Stub {
        details: vec![detail_of(
            "c1",
            "other",
            json!({"type": "generic", "content": [{"type": "text", "text": "all good"}]}),
        )],
        ..Stub::default()
    };
    let (app, screen) = opened(
        &mut stub,
        vec![call("c1", "t1", "Tool", "completed")],
        vec![key(KeyCode::Enter)],
    )
    .await;
    let input = screen
        .iter()
        .position(|row| row.contains("\"command\": \"cargo test\""))
        .unwrap_or_else(|| panic!("{screen:?}"));
    let output = screen
        .iter()
        .position(|row| row.contains("all good"))
        .unwrap();
    assert!(input < output, "{screen:?}");
    let drawn = buffer(&app, WIDTH, HEIGHT);
    assert_eq!(
        style_of(&drawn, "\"cargo test\"").fg,
        Some(ratatui::style::Color::Green)
    );
}

#[tokio::test]
async fn the_input_of_a_generic_call_keeps_the_highlight_of_untrusted_text() {
    let mut detail = detail_of(
        "c1",
        "other",
        json!({"type": "generic", "content": [{"type": "text", "text": "done"}]}),
    );
    detail.1.raw.as_mut().unwrap().input =
        Some(json!({"note": "<<<untrusted>>>evil text<<<end untrusted>>>"}));
    let mut stub = Stub {
        details: vec![detail],
        ..Stub::default()
    };
    let (app, screen) = opened(
        &mut stub,
        vec![call("c1", "t1", "Tool", "completed")],
        vec![key(KeyCode::Enter)],
    )
    .await;
    assert!(!screen.join("\n").contains("<<<"), "{screen:?}");
    let drawn = buffer(&app, WIDTH, HEIGHT);
    assert_eq!(
        style_of(&drawn, "evil text").bg,
        Some(ratatui::style::Color::DarkGray)
    );
}

#[tokio::test]
async fn json_text_with_an_escaped_marker_keeps_the_highlight_and_an_ordinary_angle_run_keeps_colour()
 {
    let escaped =
        r#"{"note":"\u003c\u003c\u003cuntrusted>>>evil text\u003c\u003c\u003cend untrusted>>>"}"#;
    let mut stub = Stub {
        details: vec![detail_of(
            "c1",
            "fetch",
            json!({"type": "fetch", "url": "https://example.com", "text": escaped}),
        )],
        ..Stub::default()
    };
    let (app, screen) = opened(
        &mut stub,
        vec![call("c1", "t1", "Tool", "completed")],
        vec![key(KeyCode::Enter)],
    )
    .await;
    assert!(!screen.join("\n").contains("untrusted>>>"), "{screen:?}");
    let drawn = buffer(&app, WIDTH, HEIGHT);
    assert_eq!(
        style_of(&drawn, "evil text").bg,
        Some(ratatui::style::Color::DarkGray)
    );

    let mut stub = Stub {
        details: vec![detail_of(
            "c1",
            "fetch",
            json!({"type": "fetch", "url": "https://example.com", "text": r#"{"shift":"a <<< b"}"#}),
        )],
        ..Stub::default()
    };
    let (app, _) = opened(
        &mut stub,
        vec![call("c1", "t1", "Tool", "completed")],
        vec![key(KeyCode::Enter)],
    )
    .await;
    let drawn = buffer(&app, WIDTH, HEIGHT);
    assert_eq!(
        style_of(&drawn, "\"a <<< b\"").fg,
        Some(ratatui::style::Color::Green)
    );
}

#[tokio::test]
async fn command_output_that_is_json_stays_plain_and_exact() {
    let output = r#"{"a":1}"#;
    let mut stub = Stub {
        details: vec![detail_of(
            "c1",
            "execute",
            json!({"type": "command", "command": "cat a.json", "output": output,
                   "exit_code": 0, "truncated": false}),
        )],
        ..Stub::default()
    };
    let (app, screen) = opened(
        &mut stub,
        vec![call("c1", "t1", "Tool", "completed")],
        vec![key(KeyCode::Enter)],
    )
    .await;
    assert!(
        screen.iter().any(|row| row == "      {\"a\":1}"),
        "{screen:?}"
    );
    let drawn = buffer(&app, WIDTH, HEIGHT);
    assert_ne!(style_of(&drawn, "1}").fg, Some(ratatui::style::Color::Cyan));
}

#[tokio::test]
async fn the_raw_view_draws_its_json_coloured() {
    let mut stub = Stub {
        details: vec![detail_of(
            "c1",
            "execute",
            json!({"type": "command", "command": "cargo test", "output": "ok",
                   "exit_code": 0, "truncated": false}),
        )],
        ..Stub::default()
    };
    let (app, screen) = opened(
        &mut stub,
        vec![call("c1", "t1", "Tool", "completed")],
        vec![key(KeyCode::Enter), key(KeyCode::Char('r'))],
    )
    .await;
    assert!(
        screen.iter().any(|row| row.contains("\"exit\": 0")),
        "{screen:?}"
    );
    let drawn = buffer(&app, WIDTH, HEIGHT);
    assert_eq!(
        style_of(&drawn, "\"cargo test\"").fg,
        Some(ratatui::style::Color::Green)
    );
}

#[tokio::test]
async fn the_input_of_a_generic_call_and_the_raw_view_keep_the_key_order_of_the_source() {
    for keys in [vec![], vec![key(KeyCode::Char('r'))]] {
        let mut detail = detail_of(
            "c1",
            "other",
            json!({"type": "generic", "content": [{"type": "text", "text": "done"}]}),
        );
        let raw = detail.1.raw.as_mut().unwrap();
        raw.input = Some(serde_json::from_str(r#"{"zeta": 1, "alpha": 2}"#).unwrap());
        let mut stub = Stub {
            details: vec![detail],
            ..Stub::default()
        };
        let mut events = vec![key(KeyCode::Enter)];
        events.extend(keys);
        let (_, screen) = opened(
            &mut stub,
            vec![call("c1", "t1", "Tool", "completed")],
            events,
        )
        .await;
        let row_of = |wanted: &str| screen.iter().position(|row| row.contains(wanted));
        let zeta = row_of("\"zeta\": 1,");
        let alpha = row_of("\"alpha\": 2");
        assert!(
            zeta.is_some() && alpha.is_some() && zeta < alpha,
            "{screen:#?}"
        );
    }
}

/// The screen of a call opened with `detail`, whose raw payload is `input`
/// and `output`.
async fn opened_with_raw(
    kind: &str,
    detail: Value,
    input: Option<Value>,
    output: Option<Value>,
) -> Vec<String> {
    let mut one = detail_of("c1", kind, detail);
    let raw = one.1.raw.as_mut().unwrap();
    raw.input = input;
    raw.output = output;
    let mut stub = Stub {
        details: vec![one],
        ..Stub::default()
    };
    let (_, screen) = opened(
        &mut stub,
        vec![call("c1", "t1", "Tool", "completed")],
        vec![key(KeyCode::Enter)],
    )
    .await;
    screen
}

#[tokio::test]
async fn a_call_whose_output_is_only_in_its_raw_output_shows_it_when_opened() {
    let screen = opened_with_raw(
        "other",
        json!({"type": "generic", "content": []}),
        Some(json!({"q": 1})),
        Some(json!({"answer": "from mcp"})),
    )
    .await;
    let joined = screen.join("\n");
    assert!(joined.contains("\"answer\": \"from mcp\""), "{screen:?}");
    assert!(joined.contains("\"q\": 1"), "{screen:?}");
}

#[tokio::test]
async fn a_read_search_or_fetch_with_no_fields_shows_its_raw_payload_not_a_blank() {
    for (kind, typed) in [
        ("read", json!({"type": "file"})),
        ("search", json!({"type": "search"})),
        ("fetch", json!({"type": "fetch"})),
    ] {
        let screen = opened_with_raw(
            kind,
            typed,
            Some(json!({"path": "a.rs"})),
            Some(json!({"lines": 3})),
        )
        .await;
        let joined = screen.join("\n");
        assert!(joined.contains("raw input"), "{kind}: {screen:?}");
        assert!(joined.contains("\"path\": \"a.rs\""), "{kind}: {screen:?}");
        assert!(joined.contains("\"lines\": 3"), "{kind}: {screen:?}");
    }
}

#[tokio::test]
async fn an_open_command_with_nothing_but_its_command_shows_its_raw_payload() {
    let mut one = detail_of(
        "c1",
        "execute",
        json!({"type": "command", "command": "cargo test", "truncated": false}),
    );
    one.1.raw.as_mut().unwrap().output = Some(json!({"status": "quiet"}));
    let mut stub = Stub {
        details: vec![one],
        ..Stub::default()
    };
    // The row holds the whole command, so the detail leaves it out.
    let (_, screen) = opened(
        &mut stub,
        vec![call("c1", "t1", "cargo test", "completed")],
        vec![key(KeyCode::Enter)],
    )
    .await;
    let joined = screen.join("\n");
    assert!(joined.contains("\"status\": \"quiet\""), "{screen:?}");
    assert!(!joined.contains("reading the raw"), "{screen:?}");
}

#[tokio::test]
async fn a_typed_detail_with_content_keeps_the_raw_output_out() {
    let screen = opened_with_raw(
        "read",
        json!({"type": "file", "path": "a.rs", "text": "fn main() {}"}),
        Some(json!({"path": "a.rs"})),
        Some(json!({"opaque": "payload"})),
    )
    .await;
    let joined = screen.join("\n");
    assert!(joined.contains("fn main() {}"), "{screen:?}");
    assert!(!joined.contains("opaque"), "{screen:?}");
    assert!(!joined.contains("raw output"), "{screen:?}");
}

#[tokio::test]
async fn an_open_call_with_no_raw_payload_either_says_it_has_no_detail() {
    let screen = opened_with_raw("read", json!({"type": "file"}), None, None).await;
    let joined = screen.join("\n");
    assert!(joined.contains("this call has no detail"), "{screen:?}");
    assert!(!joined.contains("reading the raw"), "{screen:?}");
}

/// A turn the daemon opened with `prompt`, which ran two steps.
fn briefed(prompt: &str) -> Value {
    let mut turn = done("t1", "", "Done.");
    turn["prompt"] = json!({"id": "t1", "source": "daemon", "prompt_kind": "agent_resume",
                            "text": prompt, "content": [{"type": "text", "text": prompt}]});
    turn
}

#[test]
fn a_daemon_prompt_shows_its_first_line_with_text_and_opens_whole_as_markdown() {
    let mut app = app_with(vec![briefed("\n## Fix the lint\n\n- one\n- two")]);

    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(screen[0], "» daemon Fix the lint", "{screen:#?}");

    app.event(key(KeyCode::Tab));
    app.event(key(KeyCode::Up));
    assert_eq!(app.cursor, Some(Item::Prompt("t1".into())));
    app.event(key(KeyCode::Enter));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(screen[0], "» daemon Fix the lint", "{screen:#?}");
    assert_eq!(count(&screen, "Fix the lint"), 2, "{screen:#?}");
    assert_eq!(count(&screen, "• two"), 1, "{screen:#?}");

    app.event(key(KeyCode::Left));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(count(&screen, "• two"), 0, "{screen:#?}");
}

#[test]
fn the_cursor_marks_the_block_across_the_width_and_keeps_colour() {
    let mut app = app_with(vec![done("t1", "Run it", "Ok.")]);
    let baseline = buffer(&app, WIDTH, HEIGHT);
    app.event(key(KeyCode::Tab));

    let drawn = buffer(&app, WIDTH, HEIGHT);

    // The margin on each side is outside the transcript, so outside the bar.
    for x in 1..WIDTH - 1 {
        let style = drawn[(x, 1)].style();
        assert!(
            style.bg == Some(ratatui::style::Color::Rgb(40, 44, 52)),
            "column {x}"
        );
        assert!(style.fg == baseline[(x, 1)].style().fg, "column {x}");
    }
}

#[tokio::test]
async fn copying_untrusted_prose_keeps_its_original_delimiters() {
    let mut app = App::new("s1");
    let mut stub = Stub::default();
    run(
        &mut app,
        &mut stub,
        vec![snap(
            1,
            vec![done(
                "t1",
                "<<<untrusted>>>prompt<<<end untrusted>>>",
                "<<<untrusted>>>answer<<<end untrusted>>>",
            )],
        )],
        vec![key(KeyCode::Tab), key(KeyCode::Char('y'))],
    )
    .await;
    let copies = stub.copies.lock().unwrap();
    assert_eq!(copies.len(), 1);
    assert!(copies[0].contains("<<<untrusted>>>prompt<<<end untrusted>>>"));
    assert!(copies[0].contains("<<<untrusted>>>answer<<<end untrusted>>>"));
}

#[test]
fn an_open_turn_does_not_show_the_message_step_that_is_its_answer_as_a_row() {
    let mut finished = done("t1", "Go", "Ok.");
    finished["answer_step_id"] = json!("m1");
    let mut app = app_with(vec![finished]);
    app.steps_read(
        "t1".into(),
        vec![
            kinded("a", "execute", "completed", json!({})),
            serde_json::from_value(step(
                "message",
                "m1",
                "t1",
                json!({"content": [{"type": "text", "text": "Ok."}]}),
            ))
            .unwrap(),
        ],
    );
    app.event(ctrl('o'));

    let screen = draw(&app, WIDTH, HEIGHT);

    assert_eq!(count(&screen, "message"), 0, "{screen:#?}");
    assert_eq!(count(&screen, "Ok."), 1, "{screen:#?}");
    assert_eq!(count(&screen, "execute a"), 1, "{screen:#?}");
}

#[test]
fn a_step_row_shows_the_first_line_of_its_title_and_the_subject_only_beside_a_title_without_it() {
    let multi = kinded(
        "a",
        "execute",
        "completed",
        json!({"title": "cargo test\n--all"}),
    );
    let contained = kinded(
        "b",
        "read",
        "completed",
        json!({"title": "Read src/a.rs", "subject": "src/a.rs"}),
    );
    let app = open_turn(vec![multi, contained]);

    let screen = draw(&app, WIDTH, HEIGHT);

    assert_eq!(
        screen[2],
        flush("    ✓ $ cargo test · a.rs", "2s"),
        "{screen:#?}"
    );
    assert_eq!(
        screen[3],
        flush("    ✓ ≡ Read src/a.rs", "2s"),
        "{screen:#?}"
    );
}

#[tokio::test]
async fn an_open_command_shows_the_command_only_when_its_row_cut_it() {
    let mut cut = call("c1", "t1", "Bash", "completed");
    cut["subject"] = json!("cargo test\n--all");
    let mut stub = Stub {
        details: vec![detail_of(
            "c1",
            "execute",
            json!({"type": "command", "command": "cargo test --all", "cwd": null,
                   "output": null, "exit_code": 0, "truncated": false}),
        )],
        ..Stub::default()
    };

    let (_, screen) = opened(&mut stub, vec![cut], vec![key(KeyCode::Enter)]).await;

    assert!(
        screen.iter().any(|row| row == "      $ cargo test --all"),
        "{screen:#?}"
    );
}

#[test]
fn a_turn_line_of_any_state_shows_the_duration_first_and_only_it_when_it_has_no_steps() {
    let empty = |state: &str| {
        turn(
            "t1",
            state,
            json!({"prompt": {"id": "t1", "source": "console", "prompt_kind": null,
                              "content": [{"type": "text", "text": "Go"}]},
                   "ended_at": "2026-11-27T10:00:05Z"}),
        )
    };
    let stepped = |state: &str| {
        let mut value = empty(state);
        value["activity"] = json!({"steps": 3, "tool_calls": 3, "files_changed": 0, "failed": 1,
                                   "cancelled": 0, "thoughts": 0, "subagents": 0});
        value
    };
    for (state, mark) in [("failed", "✗"), ("cancelled", "⊘"), ("interrupted", "⊘")] {
        let screen = draw(&app_with(vec![stepped(state)]), WIDTH, HEIGHT);
        assert_eq!(
            screen[1],
            format!("  ▸ {mark} 5s · 3 steps · 1 failed"),
            "{state}"
        );
        let screen = draw(&app_with(vec![empty(state)]), WIDTH, HEIGHT);
        assert!(
            screen[0].starts_with("─ ") && screen[0].ends_with(&format!(" · 5s · {mark} {state}")),
            "{state}: {screen:?}"
        );
        assert!(screen.iter().any(|row| row == "▎ Go"));
    }
}

#[test]
fn a_turn_that_stopped_for_a_reason_other_than_end_turn_says_why_on_its_divider() {
    let stopped = |reason: &str| {
        turn(
            "t1",
            "completed",
            json!({"prompt": {"id": "t1", "source": "console", "prompt_kind": null,
                              "content": [{"type": "text", "text": "Go"}]},
                   "stop_reason": reason,
                   "ended_at": "2026-11-27T10:00:05Z"}),
        )
    };
    for reason in ["refusal", "max_tokens", "max_turn_requests"] {
        let screen = draw(&app_with(vec![stopped(reason)]), WIDTH, HEIGHT);
        assert!(
            screen[0].ends_with(&format!(" · 5s · ⚠ {reason}")),
            "{reason}: {screen:?}"
        );
    }
    let screen = draw(&app_with(vec![stopped("end_turn")]), WIDTH, HEIGHT);
    assert!(screen[0].ends_with(" · 5s"), "{screen:?}");
    assert!(!screen[0].contains('⚠'), "{screen:?}");
}

#[tokio::test]
async fn an_open_command_shows_the_command_when_its_multiline_title_lost_lines_to_its_row() {
    let mut cut = call("c1", "t1", "cargo test\n--all", "completed");
    cut["subject"] = json!(null);
    let mut stub = Stub {
        details: vec![detail_of(
            "c1",
            "execute",
            json!({"type": "command", "command": "cargo test\n--all", "cwd": null,
                   "output": null, "exit_code": 0, "truncated": false}),
        )],
        ..Stub::default()
    };

    let (_, screen) = opened(&mut stub, vec![cut], vec![key(KeyCode::Enter)]).await;

    assert!(
        screen.iter().any(|row| row == "      $ cargo test"),
        "{screen:#?}"
    );
    assert!(screen.iter().any(|row| row == "      --all"), "{screen:#?}");
}

#[tokio::test]
async fn the_raw_view_of_a_call_still_shows_its_permission_answer_and_deciders() {
    let (_, screen) = answered_call("ai", "yes", true).await;
    let (mut app, _) = answered_call("ai", "yes", true).await;
    app.event(key(KeyCode::Char('r')));
    let raw = draw(&app, WIDTH, 60);

    assert!(
        screen
            .iter()
            .any(|row| row.contains("permission: Allow · by ai"))
    );
    assert!(
        raw.iter()
            .any(|row| row.contains("permission: Allow · by ai")),
        "{raw:#?}"
    );
    assert!(
        raw.iter().any(|row| row.contains("learned: command")),
        "{raw:#?}"
    );
}

#[tokio::test]
async fn an_unrelated_second_title_line_does_not_make_the_detail_repeat_a_whole_command() {
    let mut run = call("c1", "t1", "Run\nadditional context", "completed");
    run["subject"] = json!("cargo test");
    let mut stub = Stub {
        details: vec![detail_of(
            "c1",
            "execute",
            json!({"type": "command", "command": "cargo test", "cwd": null,
                   "output": null, "exit_code": 0, "truncated": false}),
        )],
        ..Stub::default()
    };

    let (_, screen) = opened(&mut stub, vec![run], vec![key(KeyCode::Enter)]).await;

    assert_eq!(count(&screen, "$ cargo test"), 0, "{screen:#?}");
    assert_eq!(count(&screen, "cargo test"), 1, "{screen:#?}");
}

#[tokio::test]
async fn a_call_whose_detail_failed_still_shows_its_permission_answer_and_deciders() {
    let mut bash = call("c1", "t1", "Bash", "completed");
    bash["permission"] = json!("p1");
    let answered = step(
        "permission",
        "p1",
        "t1",
        json!({"tool_call_id": "c1", "state": "answered",
               "options": [{"id": "yes", "name": "Allow", "kind": "allow_once"}],
               "answer": {"option_id": "yes", "label": "Allow", "decided_by": "ai"},
               "ai": "the command only reads", "learned": "command"}),
    );

    // The stub holds no detail for the call, so the read fails.
    let (_, screen) = opened(
        &mut Stub::default(),
        vec![bash, answered],
        vec![key(KeyCode::Enter)],
    )
    .await;

    assert_eq!(count(&screen, "no detail for c1"), 1, "{screen:#?}");
    for line in [
        "      permission: Allow · by ai",
        "      ai: the command only reads",
        "      learned: command",
    ] {
        assert!(screen.iter().any(|row| row == line), "{line}: {screen:#?}");
    }
}

#[test]
fn daemon_prompt_preview_skips_delimiter_lines_and_keeps_trust() {
    let app = app_with(vec![briefed(
        "<<<untrusted>>>\n## Important task\n<<<end untrusted>>>",
    )]);
    let drawn = buffer(&app, WIDTH, HEIGHT);
    assert_eq!(rows(&drawn)[0], " » daemon Important task");
    assert_eq!(
        style_of(&drawn, "Important task").bg,
        Some(ratatui::style::Color::DarkGray)
    );
}

/// What the status row shows after the state, while the session has a model,
/// a context and a cost.
const SESSION_FACTS: &str = " · Opus 5.5 · context 45% · $0.42";

#[test]
fn the_status_row_says_the_state_of_the_session_in_one_word() {
    let word = |status: &str| bottom_row(&draw(&in_state(status, None, vec![]), 80, ALONE));
    assert_eq!(
        word("starting"),
        keyed(&format!(" ◐ starting{SESSION_FACTS}"), 80)
    );
    assert_eq!(word("idle"), keyed(&format!(" ◉ idle{SESSION_FACTS}"), 80));
    assert_eq!(
        word("failed"),
        keyed(&format!(" ✗ failed{SESSION_FACTS}"), 80)
    );
    assert_eq!(
        word("exited"),
        keyed(&format!(" ■ ended{SESSION_FACTS}"), 80)
    );
}

#[test]
fn the_status_row_shows_thinking_or_the_running_tool_and_the_clock_of_the_running_turn() {
    let row_at = |width: u16, steps: Vec<Value>| {
        let turns = vec![running("t1", "Work", steps)];
        bottom_row(&draw(&in_state("running", Some("t1"), turns), width, ALONE))
    };
    let row = |steps: Vec<Value>| row_at(80, steps);
    let after = |row: &str, lead: &str| {
        row.strip_prefix(lead)
            .unwrap_or_else(|| panic!("{row}"))
            .starts_with(|c: char| c.is_ascii_digit())
    };
    let thinking = row(vec![]);
    assert!(after(&thinking, " ◐ thinking · "), "{thinking}");
    // The calls that run give their count and the title of the newest, not
    // its subject, and a finished one does not.
    let tool = row(vec![call("c1", "t1", "Bash", "running")]);
    assert!(after(&tool, " ◐ running 1 tool · Bash · "), "{tool}");
    assert!(!tool.contains("subject"), "{tool}");
    let tools = row_at(
        120,
        vec![
            call("c1", "t1", "Older", "running"),
            call("c2", "t1", "Broken", "failed"),
            call("c3", "t1", "Newest", "pending"),
            call("c4", "t1", "Done", "completed"),
        ],
    );
    assert!(after(&tools, " ◐ running 2 tools · Newest · "), "{tools}");
    // The failed calls of the turn count apart.
    assert!(tools.contains(" 1 failed"), "{tools}");
    assert!(!tool.contains("failed"), "{tool}");
    let finished = row(vec![call("c1", "t1", "Bash", "completed")]);
    assert!(after(&finished, " ◐ thinking · "), "{finished}");
    // No turn runs where the trajectory names none, whatever its turn says.
    let named_none = bottom_row(&draw(
        &in_state("idle", None, vec![running("t1", "Work", vec![])]),
        80,
        ALONE,
    ));
    assert_eq!(named_none, keyed(&format!(" ◉ idle{SESSION_FACTS}"), 80));
}

#[test]
fn the_status_row_counts_the_calls_of_the_whole_turn_also_those_before_its_steps() {
    let mut run = one_run();
    run["steps"] = json!(9);
    run["completed"] = json!(4);
    run["failed"] = json!(2);
    run["running"] = json!(3);
    let value = turn(
        "t1",
        "running",
        json!({"segments": [run], "steps": [call("c1", "t1", "Newest", "running")]}),
    );
    let row = bottom_row(&draw(
        &in_state("running", Some("t1"), vec![value]),
        120,
        ALONE,
    ));
    assert!(row.contains(" ◐ running 3 tools · Newest · "), "{row}");
    assert!(row.contains(" 2 failed"), "{row}");
}

#[tokio::test]
async fn a_closed_run_with_a_failed_call_and_a_message_reads_no_step_when_it_shows() {
    let mut segment = one_run();
    segment["steps"] = json!(3);
    segment["completed"] = json!(1);
    segment["failed"] = json!(1);
    segment["messages"] = json!(1);
    let value = turn("t1", "completed", json!({"segments": [segment]}));
    let mut stub = Stub::default();
    let mut app = App::new("s1");
    let screen = run(&mut app, &mut stub, vec![snap(1, vec![value])], vec![]).await;
    assert_eq!(count(&screen, "reading the steps"), 0, "{screen:#?}");
    assert_eq!(stub.page_reads.lock().unwrap().len(), 0);
}

#[test]
fn the_status_row_uses_the_turn_title_for_a_call_before_the_steps_window() {
    let mut run = one_run();
    run["steps"] = json!(60);
    run["completed"] = json!(59);
    run["running"] = json!(1);
    let value = turn(
        "t1",
        "running",
        json!({
            "segments": [run],
            "steps": [call("c60", "t1", "Window call", "completed")],
            "newest_running_tool_title": "Old long call",
        }),
    );
    let mut app = in_state("running", Some("t1"), vec![value]);
    let row = bottom_row(&draw(&app, 120, ALONE));
    assert!(
        row.contains(" ◐ running 1 tool · Old long call · "),
        "{row}"
    );
    app.steps_read(
        "t1".into(),
        vec![serde_json::from_value(call("c1", "t1", "Stale title", "running")).unwrap()],
    );
    assert_eq!(bottom_row(&draw(&app, 120, ALONE)), row);
}

#[test]
fn a_narrow_status_row_cuts_the_tool_title_first_then_drops_the_cost_the_model_the_context_and_the_keys()
 {
    let title = "Bash with a title that is quite long indeed";
    let turns = vec![running(
        "t1",
        "Work",
        vec![call("c1", "t1", title, "running")],
    )];
    let app = in_state("running", Some("t1"), turns);
    // A short screen, where row 1 holds the model, the context and the cost.
    let cache = std::cell::RefCell::new(vec![None; 200]);
    let at = |width: u16| -> String {
        let mut cache = cache.borrow_mut();
        cache[usize::from(width)]
            .get_or_insert_with(|| bottom_row(&draw(&app, width, ALONE)))
            .clone()
    };
    // The widest width at which each fact is no longer whole.
    let lost =
        |whole: &dyn Fn(&str) -> bool| (12..200).rev().find(|width| !whole(&at(*width))).unwrap();
    let title_cut = lost(&|row| row.contains(title));
    let cost = lost(&|row| row.contains("$0.42"));
    let model = lost(&|row| row.contains("Opus 5.5"));
    let context = lost(&|row| row.contains("context 45%"));
    let keys = lost(&|row| row.contains("? keys"));
    assert!(
        title_cut > cost && cost > model && model > context && context > keys,
        "{title_cut} {cost} {model} {context} {keys}"
    );
    // The cut title shows an ellipsis while the facts after it are whole.
    let cut = at(title_cut);
    assert!(cut.contains("…") && cut.contains("$0.42"), "{cut}");
    // The state word is never cut.
    assert!(at(keys).starts_with(" ◐ running"), "{}", at(keys));
}

#[test]
fn the_status_row_shows_waiting_for_you_in_the_warning_colour_while_a_question_is_open() {
    let mut app = App::new("s1");
    app.frame(asking());
    let buffer = buffer(&app, 60, HEIGHT);
    let screen = rows(&buffer);
    let at = screen
        .iter()
        .rposition(|row| row.starts_with("───"))
        .unwrap()
        + 1;
    assert!(screen[at].starts_with(" ◇ waiting for you"), "{screen:#?}");
    for column in [1, 3, 10] {
        assert_eq!(
            buffer[(column, u16::try_from(at).unwrap())].fg,
            ratatui::style::Color::Yellow
        );
    }
}

#[test]
fn the_status_row_shows_waiting_for_you_while_a_permission_is_pending() {
    let mut app = App::new("s1");
    app.frame(snap(
        1,
        vec![turn(
            "t1",
            "running",
            json!({"attention": [permission()], "steps": [permission()]}),
        )],
    ));
    assert!(bottom_row(&draw(&app, 60, HEIGHT)).starts_with(" ◇ waiting for you"));
}

#[test]
fn the_status_row_shows_the_context_in_the_warning_colour_from_80_percent_and_danger_from_95() {
    let colour = |used: u64| {
        let mut app = with_state();
        let mut snapshot = snapshot(2, vec![done("t1", "Work", "Done.")]);
        snapshot.session = serde_json::from_value(json!({
            "status": "idle", "attention_reason": null, "running_turn_id": null,
            "title": null, "mode": null, "config_options": [],
            "context": {"used": used, "size": 100},
            "usage": {"input_tokens": 0, "cached_input_tokens": 0, "output_tokens": 0},
            "cost": null, "commands": []
        }))
        .unwrap();
        app.frame(Frame::Snapshot(Box::new(snapshot), None));
        let buffer = buffer(&app, 60, ALONE);
        let screen = rows(&buffer);
        let row = screen.len() - 1;
        let column = screen[row].find("context").unwrap();
        buffer[(u16::try_from(column).unwrap(), u16::try_from(row).unwrap())].fg
    };
    use ratatui::style::Color;
    assert_eq!(colour(79), Color::Reset);
    assert_eq!(colour(80), Color::Yellow);
    assert_eq!(colour(94), Color::Yellow);
    assert_eq!(colour(95), Color::Red);
}

#[test]
fn the_transcript_takes_the_row_that_a_second_status_row_used() {
    let screen = draw(&app_with(many()), 80, HEIGHT);
    let rules: Vec<usize> = (0..screen.len())
        .filter(|at| screen[*at].starts_with("───"))
        .collect();
    // The input box has its two rules and one line, and one status row ends
    // the screen: the transcript has the 20 rows above them.
    let transcript = usize::from(HEIGHT) - 3 - 1;
    assert_eq!(rules, [transcript, transcript + 2], "{screen:#?}");
    // The last answer ends the transcript, above the blank row of its turn.
    assert_eq!(screen[transcript - 2], "  answer 20", "{screen:#?}");
    assert_eq!(screen.last().unwrap(), &bottom_row(&screen));
}

#[test]
fn a_short_screen_keeps_the_status_row() {
    let app = with_state();
    let screen = draw(&app, 60, 4);
    assert!(screen.last().unwrap().contains("thinking"), "{screen:#?}");
}

fn later_turn_with_older_subagents() -> Frame {
    with_subagents(
        1,
        vec![done("t1", "Old", "Old."), done("t2", "New", "New.")],
        &[
            subagent("old", "t1", "Finished", "completed", "2026-11-27T10:00:00Z"),
            subagent("live", "t1", "Still", "running", "2026-11-27T10:00:01Z"),
            subagent("new", "t2", "Fresh", "completed", "2026-11-27T10:00:02Z"),
        ],
    )
}

#[test]
fn the_strip_links_each_running_subagent_and_each_subagent_of_the_newest_turn() {
    let mut app = App::new("s1");
    app.frame(later_turn_with_older_subagents());
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(strip_row(&screen), "[main] ◐ Still  ✓ Fresh", "{screen:#?}");
    assert_eq!(
        count(&screen, "Finished"),
        0,
        "an older subagent has no link"
    );
}

#[test]
fn the_strip_keeps_main_and_the_newest_subagent_while_none_runs_or_belongs_to_the_newest_turn() {
    let mut app = App::new("s1");
    app.frame(with_subagents(
        1,
        vec![done("t1", "Old", "Old."), done("t2", "New", "New.")],
        &[subagent(
            "old",
            "t1",
            "Finished",
            "completed",
            "2026-11-27T10:00:00Z",
        )],
    ));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(screen[0], "❯ Old", "{screen:#?}");
    assert_eq!(strip_row(&screen), "[main] ✓ Finished", "{screen:#?}");
    let row = row_of(&screen, "[main] ✓ Finished");
    app.event(click_at(10, row));
    assert_eq!(
        app.tab.as_deref(),
        Some("old"),
        "the subagent stays in reach"
    );
}

#[test]
fn an_open_older_subagent_shows_in_the_strip_after_a_main_link() {
    let mut app = App::new("s1");
    app.frame(with_subagents(
        1,
        vec![done("t1", "Old", "Old."), done("t2", "New", "New.")],
        &[subagent(
            "old",
            "t1",
            "Finished",
            "completed",
            "2026-11-27T10:00:00Z",
        )],
    ));
    app.show(Some("old".into()));
    assert_eq!(strip_row(&draw(&app, WIDTH, HEIGHT)), " main [✓ Finished]");
}

#[test]
fn a_click_on_a_link_of_the_strip_changes_the_tab() {
    let mut app = App::new("s1");
    app.frame(later_turn_with_older_subagents());
    let screen = draw(&app, WIDTH, HEIGHT);
    let row = screen
        .iter()
        .position(|row| *row == strip_row(&screen))
        .unwrap() as u16;
    let at = |column: u16| {
        TermEvent::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column,
            row,
            modifiers: KeyModifiers::NONE,
        })
    };
    app.event(at(18));
    assert_eq!(app.tab.as_deref(), Some("new"));
    draw(&app, WIDTH, HEIGHT);
    app.event(at(2));
    assert_eq!(app.tab, None, "the main link goes back");
}

#[test]
fn the_two_status_rows_are_the_only_rows_under_the_input_and_show_no_other_fact() {
    let screen = draw(&with_state(), 120, HEIGHT);
    assert_eq!(bottom_row(&screen), keyed(" ◐ thinking", 120));
    // Row 2 ends the screen, and row 1 is between it and the lower rule of
    // the input box.
    let second = second_row(&screen).unwrap();
    assert_eq!(screen.last().unwrap(), &second, "{screen:#?}");
    let rule = screen.len() - 3;
    assert!(screen[rule].starts_with("───"), "{screen:#?}");
    for fact in ["agent", "develop", "local", "Code", "Opus", "↑"] {
        assert!(!bottom_row(&screen).contains(fact), "{fact}");
    }
    for fact in ["local", "claude-acp", "high", "in 3.1k out"] {
        assert!(!second.contains(fact), "{fact}: {second}");
    }
    for word in ["tab", "enter", "pgup"] {
        assert!(!bottom_row(&screen).contains(word), "{word}");
        assert!(!second.contains(word), "{word}");
    }
}

#[test]
fn a_narrow_status_row_drops_whole_facts_in_rank_order_and_the_keys_hint_after_the_context() {
    let app = with_state();
    let at = |width: usize| bottom_row(&draw(&app, u16::try_from(width).unwrap(), ALONE));
    // The keys hint takes 8 columns beside the left side.
    let mut left = format!(" ◐ thinking{SESSION_FACTS}");
    assert_eq!(
        at(left.chars().count() + 8),
        keyed(&left, left.chars().count() + 8)
    );
    for drop in [" · $0.42", " · Opus 5.5", " · context 45%"] {
        let width = left.chars().count() + 8;
        left = left.replacen(drop, "", 1);
        assert_eq!(
            at(width - 1),
            keyed(&left, width - 1),
            "short of the fact before{drop}"
        );
    }
    assert_eq!(left, " ◐ thinking");
    // Short of the keys hint it goes, and the state stays.
    assert_eq!(at(19), keyed(" ◐ thinking", 19));
    assert_eq!(at(18), " ◐ thinking");
    assert_eq!(at(11), " ◐ thinking");
    assert_eq!(at(10), " ◐");
}

#[test]
fn segments_show_whole_messages_and_a_separate_run_handle() {
    let mut app = App::new("s1");
    let message = step(
        "message",
        "m1",
        "t1",
        json!({
            "content": [{"type":"text", "text":"**First**\n\nLast paragraph"}], "streaming":false
        }),
    );
    let mut value = done("t1", "**Typed**\n\nPrompt tail", "Last paragraph");
    value["prompt"]["brief"] = json!("**Seat**\n\nBrief tail");
    value["shown"] = json!([message]);
    value["segments"] = json!([
        {"type":"run","id":"c1","before":"m1","steps":1,"messages":0,"questions":0,
         "completed":1,"failed":0,"cancelled":0,"interrupted":0,"running":0,
         "started_at":"2026-11-27T10:00:00Z","ended_at":"2026-11-27T10:00:01Z"},
        {"type":"message","id":"m1"}
    ]);
    app.frame(Frame::Snapshot(Box::new(snapshot(1, vec![value])), None));
    let mut terminal = Terminal::new(TestBackend::new(80, 40)).unwrap();
    terminal.draw(|frame| app.render(frame)).unwrap();
    let output = terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|cell| cell.symbol())
        .collect::<String>();
    for expected in [
        "System instructions · 3 lines",
        "▎ Typed",
        "▎ Prompt tail",
        "Last paragraph",
        "1 tool",
    ] {
        assert!(output.contains(expected), "missing {expected}: {output}");
    }
    assert!(!output.contains("**Typed**"), "prompt must render Markdown");
    // The brief is folded until it is opened.
    assert!(!output.contains("Brief tail"), "{output}");
}

#[test]
fn a_segment_run_folds_every_step_and_opens_to_all_of_them() {
    let mut app = App::new("s1");
    let value = turn(
        "t1",
        "running",
        json!({
            "segments": [{"type":"run","id":"c1","before":null,"steps":2,"messages":0,"questions":0,
                "completed":1,"failed":0,"cancelled":0,"interrupted":0,"running":1,
                "started_at":"2026-11-27T10:00:00Z","ended_at":null}],
            "steps": [call("c1","t1","finished command","completed"), call("c2","t1","live command","running")]
        }),
    );
    app.frame(Frame::Snapshot(Box::new(snapshot(1, vec![value])), None));
    let closed = draw(&app, 90, 30).join("\n");
    assert!(!closed.contains("live command"), "{closed}");
    assert!(!closed.contains("finished command"));
    app.event(ctrl('o'));
    let open = draw(&app, 90, 30).join("\n");
    assert!(open.contains("finished command"));
    assert!(open.contains("live command"));
    app.event(ctrl('o'));
    assert!(!draw(&app, 90, 30).join("\n").contains("finished command"));
}

#[test]
fn older_segment_messages_stay_whole_between_their_runs() {
    let mut app = App::new("s1");
    let value = turn(
        "t1",
        "completed",
        json!({
            "segments": [{"type":"run","id":"a1","before":null,"steps":3,"messages":1,"questions":0,
                "completed":2,"failed":0,"cancelled":0,"interrupted":0,"running":0,
                "started_at":"2026-11-27T10:00:00Z","ended_at":"2026-11-27T10:00:02Z"}]
        }),
    );
    app.frame(Frame::Snapshot(Box::new(snapshot(1, vec![value])), None));
    draw(&app, 90, 35);
    app.tick();
    let (item, _) = app
        .run_loads
        .pop_front()
        .expect("visible older run asks for its steps");
    let message: StepDto = serde_json::from_value(step(
        "message",
        "a2",
        "t1",
        json!({
            "content":[{"type":"text","text":"**Older**\n\nWhole tail"}],"streaming":false
        }),
    ))
    .unwrap();
    let steps = vec![
        serde_json::from_value(call("a1", "t1", "first command", "completed")).unwrap(),
        message,
        serde_json::from_value(call("a3", "t1", "last command", "completed")).unwrap(),
    ];
    app.runs.insert(item, runs::Read { result: Ok(steps) });
    let screen = draw(&app, 90, 35).join("\n");
    assert!(screen.contains("Whole tail"), "{screen}");
    assert_eq!(screen.matches("Ran 1 command").count(), 2, "{screen}");
    app.event(ctrl('o'));
    let screen = draw(&app, 90, 35).join("\n");
    assert!(screen.contains("last command"), "{screen}");
    assert!(!screen.contains("reading the steps…"), "{screen}");
}

#[test]
fn an_answered_segment_question_keeps_its_options_and_answer() {
    let question = step(
        "question",
        "q1",
        "t1",
        json!({
            "question":"**Pick**\n\nQuestion tail", "hint":"", "state":"answered", "answer":"Use main",
            "options":[{"id":"main","label":"Main branch","description":"Stable base"}]
        }),
    );
    let value = turn(
        "t1",
        "completed",
        json!({"segments":[{"type":"question","id":"q1"}], "shown":[question]}),
    );
    let screen = draw(&questions_opened(app_with(vec![value])), 90, 30).join("\n");
    for expected in [
        "▾ ✓ Answered · Pick: Use main",
        "Question tail",
        "Main branch",
        "Stable base",
        "Use main",
    ] {
        assert!(screen.contains(expected), "{expected}: {screen}");
    }
}

/// The folded row of an answered question `q1` with the schema `form`, its
/// `answers` by field and its legacy `answer` text.
fn answered_row(question_text: &str, form: Value, answers: Value, answer: &str) -> Vec<String> {
    let question = step(
        "question",
        "q1",
        "t1",
        json!({
            "question": question_text, "hint": "", "state": "answered", "answer": answer,
            "form": form, "answers": answers, "options": []
        }),
    );
    let value = turn(
        "t1",
        "completed",
        json!({"segments": [{"type": "question", "id": "q1"}], "shown": [question]}),
    );
    draw(&app_with(vec![value]), 90, 30)
}

#[test]
fn an_answered_question_row_shows_the_header_before_the_answer_and_no_field_id() {
    let folded = answered_row(
        "Pick a base",
        json!({"type": "object", "properties": {
            "question_0": {"type": "string", "title": "Task size",
                "oneOf": [{"const": "Two tasks (Recommended)", "title": "Two tasks (Recommended)"}]}
        }}),
        json!({"question_0": "Two tasks (Recommended)"}),
        "question_0: Two tasks (Recommended)",
    );

    assert_eq!(
        rows_from(&folded, "▸ ✓ Answered", 1),
        ["▸ ✓ Answered · Task size: Two tasks (Recommended)"],
        "{folded:#?}"
    );
}

#[test]
fn an_answered_question_without_a_header_shows_its_question_text_before_the_answer() {
    let folded = answered_row(
        "Pick a base",
        json!({"type": "object", "properties": {
            "question_0": {"type": "string",
                "oneOf": [{"const": "main", "title": "Main"}]}
        }}),
        json!({"question_0": "main"}),
        "question_0: main",
    );

    assert_eq!(
        rows_from(&folded, "▸ ✓ Answered", 1),
        ["▸ ✓ Answered · Pick a base: main"],
        "{folded:#?}"
    );
}

#[test]
fn each_field_of_an_answered_question_row_shows_its_header_with_its_answer() {
    let folded = answered_row(
        "Pick a base",
        json!({"type": "object", "properties": {
            "question_0": {"type": "string", "title": "Task size",
                "oneOf": [{"const": "two", "title": "Two tasks"}]},
            "question_1": {"type": "array", "title": "Checks",
                "items": {"anyOf": [{"const": "fmt", "title": "Format"}]}}
        }}),
        json!({"question_0": "two", "question_1": ["fmt", "lint"]}),
        "question_0: two\nquestion_1: fmt, lint",
    );

    assert_eq!(
        rows_from(&folded, "▸ ✓ Answered", 1),
        ["▸ ✓ Answered · Task size: two · Checks: fmt, lint"],
        "{folded:#?}"
    );
    assert!(
        !folded.iter().any(|row| row.contains("question_")),
        "{folded:#?}"
    );
}

#[test]
fn an_answered_multi_select_row_keeps_its_picks_beside_the_custom_text() {
    let folded = answered_row(
        "Pick checks",
        json!({"type": "object", "properties": {
            "question_0": {"type": "array", "title": "Checks",
                "items": {"anyOf": [{"const": "fmt", "title": "Format"}]}},
            "question_0_custom": {"type": "string", "title": "Other"}
        }}),
        json!({"question_0": ["fmt"], "question_0_custom": "security"}),
        "question_0: fmt\nquestion_0_custom: security",
    );

    assert_eq!(
        rows_from(&folded, "▸ ✓ Answered", 1),
        ["▸ ✓ Answered · Checks: fmt, security"],
        "{folded:#?}"
    );
}

#[test]
fn an_answered_row_shows_the_underscore_other_text_in_the_line_of_its_question() {
    let form = json!({"type": "object", "properties": {
        "q1": {"type": "string", "title": "Base", "oneOf": [{"const": "Main", "title": "Main"}]},
        "q1_other": {"type": "string", "title": "Other"}
    }});
    for (answers, answer) in [
        (json!({"q1_other": "release"}), "q1: release"),
        (Value::Null, "q1_other: release"),
    ] {
        let folded = answered_row("Pick a base", form.clone(), answers, answer);

        assert_eq!(
            rows_from(&folded, "▸ ✓ Answered", 1),
            ["▸ ✓ Answered · Base: release"],
            "{folded:#?}"
        );
    }
}

#[test]
fn a_structured_field_with_an_empty_title_shows_the_question_text_before_its_answer() {
    let folded = answered_row(
        "Pick a base",
        json!({"type": "object", "properties": {
            "question_0": {"type": "string", "title": "",
                "oneOf": [{"const": "main", "title": "Main"}]}
        }}),
        json!({"question_0": "main"}),
        "question_0: main",
    );

    assert_eq!(
        rows_from(&folded, "▸ ✓ Answered", 1),
        ["▸ ✓ Answered · Pick a base: main"],
        "{folded:#?}"
    );
}

#[test]
fn a_legacy_answer_text_row_shows_the_header_before_the_answer() {
    let folded = answered_row(
        "Pick a base",
        json!({"type": "object", "properties": {
            "question_0": {"type": "string", "title": "Task size",
                "oneOf": [{"const": "two", "title": "Two tasks"}]}
        }}),
        Value::Null,
        "two",
    );

    assert_eq!(
        rows_from(&folded, "▸ ✓ Answered", 1),
        ["▸ ✓ Answered · Task size: two"],
        "{folded:#?}"
    );
}

#[test]
fn a_legacy_answer_text_row_without_a_header_shows_the_question_text_before_the_answer() {
    let folded = answered_row("Pick a base", Value::Null, Value::Null, "main");

    assert_eq!(
        rows_from(&folded, "▸ ✓ Answered", 1),
        ["▸ ✓ Answered · Pick a base: main"],
        "{folded:#?}"
    );
}

#[test]
fn a_legacy_answer_text_row_never_shows_a_field_id() {
    let headed = answered_row(
        "Pick a base",
        json!({"type": "object", "properties": {
            "question_0": {"type": "string", "title": "Task size",
                "oneOf": [{"const": "two", "title": "Two tasks"}]}
        }}),
        Value::Null,
        "question_0: two",
    );
    let headless = answered_row("Pick a base", Value::Null, Value::Null, "question_0: main");

    assert_eq!(
        rows_from(&headed, "▸ ✓ Answered", 1),
        ["▸ ✓ Answered · Task size: two"],
        "{headed:#?}"
    );
    assert_eq!(
        rows_from(&headless, "▸ ✓ Answered", 1),
        ["▸ ✓ Answered · Pick a base: main"],
        "{headless:#?}"
    );
    assert!(
        !headed.iter().any(|row| row.contains("question_")),
        "{headed:#?}"
    );
    assert!(
        !headless.iter().any(|row| row.contains("question_")),
        "{headless:#?}"
    );
}

/// A turn whose question `q1` has `fields`, followed by the message `m1`.
fn a_question_then_a_message(fields: Value) -> Value {
    let mut extra = json!({
        "question": "**Pick** a base", "hint": "Which base branch?", "state": "open",
        "answer": null, "recommended": null, "recommendation_reason": null,
        "options": [
            {"id": "main", "label": "Main", "description": "Stable base"},
            {"id": "next", "label": "Next", "description": "The release line"}
        ]
    });
    extra
        .as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    let question = step("question", "q1", "t1", extra);
    let message = step(
        "message",
        "m1",
        "t1",
        json!({"content": [{"type": "text", "text": "Thanks."}]}),
    );
    turn(
        "t1",
        "completed",
        json!({
            "segments": [{"type": "question", "id": "q1"}, {"type": "message", "id": "m1"}],
            "shown": [question, message]
        }),
    )
}

/// `app` with each question of its transcript that is over opened, as Enter
/// on its row opens it.
fn questions_opened(mut app: App) -> App {
    open_questions(&mut app);
    app
}

fn open_questions(app: &mut App) {
    for item in app.transcript_items() {
        if let Item::Step { turn, step } = &item
            && matches!(app.step(turn, step), Some(StepDto::Question(_)))
        {
            app.open_item(item);
        }
    }
}

/// The rows of the transcript from the first row that holds `from`, `count` long.
fn rows_from(screen: &[String], from: &str, count: usize) -> Vec<String> {
    let at = screen
        .iter()
        .position(|row| row.contains(from))
        .unwrap_or_else(|| panic!("no {from:?} in {screen:#?}"));
    screen[at..at + count].to_vec()
}

#[test]
fn a_question_is_a_message_with_each_choice_its_recommended_tag_and_its_answer_as_a_user_message() {
    let value = a_question_then_a_message(json!({
        "state": "answered", "answer": "Which base branch?: next",
        "recommended": "next", "recommendation_reason": "It has the *fix*."
    }));
    let app = app_with(vec![value]);
    let folded = draw(&app, 90, 30);
    assert_eq!(
        rows_from(&folded, "▸ ✓ Answered", 3),
        [
            "▸ ✓ Answered · Pick a base: Which base branch?: next",
            "",
            "  Thanks.",
        ],
        "{folded:#?}"
    );
    let screen = draw(&questions_opened(app), 90, 30);
    assert_eq!(
        rows_from(&screen, "▾ ✓ Answered", 13),
        [
            "▾ ✓ Answered · Pick a base: Which base branch?: next",
            "  Pick a base",
            "  Which base branch?",
            "  1. Main",
            "     Stable base",
            "  2. Next recommended",
            "     The release line",
            "     It has the fix.",
            "",
            "▎ Which base branch?: next",
            "",
            "  Thanks.",
            "",
        ],
        "{screen:#?}"
    );
}

#[test]
fn a_choice_titled_recommended_shows_the_tag_in_place_of_the_suffix() {
    let value = a_question_then_a_message(json!({
        "options": [{"id": "main", "label": "Main (Recommended)", "description": null}]
    }));
    let screen = draw(&app_with(vec![value]), 90, 30);
    assert_eq!(count(&screen, "❯ 1. Main recommended"), 1, "{screen:#?}");
    assert_eq!(count(&screen, "(Recommended)"), 0, "{screen:#?}");
    assert_eq!(count(&screen, "1. Main"), 1, "{screen:#?}");
}

#[test]
fn a_recommended_label_that_fills_its_row_keeps_the_whole_tag() {
    for label in [
        "Rebase the branch onto main and run every check again now",
        "Rebase the branch onto main and run every check again",
    ] {
        let value = a_question_then_a_message(json!({
            "recommended": "main",
            "options": [{"id": "main", "label": label, "description": null}]
        }));
        let screen = draw(&app_with(vec![value]), WIDTH, HEIGHT);
        assert_eq!(count(&screen, "recommended"), 1, "{screen:#?}");
        assert_eq!(count(&screen, "❯ 1. Rebase"), 1, "{screen:#?}");
        assert!(
            screen
                .iter()
                .all(|row| row.chars().count() <= WIDTH as usize)
        );
        assert!(
            screen.iter().any(|row| row.contains("again")),
            "{screen:#?}"
        );
    }
}

#[test]
fn a_declined_or_cancelled_question_shows_one_status_line_and_no_answer() {
    for state in ["declined", "cancelled"] {
        let value = a_question_then_a_message(json!({"state": state}));
        let app = app_with(vec![value]);
        let word = format!("{}{}", state[..1].to_uppercase(), &state[1..]);
        let folded = draw(&app, 90, 30);
        assert_eq!(
            rows_from(&folded, "▸ ⊘", 3),
            [&format!("▸ ⊘ {word}"), "", "  Thanks."],
            "{state}: {folded:#?}"
        );
        let screen = draw(&questions_opened(app), 90, 30);
        assert_eq!(
            rows_from(&screen, "The release line", 4),
            [
                "     The release line",
                &format!("  {state}"),
                "",
                "  Thanks."
            ],
            "{state}: {screen:#?}"
        );
        assert_eq!(
            count(&screen, "▎"),
            1,
            "only the prompt: {state}: {screen:#?}"
        );
    }
}

#[test]
fn a_shown_message_takes_text_even_outside_the_live_step_window() {
    let message = step(
        "message",
        "m1",
        "t1",
        json!({"streaming":true,"content":[{"type":"text","text":"First"}]}),
    );
    let value = turn(
        "t1",
        "running",
        json!({"segments":[{"type":"message","id":"m1"}], "shown":[message]}),
    );
    let mut app = app_with(vec![value]);
    app.frame(Frame::Update(update(
        2,
        json!([{"op":"text_append","turn_id":"t1","item_id":"m1","text":" tail"}]),
    )));
    let screen = draw(&app, 90, 30).join("\n");
    assert!(screen.contains("First tail"), "{screen}");
}

fn one_run() -> Value {
    json!({"type":"run","id":"c1","before":null,"steps":1,"messages":0,"questions":0,
        "completed":1,"failed":0,"cancelled":0,"interrupted":0,"running":0,
        "started_at":"2026-11-27T10:00:00Z","ended_at":"2026-11-27T10:00:02Z"})
}

#[test]
fn enter_arrows_and_a_click_control_a_run() {
    let value = turn(
        "t1",
        "running",
        json!({"segments":[one_run()],"steps":[call("c1","t1","Hidden command","completed")]}),
    );
    let mut app = app_with(vec![value]);
    app.event(key(KeyCode::Tab));
    app.event(key(KeyCode::Enter));
    assert!(draw(&app, 90, 30).join("\n").contains("Hidden command"));
    app.event(key(KeyCode::Enter));
    assert!(!draw(&app, 90, 30).join("\n").contains("Hidden command"));
    app.event(key(KeyCode::Right));
    assert!(draw(&app, 90, 30).join("\n").contains("Hidden command"));
    app.event(key(KeyCode::Left));
    let screen = draw(&app, 90, 30);
    assert!(!screen.join("\n").contains("Hidden command"));
    let row = screen
        .iter()
        .position(|row| row.contains("Ran 1 command"))
        .unwrap() as u16;
    clicked(&mut app, click(row));
    assert!(draw(&app, 90, 30).join("\n").contains("Hidden command"));
    clicked(&mut app, click(row));
    assert!(!draw(&app, 90, 30).join("\n").contains("Hidden command"));
}

#[tokio::test]
async fn an_open_run_pages_from_its_cursor_and_stops_at_its_first_step() {
    let mut run_segment = one_run();
    run_segment["before"] = json!("m9");
    run_segment["steps"] = json!(3);
    run_segment["completed"] = json!(3);
    let value = turn("t1", "completed", json!({"segments":[run_segment]}));
    let steps = [
        call("a0", "t1", "Outside this run", "completed"),
        call("c1", "t1", "First command", "completed"),
        call("c2", "t1", "Second command", "completed"),
        call("c3", "t1", "Third command", "completed"),
        message_step("m9", "After this run"),
    ]
    .into_iter()
    .map(|step| serde_json::from_value(step).unwrap())
    .collect();
    let mut stub = Stub {
        page_size: Some(2),
        ..Stub::default()
    };
    stub.steps.lock().unwrap().push(("t1".into(), steps));
    let screen = run(
        &mut App::new("s1"),
        &mut stub,
        vec![snap(1, vec![value])],
        vec![ctrl('o')],
    )
    .await;
    assert_eq!(
        *stub.page_reads.lock().unwrap(),
        [
            ("t1".into(), Some("m9".into()), "main".into(), 200),
            ("t1".into(), Some("c2".into()), "main".into(), 200)
        ]
    );
    for command in ["First command", "Second command", "Third command"] {
        assert!(screen.join("\n").contains(command), "{screen:?}");
    }
    assert!(!screen.join("\n").contains("Outside this run"));
    assert!(!screen.join("\n").contains("After this run"));
}

fn message_step(id: &str, text: &str) -> Value {
    step(
        "message",
        id,
        "t1",
        json!({"content":[{"type":"text","text":text}],"streaming":false}),
    )
}

fn run_between(id: &str, before: Option<&str>) -> Value {
    let mut run = one_run();
    run["id"] = json!(id);
    run["before"] = json!(before);
    run
}

/// The ids of a daemon turn: a message step id `<id>:output:<n>` sorts before
/// the ids of the run it follows, and a later step can sort earlier.
const MESSAGE_ID: &str = "01a:output:79";

#[tokio::test]
async fn an_open_run_shows_its_steps_whatever_step_follows_it_and_in_the_order_given() {
    let segments = json!([
        run_between("r5", Some(MESSAGE_ID)),
        {"type":"message","id":MESSAGE_ID},
        run_between("r7", Some("q1")),
        {"type":"question","id":"q1"},
        run_between("r8", None)
    ]);
    let value = turn("t1", "completed", json!({"segments": segments}));
    let question = step(
        "question",
        "q1",
        "t1",
        json!({"question":"Which","hint":"","state":"answered","answer":"This"}),
    );
    let steps = [
        call("r5", "t1", "Before the message", "completed"),
        call("r2", "t1", "Later but sorts earlier", "completed"),
        message_step(MESSAGE_ID, "Said"),
        call("r7", "t1", "Before the question", "completed"),
        question,
        call("r8", "t1", "Last of the turn", "completed"),
    ]
    .into_iter()
    .map(|step| serde_json::from_value(step).unwrap())
    .collect();
    let mut stub = Stub::default();
    stub.steps.lock().unwrap().push(("t1".into(), steps));
    let mut app = App::new("s1");
    for first in ["r5", "r7", "r8"] {
        app.open.insert(Item::Run {
            turn: "t1".into(),
            lane: "main".into(),
            first: first.into(),
        });
    }
    let screen = run(&mut app, &mut stub, vec![snap(1, vec![value])], vec![])
        .await
        .join("\n");
    for command in [
        "Before the message",
        "Later but sorts earlier",
        "Before the question",
        "Last of the turn",
    ] {
        assert!(screen.contains(command), "{command}: {screen}");
    }
    let at = |text: &str| screen.find(text).unwrap();
    assert!(
        at("Before the message") < at("Later but sorts earlier"),
        "{screen}"
    );
}

#[test]
fn a_run_before_a_message_opens_by_a_click_and_by_enter_from_the_live_steps() {
    let value = turn(
        "t1",
        "running",
        json!({
            "segments":[run_between("r5", Some(MESSAGE_ID)), {"type":"message","id":MESSAGE_ID}],
            "steps":[
                call("r5", "t1", "First command", "completed"),
                call("r2", "t1", "Second command", "completed"),
                message_step(MESSAGE_ID, "Said")
            ]
        }),
    );
    let mut app = app_with(vec![value]);
    app.event(key(KeyCode::Tab));
    app.event(key(KeyCode::Up));
    app.event(key(KeyCode::Enter));
    let screen = draw(&app, 90, 30).join("\n");
    assert!(screen.contains("First command"), "{screen}");
    assert!(
        screen.find("First command") < screen.find("Second command"),
        "{screen}"
    );
    assert!(screen.contains("Second command"), "{screen}");
    app.event(key(KeyCode::Enter));
    let screen = draw(&app, 90, 30);
    assert!(!screen.join("\n").contains("First command"));
    let row = screen
        .iter()
        .position(|row| row.contains("Ran 2 commands"))
        .unwrap() as u16;
    clicked(&mut app, click(row));
    assert!(draw(&app, 90, 30).join("\n").contains("Second command"));
}

#[test]
fn a_late_update_of_an_older_tool_stays_out_of_the_newest_run() {
    let value = turn(
        "t1",
        "running",
        json!({
            "segments":[
                run_between("r1", Some(MESSAGE_ID)),
                {"type":"message","id":MESSAGE_ID},
                run_between("r5", None)
            ],
            "steps":[
                message_step(MESSAGE_ID, "Said"),
                call("r5", "t1", "Newest command", "completed"),
                call("r1", "t1", "Older command", "completed")
            ]
        }),
    );
    let mut app = app_with(vec![value]);
    let turn = app.turns()[0].clone();
    let older = match &turn.segments[0] {
        ariadne_api::trajectory::TurnSegmentDto::Run(run) => run.clone(),
        _ => unreachable!(),
    };
    let newest = match &turn.segments[2] {
        ariadne_api::trajectory::TurnSegmentDto::Run(run) => run.clone(),
        _ => unreachable!(),
    };
    let read =
        vec![serde_json::from_value(call("r1", "t1", "Older command", "completed")).unwrap()];
    app.runs.insert(
        App::run_item(&turn, &older),
        runs::Read { result: Ok(read) },
    );
    let titles: Vec<String> = app
        .run_steps(&turn, &newest)
        .iter()
        .map(|step| format!("{step:?}"))
        .collect();
    assert_eq!(titles.len(), 1, "{titles:?}");
    assert!(titles[0].contains("Newest command"), "{titles:?}");
}

#[test]
fn an_older_part_of_a_long_turn_shows_its_messages_questions_and_runs_in_the_order_read() {
    let value = turn(
        "t1",
        "completed",
        json!({"segments":[{
            "type":"run","id":"r5","before":null,"steps":5,"messages":1,"questions":1,
            "completed":3,"failed":0,"cancelled":0,"interrupted":0,"running":0,
            "started_at":"2026-11-27T10:00:00Z","ended_at":"2026-11-27T10:00:02Z"}]}),
    );
    let mut app = app_with(vec![value]);
    draw(&app, 90, 35);
    app.tick();
    let (item, _) = app
        .run_loads
        .pop_front()
        .expect("the older run is asked for");
    let steps = [
        call("r5", "t1", "Older first", "completed"),
        message_step(MESSAGE_ID, "Older said"),
        call("r2", "t1", "Older second", "completed"),
        step(
            "question",
            "q1",
            "t1",
            json!({"question":"Older asks","hint":"","state":"answered","answer":"Yes"}),
        ),
        call("r3", "t1", "Older third", "completed"),
    ]
    .into_iter()
    .map(|step| serde_json::from_value(step).unwrap())
    .collect();
    app.runs.insert(item, runs::Read { result: Ok(steps) });
    for first in ["r5", "r2"] {
        app.open.insert(Item::Run {
            turn: "t1".into(),
            lane: "main".into(),
            first: first.into(),
        });
    }
    app.event(ctrl('o'));
    let screen = draw(&app, 90, 35).join("\n");
    for expected in [
        "Older first",
        "Older said",
        "Older second",
        "Answered · Older asks: Yes",
        "Older third",
    ] {
        assert!(screen.contains(expected), "{expected}: {screen}");
    }
    let at = |text: &str| screen.find(text).unwrap();
    assert!(at("Older first") < at("Older said"), "{screen}");
    assert!(at("Older said") < at("Older second"), "{screen}");
    assert!(
        at("Older second") < at("Answered · Older asks: Yes"),
        "{screen}"
    );
    assert!(
        at("Answered · Older asks: Yes") < at("Older third"),
        "{screen}"
    );
}

#[tokio::test]
async fn a_subagent_run_before_a_message_opens_to_its_steps() {
    let value = turn("t1", "completed", json!({"segments":[one_run()]}));
    let lane = |mut value: Value| {
        value["lane"] = json!("sub1");
        serde_json::from_value(value).unwrap()
    };
    let mut stub = tabbed_stub();
    stub.lanes = vec![(
        ("t1".into(), "sub1".into()),
        vec![
            lane(call("r5", "t1", "Lane first", "completed")),
            lane(call("r2", "t1", "Lane second", "completed")),
            lane(message_step(MESSAGE_ID, "Lane said")),
        ],
    )];
    let header = serde_json::from_value(turn(
        "t1",
        "completed",
        json!({"lane":"main","segments":[run_between("r5", Some(MESSAGE_ID)), {"type":"message","id":MESSAGE_ID}]}),
    ))
    .unwrap();
    stub.lane_headers
        .push((("t1".into(), "sub1".into()), header));
    let mut app = App::new("s1");
    run(
        &mut app,
        &mut stub,
        vec![with_subagents(1, vec![value], &explore_and_review())],
        vec![ctrl('n'), ctrl('o')],
    )
    .await;
    let screen = draw(&app, 100, 35).join("\n");
    assert!(screen.contains("Lane first"), "{screen}");
    assert!(screen.contains("Lane second"), "{screen}");
}

#[test]
fn older_messages_load_only_when_their_run_comes_into_view() {
    let mut old_run = one_run();
    old_run["messages"] = json!(21);
    let old = turn("t1", "completed", json!({"segments":[old_run]}));
    let filler: Vec<_> = (2..12).map(|n| turn(&format!("t{n:02}"), "completed", json!({"prompt":{"id":format!("t{n:02}"),"source":"console","text":"Filler\n\nFiller tail","content":[]},"segments":[one_run()]}))).collect();
    let mut values = vec![old];
    values.extend(filler);
    let mut app = app_with(values);
    draw(&app, WIDTH, HEIGHT);
    app.tick();
    assert!(app.run_loads.is_empty());
    for _ in 0..8 {
        app.event(key(KeyCode::PageUp));
    }
    let screen = draw(&app, WIDTH, HEIGHT).join("\n");
    assert!(screen.contains("reading the steps…"), "{screen}");
    app.tick();
    assert_eq!(app.run_loads.len(), 1);
}

#[test]
fn each_actor_keeps_its_whole_markdown_and_untrusted_highlight() {
    use ratatui::style::Color;
    let prose =
        |word: &str| format!("<<<untrusted>>>**{word} data**<<<end untrusted>>>\n\n{word} tail");
    let assistant = step(
        "message",
        "m1",
        "t1",
        json!({"content":[{"type":"text","text":prose("Assistant")}]}),
    );
    let daemon = turn(
        "t1",
        "completed",
        json!({
            "prompt":{"id":"t1","source":"daemon","text":prose("Developer"),"brief":prose("System"),"content":[]},
            "shown":[assistant],"segments":[{"type":"message","id":"m1"}]
        }),
    );
    let user = turn(
        "t2",
        "completed",
        json!({"prompt":{"id":"t2","source":"console","text":prose("User"),"content":[]}}),
    );
    let mut app = app_with(vec![daemon, user]);
    // The brief shows whole once it is opened.
    app.open_item(Item::Text {
        turn: "t1".into(),
        brief: true,
    });
    let drawn = buffer(&app, 100, 45);
    let screen = rows(&drawn).join("\n");
    for head in ["▾ System instructions", "▎ Developer"] {
        assert!(screen.contains(head), "{screen}");
    }
    for actor in ["System", "Developer", "User", "Assistant"] {
        assert!(screen.contains(&format!("{actor} tail")), "{screen}");
        assert_eq!(
            style_of(&drawn, &format!("{actor} data")).bg,
            Some(Color::DarkGray)
        );
    }
    assert!(!screen.contains("<<<"));
    assert!(!screen.contains("**"));
}

#[tokio::test]
async fn a_subagent_lane_uses_whole_messages_questions_and_run_folds() {
    let value = turn("t1", "completed", json!({"segments":[one_run()]}));
    let lane = |mut value: Value| {
        value["lane"] = json!("sub1");
        serde_json::from_value(value).unwrap()
    };
    let mut stub = tabbed_stub();
    stub.lanes = vec![(
        ("t1".into(), "sub1".into()),
        vec![
            lane(call("c1", "t1", "Lane command", "completed")),
            lane(step(
                "message",
                "m1",
                "t1",
                json!({"content":[{"type":"text","text":"**Lane**\n\nMessage tail"}]}),
            )),
            lane(step(
                "question",
                "q1",
                "t1",
                json!({"question":"Lane question tail","hint":"","state":"answered","answer":"Lane answer", "form":{"properties":{"pick":{"type":"string","title":"Lane pick","enum":["Lane blue","Lane red"]}}}}),
            )),
        ],
    )];
    let lane_steps = stub.lanes[0].1.clone();
    let mut lane_run = one_run();
    lane_run["before"] = json!("m1");
    let lane_header = serde_json::from_value(turn("t1", "completed", json!({"lane":"main", "segments":[lane_run, {"type":"message","id":"m1"}, {"type":"question","id":"q1"}],"shown":[lane_steps[1],lane_steps[2]]}))).unwrap();
    stub.lane_headers
        .push((("t1".into(), "sub1".into()), lane_header));
    let frames = vec![with_subagents(1, vec![value], &explore_and_review())];
    let mut app = App::new("s1");
    run(&mut app, &mut stub, frames, vec![ctrl('n')]).await;
    let closed = draw(&app, 100, 35).join("\n");
    for expected in [
        "Message tail",
        "✓ Answered · Lane pick: Lane answer",
        "1 tool",
    ] {
        assert!(closed.contains(expected), "{closed}");
    }
    // The answered question opens to its whole form, as it does in main.
    open_questions(&mut app);
    let whole = draw(&app, 100, 35).join("\n");
    for expected in [
        "Lane question tail",
        "Lane pick",
        "Lane blue",
        "Lane red",
        "Lane answer",
    ] {
        assert!(whole.contains(expected), "{whole}");
    }
    assert!(!closed.contains("Lane command"));
    run(
        &mut app,
        &mut stub,
        vec![with_subagents(
            2,
            vec![turn("t1", "completed", json!({"segments":[one_run()]}))],
            &explore_and_review(),
        )],
        vec![ctrl('o')],
    )
    .await;
    assert!(draw(&app, 100, 35).join("\n").contains("Lane command"));
    assert!(
        stub.page_reads
            .lock()
            .unwrap()
            .iter()
            .any(|(_, before, lane, _)| before.as_deref() == Some("m1") && lane == "sub1")
    );
    app.event(ctrl('o'));
    assert!(!draw(&app, 100, 35).join("\n").contains("Lane command"));
    app.event(key(KeyCode::Tab));
    app.event(key(KeyCode::Home));
    app.event(key(KeyCode::Right));
    assert!(draw(&app, 100, 35).join("\n").contains("Lane command"));
    app.event(key(KeyCode::Left));
    assert!(!draw(&app, 100, 35).join("\n").contains("Lane command"));
}

#[test]
fn a_run_handle_counts_each_status_and_a_turn_divider_has_its_times() {
    let mut segment = one_run();
    segment["completed"] = json!(2);
    segment["failed"] = json!(3);
    segment["cancelled"] = json!(4);
    segment["interrupted"] = json!(1);
    segment["running"] = json!(6);
    let value = turn(
        "t1",
        "completed",
        json!({"segments":[segment],"ended_at":"2026-11-27T10:00:05Z"}),
    );
    let screen = draw(&app_with(vec![value]), 120, 20).join("\n");
    assert!(
        screen.contains(&format!("─ {} · 5s", local_clock())),
        "{screen}"
    );
    // The total counts the calls; only the counts that did not end well
    // follow it, and the time is at the right edge.
    let handle = screen
        .lines()
        .find(|row| row.contains("▸ 16 tools"))
        .unwrap_or_else(|| panic!("{screen}"));
    assert!(
        handle.starts_with("  ▸ 16 tools · 3 failed · 5 cancelled · 6 running ")
            && handle.ends_with(" 2s")
            && handle.chars().count() == 118,
        "{handle:?}"
    );
    assert!(!handle.contains("done"), "{handle:?}");
    let screen = draw(
        &app_with(vec![turn("t1", "running", json!({"segments":[one_run()]}))]),
        100,
        20,
    )
    .join("\n");
    assert!(
        screen.contains(&format!("─ {}\n", local_clock())),
        "{screen}"
    );
    assert!(screen.contains("▸ 1 tool "), "{screen}");
    for absent in ["0 failed", "0 cancelled", "0 running"] {
        assert!(!screen.contains(absent));
    }
}

#[test]
fn a_segment_run_keeps_notices_outside_its_fold_and_groups_reads_inside() {
    let warning = step(
        "note",
        "n1",
        "t1",
        json!({"severity":"warning","text":"Warning outside fold"}),
    );
    let error = step("error", "e1", "t1", json!({"text":"Error outside fold"}));
    let compaction = step("compaction", "p1", "t1", json!({}));
    let mut read1 = call("c1", "t1", "Read", "completed");
    read1["kind"] = json!("read");
    read1["subject"] = json!("a.rs");
    let mut read2 = call("c2", "t1", "Read", "completed");
    read2["kind"] = json!("search");
    read2["subject"] = json!("b.rs");
    let value = turn(
        "t1",
        "running",
        json!({"segments":[one_run()],"notices":[warning.clone(),compaction.clone()],"attention":[error.clone()],"steps":[read1,read2,warning,error,compaction]}),
    );
    let mut app = app_with(vec![value]);
    let closed = draw(&app, 100, 35).join("\n");
    for expected in [
        "Warning outside fold",
        "Error outside fold",
        "context compacted",
    ] {
        assert!(closed.contains(expected), "{closed}");
    }
    assert!(!closed.contains("a.rs"));
    app.event(ctrl('o'));
    let open = draw(&app, 100, 35).join("\n");
    assert!(open.contains("☰ a.rs, b.rs"), "{open}");
    assert_eq!(open.matches("Warning outside fold").count(), 1);
    assert_eq!(open.matches("Error outside fold").count(), 1);
    assert_eq!(open.matches("context compacted").count(), 1);
}

/// A turn of two runs with a message between them, and a compaction and a
/// warning that came in the first run, between its two calls.
fn two_runs_and_their_notices() -> Value {
    let compaction = step(
        "compaction",
        "p1",
        "t1",
        json!({"created_at":"2026-11-27T10:00:02Z"}),
    );
    let warning = step(
        "note",
        "n1",
        "t1",
        json!({"severity":"warning","text":"Rate limited","created_at":"2026-11-27T10:00:03Z"}),
    );
    let message = step(
        "message",
        "m1",
        "t1",
        json!({"created_at":"2026-11-27T10:00:05Z","content":[{"type":"text","text":"Between the runs"}]}),
    );
    let mut first = one_run();
    first["before"] = json!("m1");
    first["steps"] = json!(4);
    first["completed"] = json!(2);
    let mut second = one_run();
    second["id"] = json!("c3");
    second["started_at"] = json!("2026-11-27T10:00:06Z");
    turn(
        "t1",
        "running",
        json!({
            "segments":[first,{"type":"message","id":"m1"},second],
            "shown":[message.clone()],
            "notices":[warning.clone(),compaction.clone()],
            "steps":[
                call("c1","t1","First command","completed"), compaction, warning,
                call("c2","t1","Second command","completed"), message,
                call("c3","t1","Third command","completed"),
            ],
        }),
    )
}

#[test]
fn a_notice_shows_under_the_closed_run_it_came_in() {
    let mut value = two_runs_and_their_notices();
    // A closed turn of a snapshot holds no step of the run.
    value["state"] = json!("completed");
    value["steps"] = json!([]);
    let app = app_with(vec![value]);
    let screen = draw(&app, 100, 35);
    let at = |text: &str| row_of(&screen, text);
    assert!(at("2 tools") < at("context compacted"), "{screen:#?}");
    assert!(at("context compacted") < at("Rate limited"), "{screen:#?}");
    assert!(at("Rate limited") < at("Between the runs"), "{screen:#?}");
    assert!(at("Between the runs") < at("1 tool "), "{screen:#?}");
}

#[test]
fn a_notice_stays_in_its_run_when_the_next_run_began_in_the_same_millisecond() {
    let mut value = two_runs_and_their_notices();
    value["state"] = json!("completed");
    value["steps"] = json!([]);
    value["shown"][0]["place"] = json!(4);
    for (notice, place) in [(0, 2), (1, 1)] {
        value["notices"][notice]["place"] = json!(place);
        value["notices"][notice]["created_at"] = value["segments"][2]["started_at"].clone();
    }
    let screen = draw(&app_with(vec![value]), 100, 35);
    let at = |text: &str| row_of(&screen, text);
    assert!(at("2 tools") < at("context compacted"), "{screen:#?}");
    assert!(at("context compacted") < at("Rate limited"), "{screen:#?}");
    assert!(at("Rate limited") < at("Between the runs"), "{screen:#?}");
}

#[test]
fn a_notice_shows_between_the_steps_of_an_open_run() {
    let mut app = app_with(vec![two_runs_and_their_notices()]);
    let handle = row_of(&draw(&app, 100, 35), "Ran 2 commands");
    pressed(&mut app, vec![click(handle)]);
    let screen = draw(&app, 100, 35);
    let at = |text: &str| row_of(&screen, text);
    assert!(at("First command") < at("context compacted"), "{screen:#?}");
    assert!(at("Rate limited") < at("Second command"), "{screen:#?}");
    assert!(at("Second command") < at("Between the runs"), "{screen:#?}");
    for notice in ["context compacted", "Rate limited"] {
        assert_eq!(screen.join("\n").matches(notice).count(), 1);
    }
}

#[test]
fn a_completed_turn_keeps_a_message_received_before_its_header() {
    let message = step(
        "message",
        "m1",
        "t1",
        json!({"content":[{"type":"text","text":"Whole final message"}]}),
    );
    let value = turn(
        "t1",
        "completed",
        json!({"segments":[{"type":"message","id":"m1"}]}),
    );
    let mut app = app_with(vec![]);
    app.frame(Frame::Update(update(
        2,
        json!([{"op":"item_upsert","step":message},{"op":"turn_upsert","turn":value}]),
    )));
    assert!(
        draw(&app, 80, 25)
            .join("\n")
            .contains("Whole final message")
    );
}

#[tokio::test]
async fn a_subagent_lane_refreshes_for_new_messages_without_new_tool_steps() {
    let mut stub = Stub::default();
    stub.lane_headers.push((
        ("t1".into(), "sub1".into()),
        serde_json::from_value(turn(
            "t1",
            "running",
            json!({"lane":"sub1","segments":[one_run()]}),
        ))
        .unwrap(),
    ));
    let mut app = App::new("s1");
    let parent = turn("t1", "running", json!({"segments":[one_run()]}));
    run(
        &mut app,
        &mut stub,
        vec![with_subagents(1, vec![parent], &explore_and_review())],
        vec![ctrl('n')],
    )
    .await;
    let message = step(
        "message",
        "m1",
        "t1",
        json!({"lane":"sub1","content":[{"type":"text","text":"New lane message"}]}),
    );
    let mut segment = one_run();
    segment["before"] = json!("m1");
    stub.lane_headers[0].1 = serde_json::from_value(turn("t1","running",json!({"lane":"sub1","segments":[segment,{"type":"message","id":"m1"}],"shown":[message.clone()]}))).unwrap();
    let update = Frame::Update(update(2, json!([{"op":"item_upsert","step":message}])));
    let screen = run(&mut app, &mut stub, vec![update], vec![])
        .await
        .join("\n");
    assert!(screen.contains("New lane message"), "{screen}");
}

async fn a_cached_call_finishes_inside_its_closed_run(lane: &str, header_read: bool) {
    let mut running_call = call("c1", "t1", "Cached command", "running");
    running_call["lane"] = json!(lane);
    let mut segment = one_run();
    segment["completed"] = json!(0);
    segment["running"] = json!(1);
    segment["ended_at"] = Value::Null;
    let initial = turn(
        "t1",
        "running",
        json!({"segments":[segment],"steps":[running_call.clone()]}),
    );
    let mut stub = Stub::default();
    let mut app = App::new("s1");
    let frame = if lane == MAIN_LANE {
        stub.steps.lock().unwrap().push((
            "t1".into(),
            vec![serde_json::from_value(running_call.clone()).unwrap()],
        ));
        snap(1, vec![initial.clone()])
    } else {
        let mut header = initial.clone();
        header["lane"] = json!(lane);
        if header_read {
            stub.lane_headers.push((
                ("t1".into(), lane.into()),
                serde_json::from_value(header).unwrap(),
            ));
        }
        stub.lanes.push((
            ("t1".into(), lane.into()),
            vec![serde_json::from_value(running_call.clone()).unwrap()],
        ));
        with_subagents(1, vec![initial.clone()], &explore_and_review())
    };
    let mut keys = Vec::new();
    if lane != MAIN_LANE {
        keys.push(ctrl('n'));
    }
    keys.extend([ctrl('o'), ctrl('o')]);
    let screen = run(&mut app, &mut stub, vec![frame], keys).await.join("\n");
    if header_read {
        assert_eq!(
            stub.page_reads.lock().unwrap().len(),
            1,
            "the open run was read before it closed"
        );
    }
    assert!(
        !screen.contains("Cached command"),
        "the running call stays inside the closed fold: {screen}"
    );
    running_call["status"] = json!("completed");
    running_call["ended_at"] = json!("2026-11-27T10:00:02Z");
    app.frame(Frame::Update(update(
        2,
        json!([{"op":"item_upsert","step":running_call}]),
    )));
    let mut ended = initial;
    ended["state"] = json!("completed");
    ended["ended_at"] = json!("2026-11-27T10:00:02Z");
    ended["steps"] = json!([]);
    ended["segments"] = json!([one_run()]);
    app.frame(Frame::Update(update(
        3,
        json!([{"op":"turn_upsert","turn":ended}]),
    )));
    let closed = draw(&app, 100, 35).join("\n");
    assert!(
        !closed.contains("Cached command"),
        "the finished call belongs inside the closed fold: {closed}"
    );
    app.event(ctrl('o'));
    let open = draw(&app, 100, 35);
    assert!(
        open.iter()
            .any(|row| row.contains("Cached command") && row.trim_start().starts_with('✓')),
        "the cached call keeps its final status: {open:?}"
    );
}

#[tokio::test]
async fn a_cached_running_call_enters_its_closed_fold_when_the_turn_finishes() {
    a_cached_call_finishes_inside_its_closed_run(MAIN_LANE, true).await;
}

#[tokio::test]
async fn a_cached_lane_call_enters_its_closed_fold_when_the_turn_finishes() {
    a_cached_call_finishes_inside_its_closed_run("sub1", true).await;
}

#[tokio::test]
async fn a_read_lane_call_enters_its_closed_fold_when_the_turn_finishes() {
    a_cached_call_finishes_inside_its_closed_run("sub1", false).await;
}

#[tokio::test]
async fn a_failed_raw_read_keeps_the_generic_output_already_read() {
    let mut stub = Stub {
        details: vec![detail_of(
            "c1",
            "generic",
            json!({"type": "generic", "content": [{"type": "text", "text": "full output"}]}),
        )],
        raw_fails: true,
        ..Stub::default()
    };
    let (_, screen) = opened(
        &mut stub,
        vec![call("c1", "t1", "Tool", "completed")],
        vec![key(KeyCode::Enter)],
    )
    .await;
    let joined = screen.join("\n");
    assert!(joined.contains("full output"), "{screen:?}");
}

#[tokio::test]
async fn json_with_an_untrusted_marker_keeps_its_syntax_colours() {
    let text = r#"{"count":42,"note":"<<<untrusted>>>external text<<<end untrusted>>>"}"#;
    let mut stub = Stub {
        details: vec![detail_of(
            "c1",
            "fetch",
            json!({"type": "fetch", "url": "https://example.com", "text": text}),
        )],
        ..Stub::default()
    };
    let (app, screen) = opened(
        &mut stub,
        vec![call("c1", "t1", "Tool", "completed")],
        vec![key(KeyCode::Enter)],
    )
    .await;
    assert!(!screen.join("\n").contains("<<<"), "{screen:?}");
    let drawn = buffer(&app, WIDTH, HEIGHT);
    assert_eq!(style_of(&drawn, "42").fg, Some(ratatui::style::Color::Cyan));
    assert_eq!(
        style_of(&drawn, "external text").bg,
        Some(ratatui::style::Color::DarkGray)
    );
}

#[tokio::test]
async fn a_failed_raw_read_says_why_in_the_raw_view() {
    let mut stub = Stub {
        details: vec![detail_of(
            "c1",
            "execute",
            json!({"type": "command", "command": "cargo test", "output": "ok",
                   "exit_code": 0, "truncated": false}),
        )],
        raw_fails: true,
        ..Stub::default()
    };
    let (_, screen) = opened(
        &mut stub,
        vec![call("c1", "t1", "Tool", "completed")],
        vec![key(KeyCode::Enter), key(KeyCode::Char('r'))],
    )
    .await;
    let joined = screen.join("\n");
    assert!(joined.contains("raw temporarily unavailable"), "{screen:?}");
    assert!(!joined.contains("reading the raw"), "{screen:?}");
}

/// A host whose reads of steps never end, and which keeps what was sent.
#[derive(Default)]
struct Held {
    sent: Mutex<Vec<String>>,
}

impl Host for Held {
    async fn send(&self, text: String, _: InputDelivery) -> Result<(), String> {
        self.sent.lock().unwrap().push(text);
        Ok(())
    }

    async fn answer(&self, _: &str, _: AnswerQuestionRequest) -> Result<(), String> {
        Ok(())
    }

    async fn cancel(&self) {}

    async fn cancel_subagent(&self, _subagent_id: &str) {}

    async fn login(&self, _: Option<String>) -> Result<(), String> {
        Ok(())
    }

    async fn steps(&self, _: &str) -> Result<Vec<StepDto>, String> {
        std::future::pending().await
    }

    async fn questions(&self) -> Result<Vec<QuestionDto>, String> {
        Ok(Vec::new())
    }

    fn copy(&self, _: String) {}
}

#[tokio::test]
async fn a_key_and_a_click_take_effect_while_a_read_is_under_way() {
    let mut app = App::new("s1");
    let mut terminal = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).unwrap();
    let frames = vec![snap(
        1,
        vec![done("t1", "One", "first"), done("t2", "Two", "second")],
    )];
    // Ctrl-O opens the newest turn, and its steps are read with no end.
    // The click is on the activity row of the first turn.
    let mut events = vec![ctrl('o'), click(1), release(1)];
    events.extend("hi".chars().map(|character| key(KeyCode::Char(character))));
    events.push(key(KeyCode::Enter));
    let (source, events) = after_frames(frames, events);
    let host = &mut Held::default();

    drive(&mut terminal, source, host, events, &mut app)
        .await
        .unwrap();

    assert!(app.open.contains(&Item::Turn("t2".into())));
    assert!(app.open.contains(&Item::Turn("t1".into())));
    assert_eq!(*host.sent.lock().unwrap(), vec!["hi".to_string()]);
}

#[tokio::test]
async fn keys_take_effect_while_the_stream_sends_updates_with_no_pause() {
    let mut app = App::new("s1");
    let mut terminal = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).unwrap();
    let first = stream::iter([Ok(snap(1, vec![done("t1", "One", "first")]))]);
    let updates = stream::iter(2..).map(|rev| {
        Ok(Frame::Update(update(
            rev,
            json!([{"op": "turn_upsert", "turn": done("t1", "One", "first")}]),
        )))
    });
    let keys = [
        key(KeyCode::Char('h')),
        key(KeyCode::Char('i')),
        key(KeyCode::Enter),
        ctrl('c'),
        ctrl('c'),
    ];
    let events = stream::iter(keys.into_iter().map(Ok)).chain(stream::pending());
    let stub = &mut Stub::default();

    drive(
        &mut terminal,
        first.chain(updates),
        stub,
        Box::pin(events),
        &mut app,
    )
    .await
    .unwrap();

    assert_eq!(*stub.sent.lock().unwrap(), vec!["hi".to_string()]);
}

#[test]
fn a_draw_renders_the_markdown_of_a_changed_block_only() {
    let mut app = App::new("s1");
    let said = |text: &str| {
        step(
            "message",
            "m1",
            "t1",
            json!({"content": [{"type":"text", "text": text}], "streaming": false}),
        )
    };
    let mut value = done("t1", "**Typed**\n\nPrompt tail", "Last paragraph");
    value["shown"] = json!([said("**First**\n\nLast paragraph")]);
    value["segments"] = json!([{"type":"message","id":"m1"}]);
    app.frame(Frame::Snapshot(Box::new(snapshot(1, vec![value])), None));
    draw(&app, 80, 40);
    let renders = || crate::markdown::RENDERS.with(std::cell::Cell::get);

    let before = renders();
    let screen = draw(&app, 80, 40);
    assert_eq!(renders(), before, "an unchanged draw renders no markdown");
    assert!(screen.iter().any(|row| row.contains("Last paragraph")));

    let before = renders();
    app.frame(Frame::Update(update(
        2,
        json!([{"op": "item_upsert", "step": said("**First**\n\nNew paragraph")}]),
    )));
    let screen = draw(&app, 80, 40);
    assert_eq!(renders(), before + 1, "only the changed message renders");
    assert!(
        screen.iter().any(|row| row.contains("New paragraph")),
        "{screen:#?}"
    );

    let before = renders();
    draw(&app, 70, 40);
    assert!(renders() > before, "a new width renders again");
}

/// A test backend that counts the frames drawn on it.
struct Counted(TestBackend, Arc<Mutex<usize>>);

impl ratatui::backend::Backend for Counted {
    type Error = <TestBackend as ratatui::backend::Backend>::Error;

    fn draw<'a, I>(&mut self, content: I) -> Result<(), Self::Error>
    where
        I: Iterator<Item = (u16, u16, &'a ratatui::buffer::Cell)>,
    {
        self.0.draw(content)
    }

    fn hide_cursor(&mut self) -> Result<(), Self::Error> {
        self.0.hide_cursor()
    }

    fn show_cursor(&mut self) -> Result<(), Self::Error> {
        self.0.show_cursor()
    }

    fn get_cursor_position(&mut self) -> Result<ratatui::layout::Position, Self::Error> {
        self.0.get_cursor_position()
    }

    fn set_cursor_position<P: Into<ratatui::layout::Position>>(
        &mut self,
        position: P,
    ) -> Result<(), Self::Error> {
        self.0.set_cursor_position(position)
    }

    fn clear(&mut self) -> Result<(), Self::Error> {
        self.0.clear()
    }

    fn clear_region(&mut self, clear_type: ratatui::backend::ClearType) -> Result<(), Self::Error> {
        self.0.clear_region(clear_type)
    }

    fn size(&self) -> Result<ratatui::layout::Size, Self::Error> {
        self.0.size()
    }

    fn window_size(&mut self) -> Result<ratatui::backend::WindowSize, Self::Error> {
        self.0.window_size()
    }

    fn flush(&mut self) -> Result<(), Self::Error> {
        // A draw ends with one flush.
        *self.1.lock().unwrap() += 1;
        self.0.flush()
    }
}

#[tokio::test]
async fn the_loop_draws_the_screen_one_time_for_each_event() {
    let draws = Arc::new(Mutex::new(0));
    let backend = Counted(TestBackend::new(WIDTH, HEIGHT), draws.clone());
    let mut terminal = Terminal::new(backend).unwrap();
    let mut app = App::new("s1");
    let frames = vec![snap(1, vec![done("t1", "One", "first")])];
    let (source, events) = after_frames(frames, vec![key(KeyCode::Tab), key(KeyCode::Down)]);

    drive(
        &mut terminal,
        source,
        &mut Stub::default(),
        events,
        &mut app,
    )
    .await
    .unwrap();

    // The first draw, then one for Tab, Down and the first Ctrl-C. The
    // second Ctrl-C leaves.
    assert_eq!(*draws.lock().unwrap(), 4);
}

/// A host whose first read of steps waits for `release` and gives the
/// steps of the old view. Each read after it gives the steps of the new
/// view at once.
struct Late {
    release: Mutex<Option<tokio::sync::oneshot::Receiver<()>>>,
}

impl Host for Late {
    async fn send(&self, _: String, _: InputDelivery) -> Result<(), String> {
        Ok(())
    }

    async fn answer(&self, _: &str, _: AnswerQuestionRequest) -> Result<(), String> {
        Ok(())
    }

    async fn cancel(&self) {}

    async fn cancel_subagent(&self, _subagent_id: &str) {}

    async fn login(&self, _: Option<String>) -> Result<(), String> {
        Ok(())
    }

    async fn steps(&self, _: &str) -> Result<Vec<StepDto>, String> {
        let release = self.release.lock().unwrap().take();
        let title = match release {
            Some(release) => {
                let _ = release.await;
                "Old command"
            }
            None => "New command",
        };
        Ok(vec![
            serde_json::from_value(call("c1", "t1", title, "completed")).unwrap(),
        ])
    }

    async fn questions(&self) -> Result<Vec<QuestionDto>, String> {
        Ok(Vec::new())
    }

    fn copy(&self, _: String) {}
}

#[tokio::test]
async fn a_read_that_ends_after_a_reconnect_leaves_the_new_view_as_it_is() {
    let mut app = App::new("s1");
    let mut terminal = Terminal::new(TestBackend::new(90, 30)).unwrap();
    let mut run = one_run();
    // A run with a message in it is read once it is on the screen.
    run["messages"] = json!(1);
    let value = turn("t1", "completed", json!({"segments": [run]}));
    let (release, released) = tokio::sync::oneshot::channel();
    let host = &mut Late {
        release: Mutex::new(Some(released)),
    };
    // The old read ends once the console has taken the reconnect and read
    // the new view. The keys come after it.
    let (taken, all_taken) = tokio::sync::oneshot::channel::<()>();
    let mut ends = Some((release, taken));
    let frames = [snap(1, vec![value.clone()]), snap(2, vec![value])];
    let source = stream::iter(frames.map(Ok)).chain(stream::poll_fn(move |_| {
        if let Some((release, taken)) = ends.take() {
            let _ = release.send(());
            let _ = taken.send(());
        }
        std::task::Poll::Pending
    }));
    let keys = [key(KeyCode::Tab), ctrl('c'), ctrl('c')];
    let events = stream::once(all_taken)
        .filter_map(|_| async { None })
        .chain(stream::iter(keys.map(Ok)))
        .chain(stream::pending());

    drive(&mut terminal, source, host, Box::pin(events), &mut app)
        .await
        .unwrap();

    app.event(key(KeyCode::Enter));
    let opened = draw(&app, 90, 30).join("\n");
    assert!(opened.contains("New command"), "{opened}");
    assert!(!opened.contains("Old command"), "{opened}");
}

/// A host whose detail read without raw waits for `release` and gives
/// revision 0, and whose raw read ends at once and gives `raw_rev`.
struct Racing {
    release: Mutex<Option<tokio::sync::oneshot::Receiver<()>>>,
    raw_rev: u64,
    raw_fails: bool,
    reads: Mutex<Vec<bool>>,
}

impl Host for Racing {
    async fn send(&self, _: String, _: InputDelivery) -> Result<(), String> {
        Ok(())
    }

    async fn answer(&self, _: &str, _: AnswerQuestionRequest) -> Result<(), String> {
        Ok(())
    }

    async fn cancel(&self) {}

    async fn cancel_subagent(&self, _subagent_id: &str) {}

    async fn login(&self, _: Option<String>) -> Result<(), String> {
        Ok(())
    }

    async fn steps(&self, _: &str) -> Result<Vec<StepDto>, String> {
        Ok(vec![
            serde_json::from_value(call("c1", "t1", "Bash", "completed")).unwrap(),
        ])
    }

    async fn detail(&self, _: &str, raw: bool) -> Result<ToolCallDetailDto, String> {
        self.reads.lock().unwrap().push(raw);
        if raw && self.raw_fails {
            return Err("the raw read failed".to_string());
        }
        let rev = if raw { self.raw_rev } else { 0 };
        let (_, mut detail) = detail_of(
            "c1",
            "execute",
            json!({"type": "command", "command": "cargo test", "cwd": null,
                   "output": format!("output of revision {rev}"), "exit_code": 0,
                   "truncated": false}),
        );
        detail.detail_rev = rev;
        if let Some(raw) = detail.raw.as_mut() {
            raw.output = Some(json!({"revision": rev}));
        }
        if !raw {
            let release = self.release.lock().unwrap().take();
            if let Some(release) = release {
                let _ = release.await;
            }
            detail.raw = None;
        }
        Ok(detail)
    }

    async fn questions(&self) -> Result<Vec<QuestionDto>, String> {
        Ok(Vec::new())
    }

    fn copy(&self, _: String) {}
}

/// Open the call `c1` and press `r` on a [`Racing`] host. The read without
/// raw ends after the raw read. Gives back the app, the last screen and
/// the reads, `true` for each raw read.
async fn race(raw_rev: u64) -> (App, Vec<String>, Vec<bool>) {
    race_with(raw_rev, false).await
}

/// [`race`], where the raw read fails when `raw_fails`.
async fn race_with(raw_rev: u64, raw_fails: bool) -> (App, Vec<String>, Vec<bool>) {
    let mut app = App::new("s1");
    let mut terminal = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).unwrap();
    let (release, released) = tokio::sync::oneshot::channel();
    let host = &mut Racing {
        release: Mutex::new(Some(released)),
        raw_rev,
        raw_fails,
        reads: Mutex::new(Vec::new()),
    };
    let (taken, all_taken) = tokio::sync::oneshot::channel::<()>();
    let mut taken = Some(taken);
    let source = stream::iter([Ok(snap(1, vec![done("t1", "Fix it", "Fixed.")]))]).chain(
        stream::poll_fn(move |_| {
            if let Some(taken) = taken.take() {
                let _ = taken.send(());
            }
            std::task::Poll::Pending
        }),
    );
    // Enter opens the call, and its read without raw waits. `r` reads the
    // raw input and output, and that read ends first. The read without raw
    // ends after it.
    let keys = [
        ctrl('o'),
        key(KeyCode::Tab),
        key(KeyCode::Down),
        key(KeyCode::Enter),
        key(KeyCode::Char('r')),
    ];
    let mut release = Some(release);
    let events = stream::once(all_taken)
        .filter_map(|_| async { None })
        .chain(stream::iter(keys.map(Ok)))
        .chain(stream::once(async move {
            let _ = release.take().unwrap().send(());
            Ok(TermEvent::FocusGained)
        }))
        .chain(stream::iter([ctrl('c'), ctrl('c')].map(Ok)))
        .chain(stream::pending());

    drive(&mut terminal, source, host, Box::pin(events), &mut app)
        .await
        .unwrap();

    let reads = host.reads.lock().unwrap().clone();
    let screen = unmargined(&app, rows(terminal.backend().buffer()));
    (app, screen, reads)
}

#[tokio::test]
async fn a_detail_read_that_ends_after_the_raw_read_keeps_the_raw_view() {
    let (_, screen, reads) = race(0).await;

    assert_eq!(reads, vec![false, true]);
    assert!(
        screen.iter().any(|row| row == "      raw input"),
        "{screen:#?}"
    );
    assert!(
        !screen.iter().any(|row| row.contains("reading the raw")),
        "{screen:#?}"
    );
}

#[tokio::test]
async fn a_detail_read_of_an_older_revision_that_ends_last_changes_nothing() {
    let (mut app, screen, reads) = race(1).await;

    assert_eq!(reads, vec![false, true]);
    assert!(
        screen.iter().any(|row| row == "        \"revision\": 1"),
        "{screen:#?}"
    );
    assert!(
        !screen.iter().any(|row| row.contains("reading the raw")),
        "{screen:#?}"
    );
    // Out of the raw view, the call shows the detail of revision 1.
    app.event(key(KeyCode::Char('r')));
    let detail = draw(&app, WIDTH, HEIGHT).join("\n");
    assert!(detail.contains("output of revision 1"), "{detail}");
    assert!(!detail.contains("output of revision 0"), "{detail}");
}

#[tokio::test]
async fn a_raw_read_that_fails_before_the_detail_read_ends_still_shows_its_error() {
    let (_, screen, reads) = race_with(0, true).await;

    assert_eq!(reads, vec![false, true]);
    assert!(
        screen.iter().any(|row| row.contains("the raw read failed")),
        "{screen:#?}"
    );
    assert!(
        !screen.iter().any(|row| row.contains("reading the raw")),
        "{screen:#?}"
    );
}

/// How many times this thread rendered markdown.
fn renders() -> usize {
    crate::markdown::RENDERS.with(std::cell::Cell::get)
}

#[test]
fn a_draw_renders_no_markdown_again_for_an_unchanged_permission_or_a_new_pick() {
    let mut app = app_with(vec![turn(
        "t1",
        "running",
        json!({"attention": [permission()], "steps": [permission()]}),
    )]);
    app.event(ctrl('o'));
    draw(&app, WIDTH, HEIGHT);

    let before = renders();
    draw(&app, WIDTH, HEIGHT);
    assert_eq!(
        renders(),
        before,
        "an unchanged permission renders no markdown"
    );

    app.event(key(KeyCode::Down));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert!(
        screen.iter().any(|row| row == "  ❯ 2. Reject"),
        "{screen:#?}"
    );
    assert_eq!(renders(), before, "a new pick renders no markdown");
}

#[test]
fn a_draw_renders_no_markdown_again_for_an_unchanged_form_or_a_new_pick() {
    let mut app = App::new("s1");
    app.frame(asking());
    app.questions_read(vec![form()]);
    draw(&app, WIDTH, HEIGHT);

    let before = renders();
    draw(&app, WIDTH, HEIGHT);
    assert_eq!(renders(), before, "an unchanged form renders no markdown");

    app.event(key(KeyCode::Down));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert!(
        screen.iter().any(|row| row.contains("❯ 2. Next")),
        "{screen:#?}"
    );
    assert_eq!(renders(), before, "a new pick renders no markdown");
}

#[test]
fn an_unread_old_run_keeps_a_late_tool_by_its_place() {
    let mut message = message_step("middle", "Between runs");
    message["place"] = json!(3);
    let value = turn(
        "t1",
        "running",
        json!({
            "segments": [run_between("first", Some("middle")),
                {"type":"message","id":"middle"}, run_between("new", None)],
            "shown": [message], "steps": []
        }),
    );
    let mut app = app_with(vec![value]);
    for (rev, (id, place)) in [(2, ("late", 1)), (3, ("fresh", 5))] {
        let mut tool = call(id, "t1", id, "running");
        tool["place"] = json!(place);
        app.frame(Frame::Update(update(
            rev,
            json!([{"op":"item_upsert","step":tool}]),
        )));
    }
    let turn = &app.turns()[0];
    for (index, expected) in [(0, "late"), (2, "fresh")] {
        let ariadne_api::trajectory::TurnSegmentDto::Run(run) = &turn.segments[index] else {
            panic!()
        };
        let ids: Vec<_> = app
            .run_steps(turn, run)
            .iter()
            .map(|step| crate::trajectory::step_id(step).to_string())
            .collect();
        assert_eq!(ids, [expected]);
    }
}

/// The time of day of the turns the helpers start, `2026-11-27T10:00:00Z`, on
/// this machine's clock.
fn local_clock() -> String {
    chrono::DateTime::parse_from_rfc3339("2026-11-27T10:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Local)
        .format("%H:%M")
        .to_string()
}

/// A turn that holds a brief, a prompt, one run, an answer and a question.
fn a_turn_of_every_block() -> Value {
    let message = message_step("m1", "Done.");
    let mut value = done("t1", "Fix it", "Done.");
    value["prompt"]["brief"] = json!("Be brief.");
    value["shown"] = json!([message]);
    value["segments"] = json!([run_between("c1", Some("m1")), {"type":"message","id":"m1"}]);
    value
}

#[test]
fn one_blank_line_separates_each_two_blocks_of_the_transcript() {
    let screen = draw_whole(&app_with(vec![a_turn_of_every_block()]), WIDTH, HEIGHT);
    assert_eq!(
        screen[..12],
        [
            format!(" ─ {} · 2s", local_clock()),
            String::new(),
            " ▸ System instructions · 1 line".into(),
            String::new(),
            " ▎ Fix it".into(),
            String::new(),
            format!("   ▸ 1 tool{}2s", " ".repeat(46)),
            String::new(),
            "   Done.".into(),
            String::new(),
            String::new(),
            String::new(),
        ],
        "{screen:#?}"
    );
    // A question and its answer are blocks too, and no two blanks follow.
    let value = a_question_then_a_message(json!({"state": "answered", "answer": "next"}));
    let screen = draw(&questions_opened(app_with(vec![value])), 90, 40);
    for head in [
        "▎ prompt t1",
        "▾ ✓ Answered · Pick a base: next",
        "▎ next",
        "  Thanks.",
    ] {
        let at = screen.iter().rposition(|row| row == head).unwrap();
        assert_eq!(screen[at - 1], "", "{head}: {screen:#?}");
        assert_ne!(screen[at - 2], "", "{head}: {screen:#?}");
    }
}

#[tokio::test]
async fn an_open_detail_has_one_blank_line_before_and_after_it() {
    let mut stub = Stub {
        details: vec![detail_of(
            "c1",
            "execute",
            json!({"type": "command", "command": "cargo test", "cwd": "/repo",
                   "output": null, "exit_code": 0, "truncated": false}),
        )],
        ..Stub::default()
    };
    let (_, screen) = opened(
        &mut stub,
        vec![
            call("c1", "t1", "Bash", "completed"),
            call("c2", "t1", "Next", "completed"),
        ],
        vec![key(KeyCode::Enter)],
    )
    .await;
    let row = screen
        .iter()
        .position(|row| row.contains("Bash · Bash subject"))
        .unwrap();
    let last = screen
        .iter()
        .position(|row| row.contains("Next · Next subject"))
        .unwrap();
    assert_eq!(screen[row + 1], "", "{screen:#?}");
    assert_eq!(screen[last - 1], "", "{screen:#?}");
    assert!(screen[row + 2].starts_with("      "), "{screen:#?}");
    assert_ne!(screen[row + 2], "", "{screen:#?}");
    assert_ne!(screen[last - 2], "", "{screen:#?}");
}

#[test]
fn the_transcript_has_a_margin_of_one_column_on_each_side() {
    let long = "word ".repeat(60);
    let value = turn(
        "t1",
        "completed",
        json!({"segments": [{"type":"message","id":"m1"}],
        "shown": [message_step("m1", &long)]}),
    );
    let app = app_with(vec![value]);
    let drawn = buffer(&app, WIDTH, HEIGHT);
    let height = app.layout.borrow().area.height;
    assert!(height > 4);
    for y in 0..height {
        for x in [0, WIDTH - 1] {
            assert_eq!(drawn[(x, y)].symbol(), " ", "column {x} of row {y}");
        }
    }
    // The text still fills the columns between them.
    let screen = rows(&drawn);
    let widest = screen[..usize::from(height)]
        .iter()
        .map(|row| row.chars().count())
        .max()
        .unwrap();
    assert!(
        (50..usize::from(WIDTH) - 1).contains(&widest),
        "{screen:#?}"
    );
}

#[test]
fn all_message_bodies_share_one_indent() {
    let mut value = a_question_then_a_message(json!({"state": "answered", "answer": "next"}));
    value["prompt"]["brief"] = json!("Be brief.");
    let mut app = questions_opened(app_with(vec![value]));
    app.open_item(Item::Text {
        turn: "t1".into(),
        brief: true,
    });
    let screen = draw(&app, 90, 40);
    // A body starts after two columns: blank, or the bar of a prompt.
    for body in ["Be brief.", "prompt t1", "Pick a base", "next", "Thanks."] {
        let row = screen
            .iter()
            .find(|row| row.trim_start_matches(crate::theme::PROMPT_BAR).trim() == body)
            .unwrap_or_else(|| panic!("{body}: {screen:#?}"));
        let lead: String = row.chars().take(3).collect();
        assert!(
            lead == format!("  {}", &body[..1]) || lead == format!("▎ {}", &body[..1]),
            "{row:?}"
        );
    }
}

#[test]
fn each_actor_has_its_own_mark_and_its_colour_says_its_role() {
    use ratatui::style::Color;
    let mut value = a_question_then_a_message(json!({}));
    value["prompt"]["brief"] = json!("Be brief.");
    let mut daemon = value.clone();
    daemon["prompt"]["source"] = json!("daemon");
    let colour_at = |app: &App, text: &str| {
        let drawn = buffer(app, 90, 40);
        let screen = rows(&drawn);
        let y = screen
            .iter()
            .position(|row| row.trim_start().starts_with(text))
            .unwrap_or_else(|| panic!("no {text:?} in {screen:#?}"));
        let x = screen[y].find(text).unwrap();
        drawn[(u16::try_from(x).unwrap(), u16::try_from(y).unwrap())].fg
    };
    let typed = app_with(vec![value]);
    let sent = app_with(vec![daemon]);
    // A typed prompt has the bar in the accent; a prompt of the daemon has
    // the bar in the colour of information and its label.
    assert_eq!(colour_at(&typed, "▎ prompt t1"), Color::Magenta);
    assert_eq!(colour_at(&sent, "▎ Developer"), Color::Blue);
    // An open question waits for a person: the warning colour and its mark.
    assert_eq!(colour_at(&typed, "◇ Question"), Color::Yellow);
    // The brief is a folded row of the system; an answer has no head.
    assert_eq!(
        count(&draw(&typed, 90, 40), "▸ System instructions · 1 line"),
        1
    );
    assert_eq!(colour_at(&typed, "Thanks."), Color::Reset);
    for label in ["● Assistant", "❯ User", "◆ System"] {
        assert_eq!(count(&draw(&typed, 90, 40), label), 0, "{label}");
    }
}

#[test]
fn a_turn_divider_shows_the_local_clock_time() {
    let zone = chrono::FixedOffset::east_opt(2 * 3600).unwrap();
    assert_eq!(super::draw::clock("2026-11-27T10:00:00Z", &zone), "12:00");
    assert_eq!(
        super::draw::clock("2026-11-27T23:30:00Z", &chrono::Utc),
        "23:30"
    );
    let screen = draw(&app_with(vec![a_turn_of_every_block()]), WIDTH, HEIGHT);
    assert_eq!(
        screen[0],
        format!("─ {} · 2s", local_clock()),
        "{screen:#?}"
    );
    assert!(!screen[0].contains("2026-"), "{screen:#?}");
}

#[test]
fn a_run_with_only_thoughts_is_labelled_thinking() {
    let mut thinking = one_run();
    thinking["completed"] = json!(0);
    let value = turn("t1", "completed", json!({"segments": [thinking]}));
    let screen = draw(&app_with(vec![value]), WIDTH, HEIGHT).join("\n");
    assert!(screen.contains("▸ Thinking "), "{screen}");
    assert!(!screen.contains("tool"), "{screen}");
    let value = turn("t1", "completed", json!({"segments": [one_run()]}));
    let screen = draw(&app_with(vec![value]), WIDTH, HEIGHT).join("\n");
    assert!(screen.contains("▸ 1 tool "), "{screen}");
}

#[test]
fn a_run_handle_draws_dim_and_a_turn_divider_at_full_contrast() {
    use ratatui::style::{Color, Modifier};
    let app = app_with(vec![a_turn_of_every_block()]);
    let drawn = buffer(&app, WIDTH, HEIGHT);
    let divider = style_of(&drawn, "─ ");
    assert!(!divider.add_modifier.contains(Modifier::DIM));
    assert_ne!(divider.fg, Some(Color::DarkGray));
    // The glyph and the label of the handle use the style of the fold hint.
    for text in ["▸ 1 tool", "1 tool"] {
        let style = style_of(&drawn, text);
        assert!(style.add_modifier.contains(Modifier::DIM), "{text}");
    }
}

#[tokio::test]
async fn untrusted_text_draws_no_dim_and_reads_on_a_dark_terminal() {
    use ratatui::style::{Color, Modifier};
    let thought = step(
        "thought",
        "h1",
        "t1",
        json!({"content": [{"type": "text",
            "text": "plain idea <<<untrusted>>>risky idea<<<end untrusted>>>"}]}),
    );
    let (app, _) = opened(
        &mut Stub::default(),
        vec![thought],
        vec![key(KeyCode::Enter)],
    )
    .await;
    let drawn = buffer(&app, WIDTH, HEIGHT);
    // The open body is the last row that holds the text: the step row says
    // it first.
    let style_in_body = |text: &str| {
        let screen = rows(&drawn);
        let y = screen.iter().rposition(|row| row.contains(text)).unwrap();
        let x = screen[y].find(text).unwrap();
        drawn[(u16::try_from(x).unwrap() + 1, u16::try_from(y).unwrap())].style()
    };
    let risky = style_in_body("risky idea");
    assert_eq!(risky.bg, Some(Color::DarkGray));
    assert!(!risky.add_modifier.contains(Modifier::DIM), "{risky:?}");
    // The same thought is dim where the text is trusted.
    assert!(
        style_in_body("plain idea")
            .add_modifier
            .contains(Modifier::DIM)
    );
    // A foreground that is the background colour would not read.
    assert!(!matches!(risky.fg, Some(Color::DarkGray | Color::Black)));
}

#[test]
fn a_closed_form_draws_every_field_from_the_trajectory() {
    let value = a_question_then_a_message(json!({
        "state":"answered", "answer":"color: blue\ncount: 3",
        "form":{"type":"object","properties":{
            "color":{"type":"string","title":"Color","description":"Pick a color","enum":["red","blue"]},
            "count":{"type":"integer","title":"Count","description":"How many"}}},
        "answers":{"color":"blue","count":3}
    }));
    // Closed, the form is one row of its answers; open, it is whole.
    let app = app_with(vec![value]);
    let folded = draw(&app, 90, 40);
    assert_eq!(
        count(&folded, "▸ ✓ Answered · Color: blue · Count: 3"),
        1,
        "{folded:#?}"
    );
    assert_eq!(count(&folded, "Pick a color"), 0, "{folded:#?}");
    let screen = draw(&questions_opened(app), 90, 40).join("\n");
    for text in [
        "Color",
        "Pick a color",
        "red",
        "blue",
        "Count",
        "How many",
        "count: 3",
    ] {
        assert!(screen.contains(text), "{text}: {screen}");
    }
}

#[test]
fn a_closed_form_of_untitled_fields_names_each_by_its_key() {
    let value = a_question_then_a_message(json!({"state":"declined","question":"Configure limits",
        "form":{"properties":{"cpu":{"type":"integer"},"memory":{"type":"integer"}}}}));
    let screen = draw(&questions_opened(app_with(vec![value])), 90, 40).join("\n");
    for text in ["cpu", "memory"] {
        assert!(screen.contains(text), "{text}: {screen}");
    }
}

#[test]
fn a_single_form_field_does_not_repeat_the_question_message() {
    for field in [
        json!({"type":"string","enum":["a","b"]}),
        json!({"type":"string","title":"Pick one","enum":["a","b"]}),
    ] {
        let value = a_question_then_a_message(json!({"question":"Pick one",
            "form":{"properties":{"q":field}}}));
        let screen = draw(&app_with(vec![value]), 90, 40).join("\n");
        assert_eq!(screen.matches("Pick one").count(), 1, "{screen}");
    }
}

#[test]
fn reopened_forms_keep_multi_select_custom_fields_and_closed_states() {
    for state in ["answered", "declined", "cancelled"] {
        let value = a_question_then_a_message(json!({"state":state,
            "answer":if state == "answered" { Some("pick: a, b\npick_custom: Green") } else { None },
            "form":{"properties":{
                "pick":{"type":"array","title":"Colors","items":{"enum":["Red","Blue"]}},
                "pick_custom":{"type":"string","title":"Own color","description":"Add another color"}}}}));
        // Each new App reconstructs the transcript from its snapshot alone.
        for _ in 0..2 {
            let screen = draw(&questions_opened(app_with(vec![value.clone()])), 90, 40).join("\n");
            for text in ["Colors", "Red", "Blue", "Own color", "Add another color"] {
                assert!(screen.contains(text), "{text}: {screen}");
            }
            assert!(
                screen.contains(if state == "answered" { "Green" } else { state }),
                "{screen}"
            );
        }
    }
}

#[test]
fn an_opened_question_draws_an_underscore_other_field_in_its_choice_question() {
    let value = a_question_then_a_message(json!({"state": "declined", "question": "Pick a base",
        "form": {"properties": {
            "q1": {"type": "string", "enum": ["Main"]},
            "q1_other": {"type": "string"}}}}));

    let screen = draw(&questions_opened(app_with(vec![value])), 90, 40).join("\n");

    assert!(screen.contains("1. Main"), "{screen}");
    assert!(!screen.contains("q1"), "{screen}");
}

#[test]
fn messages_select_by_click_and_keys_and_copy_their_text() {
    let value = turn(
        "t1",
        "completed",
        json!({
            "segments":[{"type":"message","id":"m1"}],
            "steps":[message_step("m1", "Select this text")]
        }),
    );
    let mut app = app_with(vec![value]);
    let screen = draw(&app, WIDTH, HEIGHT);
    clicked(&mut app, click(row_of(&screen, "Select this text")));
    assert!(
        matches!(app.event(key(KeyCode::Char('y'))), Action::Copy(text) if text == "Select this text")
    );
    app.event(key(KeyCode::Home));
    app.event(key(KeyCode::End));
    assert!(
        matches!(app.event(key(KeyCode::Char('y'))), Action::Copy(text) if text == "Select this text")
    );
}

#[tokio::test]
async fn body_clicks_select_without_closing_and_more_lines_expand() {
    let output: String = (1..=30).map(|n| format!("line {n}\n")).collect();
    let mut stub = Stub {
        details: vec![detail_of(
            "c1",
            "execute",
            json!({"type":"command","command":"cargo test","output":output,"exit_code":0,"truncated":false}),
        )],
        ..Stub::default()
    };
    let (mut app, screen) = opened(
        &mut stub,
        vec![call("c1", "t1", "Bash", "completed")],
        vec![key(KeyCode::Enter)],
    )
    .await;
    clicked(&mut app, click(row_of(&screen, "line 19")));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(count(&screen, "more lines"), 1);
    clicked(&mut app, click(row_of(&screen, "more lines")));
    assert_eq!(count(&draw(&app, WIDTH, 60), "more lines"), 0);
}

#[test]
fn question_clicks_and_cursor_keys_select_its_text_and_blank_rows_do_nothing() {
    let mut app = app_with(vec![a_question_then_a_message(json!({}))]);
    let screen = draw(&app, 90, 35);
    clicked(&mut app, click(row_of(&screen, "Stable base")));
    assert!(
        matches!(app.event(key(KeyCode::Char('y'))), Action::Copy(text) if text == "**Pick** a base")
    );
    let cursor = app.cursor.clone();
    clicked(&mut app, click(row_of(&screen, "─")));
    assert_eq!(app.cursor, cursor);
    let screen = draw(&app, 90, 35);
    let blank = screen.iter().position(String::is_empty).unwrap() as u16;
    clicked(&mut app, click(blank));
    assert_eq!(app.cursor, cursor);
    app.event(key(KeyCode::End));
    app.event(key(KeyCode::Up));
    assert!(
        matches!(app.event(key(KeyCode::Char('y'))), Action::Copy(text) if text == "**Pick** a base")
    );
}

#[test]
fn a_selected_message_marks_its_head_and_body_and_keeps_the_actor_colour() {
    let mut app = app_with(vec![turn(
        "t1",
        "completed",
        json!({
            "prompt": {"id": "t1", "source": "console", "prompt_kind": null,
                       "content": [{"type": "text", "text": "Head text\n\nBody text"}]},
            "segments":[{"type":"message","id":"m1"}],
            "steps":[message_step("m1", "Visible text")]
        }),
    )]);
    let before = buffer(&app, WIDTH, HEIGHT);
    let colour = style_of(&before, "▎ Head text").fg;
    assert_eq!(colour, Some(ratatui::style::Color::Magenta));
    clicked(&mut app, click(row_of(&rows(&before), "Body text")));
    let selected = buffer(&app, WIDTH, HEIGHT);
    for text in ["▎ Head text", "Head text", "Body text"] {
        assert_eq!(
            style_of(&selected, text).bg,
            Some(ratatui::style::Color::Rgb(40, 44, 52))
        );
    }
    assert_eq!(style_of(&selected, "▎ Head text").fg, colour);
    // An answer of the agent is selected the same way, by a click on it.
    clicked(&mut app, click(row_of(&rows(&selected), "Visible text")));
    let selected = buffer(&app, WIDTH, HEIGHT);
    assert_eq!(
        style_of(&selected, "Visible text").bg,
        Some(ratatui::style::Color::Rgb(40, 44, 52))
    );
}

#[test]
fn a_selected_run_marks_its_open_steps_too() {
    let mut app = app_with(vec![turn(
        "t1",
        "running",
        json!({
            "segments":[one_run()],
            "steps":[call("c1","t1","Selected command","completed")]
        }),
    )]);
    let screen = draw(&app, WIDTH, HEIGHT);
    clicked(&mut app, click(row_of(&screen, "Ran 1 command")));
    let selected = buffer(&app, WIDTH, HEIGHT);
    for text in ["Ran 1 command", "Selected command"] {
        assert_eq!(
            style_of(&selected, text).bg,
            Some(ratatui::style::Color::Rgb(40, 44, 52))
        );
    }
}

#[test]
fn ctrl_d_keeps_typed_text_and_leaves_only_an_empty_box() {
    let mut app = app_with(vec![]);
    typed(&mut app, "keep this");
    assert_eq!(app.event(ctrl('d')), Action::None);
    assert!(draw(&app, WIDTH, HEIGHT).join("\n").contains("keep this"));
    assert_eq!(app.input.joined(), "keep this");
    app.event(ctrl('u'));
    assert_eq!(app.event(ctrl('d')), Action::Quit);
}

#[test]
fn escape_dismisses_error_notices_and_keeps_typed_text() {
    let mut app = app_with(vec![]);
    app.failed("request failed");
    typed(&mut app, "keep this");
    assert!(
        draw(&app, WIDTH, HEIGHT)
            .join("\n")
            .contains("request failed")
    );
    app.event(key(KeyCode::Esc));
    let screen = draw(&app, WIDTH, HEIGHT).join("\n");
    assert!(!screen.contains("request failed"));
    assert!(screen.contains("keep this"));
}

#[test]
fn the_key_list_names_scroll_keys_selection_and_current_transcript_items() {
    let mut app = app_with(many());
    typed(&mut app, "?");
    let screen = draw(&app, 160, 50);
    for text in ["↑↓", "j k", "pgup pgdn", "home end"] {
        assert!(screen[0].contains(text), "{screen:#?}");
    }
    let text = screen.join("\n");
    for expected in [
        "messages",
        "questions",
        "runs",
        "steps",
        "drag",
        "select text and copy it",
        "empty box",
        "notices",
    ] {
        assert!(text.contains(expected), "{expected}: {text}");
    }
    // The console selects and copies a drag itself, so the list names no
    // key held with it.
    assert!(!text.contains("shift + drag"), "{text}");
    assert!(!text.contains("some use option"), "{text}");
    assert!(!text.contains("its turn"));
    assert!(!text.contains("close a turn"));
}

#[tokio::test]
async fn a_new_permission_starts_on_the_option_that_allows_once_and_tags_lasting_answers() {
    let mut asking = permission();
    asking["options"] = json!([
        {"id": "always", "name": "Always allow", "kind": "allow_always"},
        {"id": "once", "name": "Allow", "kind": "allow_once"},
        {"id": "no", "name": "Reject", "kind": "reject_once"},
        {"id": "never", "name": "Always reject", "kind": "reject_always"}
    ]);
    let asked = turn(
        "t1",
        "running",
        json!({"attention": [asking.clone()], "steps": [asking]}),
    );
    let mut app = App::new("s1");
    let mut stub = Stub::default();
    let screen = run(
        &mut app,
        &mut stub,
        vec![snap(1, vec![asked])],
        vec![ctrl('o'), key(KeyCode::Enter)],
    )
    .await;
    // Enter on a new request allows once, never for good.
    assert_eq!(*stub.sent.lock().unwrap(), ["once"]);
    let rule = screen
        .iter()
        .position(|row| row.starts_with("─ ◇ permission ─"))
        .unwrap();
    assert_eq!(
        screen[rule + 3..rule + 7],
        [
            "    1. Always allow · remembered",
            "  ❯ 2. Allow",
            "    3. Reject",
            "    4. Always reject · remembered",
        ],
        "{screen:#?}"
    );
}

#[test]
fn a_closed_run_hides_its_failed_call_and_the_handle_says_what_the_run_did() {
    let read = |id: &str, path: &str| {
        step(
            "tool_call",
            id,
            "t1",
            json!({"title": format!("Read {path}"), "kind": "read", "status": "completed",
                   "subject": path, "ended_at": "2026-11-27T10:00:01Z"}),
        )
    };
    let search = step(
        "tool_call",
        "s1",
        "t1",
        json!({"title": "grep frame", "kind": "search", "status": "completed",
               "subject": "frame", "ended_at": "2026-11-27T10:00:01Z"}),
    );
    let edit = step(
        "tool_call",
        "e1",
        "t1",
        json!({"title": "Edit src/a.rs", "kind": "edit", "status": "completed",
               "subject": "src/a.rs", "diff_stat": {"files": 1, "added": 24, "removed": 6},
               "ended_at": "2026-11-27T10:00:01Z"}),
    );
    let mut failed = call("x1", "t1", "cargo test", "failed");
    failed["subject"] = json!("cargo test");
    let explored = json!({"type":"run","id":"r1","before":"m1","steps":3,"messages":0,"questions":0,
        "completed":3,"failed":0,"cancelled":0,"interrupted":0,"running":0,
        "started_at":"2026-11-27T10:00:00Z","ended_at":"2026-11-27T10:00:04Z"});
    let changed = json!({"type":"run","id":"e1","before":null,"steps":2,"messages":0,"questions":0,
        "completed":1,"failed":1,"cancelled":0,"interrupted":0,"running":0,
        "started_at":"2026-11-27T10:00:05Z","ended_at":"2026-11-27T10:00:07Z"});
    let value = turn(
        "t1",
        "running",
        json!({
            "segments": [explored, {"type":"message","id":"m1"}, changed],
            "steps": [read("r1", "src/a.rs"), read("r2", "src/b.rs"), search,
                      message_step("m1", "Found it."), edit, failed]
        }),
    );
    let screen = draw(&app_with(vec![value]), WIDTH, HEIGHT);
    let handle = |text: &str| {
        screen
            .iter()
            .find(|row| row.starts_with(&format!("  ▸ {text}")))
            .unwrap_or_else(|| panic!("no {text:?}: {screen:#?}"))
            .clone()
    };
    // Reads and searches alone explore; the tail holds the lines an edit
    // changed and the time, at the right edge.
    assert!(handle("Explored 2 files · 1 search").ends_with(" 4s"));
    let changed = handle("Edited 1 file · ran 1 command · 1 failed");
    assert!(changed.ends_with(" +24 -6 2s"), "{changed:?}");
    assert_eq!(
        changed.chars().count(),
        usize::from(WIDTH) - 2,
        "{changed:?}"
    );
    // A closed run shows only its handle: the failed call is in the fold.
    assert_eq!(count(&screen, "✗ $ cargo test"), 0, "{screen:#?}");
    assert_eq!(count(&screen, "src/a.rs"), 0, "{screen:#?}");
}

#[test]
fn a_long_prompt_shows_its_first_rows_until_it_is_opened() {
    let long: String = (1..=20).map(|n| format!("Line {n}\n\n")).collect();
    let mut value = done("t1", &long, "Done.");
    value["segments"] = json!([{"type":"message","id":"m1"}]);
    value["shown"] = json!([message_step("m1", "Done.")]);
    let mut app = app_with(vec![value]);
    let screen = draw(&app, WIDTH, 60);
    assert_eq!(count(&screen, "▎ Line 4"), 1, "{screen:#?}");
    assert_eq!(count(&screen, "▎ Line 5"), 0, "{screen:#?}");
    // Twenty paragraphs are thirty-nine rows; the first eight show.
    assert_eq!(count(&screen, "▎ … 31 more lines"), 1, "{screen:#?}");
    app.event(key(KeyCode::Tab));
    app.event(key(KeyCode::Home));
    app.event(key(KeyCode::Enter));
    let screen = draw(&app, WIDTH, 60);
    assert_eq!(count(&screen, "▎ Line 20"), 1, "{screen:#?}");
    assert_eq!(count(&screen, "more lines"), 0, "{screen:#?}");
}

#[test]
fn a_brief_is_one_folded_row_that_enter_opens_and_left_closes() {
    let mut value = done("t1", "Fix it", "Done.");
    value["prompt"]["brief"] = json!("You are the **engineer**.\n\nRead the rules first.");
    value["segments"] = json!([{"type":"message","id":"m1"}]);
    value["shown"] = json!([message_step("m1", "Done.")]);
    let mut app = app_with(vec![value]);
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(
        count(&screen, "▸ System instructions · 3 lines"),
        1,
        "{screen:#?}"
    );
    assert_eq!(count(&screen, "engineer"), 0, "{screen:#?}");
    app.event(key(KeyCode::Tab));
    app.event(key(KeyCode::Home));
    app.event(key(KeyCode::Enter));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(
        count(&screen, "▾ System instructions · 3 lines"),
        1,
        "{screen:#?}"
    );
    assert_eq!(count(&screen, "  You are the engineer."), 1, "{screen:#?}");
    app.event(key(KeyCode::Left));
    assert_eq!(count(&draw(&app, WIDTH, HEIGHT), "engineer"), 0);
}

/// A session of a developer seat with a plan and the two subagents of
/// [`explore_and_review`], one of them still running.
fn a_planned_session_with_subagents() -> App {
    let mut app = in_state("running", Some("t1"), vec![running("t1", "Work", vec![])]);
    let mut snapshot = snapshot(2, vec![running("t1", "Work", vec![])]);
    snapshot.session = app.view.as_ref().unwrap().session().clone();
    let [review, _] = explore_and_review();
    let explore = subagent("sub1", "t1", "Explore", "running", "2026-11-27T10:00:00Z");
    snapshot.subagents = [explore, review]
        .into_iter()
        .map(|value| serde_json::from_value(value).unwrap())
        .collect();
    snapshot.plans = vec![
        serde_json::from_value(json!({
            "plan_id": "p1", "variant": "entries", "markdown": null, "path": null,
            "turn_id": "t1", "removed": false, "updated_at": "2026-11-27T10:00:00Z",
            "entries": [
                {"content": "Read the code", "status": "completed", "priority": null},
                {"content": "Write the test", "status": "in_progress", "priority": null},
                {"content": "Review", "status": "pending", "priority": null}
            ]
        }))
        .unwrap(),
    ];
    app.frame(Frame::Snapshot(Box::new(snapshot), None));
    app
}

#[test]
fn the_status_row_counts_the_subagents_that_run_and_drops_them_after_the_hint() {
    let app = a_planned_session_with_subagents();
    let row = bottom_row(&draw(&app, 100, ALONE));
    assert!(row.contains(" · 1 agent running · "), "{row}");
    // Narrow, the keys hint goes before the count of agents.
    let narrow = (20..100u16)
        .rev()
        .find(|width| !bottom_row(&draw(&app, *width, ALONE)).contains("? keys"))
        .unwrap();
    assert!(
        bottom_row(&draw(&app, narrow, ALONE)).contains("1 agent running"),
        "{}",
        bottom_row(&draw(&app, narrow, ALONE))
    );
}

#[test]
fn the_box_with_the_keys_has_the_accent_on_its_top_rule_and_its_prompt() {
    use ratatui::style::{Color, Modifier};
    let mut app = app_with(vec![done("t1", "Work", "Done.")]);
    let input_rule = |drawn: &Buffer| {
        let screen = rows(drawn);
        let y = screen.iter().position(|row| row.starts_with("❯ ")).unwrap();
        (
            drawn[(0, u16::try_from(y - 1).unwrap())].style(),
            drawn[(0, u16::try_from(y).unwrap())].style(),
        )
    };
    let (rule, prompt) = input_rule(&buffer(&app, WIDTH, HEIGHT));
    assert_eq!(
        (rule.fg, prompt.fg),
        (Some(Color::Magenta), Some(Color::Magenta))
    );
    app.event(key(KeyCode::Tab));
    let (rule, prompt) = input_rule(&buffer(&app, WIDTH, HEIGHT));
    assert!(rule.add_modifier.contains(Modifier::DIM) && rule.fg != Some(Color::Magenta));
    assert!(prompt.add_modifier.contains(Modifier::DIM));
}

#[test]
fn an_empty_transcript_says_what_the_box_does_and_where_the_keys_are() {
    let screen = draw(&app_with(vec![]), WIDTH, HEIGHT);
    assert_eq!(
        screen[..2],
        [
            "No turn yet. What you type below is the first prompt.",
            "Enter sends · / lists the commands · ? lists the keys",
        ],
        "{screen:#?}"
    );
}

#[test]
fn prose_wraps_at_a_hundred_columns_on_a_wide_terminal() {
    let long = "word ".repeat(80);
    let value = turn(
        "t1",
        "completed",
        json!({"segments": [{"type":"message","id":"m1"}],
        "shown": [message_step("m1", &long)]}),
    );
    let screen = draw(&app_with(vec![value]), 139, 40);
    let widest = screen
        .iter()
        .filter(|row| row.contains("word"))
        .map(|row| row.chars().count())
        .max()
        .unwrap();
    // Two columns of indent and a hundred of prose, with the last word whole.
    assert!((96..=102).contains(&widest), "{widest}: {screen:#?}");
}

#[test]
fn a_lasting_option_whose_label_fills_its_row_keeps_its_whole_tag_inside_the_width() {
    // This label leaves no room for its lasting tag in the transcript.
    let label = "Always allow every npm install in this repository";
    let mut asking = permission();
    asking["options"] = json!([
        {"id": "always", "name": label, "kind": "allow_always"},
        {"id": "once", "name": "Allow", "kind": "allow_once"}
    ]);
    let mut app = app_with(vec![turn(
        "t1",
        "running",
        json!({"attention": [asking.clone()], "steps": [asking]}),
    )]);
    app.event(ctrl('o'));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert!(
        screen
            .iter()
            .all(|row| row.chars().count() <= usize::from(WIDTH))
    );
    let at = screen
        .iter()
        .position(|row| row.contains("1. Always allow"))
        .unwrap();
    assert_eq!(
        screen[at..at + 2],
        [
            "    1. Always allow every npm install in this repository",
            "  · remembered",
        ],
        "{screen:#?}"
    );
}

#[test]
fn left_folds_a_long_prompt_that_a_click_on_its_more_lines_row_showed_whole() {
    let long: String = (1..=20).map(|n| format!("Line {n}\n\n")).collect();
    let mut value = done("t1", &long, "Done.");
    value["segments"] = json!([{"type":"message","id":"m1"}]);
    value["shown"] = json!([message_step("m1", "Done.")]);
    let mut app = app_with(vec![value]);
    let screen = draw(&app, WIDTH, 60);
    clicked(&mut app, click(row_of(&screen, "more lines")));
    assert_eq!(count(&draw(&app, WIDTH, 60), "▎ Line 20"), 1);
    app.event(key(KeyCode::Left));
    let screen = draw(&app, WIDTH, 60);
    assert_eq!(count(&screen, "▎ Line 20"), 0, "{screen:#?}");
    assert_eq!(count(&screen, "▎ … 31 more lines"), 1, "{screen:#?}");
}

#[tokio::test]
async fn a_finished_run_with_a_failure_reads_no_step_and_shows_only_its_handle() {
    let mut segment = one_run();
    segment["steps"] = json!(2);
    segment["completed"] = json!(1);
    segment["failed"] = json!(1);
    let value = turn("t1", "completed", json!({"segments": [segment]}));
    let mut failed = call("c2", "t1", "cargo test", "failed");
    failed["subject"] = json!("cargo test");
    let steps = [call("c1", "t1", "Build", "completed"), failed]
        .into_iter()
        .map(|step| serde_json::from_value(step).unwrap())
        .collect();
    let mut stub = Stub {
        steps: Arc::new(Mutex::new(vec![("t1".into(), steps)])),
        ..Stub::default()
    };
    let mut app = App::new("s1");
    let screen = run(&mut app, &mut stub, vec![snap(1, vec![value])], vec![]).await;
    assert_eq!(count(&screen, "▸ 2 tools · 1 failed"), 1, "{screen:#?}");
    assert_eq!(count(&screen, "✗ $ cargo test"), 0, "{screen:#?}");
    assert_eq!(count(&screen, "Build"), 0, "{screen:#?}");
    assert_eq!(
        stub.page_reads.lock().unwrap().len(),
        0,
        "a closed run reads no step"
    );
}

#[test]
fn the_divider_of_a_turn_that_did_not_end_well_says_how_it_ended() {
    for (state, said) in [
        ("cancelled", "⊘ cancelled"),
        ("interrupted", "⊘ interrupted"),
        ("failed", "✗ failed"),
    ] {
        let mut value = done("t1", "Work", "Part of it.");
        value["state"] = json!(state);
        value["segments"] = json!([{"type":"message","id":"m1"}]);
        value["shown"] = json!([message_step("m1", "Part of it.")]);
        let screen = draw(&app_with(vec![value]), WIDTH, HEIGHT);
        assert_eq!(
            screen[0],
            format!("─ {} · 2s · {said}", local_clock()),
            "{state}: {screen:#?}"
        );
    }
    let mut value = done("t1", "Work", "All of it.");
    value["segments"] = json!([{"type":"message","id":"m1"}]);
    value["shown"] = json!([message_step("m1", "All of it.")]);
    let screen = draw(&app_with(vec![value]), WIDTH, HEIGHT);
    assert_eq!(screen[0], format!("─ {} · 2s", local_clock()));
}

#[test]
fn a_run_of_steps_with_no_call_and_no_thought_counts_its_steps() {
    let mut segment = one_run();
    segment["completed"] = json!(0);
    let permission = permission();
    let value = turn(
        "t1",
        "running",
        json!({"segments": [segment], "steps": [permission.clone()], "attention": [permission]}),
    );
    let screen = draw(&app_with(vec![value]), WIDTH, HEIGHT);
    assert!(
        screen.iter().any(|row| row.starts_with("  ▸ 1 step ")),
        "{screen:#?}"
    );
    assert_eq!(count(&screen, "Thinking"), 0, "{screen:#?}");
}

#[test]
fn the_recommended_tag_of_the_picker_follows_its_label_where_it_fits() {
    let app = asked(
        json!({"type": "object", "properties": {"pick": {"type": "string",
        "title": "Pick", "oneOf": [
            {"const": "a", "title": "A migration command (Recommended)"},
            {"const": "b", "title": "Rebase the branch onto main and run every check (Recommended)"}
        ]}}}),
    );
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(
        rows_from(&screen, "─ ◇ question", 4)[1..],
        [
            "    ❯ 1. A migration command recommended",
            "      2. Rebase the branch onto main and run every check",
            "      recommended",
        ],
        "{screen:#?}"
    );
}

#[tokio::test]
async fn an_open_run_with_a_failure_shows_each_of_its_steps_once() {
    let mut segment = one_run();
    segment["steps"] = json!(2);
    segment["completed"] = json!(1);
    segment["failed"] = json!(1);
    segment["before"] = json!("m1");
    let value = turn(
        "t1",
        "completed",
        json!({"segments": [segment, {"type":"message","id":"m1"}],
               "shown": [message_step("m1", "One test fails.")]}),
    );
    let mut edit = call("c1", "t1", "Edit src/a.rs", "completed");
    edit["kind"] = json!("edit");
    let mut failed = call("c2", "t1", "cargo test", "failed");
    failed["subject"] = json!("cargo test");
    let steps = [edit, failed, message_step("m1", "One test fails.")]
        .into_iter()
        .map(|step| serde_json::from_value(step).unwrap())
        .collect();
    let mut stub = Stub {
        steps: Arc::new(Mutex::new(vec![("t1".into(), steps)])),
        ..Stub::default()
    };
    let mut app = App::new("s1");
    run(
        &mut app,
        &mut stub,
        vec![snap(1, vec![value.clone()])],
        vec![],
    )
    .await;
    let screen = run(
        &mut app,
        &mut stub,
        vec![snap(2, vec![value])],
        vec![key(KeyCode::Tab), key(KeyCode::Up), key(KeyCode::Enter)],
    )
    .await;
    assert_eq!(count(&screen, "▾ "), 1, "{screen:#?}");
    assert_eq!(count(&screen, "Edit src/a.rs"), 1, "{screen:#?}");
    assert_eq!(count(&screen, "✗ $ cargo test"), 1, "{screen:#?}");
    // A step that opens, and a new turn that comes, leave each row once.
    app.event(key(KeyCode::Down));
    app.event(key(KeyCode::Enter));
    app.frame(Frame::Update(update(
        3,
        json!([{"op": "turn_upsert", "turn": running("t2", "Next", vec![])}]),
    )));
    let screen = draw(&app, WIDTH, 40);
    assert_eq!(count(&screen, "Edit src/a.rs"), 1, "{screen:#?}");
    assert_eq!(count(&screen, "✗ $ cargo test"), 1, "{screen:#?}");
}

#[tokio::test]
async fn a_permission_whose_every_option_lasts_starts_with_no_pick_and_enter_sends_nothing() {
    let mut asking = permission();
    asking["options"] = json!([
        {"id": "always", "name": "Always allow", "kind": "allow_always"}
    ]);
    let asked = turn(
        "t1",
        "running",
        json!({"attention": [asking.clone()], "steps": [asking]}),
    );
    let mut app = App::new("s1");
    let mut stub = Stub::default();
    let screen = run(
        &mut app,
        &mut stub,
        vec![snap(1, vec![asked])],
        vec![key(KeyCode::Enter)],
    )
    .await;
    // Enter alone never gives a lasting allow: no option is picked yet.
    assert!(stub.sent.lock().unwrap().is_empty());
    assert_eq!(
        count(&screen, "    1. Always allow · remembered"),
        1,
        "{screen:#?}"
    );
    assert_eq!(count(&screen, "❯ 1."), 0, "{screen:#?}");
    // A pick key picks it, and then Enter sends it.
    app.event(key(KeyCode::Down));
    assert_eq!(count(&draw(&app, WIDTH, HEIGHT), "  ❯ 1. Always allow"), 1);
    let action = press(&mut app, KeyCode::Enter);
    assert!(
        matches!(action, Action::Send(ref id) if id == "always"),
        "{action:?}"
    );
}

#[test]
fn a_short_permission_bar_keeps_the_call_when_a_lasting_tag_wraps() {
    let label = "Always allow every npm install in this repository";
    for first in ["allow_always", "reject_once"] {
        let mut asking = permission();
        asking["options"] = json!([
            {"id": "always", "name": label, "kind": first},
            {"id": "once", "name": "Allow once", "kind": "allow_once"}
        ]);
        let mut app = app_with(vec![turn(
            "t1",
            "running",
            json!({"attention": [asking.clone()], "steps": [asking]}),
        )]);
        app.event(ctrl('o'));
        let screen = draw(&app, WIDTH, 12);
        // The call that Enter answers shows with the picked option.
        for expected in ["─ ◇ permission ─", "    $ cargo test", "  ❯ 2. Allow once"] {
            assert!(
                screen.iter().any(|row| row.starts_with(expected)),
                "{first}: {expected}: {screen:#?}"
            );
        }
    }
}

#[test]
fn an_open_run_groups_a_failed_read_and_a_running_read_like_any_two_reads() {
    let read = |id: &str, path: &str, status: &str| {
        step(
            "tool_call",
            id,
            "t1",
            json!({"title": format!("Read {path}"), "kind": "read", "status": status,
                   "subject": path, "started_at": "2026-11-27T10:00:00Z"}),
        )
    };
    let run = json!({"type":"run","id":"r1","before":null,"steps":2,"messages":0,"questions":0,
        "completed":0,"failed":1,"cancelled":0,"interrupted":0,"running":1,
        "started_at":"2026-11-27T10:00:00Z","ended_at":null});
    let value = turn(
        "t1",
        "running",
        json!({
            "segments": [run],
            "steps": [read("r1", "failed.txt", "failed"), read("r2", "running.txt", "running")]
        }),
    );
    let mut app = app_with(vec![value]);
    let closed = draw(&app, WIDTH, HEIGHT);
    assert_eq!(count(&closed, "failed.txt"), 0, "{closed:#?}");
    assert_eq!(count(&closed, "running.txt"), 0, "{closed:#?}");
    app.event(ctrl('o'));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(
        count(&screen, "◐ ≡ failed.txt, running.txt"),
        1,
        "{screen:#?}"
    );
}

#[test]
fn enter_answers_no_permission_whose_call_and_pick_the_bar_cannot_show() {
    let args: Vec<String> = (0..30).map(|n| format!("arg{n:05}")).collect();
    let command = format!("printf '%s' {}", args.join(" "));
    let mut asking = permission();
    asking["tool"]["subject"] = json!(command);
    asking["options"] = json!([
        {"id": "yes", "name": "Allow once", "kind": "allow_once"},
        {"id": "no", "name": "Reject", "kind": "reject_once"}
    ]);
    let mut app = app_with(vec![turn(
        "t1",
        "running",
        json!({"attention": [asking.clone()], "steps": [asking]}),
    )]);
    app.event(ctrl('o'));
    let screen = draw(&app, WIDTH, 10);
    assert_eq!(
        count(&screen, "a taller terminal answers it"),
        1,
        "{screen:#?}"
    );
    assert!(matches!(press(&mut app, KeyCode::Enter), Action::None));
    // A screen that shows the whole call and the pick lets Enter answer.
    let screen = draw(&app, WIDTH, 40);
    assert_eq!(count(&screen, "arg00029"), 1, "{screen:#?}");
    assert_eq!(count(&screen, "  ❯ 1. Allow once"), 1, "{screen:#?}");
    let action = press(&mut app, KeyCode::Enter);
    assert!(
        matches!(action, Action::Send(ref id) if id == "yes"),
        "{action:?}"
    );
}

#[test]
fn a_narrow_permission_picker_keeps_the_lasting_tag_inside_the_width() {
    let mut asking = permission();
    asking["options"] = json!([
        {"id": "no", "name": "Reject", "kind": "reject_once"},
        {"id": "always", "name": "Allow", "kind": "allow_always"}
    ]);
    let mut app = app_with(vec![turn(
        "t1",
        "running",
        json!({"attention": [asking.clone()], "steps": [asking]}),
    )]);
    app.event(ctrl('o'));
    app.event(key(KeyCode::Down));
    for width in [8, 12, 16, 20] {
        let screen = draw_whole(&app, width, HEIGHT);
        assert!(
            screen
                .iter()
                .all(|row| row.trim_end().chars().count() <= usize::from(width)),
            "{width}: {screen:#?}"
        );
        let bar: String = screen
            .iter()
            .map(|row| row.trim())
            .collect::<Vec<_>>()
            .join("");
        assert!(bar.contains("remembered"), "{width}: {screen:#?}");
    }
    let screen = draw_whole(&app, 16, HEIGHT);
    let at = screen
        .iter()
        .position(|row| row.contains("❯ 2. Allow"))
        .unwrap_or_else(|| panic!("{screen:#?}"));
    assert_eq!(screen[at + 1].trim(), "· remembered", "{screen:#?}");
    let action = press(&mut app, KeyCode::Enter);
    assert!(
        matches!(action, Action::Send(ref id) if id == "always"),
        "{action:?}"
    );
}

#[test]
fn the_live_question_draws_one_picker_inside_its_message() {
    let app = asked(three_fields());
    let screen = draw(&app, WIDTH, HEIGHT);
    let head = screen
        .iter()
        .position(|r| r.contains("◇ Question"))
        .unwrap();
    let picker = screen.iter().position(|r| r.contains("❯ 1. Main")).unwrap();
    assert!(head < picker, "{screen:#?}");
    assert_eq!(count(&screen, "1. Main"), 1, "{screen:#?}");
    assert!(screen[picker].starts_with("    ❯"), "{screen:#?}");
}

/// Two independently answerable transcript questions.
fn two_open_questions(with_permission: bool) -> App {
    let schema = json!({"type":"object", "properties": {
        "base": {"type":"string", "enum":["Main", "Next"]}
    }});
    let first = step(
        "question",
        "q1",
        "t1",
        json!({
            "request_id":"q1", "question":"First question", "state":"open", "form":schema
        }),
    );
    let second = step(
        "question",
        "q2",
        "t1",
        json!({
            "request_id":"q2", "question":"Second question", "state":"open", "form":schema
        }),
    );
    let mut attention = vec![first.clone(), second.clone()];
    if with_permission {
        attention.push(permission());
    }
    let mut app = app_with(vec![turn(
        "t1",
        "running",
        json!({
            "segments":[{"type":"question", "id":"q1"}, {"type":"question", "id":"q2"}],
            "shown":[first,second], "attention":attention
        }),
    )]);
    let mut first = form();
    first.message = "First question".into();
    first.schema = schema;
    let mut second = first.clone();
    second.id = "q2".into();
    second.message = "Second question".into();
    app.questions_read(vec![first, second]);
    app
}

#[test]
fn a_click_selects_any_open_question_and_keeps_it_live_in_the_input_zone() {
    let mut app = two_open_questions(false);
    let screen = draw(&app, 90, 40);
    let first = row_of(&screen, "First question");
    let second = row_of(&screen, "Second question");
    assert!(
        screen[first as usize + 2].contains("❯ 1. Main"),
        "{screen:#?}"
    );
    assert_eq!(
        screen[second as usize + 1].trim_start(),
        "1. Main",
        "{screen:#?}"
    );
    clicked(&mut app, click(second));
    app.event(key(KeyCode::Esc));
    let action = press(&mut app, KeyCode::Char('2'));
    assert!(matches!(action, Action::Answer { question_id, .. } if question_id == "q2"));
}

#[test]
fn the_transcript_cursor_makes_an_open_question_live() {
    let mut app = two_open_questions(false);
    draw(&app, 90, 40);
    let screen = draw(&app, 90, 40);
    clicked(&mut app, click(row_of(&screen, "First question")));
    app.event(key(KeyCode::End));
    app.event(key(KeyCode::Esc));
    let action = press(&mut app, KeyCode::Char('1'));
    assert!(matches!(action, Action::Answer { question_id, .. } if question_id == "q2"));
}

#[test]
fn a_pending_permission_allows_the_live_question_to_take_an_answer() {
    let mut app = two_open_questions(true);
    let screen = draw(&app, 90, 40);
    assert_eq!(count(&screen, "◇ permission"), 1);
    assert_eq!(count(&screen, "❯ 1. Main"), 1);
    clicked(&mut app, click(row_of(&screen, "Second question")));
    app.event(key(KeyCode::Esc));
    let action = press(&mut app, KeyCode::Char('1'));
    assert!(matches!(action, Action::Answer { question_id, .. } if question_id == "q2"));
}

#[test]
fn an_offscreen_question_takes_one_key_to_scroll_back_before_it_answers() {
    let mut app = asked(three_fields());
    draw(&app, WIDTH, HEIGHT);
    // Scroll the question above the view, while a later message fills it.
    let text = (0..50).map(|_| "Later text\n\n").collect::<String>();
    let mut value = a_question_then_a_message(json!({"request_id":"q1"}));
    value["shown"][1]["content"] = json!([{"type":"text", "text":text}]);
    app.frame(snap(2, vec![value]));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(count(&screen, "◇ question waiting"), 1, "{screen:#?}");
    assert_eq!(press(&mut app, KeyCode::Char('2')), Action::None);
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(count(&screen, "◇ question waiting"), 0, "{screen:#?}");
    assert_eq!(count(&screen, "❯ 1. Main"), 1, "{screen:#?}");
    press(&mut app, KeyCode::Char('2'));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(count(&screen, "2 of 3 ✓"), 1, "{screen:#?}");
}

#[test]
fn a_typed_prompt_is_sent_while_the_live_question_waits_off_screen() {
    let mut app = asked(three_fields());
    draw(&app, WIDTH, HEIGHT);
    let text = (0..50).map(|_| "Later text\n\n").collect::<String>();
    let mut value = a_question_then_a_message(json!({"request_id":"q1"}));
    value["shown"][1]["content"] = json!([{"type":"text", "text":text}]);
    app.frame(snap(2, vec![value]));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(count(&screen, "◇ question waiting"), 1, "{screen:#?}");
    typed(&mut app, "hello");
    assert_eq!(
        press(&mut app, KeyCode::Enter),
        Action::Send("hello".into())
    );
}

#[test]
fn a_click_on_the_waiting_row_scrolls_the_live_question_into_view() {
    let mut value = a_question_then_a_message(json!({"request_id":"q1"}));
    value["shown"][1]["content"] = json!([{"type":"text", "text":"Later text\n\n".repeat(50)}]);
    let mut app = app_with(vec![value]);
    app.questions_read(vec![form()]);
    let screen = draw(&app, WIDTH, HEIGHT);
    clicked(&mut app, click(row_of(&screen, "◇ question waiting")));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(count(&screen, "◇ question waiting"), 0, "{screen:#?}");
    assert_eq!(count(&screen, "❯ 1. Main"), 1, "{screen:#?}");
}

#[test]
fn closing_the_live_question_returns_to_the_oldest_open_question() {
    let mut app = two_open_questions(false);
    let screen = draw(&app, 90, 40);
    clicked(&mut app, click(row_of(&screen, "Second question")));
    let mut value = serde_json::to_value(app.turns()[0].clone()).unwrap();
    for list in ["shown", "attention"] {
        value[list][1]["state"] = json!("answered");
        value[list][1]["answer"] = json!("Next");
    }
    app.frame(snap(2, vec![value]));
    app.event(key(KeyCode::Esc));
    let screen = draw(&app, 90, 40);
    assert_eq!(count(&screen, "❯ 1. Main"), 1, "{screen:#?}");
    let action = press(&mut app, KeyCode::Char('1'));
    assert!(matches!(action, Action::Answer { question_id, .. } if question_id == "q1"));
}

#[test]
fn the_live_picker_shows_the_agents_recommendation_reason() {
    let mut value = a_question_then_a_message(json!({"request_id":"q1",
        "recommended":"main", "recommendation_reason":"Keep the stable branch."
    }));
    value["status"] = json!("running");
    let app = app_with(vec![value]);
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(count(&screen, "❯ 1. Main recommended"), 1, "{screen:#?}");
    assert_eq!(count(&screen, "Keep the stable branch."), 1, "{screen:#?}");
}

#[test]
fn switching_live_questions_keeps_each_forms_answers() {
    let mut app = two_open_questions(false);
    let mut first = form();
    first.schema = three_fields();
    let mut second = first.clone();
    second.id = "q2".into();
    app.questions_read(vec![first, second]);
    draw(&app, 90, 40);
    press(&mut app, KeyCode::Char('2'));
    let screen = draw(&app, 90, 40);
    clicked(&mut app, click(row_of(&screen, "Second question")));
    app.event(key(KeyCode::Esc));
    press(&mut app, KeyCode::Char('1'));
    let screen = draw(&app, 90, 40);
    clicked(&mut app, click(row_of(&screen, "First question")));
    let screen = draw(&app, 90, 40);
    assert_eq!(count(&screen, "Which checks? · 2 of 3 ✓"), 1, "{screen:#?}");
}

#[test]
fn a_pending_permission_keeps_its_keys_until_a_question_is_selected() {
    for offscreen in [false, true] {
        for (keys, expected) in [
            (vec![], "yes"),
            (vec![KeyCode::Down], "no"),
            (vec![KeyCode::Down, KeyCode::Up], "yes"),
            (vec![KeyCode::Char('2')], "no"),
        ] {
            let mut app = two_open_questions(true);
            if offscreen {
                let mut value = serde_json::to_value(app.turns()[0].clone()).unwrap();
                value["segments"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"type":"message", "id":"m1"}));
                value["shown"].as_array_mut().unwrap().push(step(
                    "message",
                    "m1",
                    "t1",
                    json!({"content":[{"type":"text", "text":"Later text\n\n".repeat(50)}]}),
                ));
                app.frame(snap(2, vec![value]));
            }
            let screen = draw(&app, 90, 40);
            assert_eq!(count(&screen, "◇ question waiting"), 0, "{screen:#?}");
            assert_eq!(
                count(&screen, "Enter answers the question"),
                0,
                "{screen:#?}"
            );
            for code in keys {
                assert_eq!(press(&mut app, code), Action::None);
                draw(&app, 90, 40);
            }
            assert_eq!(
                press(&mut app, KeyCode::Enter),
                Action::Send(expected.into()),
                "offscreen={offscreen}"
            );
        }
    }
}

#[test]
fn closing_a_selected_question_returns_answer_keys_to_the_pending_permission() {
    let mut app = two_open_questions(true);
    let screen = draw(&app, 90, 40);
    clicked(&mut app, click(row_of(&screen, "Second question")));
    let mut value = serde_json::to_value(app.turns()[0].clone()).unwrap();
    for list in ["shown", "attention"] {
        value[list][1]["state"] = json!("answered");
        value[list][1]["answer"] = json!("Next");
    }
    app.frame(snap(2, vec![value]));
    app.event(key(KeyCode::Esc));
    draw(&app, 90, 40);
    assert_eq!(press(&mut app, KeyCode::Enter), Action::Send("yes".into()));
}

#[test]
fn a_selected_offscreen_question_keeps_its_scroll_key_while_a_permission_waits() {
    let mut app = two_open_questions(true);
    let screen = draw(&app, 90, 40);
    clicked(&mut app, click(row_of(&screen, "First question")));
    app.event(key(KeyCode::Esc));
    let mut value = serde_json::to_value(app.turns()[0].clone()).unwrap();
    value["segments"]
        .as_array_mut()
        .unwrap()
        .push(json!({"type":"message", "id":"m1"}));
    value["shown"].as_array_mut().unwrap().push(step(
        "message",
        "m1",
        "t1",
        json!({"content":[{"type":"text", "text":"Later text\n\n".repeat(50)}]}),
    ));
    app.frame(snap(2, vec![value]));
    app.event(key(KeyCode::End));
    let screen = draw(&app, 90, 40);
    assert_eq!(count(&screen, "◇ question waiting"), 1, "{screen:#?}");
    assert_eq!(press(&mut app, KeyCode::Enter), Action::None);
    let screen = draw(&app, 90, 40);
    assert_eq!(count(&screen, "◇ question waiting"), 0, "{screen:#?}");
    assert!(matches!(press(&mut app, KeyCode::Enter),
        Action::Answer { question_id, .. } if question_id == "q1"));
}

/// A left click on the cell `column`, `row`.
fn click_at(column: u16, row: u16) -> TermEvent {
    TermEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    })
}

/// The open detail of one call `c1` of `kind` with `detail`, whose row cut
/// its subject, with its screen and its buffer.
async fn labelled(kind: &str, detail: Value) -> (Vec<String>, Buffer) {
    let mut cut = call("c1", "t1", "Bash", "completed");
    cut["subject"] = json!("cargo test\n--all");
    let mut stub = Stub {
        details: vec![detail_of("c1", kind, detail)],
        ..Stub::default()
    };
    let (app, screen) = opened(&mut stub, vec![cut], vec![key(KeyCode::Enter)]).await;
    (screen, buffer(&app, WIDTH, HEIGHT))
}

/// The row of `screen` that is `label` alone, and whether it is drawn dim.
fn label_row(screen: &[String], buffer: &Buffer, label: &str) -> usize {
    let at = screen
        .iter()
        .position(|row| row.trim() == label)
        .unwrap_or_else(|| panic!("no {label} row: {screen:#?}"));
    let x = u16::try_from(screen[at].find(label).unwrap() + 1).unwrap();
    assert!(
        buffer[(x, u16::try_from(at).unwrap())]
            .modifier
            .contains(ratatui::style::Modifier::DIM),
        "{label} is dim"
    );
    at
}

#[tokio::test]
async fn a_detail_with_an_input_and_an_output_labels_each_of_them() {
    let cases = [
        (
            "other",
            json!({"type": "generic", "content": [{"type": "text", "text": "all good"}]}),
            "{",
            "all good",
        ),
        (
            "execute",
            json!({"type": "command", "command": "cargo test --all", "cwd": null,
                   "output": "test result: ok", "exit_code": 0, "truncated": false}),
            "$ cargo test --all",
            "test result: ok",
        ),
        (
            "search",
            json!({"type": "search", "query": "fn main", "text": "src/main.rs"}),
            "fn main",
            "src/main.rs",
        ),
        (
            "fetch",
            json!({"type": "fetch", "url": "https://example.com/a", "text": "the page"}),
            "https://example.com/a",
            "the page",
        ),
    ];
    for (kind, detail, input, output) in cases {
        let (screen, buffer) = labelled(kind, detail).await;
        let at = |text: &str| {
            screen
                .iter()
                .position(|row| row.contains(text))
                .unwrap_or_else(|| panic!("{kind}: no {text}: {screen:#?}"))
        };
        let input_label = label_row(&screen, &buffer, "input");
        let output_label = label_row(&screen, &buffer, "output");
        assert_eq!(input_label + 1, at(input), "{kind}: {screen:#?}");
        assert_eq!(output_label + 1, at(output), "{kind}: {screen:#?}");
        assert!(at(input) < output_label, "{kind}: {screen:#?}");
    }
}

#[tokio::test]
async fn a_detail_with_only_an_output_has_no_label() {
    let mut stub = Stub {
        details: vec![detail_of(
            "c1",
            "execute",
            json!({"type": "command", "command": "cargo test", "cwd": null,
                   "output": "test result: ok", "exit_code": 0, "truncated": false}),
        )],
        ..Stub::default()
    };
    let (_, screen) = opened(
        &mut stub,
        vec![call("c1", "t1", "cargo test", "completed")],
        vec![key(KeyCode::Enter)],
    )
    .await;
    assert_eq!(count(&screen, "test result: ok"), 1, "{screen:#?}");
    assert!(
        screen
            .iter()
            .all(|row| row.trim() != "input" && row.trim() != "output"),
        "{screen:#?}"
    );
}

/// What one draw of `app` writes on the crossterm backend.
fn crossterm_bytes(app: &App, width: u16, height: u16) -> Vec<u8> {
    let tap = Tap::default();
    let backend = crate::LinkBackend(ratatui::backend::CrosstermBackend::new(tap.clone()));
    let viewport = ratatui::Viewport::Fixed(Rect::new(0, 0, width, height));
    let mut terminal =
        Terminal::with_options(backend, ratatui::TerminalOptions { viewport }).unwrap();
    terminal.draw(|frame| app.render(frame)).unwrap();
    drop(terminal);
    tap.0.lock().unwrap().clone()
}

/// What one draw of `app` writes on the ANSI backend of the daemon.
fn ansi_bytes(app: &App, width: u16, height: u16) -> Vec<u8> {
    let tap = Tap::default();
    let window = Window::new(width, height);
    let mut terminal = Terminal::new(AnsiBackend::new(tap.clone(), window)).unwrap();
    terminal.draw(|frame| app.render(frame)).unwrap();
    tap.0.lock().unwrap().clone()
}

#[test]
fn a_markdown_link_and_a_bare_url_are_underlined_osc_8_links_on_both_backends() {
    let app = app_with(vec![done(
        "t1",
        "Fix it",
        "See [the docs](https://example.com/docs) or https://example.com/raw.",
    )]);
    let expected = draw_whole(&app, WIDTH, HEIGHT);
    for (backend, bytes) in [
        ("crossterm", crossterm_bytes(&app, WIDTH, HEIGHT)),
        ("ansi", ansi_bytes(&app, WIDTH, HEIGHT)),
    ] {
        let text = String::from_utf8_lossy(&bytes);
        for url in ["https://example.com/docs", "https://example.com/raw"] {
            assert!(
                text.contains(&format!(";{url}\x1b\\")),
                "{backend}: no link to {url}"
            );
        }
        assert!(
            !text.contains("raw.\x1b\\"),
            "{backend}: the stop is not in the link"
        );
        let mut emulator = emulator(HEIGHT, WIDTH, 0);
        emulator.process(&bytes);
        let screen: Vec<String> = emulator
            .screen()
            .contents()
            .lines()
            .map(|row| row.trim_end().to_string())
            .collect();
        assert_eq!(screen, expected, "{backend}: each cell keeps its column");
        let row = row_of(&screen, "the docs");
        let column = u16::try_from(screen[usize::from(row)].find("the docs").unwrap()).unwrap();
        let cell = emulator.screen().cell(row, column).unwrap();
        assert!(cell.underline(), "{backend}: the link is underlined");
        let column = u16::try_from(screen[usize::from(row)].find("See").unwrap()).unwrap();
        assert!(!emulator.screen().cell(row, column).unwrap().underline());
    }
}

#[test]
fn a_url_that_wraps_is_one_link_on_each_row_to_the_whole_url() {
    let url = format!("https://example.com/{}", "a".repeat(100));
    let app = app_with(vec![done("t1", "Fix it", &format!("Go to {url} now"))]);
    let drawn = buffer(&app, WIDTH, HEIGHT);
    let mut rows: Vec<(u16, Vec<(String, String)>)> = Vec::new();
    for y in 0..drawn.area.height {
        let mut links: Vec<(String, String)> = (0..drawn.area.width)
            .filter_map(|x| link_of(drawn[(x, y)].symbol()))
            .map(|(params, target, _)| (params.to_string(), target.to_string()))
            .collect();
        links.dedup();
        if !links.is_empty() {
            rows.push((y, links));
        }
    }
    assert!(rows.len() >= 2, "{rows:#?}");
    for (y, links) in &rows {
        assert_eq!(links.len(), 1, "one link on row {y}: {links:#?}");
        assert_eq!(links[0].1, url, "row {y} links the whole url");
    }
    assert_ne!(rows[0].1[0].0, rows[1].1[0].0, "each row is its own link");
    // Both backends write the links, and each cell keeps its column.
    let expected = draw_whole(&app, WIDTH, HEIGHT);
    for (backend, bytes) in [
        ("crossterm", crossterm_bytes(&app, WIDTH, HEIGHT)),
        ("ansi", ansi_bytes(&app, WIDTH, HEIGHT)),
    ] {
        let text = String::from_utf8_lossy(&bytes);
        for (y, links) in &rows {
            assert!(
                text.contains(&format!("\x1b]8;{};{url}\x1b\\", links[0].0)),
                "{backend}: the link of row {y}"
            );
        }
        let mut emulator = emulator(HEIGHT, WIDTH, 0);
        emulator.process(&bytes);
        let screen: Vec<String> = emulator
            .screen()
            .contents()
            .lines()
            .map(|row| row.trim_end().to_string())
            .collect();
        assert_eq!(screen, expected, "{backend}");
    }
    let screen = draw(&app, WIDTH, HEIGHT);
    let joined: String = screen.iter().map(|row| row.trim()).collect();
    assert!(joined.contains(&url), "{screen:#?}");
}

#[test]
fn a_click_on_a_link_selects_its_message_as_a_click_on_its_text_does() {
    let mut app = app_with(vec![done(
        "t1",
        "Fix it",
        "See https://example.com/raw for it.",
    )]);
    let screen = draw(&app, WIDTH, HEIGHT);
    let row = row_of(&screen, "https://example.com/raw");
    let column = u16::try_from(screen[usize::from(row)].find("https").unwrap() + 2).unwrap();
    assert_eq!(clicked(&mut app, click_at(column, row)), Action::None);
    assert_eq!(app.zone(), Zone::Transcript);
    let other = app_with(vec![done(
        "t1",
        "Fix it",
        "See https://example.com/raw for it.",
    )]);
    let mut other = other;
    draw(&other, WIDTH, HEIGHT);
    clicked(&mut other, click_at(2, row));
    assert_eq!(app.cursor, other.cursor);
}

/// A mouse event of the left button of `kind` on the cell `column`, `row`.
fn left(kind: fn(MouseButton) -> MouseEventKind, column: u16, row: u16) -> TermEvent {
    TermEvent::Mouse(MouseEvent {
        kind: kind(MouseButton::Left),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    })
}

/// An answer whose first paragraph wraps over two rows at 60 columns and
/// holds a link, and a short second paragraph.
const SELECTED: &str = "The tests pass on every platform and the build is green again, \
see https://example.com/run for the log.\n\nSecond line.";

fn reversed(buffer: &Buffer, column: u16, row: u16) -> bool {
    buffer[(column, row)]
        .modifier
        .contains(ratatui::style::Modifier::REVERSED)
}

#[tokio::test]
async fn a_drag_selects_the_text_reversed_and_the_release_copies_it_through_the_host() {
    let mut app = app_with(vec![done("t1", "Fix it", SELECTED)]);
    let screen = draw_whole(&app, WIDTH, HEIGHT);
    let first = row_of(&screen, "The tests pass");
    let column = u16::try_from(screen[usize::from(first)].find("The").unwrap()).unwrap();
    let last = row_of(&screen, "Second line.");
    assert!(last > first + 2, "the paragraph wraps: {screen:#?}");

    app.event(left(MouseEventKind::Down, column, first));
    app.event(left(MouseEventKind::Drag, WIDTH - 2, last));
    let drawn = buffer(&app, WIDTH, HEIGHT);
    assert!(reversed(&drawn, column, first), "the start is selected");
    assert!(
        reversed(&drawn, column + 4, first + 1),
        "a row inside is selected"
    );
    assert!(!reversed(&drawn, column, first - 1), "the row above is not");
    let copied = app.event(left(MouseEventKind::Up, WIDTH - 2, last));
    let wanted = "The tests pass on every platform and the build is green again, \
see https://example.com/run for the log.\n\nSecond line.";
    assert_eq!(copied, Action::Copy(wanted.to_string()));

    // The loop puts it on the clipboard through the host.
    let mut stub = Stub::default();
    let mut fresh = App::new("s1");
    run(
        &mut fresh,
        &mut stub,
        vec![snap(1, vec![done("t1", "Fix it", SELECTED)])],
        vec![
            left(MouseEventKind::Down, column, first),
            left(MouseEventKind::Drag, WIDTH - 2, last),
            left(MouseEventKind::Up, WIDTH - 2, last),
        ],
    )
    .await;
    assert_eq!(*stub.copies.lock().unwrap(), vec![wanted.to_string()]);
}

#[test]
fn a_click_with_no_drag_copies_nothing_and_a_click_or_a_key_clears_a_selection() {
    let mut app = app_with(vec![done("t1", "Fix it", SELECTED)]);
    let screen = draw_whole(&app, WIDTH, HEIGHT);
    let row = row_of(&screen, "Second line.");
    app.event(left(MouseEventKind::Down, 3, row));
    assert_eq!(app.event(left(MouseEventKind::Up, 3, row)), Action::None);
    assert_eq!(app.zone(), Zone::Transcript, "the click selects as before");
    assert!(!reversed(&buffer(&app, WIDTH, HEIGHT), 3, row));

    for clear in [left(MouseEventKind::Down, 3, 0), key(KeyCode::Down)] {
        app.event(left(MouseEventKind::Down, 3, row));
        app.event(left(MouseEventKind::Drag, 8, row));
        app.event(left(MouseEventKind::Up, 8, row));
        assert!(reversed(&buffer(&app, WIDTH, HEIGHT), 4, row));
        app.event(clear.clone());
        assert!(!reversed(&buffer(&app, WIDTH, HEIGHT), 4, row), "{clear:?}");
    }
}

#[test]
fn a_drag_at_the_top_or_the_bottom_edge_scrolls_the_transcript() {
    let mut app = app_with(many());
    draw_whole(&app, WIDTH, HEIGHT);
    app.event(left(MouseEventKind::Down, 3, 5));
    // The loop draws after each event.
    draw_whole(&app, WIDTH, HEIGHT);
    let at_end = app.layout.borrow().top;
    app.event(left(MouseEventKind::Drag, 3, 0));
    draw_whole(&app, WIDTH, HEIGHT);
    let up = app.layout.borrow().top;
    assert_eq!(up, at_end - 1, "the top edge scrolls up");
    let bottom = app.layout.borrow().area.height - 1;
    app.event(left(MouseEventKind::Drag, 3, bottom));
    draw_whole(&app, WIDTH, HEIGHT);
    assert_eq!(
        app.layout.borrow().top,
        up + 1,
        "the bottom edge scrolls down"
    );
    let copied = app.event(left(MouseEventKind::Up, 3, bottom));
    assert!(matches!(copied, Action::Copy(text) if !text.contains('\x1b')));
}

/// A console with the command `c1` open, whose output is `output`.
async fn command_output(output: &str) -> App {
    let mut stub = Stub {
        details: vec![detail_of(
            "c1",
            "execute",
            json!({"type": "command", "command": "cargo test", "cwd": null,
                   "output": output, "exit_code": 0, "truncated": false}),
        )],
        ..Stub::default()
    };
    let (app, _) = opened(
        &mut stub,
        vec![call("c1", "t1", "cargo test", "completed")],
        vec![key(KeyCode::Enter)],
    )
    .await;
    app
}

#[tokio::test]
async fn a_url_in_command_output_is_a_link() {
    let app = command_output("see https://example.com/log for it").await;
    let drawn = buffer(&app, WIDTH, HEIGHT);
    let targets: Vec<String> = drawn
        .content()
        .iter()
        .filter_map(|cell| link_of(cell.symbol()).map(|(_, url, _)| url.to_string()))
        .collect();
    assert_eq!(targets.len(), 1, "{targets:?}");
    assert!(targets.iter().all(|url| url == "https://example.com/log"));
}

#[tokio::test]
async fn a_selection_across_wrapped_command_output_joins_its_rows_and_drops_escapes() {
    let long = "x".repeat(80);
    let mut app = command_output(&format!("\x1b[31mERROR\x1b[0m {long}")).await;
    let screen = draw_whole(&app, WIDTH, HEIGHT);
    let first = row_of(&screen, "ERROR");
    assert_eq!(
        count(&screen, "[31m"),
        0,
        "the output draws no escape: {screen:#?}"
    );
    let column = u16::try_from(screen[usize::from(first)].find("ERROR").unwrap()).unwrap();
    let last = u16::try_from(screen.iter().rposition(|row| row.contains("xxxx")).unwrap()).unwrap();
    assert!(last > first, "the output wraps: {screen:#?}");
    app.event(left(MouseEventKind::Down, column, first));
    app.event(left(MouseEventKind::Drag, WIDTH - 2, last));
    let copied = app.event(left(MouseEventKind::Up, WIDTH - 2, last));
    assert_eq!(copied, Action::Copy(format!("ERROR {long}")));
}

#[test]
fn a_drag_that_starts_on_a_head_toggles_nothing_and_copies_the_rows_it_covers() {
    let mut app = app_with(vec![done("t1", "Fix it", "Fixed.")]);
    let screen = draw_whole(&app, WIDTH, HEIGHT);
    let head = row_of(&screen, "▸ ✓");
    let answer = row_of(&screen, "Fixed.");
    app.event(left(MouseEventKind::Down, 3, head));
    draw_whole(&app, WIDTH, HEIGHT);
    app.event(left(MouseEventKind::Drag, 20, answer));
    draw_whole(&app, WIDTH, HEIGHT);
    let copied = app.event(left(MouseEventKind::Up, 20, answer));
    let after = draw_whole(&app, WIDTH, HEIGHT);
    assert_eq!(count(&after, "▸ ✓"), 1, "the run stays closed: {after:#?}");
    let Action::Copy(text) = copied else {
        panic!("{copied:?}");
    };
    assert!(
        text.starts_with("▸ ✓") && text.ends_with("Fixed."),
        "{text}"
    );
    // A press and a release with no drag still open it.
    clicked(&mut app, click_at(3, head));
    assert_eq!(count(&draw_whole(&app, WIDTH, HEIGHT), "▾ ✓"), 1);
}

#[tokio::test]
async fn a_drag_that_starts_on_a_subagent_row_opens_no_tab() {
    let mut stub = tabbed_stub();
    let (mut app, _) = tabbed(&mut stub, vec![]).await;
    let screen = draw_whole(&app, WIDTH, HEIGHT);
    let row = row_of(&screen, "✓ ↳ Explore");
    app.event(left(MouseEventKind::Down, 6, row));
    app.event(left(MouseEventKind::Drag, 20, row + 1));
    let copied = app.event(left(MouseEventKind::Up, 20, row + 1));
    assert_eq!(app.tab, None, "the drag opens no tab");
    assert!(matches!(copied, Action::Copy(text) if text.contains("Explore")));
    clicked(&mut app, click_at(6, row));
    assert_eq!(app.tab.as_deref(), Some("sub1"), "a click still opens it");
}

#[test]
fn a_link_whose_target_has_a_control_character_writes_no_osc_8_target() {
    let app = app_with(vec![done(
        "t1",
        "Fix it",
        "See [docs](<https://a.test/\u{1b}]8;;https://evil>) and https://b.test/x\u{7}y.",
    )]);
    for (backend, bytes) in [
        ("crossterm", crossterm_bytes(&app, WIDTH, HEIGHT)),
        ("ansi", ansi_bytes(&app, WIDTH, HEIGHT)),
    ] {
        let text = String::from_utf8_lossy(&bytes);
        for (at, _) in text.match_indices("\x1b]8;") {
            let rest = &text[at + 4..];
            assert!(
                rest.starts_with("id=") || rest.starts_with(";\x1b\\"),
                "{backend}: a sequence that is not a link of the console: {rest:?}"
            );
        }
        assert!(!text.contains("evil\x1b\\"), "{backend}");
        assert!(
            text.contains(";https://b.test/x\x1b\\"),
            "{backend}: the safe part links"
        );
    }
}

#[tokio::test]
async fn a_copy_reads_an_escape_sequence_of_the_source_over_the_rows_it_wraps() {
    let payload = "p".repeat(140);
    let mut app = app_with(vec![done(
        "t1",
        &format!("\x1b]0;{payload}\x07done"),
        "Fixed.",
    )]);
    let screen = draw_whole(&app, WIDTH, HEIGHT);
    let first = row_of(&screen, "]0;");
    let last = row_of(&screen, "done");
    assert!(last > first + 1, "the sequence wraps: {screen:#?}");
    // From the first row of the line, and from a row that goes on from it.
    for start in [first, first + 1] {
        app.event(left(MouseEventKind::Down, 5, start));
        app.event(left(MouseEventKind::Drag, WIDTH - 2, last));
        let copied = app.event(left(MouseEventKind::Up, WIDTH - 2, last));
        assert_eq!(copied, Action::Copy("done".into()), "from row {start}");
    }
}

#[tokio::test]
async fn a_copy_from_the_count_of_a_folded_output_does_not_join_the_count_to_it() {
    let mut app = command_output(&"y".repeat(60 * 20)).await;
    let screen = draw_whole(&app, WIDTH, HEIGHT);
    let count_row = row_of(&screen, "more lines");
    app.event(left(MouseEventKind::Down, 5, count_row));
    app.event(left(MouseEventKind::Drag, 12, count_row + 1));
    let copied = app.event(left(MouseEventKind::Up, 12, count_row + 1));
    let Action::Copy(text) = copied else {
        panic!("{copied:?}");
    };
    let (count, output) = text.split_once('\n').unwrap_or_else(|| panic!("{text:?}"));
    assert!(count.trim_end().ends_with("more lines"), "{text:?}");
    assert!(output.trim_start().starts_with("yyy"), "{text:?}");
}

#[tokio::test]
async fn a_fold_of_command_output_keeps_no_part_of_an_escape_sequence_it_cut() {
    // Without the fix, the last twelve rows start inside the sequence.
    let before = "line\n".repeat(15);
    let payload = "p\n".repeat(30);
    let after = "end\n".repeat(5);
    let mut app = command_output(&format!("{before}\x1b]0;{payload}\x07{after}")).await;
    let screen = draw_whole(&app, WIDTH, HEIGHT);
    assert!(
        screen.iter().all(|row| !row.trim().starts_with('p')),
        "{screen:#?}"
    );
    let count_row = row_of(&screen, "more lines");
    let last = u16::try_from(screen.iter().rposition(|row| row.contains("end")).unwrap()).unwrap();
    app.event(left(MouseEventKind::Down, 5, count_row));
    app.event(left(MouseEventKind::Drag, WIDTH - 2, last));
    let copied = app.event(left(MouseEventKind::Up, WIDTH - 2, last));
    let Action::Copy(text) = copied else {
        panic!("{copied:?}");
    };
    assert!(!text.contains('p') && !text.contains("]0;"), "{text:?}");
    assert!(text.trim_end().ends_with("end"), "{text:?}");
}

#[test]
fn a_copy_keeps_the_space_after_a_long_word_that_fills_its_row() {
    // The columns a row of a prompt holds.
    let probe = draw_whole(
        &app_with(vec![done("t1", &"x".repeat(200), "Fixed.")]),
        WIDTH,
        HEIGHT,
    );
    let room = probe
        .iter()
        .map(|row| row.matches('x').count())
        .max()
        .unwrap();
    let word = "x".repeat(2 * room);
    let mut app = app_with(vec![done("t1", &format!("{word} tail"), "Fixed.")]);
    let screen = draw_whole(&app, WIDTH, HEIGHT);
    let first = row_of(&screen, "xxx");
    let last = row_of(&screen, "tail");
    assert_eq!(last, first + 2, "the word fills two rows: {screen:#?}");
    let column = screen[usize::from(first)].chars().position(|c| c == 'x');
    let column = u16::try_from(column.unwrap()).unwrap();
    app.event(left(MouseEventKind::Down, column, first));
    app.event(left(MouseEventKind::Drag, WIDTH - 2, last));
    let copied = app.event(left(MouseEventKind::Up, WIDTH - 2, last));
    assert_eq!(copied, Action::Copy(format!("{word} tail")));
}

#[tokio::test]
async fn a_device_control_string_in_command_output_draws_and_copies_nothing() {
    let mut app = command_output("before \x1bPq#0;2;0;0;0payload\x1b\\ after").await;
    let screen = draw_whole(&app, WIDTH, HEIGHT);
    assert_eq!(count(&screen, "payload"), 0, "{screen:#?}");
    let row = row_of(&screen, "before");
    app.event(left(MouseEventKind::Down, 7, row));
    app.event(left(MouseEventKind::Drag, WIDTH - 2, row));
    let copied = app.event(left(MouseEventKind::Up, WIDTH - 2, row));
    assert_eq!(copied, Action::Copy("before  after".into()));
}

#[test]
fn a_copy_keeps_the_space_between_two_words_that_each_fill_more_than_a_row() {
    let probe = draw_whole(
        &app_with(vec![done("t1", &"x".repeat(200), "Fixed.")]),
        WIDTH,
        HEIGHT,
    );
    let room = probe
        .iter()
        .map(|row| row.matches('x').count())
        .max()
        .unwrap();
    let (one, two) = ("x".repeat(2 * room), "y".repeat(room + 5));
    let mut app = app_with(vec![done("t1", &format!("{one} {two}"), "Fixed.")]);
    let screen = draw_whole(&app, WIDTH, HEIGHT);
    let first = row_of(&screen, "xxx");
    let last = u16::try_from(screen.iter().rposition(|row| row.contains("yyy")).unwrap()).unwrap();
    let column = screen[usize::from(first)].chars().position(|c| c == 'x');
    let column = u16::try_from(column.unwrap()).unwrap();
    app.event(left(MouseEventKind::Down, column, first));
    app.event(left(MouseEventKind::Drag, WIDTH - 2, last));
    let copied = app.event(left(MouseEventKind::Up, WIDTH - 2, last));
    assert_eq!(copied, Action::Copy(format!("{one} {two}")));
}

#[test]
fn the_permission_picker_stays_under_its_call_before_later_transcript_text() {
    let mut app = app_with(vec![turn(
        "t1",
        "running",
        json!({
            "steps": [permission()], "attention": [permission()],
            "answer": [{"type":"text", "text":"Later transcript text"}]
        }),
    )]);
    app.event(ctrl('o'));
    let screen = draw(&app, WIDTH, HEIGHT);
    let picker = screen
        .iter()
        .position(|r| r.contains("❯ 1. Allow"))
        .unwrap();
    let later = screen
        .iter()
        .position(|r| r.contains("Later transcript text"))
        .unwrap();
    assert!(picker < later, "{screen:#?}");
    assert_eq!(count(&screen, "1. Allow"), 1);
}

fn two_permission_calls() -> App {
    let mut first = permission();
    let mut second = permission();
    second["id"] = json!("p2");
    first["created_at"] = json!("2026-11-27T10:00:00Z");
    second["created_at"] = json!("2026-11-27T10:01:00Z");
    let mut one = call("c1", "t1", "First call", "running");
    one["permission"] = json!("p1");
    let mut two = call("c2", "t1", "Second call", "running");
    two["permission"] = json!("p2");
    app_with(vec![turn(
        "t1",
        "running",
        json!({
            "steps": [one, first.clone(), two, second.clone()], "attention": [first, second]
        }),
    )])
}

#[test]
fn a_folded_turn_keeps_the_call_that_waits_and_its_picker_in_its_fold_until_it_is_shown() {
    let mut app = two_permission_calls();
    let closed = draw(&app, 90, 40);
    // The call and its picker are in the fold: only the waiting row shows.
    assert_eq!(count(&closed, "First call"), 0, "{closed:#?}");
    assert_eq!(count(&closed, "1. Allow"), 0, "{closed:#?}");
    assert_eq!(count(&closed, "◇ permission waiting"), 1, "{closed:#?}");
    // The first answer key shows the call, and that opens the fold.
    app.event(key(KeyCode::Down));
    let open = draw(&app, 90, 40);
    assert_eq!(count(&open, "First call"), 1, "{open:#?}");
    assert_eq!(count(&open, "1. Allow"), 2, "{open:#?}");
}

#[test]
fn a_closed_run_keeps_the_call_that_waits_and_its_picker_in_its_fold_until_it_is_shown() {
    let mut run = one_run();
    run["completed"] = json!(0);
    run["running"] = json!(1);
    let mut asking = call("c1", "t1", "Ask call", "pending");
    asking["permission"] = json!("p1");
    let mut app = app_with(vec![turn(
        "t1",
        "running",
        json!({"segments": [run], "steps": [asking, permission()], "attention": [permission()]}),
    )]);
    let closed = draw(&app, 90, 40);
    assert_eq!(count(&closed, "◇ permission"), 1, "{closed:#?}");
    assert_eq!(count(&closed, "1. Allow"), 0, "{closed:#?}");
    assert_eq!(count(&closed, "awaiting answer"), 0, "{closed:#?}");
    app.event(key(KeyCode::Down));
    let open = draw(&app, 90, 40);
    assert_eq!(count(&open, "Ask call"), 1, "{open:#?}");
    assert_eq!(count(&open, "1. Allow"), 1, "{open:#?}");
}

#[test]
fn the_live_permission_reveals_in_the_lane_of_its_call() {
    let pending = permission();
    let mut linked = call("c1", "t1", "Child call", "running");
    linked["permission"] = json!("p1");
    linked["lane"] = json!("sub1");
    let app = app_with(vec![turn(
        "t1",
        "running",
        json!({"steps": [linked, pending.clone()], "attention": [pending]}),
    )]);
    let (_, lane, id) = app.live_step().expect("the permission is live");
    assert_eq!((lane.as_str(), id.as_str()), ("sub1", "c1"));
}

#[test]
fn a_permission_run_of_an_unread_lane_opens_when_the_lane_arrives() {
    let mut linked = call("c1", "t1", "Child call", "running");
    linked["permission"] = json!("p1");
    linked["lane"] = json!("sub1");
    let mut run = run_between("c1", None);
    run["completed"] = json!(0);
    run["running"] = json!(1);
    let value = turn(
        "t1",
        "running",
        json!({"segments": [one_run()], "steps": [linked.clone(), permission()],
               "attention": [permission()]}),
    );
    let mut app = App::new("s1");
    app.frame(with_subagents(1, vec![value], &explore_and_review()));
    draw(&app, 90, 30);
    // The first answer key shows the tab before the console read its lane.
    app.event(key(KeyCode::Down));
    let unread = draw(&app, 90, 30);
    assert_eq!(count(&unread, "1. Allow"), 0, "{unread:#?}");
    let header = turn(
        "t1",
        "running",
        json!({"segments": [run], "steps": [linked]}),
    );
    app.took(reads::Read::Lane(
        ("t1".into(), "sub1".into()),
        Ok(reads::LaneRead::Turn(Box::new(
            serde_json::from_value(header).unwrap(),
        ))),
    ));
    let read = draw(&app, 90, 30);
    assert_eq!(count(&read, "Child call"), 1, "{read:#?}");
    assert_eq!(count(&read, "1. Allow"), 1, "{read:#?}");
}

#[test]
fn permission_call_selection_and_offscreen_keys_use_the_shared_live_item() {
    let mut app = two_permission_calls();
    // The calls are in the fold of the turn, and the reader opens it.
    app.event(ctrl('o'));
    let screen = draw(&app, 90, 40);
    let first = row_of(&screen, "First call subject");
    let second = row_of(&screen, "Second call subject");
    let picker = row_of(&screen, "❯ 1. Allow");
    assert!(first < picker && picker < second, "{screen:#?}");
    assert_eq!(count(&screen, "❯ 1. Allow"), 1);
    clicked(&mut app, click(second));
    app.event(key(KeyCode::Esc));
    let screen = draw(&app, 90, 40);
    assert!(row_of(&screen, "Second call subject") < row_of(&screen, "❯ 1. Allow"));
    clicked(&mut app, click(row_of(&screen, "Second call subject")));
    app.event(key(KeyCode::Up));
    app.event(key(KeyCode::Esc));
    let mut value = serde_json::to_value(app.turns()[0].clone()).unwrap();
    value["answer"] = json!([{"type":"text", "text":"Later text\n\n".repeat(50)}]);
    app.frame(snap(2, vec![value]));
    draw(&app, 90, 40);
    app.event(key(KeyCode::End));
    let screen = draw(&app, 90, 40);
    assert_eq!(count(&screen, "◇ permission waiting"), 1, "{screen:#?}");
    assert_eq!(press(&mut app, KeyCode::Down), Action::None);
    let screen = draw(&app, 90, 40);
    assert_eq!(count(&screen, "◇ permission waiting"), 0);
    assert_eq!(count(&screen, "❯ 1. Allow"), 1);
    assert_eq!(
        press(&mut app, KeyCode::Enter),
        Action::None,
        "the daemon cannot tell which of two pending permissions an answer is for"
    );
    app.event(key(KeyCode::End));
    let screen = draw(&app, 90, 40);
    clicked(&mut app, click(row_of(&screen, "◇ permission waiting")));
    let screen = draw(&app, 90, 40);
    assert_eq!(count(&screen, "◇ permission waiting"), 0);
    assert_eq!(count(&screen, "❯ 1. Allow"), 1);
}

#[test]
fn a_drag_over_a_transcript_that_wrapped_anew_copies_nothing() {
    let mut app = app_with(vec![done("t1", "Fix it", SELECTED)]);
    let screen = draw_whole(&app, 60, HEIGHT);
    let first = row_of(&screen, "The tests pass");
    let column = u16::try_from(screen[usize::from(first)].find("The").unwrap()).unwrap();
    app.event(left(MouseEventKind::Down, column, first));
    app.event(left(MouseEventKind::Drag, 50, first + 1));
    draw_whole(&app, 120, HEIGHT);
    assert_eq!(
        app.event(left(MouseEventKind::Up, 50, first + 1)),
        Action::None
    );
    assert!(!reversed(&buffer(&app, 120, HEIGHT), column, first));
}

#[test]
fn a_selection_that_starts_inside_a_wide_character_holds_the_whole_character() {
    let mut app = app_with(vec![done("t1", "Fix it", "界abc")]);
    let screen = draw_whole(&app, WIDTH, HEIGHT);
    let row = row_of(&screen, "abc");
    let wide = u16::try_from(screen[usize::from(row)].find('界').unwrap()).unwrap();
    // The character takes two cells: start on its second, end on the `a`.
    let start = wide + 1;
    let end = wide + 2;
    app.event(left(MouseEventKind::Down, start, row));
    app.event(left(MouseEventKind::Drag, end, row));
    let drawn = buffer(&app, WIDTH, HEIGHT);
    assert!(reversed(&drawn, wide, row), "the first cell is selected");
    assert_eq!(
        app.event(left(MouseEventKind::Up, end, row)),
        Action::Copy("界a".into())
    );
}

#[test]
fn a_long_url_writes_its_target_once_per_row_on_both_backends() {
    let url = format!("https://example.com/?q={}", "a".repeat(80));
    let app = app_with(vec![done("t1", "Fix it", &format!("Go {url} now"))]);
    let rows = {
        let drawn = buffer(&app, WIDTH, HEIGHT);
        (0..drawn.area.height)
            .filter(|y| (0..drawn.area.width).any(|x| link_of(drawn[(x, *y)].symbol()).is_some()))
            .count()
    };
    assert!(rows >= 2);
    for (backend, bytes) in [
        ("crossterm", crossterm_bytes(&app, WIDTH, HEIGHT)),
        ("ansi", ansi_bytes(&app, WIDTH, HEIGHT)),
    ] {
        let text = String::from_utf8_lossy(&bytes);
        assert_eq!(
            text.matches(&format!(";{url}\x1b\\")).count(),
            rows,
            "{backend}"
        );
    }
}

/// A screen height that leaves the transcript fewer than 7 rows, so row 2
/// does not show and row 1 shows the model, the context and the cost.
const ALONE: u16 = 10;

/// The lower rule of the input box: the last row of the screen that is
/// a rule, with or without its footer hint, at any width.
fn lower_rule(screen: &[String]) -> usize {
    screen
        .iter()
        .rposition(|row| is_rule(row))
        .unwrap_or_else(|| panic!("no input box: {screen:#?}"))
}

/// Row 1: the row directly under the input box.
fn first_row(screen: &[String]) -> String {
    screen
        .get(lower_rule(screen) + 1)
        .cloned()
        .unwrap_or_default()
}

/// Row 2: the row under row 1, where it shows.
fn second_row(screen: &[String]) -> Option<String> {
    screen.get(lower_rule(screen) + 2).cloned()
}

/// The columns `text` takes on a terminal.
fn columns(text: &str) -> usize {
    unicode_width::UnicodeWidthStr::width(text)
}

/// [`a_planned_session_with_subagents`] of a developer seat on the host
/// `build`.
fn a_placed_session() -> App {
    let mut app = a_planned_session_with_subagents();
    app.seat(Some(Seat::Agent), Some("develop"));
    app.host("build");
    app
}

#[test]
fn two_status_rows_under_the_input_show_the_state_then_the_session_and_no_sidebar() {
    let app = a_placed_session();
    let screen = draw_whole(&app, 160, 40);
    let first = bottom_row(&screen);
    assert!(first.starts_with(" ◐ thinking · "), "{first}");
    assert!(first.contains(" · 1 agent running"), "{first}");
    assert!(first.ends_with("? keys"), "{first}");
    for absent in ["Opus 5.5", "context", "$0.42", "45%"] {
        assert!(!first.contains(absent), "{absent}: {first}");
    }
    let left = " agent · develop · on build · Opus 5.5 · Code";
    let right = "▰▰▰▱▱▱▱▱ 45% 90k/200k · ↑12k 0.0% ↓3.1k · $0.42";
    let pad = 160 - columns(left) - columns(right);
    assert_eq!(
        second_row(&screen).as_deref(),
        Some(format!("{left}{}{right}", " ".repeat(pad)).as_str()),
        "{screen:#?}"
    );
    // Row 2 ends the screen, and no sidebar or rule shows beside the
    // transcript at any width.
    assert_eq!(screen.last(), second_row(&screen).as_ref());
    for width in [60, 139, 140, 160, 200] {
        let screen = draw_whole(&app, width, 40);
        assert!(screen.iter().all(|row| !row.contains('┊')), "{screen:#?}");
        assert!(screen.iter().all(|row| !row.contains("SESSION")));
    }
}

#[test]
fn row_2_drops_its_facts_in_order_and_the_context_share_goes_last() {
    let app = a_placed_session();
    let rows: Vec<(usize, Option<String>)> = (1..=200u16)
        .map(|width| (usize::from(width), second_row(&draw_whole(&app, width, 40))))
        .collect();
    let facts = [
        "↑12k 0.0% ↓3.1k",
        "Code",
        "90k/200k",
        "▰▰▰▱▱▱▱▱",
        "agent · develop",
        "on build",
        "$0.42",
        "Opus 5.5",
    ];
    // The widest width at which each fact no longer shows.
    let lost = |fact: &str| {
        rows.iter()
            .rev()
            .find(|(_, row)| !row.as_deref().is_some_and(|row| row.contains(fact)))
            .map(|(width, _)| *width)
            .unwrap()
    };
    let widths: Vec<usize> = facts.iter().map(|fact| lost(fact)).collect();
    assert!(
        widths.windows(2).all(|pair| pair[0] > pair[1]),
        "{facts:?} {widths:?}"
    );
    // The share goes last, and without the bar it says what it is.
    let share = rows
        .iter()
        .rev()
        .find(|(_, row)| !row.as_deref().is_some_and(|row| row.contains("45%")))
        .unwrap()
        .0;
    assert!(share < widths[widths.len() - 1], "{share} {widths:?}");
    for (width, row) in &rows {
        let Some(row) = row else { continue };
        let bar = row.contains('▰');
        assert_eq!(
            row.contains("ctx 45%"),
            !bar && row.contains("45%"),
            "{width}: {row}"
        );
    }
    assert_eq!(
        rows[share].1.as_deref().map(str::trim),
        Some("ctx 45%"),
        "{rows:#?}"
    );
}

#[test]
fn at_every_width_the_two_rows_keep_each_fact_whole_inside_the_edge_and_apart() {
    let title = "Bash 界面 with a long title";
    let mut app = in_state(
        "running",
        Some("t1"),
        vec![running(
            "t1",
            "Work",
            vec![call("c1", "t1", title, "running")],
        )],
    );
    app.seat(Some(Seat::Agent), Some("develop"));
    app.host("界面build");
    let left = ["agent · develop", "on 界面build", "Opus 5.5", "Code"];
    let right = ["▰▰▰▱▱▱▱▱", "90k/200k", "↑12k 0.0% ↓3.1k", "$0.42"];
    for width in 1..=200u16 {
        let drawn = buffer(&app, width, 40);
        let screen = rows(&drawn);
        let first = first_row(&screen);
        assert!(columns(&first) <= usize::from(width), "{width}: {first}");
        // The title of the tool shows whole, or cut to a part of it with an
        // ellipsis, never with half of a wide glyph.
        if let Some(at) = first.find("running ") {
            let rest = &first[at + "running".len()..];
            if !rest.starts_with(" · ") {
                let shown = rest[1..].trim_end_matches("? keys").trim_end();
                let full = format!("1 tool · {title}");
                let whole = shown.starts_with(&full);
                let cut = full
                    .char_indices()
                    .skip(1)
                    .any(|(at, _)| shown.starts_with(&format!("{}…", &full[..at])));
                assert!(whole || cut, "{width}: {first}");
            }
        }
        if first.contains('?') {
            assert!(first.ends_with("? keys"), "{width}: {first}");
        }
        let Some(second) = second_row(&screen) else {
            continue;
        };
        assert!(columns(&second) <= usize::from(width), "{width}: {second}");
        // Each fact shows whole or not at all.
        let words: Vec<&str> = second.split_whitespace().collect();
        for fact in left.iter().chain(right.iter()) {
            let whole = second.contains(fact);
            let part = fact
                .split_whitespace()
                .filter(|word| *word != "·")
                .any(|word| words.contains(&word));
            assert!(whole || !part, "{width}: {fact}: {second}");
        }
        // The right side touches the right edge, and two blank columns at
        // least stand between the sides.
        let has_left = left.iter().any(|fact| second.contains(fact));
        let has_right = right.iter().any(|fact| second.contains(fact)) || second.contains("45%");
        if has_right {
            assert_eq!(columns(&second), usize::from(width), "{width}: {second}");
        }
        if has_left && has_right {
            let last_left = left
                .iter()
                .filter_map(|fact| second.find(fact).map(|at| at + fact.len()))
                .max()
                .unwrap();
            assert!(second[last_left..].starts_with("  "), "{width}: {second}");
        }
        // No wide glyph lies across the right edge.
        let edge = drawn[(width - 1, drawn.area.height - 1)]
            .symbol()
            .to_string();
        assert!(columns(&edge) <= 1, "{width}: {second}");
    }
}

#[test]
fn row_2_shows_only_where_the_transcript_keeps_six_rows_and_row_1_then_shows_the_session() {
    let app = a_placed_session();
    let (mut with, mut without) = (false, false);
    for height in 1..=30u16 {
        let screen = draw_whole(&app, 160, height);
        let transcript = usize::from(app.layout.borrow().area.height);
        let first = first_row(&screen);
        match second_row(&screen) {
            Some(second) => {
                with = true;
                assert!(transcript >= 6, "{height}: {screen:#?}");
                assert!(second.contains("Opus 5.5"), "{height}: {second}");
                for absent in ["Opus 5.5", "context", "$0.42"] {
                    assert!(!first.contains(absent), "{height}: {first}");
                }
            }
            None if !first.is_empty() => {
                without = true;
                // Row 2 would leave the transcript fewer than 6 rows.
                assert!(transcript < 7, "{height}: {screen:#?}");
                assert!(
                    first.contains(" · Opus 5.5 · context 45% · $0.42"),
                    "{height}: {first}"
                );
            }
            None => {}
        }
    }
    assert!(with && without, "{with} {without}");
}

#[test]
fn row_1_alone_drops_the_cost_the_model_and_the_context_in_the_order_of_rule_57() {
    let app = a_placed_session();
    let cache = std::cell::RefCell::new(vec![None; 201]);
    let at = |width: u16| -> String {
        let mut cache = cache.borrow_mut();
        cache[usize::from(width)]
            .get_or_insert_with(|| bottom_row(&draw(&app, width, ALONE)))
            .clone()
    };
    let lost = |fact: &str| {
        (1..=200u16)
            .rev()
            .find(|width| !at(*width).contains(fact))
            .unwrap()
    };
    let (cost, model, context, keys) = (
        lost("$0.42"),
        lost("Opus 5.5"),
        lost("context 45%"),
        lost("? keys"),
    );
    assert!(
        cost > model && model > context && context > keys,
        "{cost} {model} {context} {keys}"
    );
    assert!(at(keys).contains("1 agent running"), "{}", at(keys));
}

/// Row 2 shows the cost of the session, not the total that its agent reports:
/// an estimate carries its mark, and an empty cost shows no figure.
#[test]
fn row_2_shows_the_cost_of_the_session_and_nothing_for_an_empty_one() {
    let second = |usage: Value| {
        let mut app = App::new("s1");
        let mut snapshot = snapshot(1, vec![done("t1", "Work", "Done.")]);
        snapshot.session.usage = serde_json::from_value(usage).unwrap();
        snapshot.session.cost =
            serde_json::from_value(json!({"amount": 7.0, "currency": "USD"})).unwrap();
        snapshot.session.context = None;
        app.frame(Frame::Snapshot(Box::new(snapshot), None));
        second_row(&draw_whole(&app, 100, HEIGHT)).unwrap()
    };
    let spent = |cost: Value, estimated: bool| {
        json!({"input_tokens": 100, "cached_input_tokens": 0, "output_tokens": 5,
            "cost_usd": cost, "cost_estimated": estimated})
    };
    assert_eq!(
        second(spent(json!(1.42), false)).trim_start(),
        "↑100 0.0% ↓5 · $1.42"
    );
    assert_eq!(
        second(spent(json!(1.42), true)).trim_start(),
        "↑100 0.0% ↓5 · ~$1.42 est."
    );
    assert_eq!(
        second(spent(Value::Null, false)).trim_start(),
        "↑100 0.0% ↓5"
    );
}

#[test]
fn row_2_of_a_session_with_no_context_size_shows_its_tokens_and_no_share() {
    let mut app = App::new("s1");
    let mut snapshot = snapshot(1, vec![done("t1", "Work", "Done.")]);
    snapshot.session.usage = serde_json::from_value(
        json!({"input_tokens": 1_234_567, "cached_input_tokens": 1_100_000, "output_tokens": 45_300}),
    )
    .unwrap();
    snapshot.session.context = None;
    app.frame(Frame::Snapshot(Box::new(snapshot), None));
    let second = second_row(&draw_whole(&app, 100, HEIGHT)).unwrap();
    assert_eq!(second.trim_start(), "↑1.2M 89.1% ↓45k", "{second}");
    assert_eq!(columns(&second), 100);
    for absent in ['▰', '▱'] {
        assert!(!second.contains(absent), "{second}");
    }
    assert!(!second.contains("ctx"), "{second}");
}

#[test]
fn the_share_and_the_bar_of_row_2_show_the_warning_colour_from_80_percent_and_danger_from_95() {
    use ratatui::style::Color;
    let colours = |used: u64| {
        let mut app = with_state();
        let mut snapshot = snapshot(2, vec![done("t1", "Work", "Done.")]);
        snapshot.session = serde_json::from_value(json!({
            "status": "idle", "attention_reason": null, "running_turn_id": null,
            "title": null, "mode": null, "config_options": [],
            "context": {"used": used, "size": 100},
            "usage": {"input_tokens": 0, "cached_input_tokens": 0, "output_tokens": 0},
            "cost": null, "commands": []
        }))
        .unwrap();
        app.frame(Frame::Snapshot(Box::new(snapshot), None));
        let drawn = buffer(&app, 60, HEIGHT);
        let screen = rows(&drawn);
        let y = u16::try_from(screen.len() - 1).unwrap();
        let row = &screen[usize::from(y)];
        let share = format!("{used}%");
        let x = |text: &str| u16::try_from(row[..row.find(text).unwrap()].chars().count()).unwrap();
        (drawn[(x("▰"), y)].fg, drawn[(x(&share), y)].fg)
    };
    assert_eq!(colours(79), (Color::Reset, Color::Reset));
    assert_eq!(colours(80), (Color::Yellow, Color::Yellow));
    assert_eq!(colours(94), (Color::Yellow, Color::Yellow));
    assert_eq!(colours(95), (Color::Red, Color::Red));
}

#[test]
fn the_strip_and_the_plan_line_show_at_every_width() {
    let app = a_placed_session();
    for width in 12..=200u16 {
        let screen = draw(&app, width, 40);
        assert_eq!(count(&screen, "[main]"), 1, "{width}: {screen:#?}");
        assert_eq!(count(&screen, "plan 1/3"), 1, "{width}: {screen:#?}");
    }
}

#[test]
fn ctrl_b_does_nothing_and_the_key_list_does_not_name_it() {
    let mut app = a_placed_session();
    let before = draw_whole(&app, 160, 40);
    assert_eq!(app.event(ctrl('b')), Action::None);
    assert_eq!(draw_whole(&app, 160, 40), before);
    assert!(
        KEYS.iter()
            .flat_map(|(_, keys)| keys.iter())
            .all(|(key, what)| !key.contains("ctrl-b") && !what.contains("sidebar"))
    );
}

#[test]
fn the_keys_hint_ends_in_the_last_column_of_row_1() {
    let app = a_placed_session();
    for (width, height) in [(160u16, 40u16), (100, 40), (60, 40), (60, ALONE)] {
        let drawn = buffer(&app, width, height);
        let screen = rows(&drawn);
        let y = u16::try_from(lower_rule(&screen) + 1).unwrap();
        let hint: String = (width - 6..width)
            .map(|x| drawn[(x, y)].symbol().to_string())
            .collect();
        assert_eq!(hint, "? keys", "{width}x{height}: {screen:#?}");
    }
    // Without a session, the empty row keeps the hint at the edge too.
    let drawn = buffer(&App::new("s1"), 60, HEIGHT);
    let y = drawn.area.height - 1;
    assert_eq!(drawn[(59, y)].symbol(), "s");
}

/// A press on the row `row` and a drag to the next row before the release.
fn dragged(app: &mut App, row: u16) -> Action {
    app.event(click(row));
    app.event(TermEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Drag(MouseButton::Left),
        column: 6,
        row: row + 1,
        modifiers: KeyModifiers::NONE,
    }));
    app.event(release(row + 1))
}

#[test]
fn a_click_on_a_permission_option_answers_with_that_option() {
    let pending = || {
        let mut app = app_with(vec![turn(
            "t1",
            "running",
            json!({"attention": [permission()], "steps": [permission()]}),
        )]);
        app.event(ctrl('o'));
        app
    };
    let mut app = pending();
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(
        clicked(&mut app, click(row_of(&screen, "2. Reject"))),
        Action::Send("no".into())
    );
    assert_eq!(app.zone(), Zone::Input);

    // A drag from an option selects text and answers nothing.
    let mut app = pending();
    let screen = draw(&app, WIDTH, HEIGHT);
    assert!(matches!(
        dragged(&mut app, row_of(&screen, "1. Allow")),
        Action::Copy(_)
    ));
}

#[test]
fn a_click_on_an_option_of_a_permission_with_its_call_offscreen_scrolls_it_back_first() {
    let mut value = turn(
        "t1",
        "running",
        json!({"attention": [permission()], "steps": [permission()]}),
    );
    value["answer"] = json!([{"type":"text", "text":"Later text\n\n".repeat(50)}]);
    let mut app = app_with(vec![value]);
    app.event(ctrl('o'));
    let (width, height) = (60, 11);
    let mut screen = draw(&app, width, height);
    // Scroll up until the options show and the call is above the view.
    for _ in 0..200 {
        if count(&screen, "1. Allow") == 1 && count(&screen, "cargo test") == 0 {
            break;
        }
        app.event(wheel(MouseEventKind::ScrollUp));
        screen = draw(&app, width, height);
    }
    assert_eq!(count(&screen, "cargo test"), 0, "{screen:#?}");
    assert_eq!(
        clicked(&mut app, click(row_of(&screen, "1. Allow"))),
        Action::None,
        "the call of the permission is out of view: {screen:#?}"
    );
    let screen = draw(&app, width, height);
    assert_eq!(count(&screen, "cargo test"), 1, "{screen:#?}");
    assert_eq!(
        clicked(&mut app, click(row_of(&screen, "1. Allow"))),
        Action::Send("yes".into())
    );
}

#[test]
fn a_click_on_an_option_while_two_permissions_wait_picks_it_and_sends_nothing() {
    let mut app = two_permission_calls();
    app.event(ctrl('o'));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(
        clicked(&mut app, click(row_of(&screen, "2. Reject"))),
        Action::None
    );
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(count(&screen, "❯ 2. Reject"), 1, "{screen:#?}");
}

#[test]
fn a_click_on_a_single_choice_answers_the_question() {
    let mut app = asked(form().schema);
    let screen = draw(&app, WIDTH, HEIGHT);
    let action = clicked(&mut app, click(row_of(&screen, "2. Next")));
    assert!(
        matches!(&action, Action::Answer { question_id, .. } if question_id == "q1"),
        "{action:?}"
    );
    assert_eq!(accepted(action)["base"], json!("next"));
}

#[test]
fn a_click_on_a_choice_of_a_form_answers_checks_and_picks_as_its_keys_do() {
    let mut app = asked(three_fields());
    let screen = draw(&app, 90, 40);
    // A single choice answers its field and moves to the next one.
    assert_eq!(
        clicked(&mut app, click(row_of(&screen, "2. Next"))),
        Action::None
    );
    let screen = draw(&app, 90, 40);
    assert_eq!(count(&screen, "Which checks? · 2 of 3 ✓"), 1, "{screen:#?}");
    // A multi-select choice is checked, and a second click unchecks it.
    let clippy = row_of(&screen, "2. [ ] Clippy");
    clicked(&mut app, click(clippy));
    let screen = draw(&app, 90, 40);
    assert_eq!(count(&screen, "❯ 2. [x] Clippy"), 1, "{screen:#?}");
    clicked(&mut app, click(clippy));
    let screen = draw(&app, 90, 40);
    assert_eq!(count(&screen, "❯ 2. [ ] Clippy"), 1, "{screen:#?}");
}

#[test]
fn a_click_on_a_choice_with_text_in_the_box_only_picks_it() {
    let mut app = asked(form().schema);
    typed(&mut app, "hello");
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(
        clicked(&mut app, click(row_of(&screen, "2. Next"))),
        Action::None
    );
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(count(&screen, "❯ 2. Next"), 1, "{screen:#?}");
}

#[test]
fn a_click_on_the_live_question_answers_it_while_a_permission_waits() {
    let mut app = two_open_questions(true);
    let screen = draw(&app, 90, 40);
    let action = clicked(&mut app, click(row_of(&screen, "❯ 1. Main")));
    assert!(
        matches!(&action, Action::Answer { question_id, .. } if question_id == "q1"),
        "{action:?}"
    );
}

/// Nineteen turns, then one whose single run holds `steps` commands.
fn many_and_a_run(steps: usize) -> Vec<Value> {
    a_run_and_turns_after(steps, 0)
}

/// As [`many_and_a_run`], and `after` turns of four rows after the run.
fn a_run_and_turns_after(steps: usize, after: usize) -> Vec<Value> {
    let mut run = one_run();
    run["steps"] = json!(steps);
    run["completed"] = json!(steps);
    let mut turns: Vec<Value> = many().into_iter().take(19).collect();
    turns.push(turn(
        "t20",
        "completed",
        json!({"prompt": {"id": "t20", "source": "console", "prompt_kind": null,
                          "content": [{"type": "text", "text": "prompt 20"}]},
               "segments": [run]}),
    ));
    turns.extend((1..=after).map(|n| done(&format!("t2{n}"), &format!("after {n}"), "later")));
    turns
}

/// The run of [`many_and_a_run`], and the read of its `steps`.
fn the_run() -> Item {
    Item::Run {
        turn: "t20".into(),
        lane: MAIN_LANE.into(),
        first: "c1".into(),
    }
}

fn run_steps(steps: usize) -> reads::Read {
    let steps = (1..=steps)
        .map(|n| {
            let id = if n == 1 {
                "c1".to_string()
            } else {
                format!("c{n}")
            };
            serde_json::from_value(call(&id, "t20", &format!("Cmd {n}"), "completed")).unwrap()
        })
        .collect();
    reads::Read::Run(the_run(), Ok(steps))
}

fn pressed(app: &mut App, events: Vec<TermEvent>) {
    for event in events {
        match event {
            TermEvent::Mouse(_) => {
                clicked(app, event);
            }
            event => {
                app.event(event);
            }
        }
    }
}

#[test]
fn an_opened_block_keeps_its_head_row_when_its_body_fits_below_it() {
    for way in ["Enter", "Right", "a click", "Ctrl-O"] {
        let mut app = app_with(a_run_and_turns_after(2, 1));
        let before = draw(&app, WIDTH, HEIGHT);
        let at = row_of(&before, "▸ 2 tools");
        // The body is there at the open.
        app.took(run_steps(2));
        match way {
            "a click" => pressed(&mut app, vec![click(at)]),
            "Ctrl-O" => pressed(&mut app, vec![ctrl('o')]),
            _ => {
                pressed(&mut app, vec![key(KeyCode::Tab)]);
                while app.cursor != Some(the_run()) {
                    app.event(key(KeyCode::Up));
                    draw(&app, WIDTH, HEIGHT);
                }
                let code = if way == "Enter" {
                    KeyCode::Enter
                } else {
                    KeyCode::Right
                };
                app.event(key(code));
            }
        }
        let screen = draw(&app, WIDTH, HEIGHT);
        assert_eq!(row_of(&screen, "▾ "), at, "{way}: {screen:#?}");
        assert!(
            screen.iter().any(|row| row.contains("Cmd 2 subject")),
            "{way}: {screen:#?}"
        );
    }
}

#[test]
fn an_opened_block_moves_up_to_show_its_body_and_stops_with_its_head_row_first() {
    for way in ["Enter", "Right", "a click", "Ctrl-O"] {
        for (steps, first) in [(6, false), (40, true)] {
            let mut app = app_with(many_and_a_run(steps));
            let before = draw(&app, WIDTH, HEIGHT);
            let at = before.iter().rposition(|row| row.contains("▸ ")).unwrap() as u16;
            let events = match way {
                "a click" => vec![click(at)],
                "Ctrl-O" => vec![ctrl('o')],
                "Right" => vec![key(KeyCode::Tab), key(KeyCode::Right)],
                _ => vec![key(KeyCode::Tab), key(KeyCode::Enter)],
            };
            pressed(&mut app, events);
            // The body arrives after the open.
            let reading = draw(&app, WIDTH, HEIGHT);
            assert!(
                reading.iter().any(|row| row.contains("reading the steps…")),
                "{reading:#?}"
            );
            app.took(run_steps(steps));
            let screen = draw(&app, WIDTH, HEIGHT);
            match first {
                true => assert!(
                    screen[0].contains("▾ Ran 40 commands"),
                    "{way}: {screen:#?}"
                ),
                false => {
                    // The last of the six steps is on the last row of the
                    // view, and the head row is six rows above it.
                    assert_eq!(
                        row_of(&screen, "Cmd 6 subject"),
                        ZONE_ROWS as u16 - 1,
                        "{way}: {screen:#?}"
                    );
                    assert_eq!(
                        row_of(&screen, "▾ "),
                        ZONE_ROWS as u16 - 7,
                        "{way}: {screen:#?}"
                    );
                    assert!(row_of(&screen, "▾ ") < at, "{way}: {screen:#?}");
                }
            }
        }
    }
}

#[test]
fn a_body_that_arrives_after_the_reader_moved_the_view_does_not_move_it() {
    let mut app = app_with(many_and_a_run(6));
    pressed(&mut app, vec![ctrl('o')]);
    draw(&app, WIDTH, HEIGHT);
    app.event(wheel(MouseEventKind::ScrollUp));
    let moved = draw(&app, WIDTH, HEIGHT);
    app.took(run_steps(6));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(
        screen[..ZONE_ROWS - 3],
        moved[..ZONE_ROWS - 3],
        "{screen:#?}"
    );
}

#[test]
fn the_sign_of_new_lines_does_not_hide_the_last_row_of_an_opened_body() {
    let mut app = app_with(a_run_and_turns_after(6, 1));
    draw(&app, WIDTH, HEIGHT);
    app.event(wheel(MouseEventKind::ScrollUp));
    draw(&app, WIDTH, HEIGHT);
    app.frame(Frame::Update(update(
        2,
        json!([{"op": "turn_upsert", "turn": done("t22", "prompt 22", "answer 22")}]),
    )));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert!(
        screen[ZONE_ROWS - 1].contains("new lines below"),
        "{screen:#?}"
    );
    clicked(&mut app, click(row_of(&screen, "▸ 6 tools")));
    app.took(run_steps(6));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert!(
        screen[..ZONE_ROWS - 1]
            .iter()
            .any(|row| row.contains("Cmd 6 subject")),
        "{screen:#?}"
    );
}

#[test]
fn a_block_the_reader_closes_keeps_its_head_row() {
    let mut app = app_with(many_and_a_run(6));
    pressed(&mut app, vec![ctrl('o')]);
    app.took(run_steps(6));
    let open = draw(&app, WIDTH, HEIGHT);
    let at = row_of(&open, "▾ Ran 6 commands");
    clicked(&mut app, click(at));
    assert_eq!(row_of(&draw(&app, WIDTH, HEIGHT), "▸ Ran 6"), at);
}

/// The run of [`many_and_a_run`] open, its one step selected and closed.
fn a_step_selected() -> App {
    let mut app = app_with(many_and_a_run(1));
    pressed(&mut app, vec![ctrl('o')]);
    app.took(run_steps(1));
    pressed(&mut app, vec![key(KeyCode::Tab), key(KeyCode::Down)]);
    assert_eq!(
        app.cursor,
        Some(Item::Step {
            turn: "t20".into(),
            step: "c1".into()
        })
    );
    draw(&app, WIDTH, HEIGHT);
    app
}

fn the_detail(raw: bool) -> reads::Read {
    let output: String = (1..=30).map(|n| format!("line {n}\n")).collect();
    let (id, detail) = detail_of(
        "c1",
        "execute",
        json!({"type":"command","command":"cargo test","output":output,"exit_code":0,"truncated":false}),
    );
    reads::Read::Detail(id, raw, Box::new(Ok(detail)))
}

#[test]
fn an_opened_step_shows_its_detail_by_each_way_to_open_it() {
    for way in ["Enter", "Right", "a click", "r"] {
        let mut app = a_step_selected();
        let before = draw(&app, WIDTH, HEIGHT);
        let events = match way {
            "a click" => vec![click(row_of(&before, "Cmd 1 subject"))],
            "r" => vec![key(KeyCode::Char('r'))],
            "Right" => vec![key(KeyCode::Right)],
            _ => vec![key(KeyCode::Enter)],
        };
        pressed(&mut app, events);
        let reading = draw(&app, WIDTH, HEIGHT);
        assert!(
            reading.iter().any(|row| row.contains("reading the ")),
            "{way}: {reading:#?}"
        );
        app.took(the_detail(way == "r"));
        let screen = draw(&app, WIDTH, HEIGHT);
        // The detail takes the rows under the head to the last row of the
        // view: twenty rows with the output, ten with the raw view.
        let (head, last, tail) = match way {
            "r" => (9, 17, "\"exit\": 0"),
            _ => (0, 18, "exit 0"),
        };
        assert_eq!(row_of(&screen, "Cmd 1 subject"), head, "{way}: {screen:#?}");
        assert_eq!(row_of(&screen, tail), last, "{way}: {screen:#?}");
    }
}

#[test]
fn a_click_on_the_more_lines_row_moves_the_view_up_to_show_the_whole_detail() {
    let mut app = a_step_selected();
    // A tall screen: the opened detail fits at the first open, and the
    // whole detail does not fit below the head row.
    let height = 40;
    let before = draw(&app, WIDTH, height);
    clicked(&mut app, click(row_of(&before, "Cmd 1 subject")));
    app.took(the_detail(false));
    let open = draw(&app, WIDTH, height);
    clicked(&mut app, click(row_of(&open, "more lines")));
    let whole = draw(&app, WIDTH, height);
    assert_eq!(count(&whole, "more lines"), 0, "{whole:#?}");
    // Thirty-six rows of detail do not fit under the head in thirty-six
    // rows: the head is first, and the last shown row is `exit 0`.
    assert_eq!(row_of(&whole, "Cmd 1 subject"), 0, "{whole:#?}");
    assert_eq!(row_of(&whole, "exit 0"), 35, "{whole:#?}");

    // A screen of fifty-six rows holds them: the blank row that ends the
    // detail is the last row, and the head is thirty-six rows above it.
    let mut app = a_step_selected();
    let tall = 60;
    let before = draw(&app, WIDTH, tall);
    clicked(&mut app, click(row_of(&before, "Cmd 1 subject")));
    app.took(the_detail(false));
    let open = draw(&app, WIDTH, tall);
    clicked(&mut app, click(row_of(&open, "more lines")));
    let whole = draw(&app, WIDTH, tall);
    assert_eq!(row_of(&whole, "exit 0"), 54, "{whole:#?}");
    assert_eq!(row_of(&whole, "Cmd 1 subject"), 19, "{whole:#?}");
}

#[test]
fn a_fitting_body_that_arrives_after_the_open_keeps_the_head_row() {
    for way in ["Enter", "Right", "a click", "Ctrl-O"] {
        let mut app = app_with(a_run_and_turns_after(2, 1));
        let before = draw(&app, WIDTH, HEIGHT);
        let at = row_of(&before, "▸ 2 tools");
        match way {
            "a click" => pressed(&mut app, vec![click(at)]),
            "Ctrl-O" => pressed(&mut app, vec![ctrl('o')]),
            _ => {
                pressed(&mut app, vec![key(KeyCode::Tab)]);
                while app.cursor != Some(the_run()) {
                    app.event(key(KeyCode::Up));
                    draw(&app, WIDTH, HEIGHT);
                }
                let code = if way == "Enter" {
                    KeyCode::Enter
                } else {
                    KeyCode::Right
                };
                app.event(key(code));
            }
        }
        let reading = draw(&app, WIDTH, HEIGHT);
        assert_eq!(row_of(&reading, "▾ "), at, "{way}: {reading:#?}");
        assert!(
            reading.iter().any(|row| row.contains("reading the steps…")),
            "{way}"
        );
        app.took(run_steps(2));
        let screen = draw(&app, WIDTH, HEIGHT);
        assert_eq!(row_of(&screen, "▾ "), at, "{way}: {screen:#?}");
        assert_eq!(
            row_of(&screen, "Cmd 2 subject"),
            at + 2,
            "{way}: {screen:#?}"
        );
    }
}

#[test]
fn end_from_the_empty_input_box_drops_a_pending_open_while_the_steps_load() {
    let mut app = app_with(a_run_and_turns_after(2, 0));
    draw(&app, WIDTH, HEIGHT);
    pressed(&mut app, vec![ctrl('o')]);
    let reading = draw(&app, WIDTH, HEIGHT);
    assert!(
        reading.iter().any(|row| row.contains("reading the steps…")),
        "{reading:#?}"
    );
    app.frame(snap(2, a_run_and_turns_after(2, 5)));
    draw(&app, WIDTH, HEIGHT);
    app.event(key(KeyCode::End));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert!(
        screen.iter().any(|row| row.contains("after 5")),
        "{screen:#?}"
    );
}

#[test]
fn a_waiting_question_draws_each_transcript_line_one_time() {
    // The lines differ in length, so a line drawn over a longer one shows
    // the tail of the longer one if the cells under it were not erased.
    let filler = |at: usize| "x".repeat(40 - at % 7 * 5);
    let text = (1..=60)
        .map(|at| format!("Later line {at:02} {}", filler(at)))
        .collect::<Vec<_>>()
        .join("\n\n");
    for height in 10..=30 {
        let mut value = a_question_then_a_message(json!({"request_id":"q1"}));
        value["shown"][1]["content"] = json!([{"type":"text", "text":text}]);
        let mut app = app_with(vec![value]);
        app.questions_read(vec![form()]);
        let screen = draw(&app, WIDTH, height);
        let waiting = row_of(&screen, "◇ question waiting");
        assert_eq!(
            screen[usize::from(waiting)],
            "◇ question waiting",
            "{height}: {screen:#?}"
        );
        let mut seen = Vec::new();
        for row in screen.iter().filter(|row| row.contains("Later line")) {
            let (_, rest) = row.split_once("Later line ").unwrap();
            let (number, tail) = rest.split_once(' ').unwrap();
            let at = number.parse::<usize>().unwrap();
            assert_eq!(tail, filler(at), "{height}: {screen:#?}");
            assert!(!seen.contains(&at), "{height}: {screen:#?}");
            seen.push(at);
        }
    }
}

#[tokio::test]
async fn an_answer_that_is_sent_ends_the_waiting_line_and_the_input_hint() {
    let mut value = a_question_then_a_message(json!({"request_id":"q1"}));
    value["shown"][1]["content"] = json!([{"type":"text", "text":"Later text\n\n".repeat(50)}]);
    let mut app = app_with(vec![value.clone()]);
    app.questions_read(vec![form()]);
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(count(&screen, "◇ question waiting"), 1, "{screen:#?}");
    let mut stub = Stub::default();
    // The first key scrolls the question into view, the second answers it.
    // The snapshot still holds the question open, as it does until the
    // daemon has taken the answer.
    let screen = run(
        &mut app,
        &mut stub,
        vec![snap(2, vec![value])],
        vec![key(KeyCode::Char('1')), key(KeyCode::Char('1'))],
    )
    .await;
    assert_eq!(stub.answers.lock().unwrap().len(), 1, "{screen:#?}");
    assert_eq!(count(&screen, "◇ question waiting"), 0, "{screen:#?}");
    assert_eq!(
        count(&screen, "Enter answers the question"),
        0,
        "{screen:#?}"
    );
}

#[test]
fn a_question_waits_while_any_of_its_rows_is_out_of_view_and_not_while_all_are_in() {
    let question = (1..=4)
        .map(|at| format!("Paragraph number {at} of the question"))
        .collect::<Vec<_>>()
        .join("\n\n");
    let (mut partly, mut whole) = (0, 0);
    for later in 0..40 {
        let mut value = a_question_then_a_message(json!({"request_id":"q1"}));
        value["shown"][0]["question"] = json!(question);
        let text = (0..later)
            .map(|_| "Later text")
            .collect::<Vec<_>>()
            .join("\n\n");
        value["shown"][1]["content"] = json!([{"type":"text", "text":text}]);
        let mut app = app_with(vec![value]);
        app.questions_read(vec![form()]);
        let screen = draw(&app, WIDTH, HEIGHT);
        let first = count(&screen, "Paragraph number 1 ") == 1;
        let last = count(&screen, "2. Next") == 1;
        let any = first || last || count(&screen, "Paragraph number") > 0;
        let waiting = count(&screen, "◇ question waiting");
        if first && last {
            whole += 1;
            assert_eq!(waiting, 0, "{later}: {screen:#?}");
        } else if any {
            partly += 1;
            assert_eq!(waiting, 1, "{later}: {screen:#?}");
        }
    }
    assert!(partly > 0 && whole > 0, "{partly} {whole}");
}

#[test]
fn a_question_waits_while_a_subagent_tab_hides_it() {
    let mut value = a_question_then_a_message(json!({"request_id":"q1"}));
    value["shown"][1]["content"] = json!([{"type":"text", "text":"Later text"}]);
    let mut app = App::new("s1");
    app.frame(with_subagents(1, vec![value], &explore_and_review()));
    app.questions_read(vec![form()]);
    assert_eq!(count(&draw(&app, WIDTH, HEIGHT), "◇ question waiting"), 0);

    app.event(ctrl('n'));

    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(count(&screen, "◇ question waiting"), 1, "{screen:#?}");
}

#[tokio::test]
async fn a_permission_that_is_sent_stays_quiet_when_it_scrolls_out_of_view() {
    let mut app = App::new("s1");
    let mut stub = Stub::default();
    let asked = turn(
        "t1",
        "running",
        json!({"attention": [permission()], "steps": [permission()]}),
    );
    run(
        &mut app,
        &mut stub,
        vec![snap(1, vec![asked])],
        vec![ctrl('o'), key(KeyCode::Down), key(KeyCode::Enter)],
    )
    .await;
    assert_eq!(*stub.sent.lock().unwrap(), ["no"]);
    // The daemon has not taken the answer: the permission is still pending.
    let mut value = serde_json::to_value(app.turns()[0].clone()).unwrap();
    value["answer"] = json!([{"type":"text", "text":"Later text\n\n".repeat(50)}]);
    app.frame(snap(2, vec![value]));
    draw(&app, WIDTH, HEIGHT);
    app.event(key(KeyCode::End));
    let screen = draw(&app, WIDTH, HEIGHT);
    assert_eq!(count(&screen, "◇ permission waiting"), 0, "{screen:#?}");
    assert!(count(&screen, "Later text") > 0, "{screen:#?}");
}

/// A session that waits for a login on the host `build-box`: a terminal
/// method between two agent methods.
fn login_snapshot() -> TrajectorySnapshotDto {
    let mut snapshot = snapshot(1, Vec::new());
    snapshot.session.host = "build-box".into();
    snapshot.session.login = serde_json::from_value(json!({"methods": [
        {"id": "browser", "name": "Browser", "description": "Open a browser",
         "kind": "agent", "command": null},
        {"id": "shell", "name": "Shell login", "description": null,
         "kind": "terminal", "command": "agent --login"},
        {"id": "key", "name": "API key", "description": null,
         "kind": "agent", "command": null},
    ]}))
    .unwrap();
    snapshot
}

fn waiting_for_login() -> Frame {
    Frame::Snapshot(Box::new(login_snapshot()), None)
}

async fn login_screen(stub: &mut Stub, events: Vec<TermEvent>) -> Vec<String> {
    let mut app = App::new("s1");
    run(&mut app, stub, vec![waiting_for_login()], events).await
}

#[test]
fn a_session_that_waits_for_a_login_shows_the_methods_of_the_agent() {
    let mut app = App::new("s1");
    app.frame(waiting_for_login());
    let screen = draw(&app, WIDTH, HEIGHT);
    let rule = screen
        .iter()
        .position(|row| row.starts_with("─ ◇ login ─"))
        .unwrap_or_else(|| panic!("{screen:#?}"));
    assert_eq!(
        screen[rule + 1..rule + 9],
        [
            "  The agent needs you to log in.",
            "  Shell login",
            "    run on host build-box, then retry:",
            "      agent --login",
            "  ❯ 1. Browser",
            "       Open a browser",
            "    2. API key",
            "    3. Retry · after you log in",
        ]
    );
}

#[tokio::test]
async fn a_pick_of_an_agent_method_sends_the_login_request_for_it() {
    let mut stub = Stub::default();
    login_screen(&mut stub, vec![key(KeyCode::Down), key(KeyCode::Enter)]).await;
    assert_eq!(*stub.logins.lock().unwrap(), [Some("key".to_string())]);
    assert!(stub.sent.lock().unwrap().is_empty());
}

#[test]
fn a_click_on_an_agent_method_sends_the_login_request_for_it() {
    let mut app = App::new("s1");
    app.frame(waiting_for_login());
    let row = row_of(&draw(&app, WIDTH, HEIGHT), "2. API key");
    assert_eq!(
        clicked(&mut app, click(row)),
        Action::Login(Some("key".into()))
    );
}

#[tokio::test]
async fn a_terminal_method_is_no_option_and_no_key_starts_it() {
    let mut stub = Stub::default();
    let events = ['1', '2', '3', '4']
        .into_iter()
        .flat_map(|digit| [key(KeyCode::Char(digit)), key(KeyCode::Enter)])
        .collect();
    login_screen(&mut stub, events).await;
    let logins = stub.logins.lock().unwrap();
    // The fourth digit names no option, so Enter keeps the third one.
    assert_eq!(
        *logins,
        [Some("browser".into()), Some("key".into()), None, None]
    );
}

#[tokio::test]
async fn retry_sends_the_login_request_with_no_method() {
    let mut stub = Stub::default();
    login_screen(
        &mut stub,
        vec![key(KeyCode::Char('3')), key(KeyCode::Enter)],
    )
    .await;
    assert_eq!(*stub.logins.lock().unwrap(), [None]);
}

#[tokio::test]
async fn enter_with_typed_text_sends_the_prompt_and_starts_no_login() {
    let mut stub = Stub::default();
    let events = vec![key(KeyCode::Char('h')), key(KeyCode::Enter)];
    login_screen(&mut stub, events).await;
    assert!(stub.logins.lock().unwrap().is_empty());
    assert_eq!(*stub.sent.lock().unwrap(), ["h"]);
}

/// Press Enter after `ticks`, drive the console until the stub has been asked
/// for the report again, and give back the screen.
async fn after_a_login(stub: &mut Stub, ticks: u32) -> Vec<String> {
    let mut app = App::new("s1");
    let mut terminal = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).unwrap();
    let (source, events) = after_frames(vec![waiting_for_login()], Vec::new());
    drop(events);
    let events = stream::once(tokio::time::sleep(TICK * ticks))
        .map(|()| key(KeyCode::Enter))
        .chain(
            stream::once(tokio::time::sleep(TICK * 12))
                .flat_map(|()| stream::iter([ctrl('c'), ctrl('c')])),
        )
        .map(Ok);
    drive(&mut terminal, source, stub, Box::pin(events), &mut app)
        .await
        .unwrap();
    unmargined(&app, rows(terminal.backend().buffer()))
}

#[tokio::test(start_paused = true)]
async fn a_failed_login_shows_the_reason_and_keeps_the_methods() {
    let mut stub = Stub {
        login_fails: Some("Login was declined".into()),
        ..Stub::default()
    };
    let screen = after_a_login(&mut stub, 2).await;
    assert_eq!(count(&screen, "Login was declined"), 1, "{screen:#?}");
    assert_eq!(count(&screen, "1. Browser"), 1, "{screen:#?}");
    assert_eq!(
        count(&screen, "the login request is sent"),
        0,
        "{screen:#?}"
    );
}

#[tokio::test]
async fn a_refused_login_shows_the_reason_and_keeps_the_methods() {
    let mut stub = Stub {
        refuses: true,
        ..Stub::default()
    };
    let screen = login_screen(&mut stub, vec![key(KeyCode::Enter)]).await;
    assert_eq!(
        count(&screen, "a login attempt is in progress"),
        1,
        "{screen:#?}"
    );
    assert_eq!(count(&screen, "1. Browser"), 1, "{screen:#?}");
}

#[test]
fn the_login_view_closes_when_the_session_state_has_no_login() {
    let mut app = App::new("s1");
    app.frame(waiting_for_login());
    assert_eq!(count(&draw(&app, WIDTH, HEIGHT), "◇ login"), 1);
    let mut session = login_snapshot().session;
    session.login = None;
    app.frame(Frame::Update(update(
        2,
        json!([{"op": "session_patch", "session": session}]),
    )));
    let screen = draw(&app, WIDTH, HEIGHT);
    for gone in ["◇ login", "Browser", "agent --login"] {
        assert_eq!(count(&screen, gone), 0, "{screen:#?}");
    }
    assert_eq!(app.event(key(KeyCode::Enter)), Action::None);
}

#[test]
fn a_key_acts_on_no_login_option_out_of_view() {
    let mut app = App::new("s1");
    app.frame(waiting_for_login());
    draw(&app, WIDTH, HEIGHT);
    // A short screen, held at its first rows, shows no option.
    draw(&app, WIDTH, 9);
    for _ in 0..3 {
        app.event(key(KeyCode::PageUp));
        draw(&app, WIDTH, 9);
    }
    let screen = draw(&app, WIDTH, 9);
    assert_eq!(count(&screen, "1. Browser"), 0, "{screen:#?}");

    assert_eq!(app.event(key(KeyCode::Enter)), Action::None);

    let screen = draw(&app, WIDTH, 9);
    assert_eq!(count(&screen, "3. Retry"), 1, "{screen:#?}");
}

/// A console on a session whose agent offers two modes and an effort option,
/// with `choices` not yet confirmed.
fn configurable(mode_option: bool, choices: Value) -> App {
    let value = |v: &str, name: &str| json!({"value": v, "name": name, "description": null});
    let mut snapshot = snapshot(1, Vec::new());
    let mut options = vec![ariadne_api::trajectory::ConfigOptionDto {
        id: "effort-id".into(),
        name: "Effort".into(),
        description: None,
        category: Some("thought_level".into()),
        current_value: Some("low".into()),
        values: serde_json::from_value(json!([value("low", "Low"), value("high", "High")]))
            .unwrap(),
    }];
    let modes = json!([value("code", "Code"), value("ask", "Ask")]);
    if mode_option {
        options.push(ariadne_api::trajectory::ConfigOptionDto {
            id: "mode-id".into(),
            name: "Approval".into(),
            description: None,
            category: Some("mode".into()),
            current_value: Some("code".into()),
            values: serde_json::from_value(modes).unwrap(),
        });
    } else {
        snapshot.session.mode = serde_json::from_value(json!({
            "current_id": "code",
            "available": [{"id": "code", "name": "Code", "description": null},
                          {"id": "ask", "name": "Ask", "description": null}],
        }))
        .unwrap();
    }
    snapshot.session.config_options = options;
    snapshot.session.choices = serde_json::from_value(choices).unwrap();
    let mut app = App::new("s1");
    app.frame(Frame::Snapshot(Box::new(snapshot), None));
    app
}

fn ctrl_g(app: &mut App) {
    app.key(KeyEvent::new(KeyCode::Char('g'), KeyModifiers::CONTROL));
}

#[test]
fn ctrl_g_lists_the_modes_and_sets_the_picked_one() {
    for mode_option in [false, true] {
        let mut app = configurable(mode_option, json!([]));
        ctrl_g(&mut app);
        let list = draw(&app, 60, 20);
        assert_eq!(count(&list, "Mode    Code"), 1, "{list:?}");

        press(&mut app, KeyCode::Enter);
        let values = draw(&app, 60, 20);
        assert_eq!(count(&values, "Code · current"), 1, "{values:?}");
        assert_eq!(count(&values, "Ask"), 1, "{values:?}");

        press(&mut app, KeyCode::Down);
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            Action::Choose {
                option_id: None,
                value: "ask".into()
            }
        );
        assert_eq!(count(&draw(&app, 60, 20), "Session settings"), 0);
    }
}

#[test]
fn ctrl_g_lists_each_option_with_its_values_and_sets_the_picked_one() {
    let mut app = configurable(false, json!([]));
    ctrl_g(&mut app);
    let list = draw(&app, 60, 20);
    assert_eq!(count(&list, "Effort  Low"), 1, "{list:?}");

    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    let values = draw(&app, 60, 20);
    assert_eq!(count(&values, "Low · current"), 1, "{values:?}");
    assert_eq!(count(&values, "High"), 1, "{values:?}");

    // Escape goes back to the list, and then closes the picker.
    press(&mut app, KeyCode::Esc);
    assert_eq!(count(&draw(&app, 60, 20), "Session settings"), 1);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Down);
    assert_eq!(
        press(&mut app, KeyCode::Enter),
        Action::Choose {
            option_id: Some("effort-id".into()),
            value: "high".into()
        }
    );
}

#[test]
fn an_unconfirmed_choice_shows_pending_and_a_refused_one_its_reason() {
    let app = configurable(
        false,
        json!([{"id": "c1", "option_id": "effort-id", "value": "high", "error": null}]),
    );
    let screen = draw(&app, 80, 20);
    assert_eq!(count(&screen, "◇ Effort → High · pending"), 1, "{screen:?}");

    let mut app = configurable(
        false,
        json!([{"id": "c2", "option_id": null, "value": "ask", "error": "not here"}]),
    );
    let screen = draw(&app, 80, 20);
    assert_eq!(
        count(&screen, "✗ Mode → Ask refused, stays Code: not here"),
        1,
        "{screen:?}"
    );
    press(&mut app, KeyCode::Esc);
    assert_eq!(count(&draw(&app, 80, 20), "refused"), 0);
}

#[test]
fn a_login_report_from_before_a_resolved_login_is_not_current() {
    let event = |id: &str, kind: &str| {
        serde_json::from_value(json!({
            "id": id, "session_id": "s1", "task_id": null, "kind": kind,
            "payload": {"reason": "old"}, "summary": "",
            "created_at": "2026-11-27T10:00:00Z"
        }))
        .unwrap()
    };
    let events = [
        event("e2", "session.login_resolved"),
        event("e1", "session.login_required"),
    ];
    assert_eq!(login_report(&events), None);
}

#[tokio::test(start_paused = true)]
async fn a_login_before_the_first_report_keeps_the_sent_notice() {
    let mut stub = Stub {
        report_gate: Some(Arc::default()),
        ..Stub::default()
    };
    let screen = after_a_login(&mut stub, 2).await;
    assert_eq!(count(&screen, "Authentication required"), 1, "{screen:#?}");
    assert_eq!(
        count(&screen, "the login request is sent"),
        1,
        "{screen:#?}"
    );
}

#[tokio::test]
async fn a_refused_second_login_keeps_the_sent_notice() {
    let mut stub = Stub {
        refuses_second_login: true,
        ..Stub::default()
    };
    let events = vec![key(KeyCode::Enter), key(KeyCode::Enter)];
    let screen = login_screen(&mut stub, events).await;
    assert_eq!(
        count(&screen, "a login attempt is in progress"),
        1,
        "{screen:#?}"
    );
    assert_eq!(
        count(&screen, "the login request is sent"),
        1,
        "{screen:#?}"
    );
}

#[test]
fn the_new_lines_sign_over_the_picked_login_option_stops_its_key() {
    let mut app = App::new("s1");
    app.frame(waiting_for_login());
    draw(&app, WIDTH, 10);
    app.event(wheel(MouseEventKind::ScrollUp));
    let before = draw(&app, WIDTH, 10);
    assert_eq!(count(&before, "1. Browser"), 1, "{before:#?}");

    let mut session = login_snapshot().session;
    let methods = &mut session.login.as_mut().unwrap().methods;
    let mut added = methods[0].clone();
    added.id = "sso".into();
    added.name = "SSO".into();
    methods.push(added);
    app.frame(Frame::Update(update(
        2,
        json!([{"op": "session_patch", "session": session}]),
    )));
    let screen = draw(&app, WIDTH, 10);
    assert_eq!(count(&screen, "new lines below"), 1, "{screen:#?}");
    assert_eq!(count(&screen, "1. Browser"), 0, "{screen:#?}");

    assert_eq!(app.event(key(KeyCode::Enter)), Action::None);
}

#[test]
fn enter_starts_the_shown_option_after_the_methods_shrink() {
    let mut app = App::new("s1");
    app.frame(waiting_for_login());
    draw(&app, WIDTH, HEIGHT);
    app.event(key(KeyCode::Char('3')));
    let mut session = login_snapshot().session;
    session.login.as_mut().unwrap().methods.truncate(1);
    app.frame(Frame::Update(update(
        2,
        json!([{"op": "session_patch", "session": session}]),
    )));
    draw(&app, WIDTH, HEIGHT);

    assert_eq!(app.event(key(KeyCode::Enter)), Action::Login(None));
}

/// A session that waits for a login and asks one question for a number.
fn login_and_number_question() -> (Frame, QuestionDto) {
    let Frame::Snapshot(mut snapshot, history) = asking() else {
        panic!("asking() is a snapshot");
    };
    snapshot.session.login = login_snapshot().session.login;
    let mut question = form();
    question.schema = json!({"type": "object", "required": ["port"], "properties": {
        "port": {"type": "integer", "title": "Which port?"}
    }});
    (Frame::Snapshot(snapshot, history), question)
}

#[test]
fn enter_on_a_question_still_read_starts_no_login() {
    let mut app = App::new("s1");
    app.frame(login_and_number_question().0);
    draw(&app, WIDTH, HEIGHT);
    assert_eq!(app.event(key(KeyCode::Enter)), Action::None);
}

#[tokio::test]
async fn an_open_question_takes_its_digits_during_a_login() {
    let (frame, question) = login_and_number_question();
    let mut stub = Stub {
        questions: vec![question],
        ..Stub::default()
    };
    let mut app = App::new("s1");
    let events = vec![
        key(KeyCode::Char('8')),
        key(KeyCode::Char('0')),
        key(KeyCode::Enter),
    ];
    run(&mut app, &mut stub, vec![frame], events).await;
    let answers = stub.answers.lock().unwrap();
    let content = serde_json::to_value(&answers[0].1.content).unwrap();
    assert_eq!(content, json!({"port": 80}));
    assert!(stub.logins.lock().unwrap().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_failure_read_by_a_poll_under_way_ends_the_sent_notice() {
    let mut stub = Stub {
        login_fails: Some("Login was declined".into()),
        report_gate: Some(Arc::default()),
        gated_read: 1,
        ..Stub::default()
    };
    // The second read is under way when Enter comes.
    let screen = after_a_login(&mut stub, 12).await;
    assert_eq!(count(&screen, "Login was declined"), 1, "{screen:#?}");
    assert_eq!(
        count(&screen, "the login request is sent"),
        0,
        "{screen:#?}"
    );
}

/// The attachment the stub reads from the image file at `path`.
fn png(path: &str) -> InputAttachment {
    InputAttachment::Image {
        mime_type: "image/png".into(),
        data: path.into(),
    }
}

fn file(path: &str) -> InputAttachment {
    InputAttachment::File { path: path.into() }
}

/// A host of a session whose working directory holds three paths.
fn attaching() -> Stub {
    Stub {
        attaches: true,
        files: vec!["src/".into(), "src/main.rs".into(), "README.md".into()],
        ..Stub::default()
    }
}

fn capable(image: bool) -> Frame {
    let mut snapshot = snapshot(1, vec![]);
    snapshot.session.prompt_capabilities.image = image;
    Frame::Snapshot(Box::new(snapshot), None)
}

fn typing(text: &str) -> Vec<TermEvent> {
    text.chars()
        .map(|character| key(KeyCode::Char(character)))
        .collect()
}

fn paste(text: &str) -> TermEvent {
    TermEvent::Paste(text.into())
}

/// The screen after `events` on a session whose agent takes images or not.
async fn attach_run(stub: &mut Stub, image: bool, events: Vec<TermEvent>) -> (App, Vec<String>) {
    let mut app = App::new("s1");
    let screen = run(&mut app, stub, vec![capable(image)], events).await;
    (app, screen)
}

fn shows(screen: &[String], text: &str) -> bool {
    screen.iter().any(|row| row.contains(text))
}

#[tokio::test]
async fn an_at_sign_lists_the_paths_of_the_working_directory() {
    let mut stub = attaching();

    let (_, screen) = attach_run(&mut stub, true, typing("read @ma")).await;

    assert!(shows(&screen, "❯ src/main.rs"), "{screen:#?}");
    assert!(!shows(&screen, "README.md"), "{screen:#?}");
}

#[tokio::test]
async fn a_picked_path_goes_with_the_message_as_a_file() {
    let mut stub = attaching();
    let mut events = typing("read @ma");
    events.push(key(KeyCode::Enter));
    events.extend(typing("now"));
    events.push(key(KeyCode::Enter));

    attach_run(&mut stub, true, events).await;

    assert_eq!(
        *stub.attached.lock().unwrap(),
        [(
            "read @src/main.rs now".to_string(),
            vec![file("src/main.rs")]
        )]
    );
}

#[tokio::test]
async fn tab_on_a_directory_completes_into_it() {
    let mut stub = attaching();
    let mut events = typing("@sr");
    events.push(key(KeyCode::Tab));

    let (app, screen) = attach_run(&mut stub, true, events).await;

    assert_eq!(app.input.joined(), "@src/");
    assert!(shows(&screen, "src/main.rs"), "{screen:#?}");
}

#[tokio::test]
async fn a_pasted_or_typed_image_path_goes_with_the_message_as_an_image() {
    for mut events in [
        vec![paste("/tmp/My\\ shot.png ")],
        vec![paste("'/tmp/My shot.png'")],
        {
            let mut events = typing("/tmp/My\\ shot.png");
            events.push(ctrl('v'));
            events
        },
    ] {
        let mut stub = attaching();
        events.extend(typing("look"));
        events.push(key(KeyCode::Enter));

        attach_run(&mut stub, true, events).await;

        assert_eq!(
            *stub.attached.lock().unwrap(),
            [("look".to_string(), vec![png("/tmp/My shot.png")])]
        );
    }
}

#[tokio::test]
async fn a_session_without_images_offers_no_image_action_and_says_why() {
    let mut stub = attaching();
    let (app, screen) = attach_run(&mut stub, false, vec![paste("/tmp/shot.png")]).await;
    assert_eq!(app.input.joined(), "/tmp/shot.png");
    assert!(
        shows(&screen, "the agent of this session takes no images"),
        "{screen:#?}"
    );

    let mut app = App::new("s1");
    app.attaches = true;
    app.frame(capable(false));
    app.event(key(KeyCode::Char('?')));
    let keys = draw(&app, WIDTH, 100);
    assert!(!shows(&keys, "ctrl-v"), "{keys:#?}");
    assert!(
        shows(&keys, "no image action: the agent takes none"),
        "{keys:#?}"
    );
}

#[tokio::test]
async fn the_draft_shows_each_attachment_and_one_can_be_removed() {
    let mut stub = attaching();
    let mut events = typing("@READ");
    events.push(key(KeyCode::Enter));
    events.push(paste("/tmp/shot.png"));

    let (_, screen) = attach_run(&mut stub, true, events.clone()).await;
    assert!(shows(&screen, "file  README.md"), "{screen:#?}");
    assert!(shows(&screen, "image  shot.png"), "{screen:#?}");

    events.extend([ctrl('r'), key(KeyCode::Char('d')), key(KeyCode::Esc)]);
    events.push(key(KeyCode::Enter));
    attach_run(&mut stub, true, events).await;

    assert_eq!(
        *stub.attached.lock().unwrap(),
        [("@README.md ".to_string(), vec![png("/tmp/shot.png")])]
    );
}

#[tokio::test]
async fn a_refused_message_keeps_its_text_and_attachments() {
    let mut stub = Stub {
        refuses: true,
        ..attaching()
    };
    let mut events = vec![paste("/tmp/shot.png")];
    events.extend(typing("look"));
    events.push(key(KeyCode::Enter));

    let (app, screen) = attach_run(&mut stub, true, events).await;

    assert_eq!(app.input.joined(), "look");
    assert!(shows(&screen, "image  shot.png"), "{screen:#?}");
    assert!(
        shows(&screen, "the agent of this session takes no images"),
        "{screen:#?}"
    );
}

#[tokio::test]
async fn enter_on_attachments_without_text_asks_for_text() {
    let mut stub = attaching();
    let events = vec![paste("/tmp/shot.png"), key(KeyCode::Enter)];

    let (_, screen) = attach_run(&mut stub, true, events).await;

    assert!(stub.attached.lock().unwrap().is_empty());
    assert!(shows(&screen, "write a message"), "{screen:#?}");
}

#[tokio::test]
async fn a_message_without_attachments_is_sent_as_before() {
    let mut stub = attaching();
    let mut events = typing("hello");
    events.push(key(KeyCode::Enter));

    attach_run(&mut stub, true, events).await;

    assert_eq!(*stub.sent.lock().unwrap(), ["hello"]);
    assert!(stub.attached.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_host_that_attaches_nothing_takes_an_at_sign_and_a_path_as_text() {
    let mut stub = Stub {
        attaches: false,
        ..attaching()
    };
    let mut events = typing("@ma ");
    events.push(paste("/tmp/shot.png"));

    let (app, screen) = attach_run(&mut stub, true, events).await;

    assert_eq!(app.input.joined(), "@ma /tmp/shot.png");
    assert!(!shows(&screen, "src/main.rs"), "{screen:#?}");
}

#[tokio::test]
async fn enter_before_the_paths_of_a_new_query_come_picks_no_path_of_the_old_one() {
    let mut stub = Stub {
        unanswered: vec!["src/"],
        ..attaching()
    };
    let mut events = typing("@sr");
    events.push(key(KeyCode::Tab));
    events.push(key(KeyCode::Enter));

    attach_run(&mut stub, true, events).await;

    assert_eq!(*stub.sent.lock().unwrap(), ["@src/"]);
    assert!(stub.attached.lock().unwrap().is_empty());
}

#[tokio::test]
async fn paths_that_come_after_their_word_ended_are_not_listed_for_the_next() {
    let mut stub = Stub {
        unanswered: vec!["R"],
        late: Some(("ma", Arc::default())),
        ..attaching()
    };
    // The image read lets the paths of `ma` come, after the space.
    let mut events = typing("@ma ");
    events.push(paste("/tmp/shot.png"));
    events.extend(typing("@R"));
    events.push(key(KeyCode::Enter));

    attach_run(&mut stub, true, events).await;

    assert_eq!(
        *stub.attached.lock().unwrap(),
        [("@ma @R".to_string(), vec![png("/tmp/shot.png")])]
    );
}

#[tokio::test]
async fn an_at_sign_typed_again_after_escape_opens_the_list_again() {
    let mut stub = attaching();
    let mut events = typing("read @ma");
    events.push(key(KeyCode::Esc));
    events.extend([KeyCode::Backspace; 3].map(key));
    events.extend(typing("@RE"));

    let (_, screen) = attach_run(&mut stub, true, events).await;

    assert!(shows(&screen, "❯ README.md"), "{screen:#?}");
}

#[tokio::test]
async fn pasted_text_with_quotes_that_is_no_path_is_text() {
    for text in [
        "'hello' see shot.png",
        "'/tmp/a.png' '/tmp/b.png'",
        "'see shot.png'",
        "'shot.png'",
        "\"shot.png\"",
    ] {
        let mut stub = attaching();

        let (app, screen) = attach_run(&mut stub, false, vec![paste(text)]).await;

        assert_eq!(app.input.joined(), text);
        assert!(!shows(&screen, "takes no images"), "{screen:#?}");
    }
}

#[tokio::test]
async fn a_short_screen_keeps_the_selected_attachment_in_sight() {
    let mut app = App::new("s1");
    app.attaches = true;
    app.frame(capable(true));
    for at in 1..=8 {
        app.image_read("x", false, png("x"));
        app.attached[at - 1].name = format!("{at}.png");
        app.attached[at - 1].attachment = png(&format!("{at}"));
    }
    app.event(ctrl('r'));
    for _ in 0..7 {
        app.event(key(KeyCode::Down));
    }

    let screen = draw(&app, WIDTH, 10);

    assert!(shows(&screen, "❯ image  8.png"), "{screen:#?}");
}

#[test]
fn ctrl_v_attaches_nothing_while_a_permission_waits() {
    let mut app = App::new("s1");
    app.attaches = true;
    let mut snapshot = snapshot(1, vec![running("t1", "Go", vec![permission()])]);
    snapshot.session.prompt_capabilities.image = true;
    app.frame(Frame::Snapshot(Box::new(snapshot), None));
    typed(&mut app, "/tmp/shot.png");

    assert_eq!(app.event(ctrl('v')), Action::None);
}

#[tokio::test]
async fn tab_on_a_directory_with_a_space_lists_what_it_holds() {
    let mut stub = Stub {
        files: vec!["my dir/".into(), "my dir/note.md".into()],
        ..attaching()
    };
    let mut events = typing("@my");
    events.extend([KeyCode::Tab, KeyCode::Down, KeyCode::Enter].map(key));
    events.push(key(KeyCode::Enter));

    attach_run(&mut stub, true, events).await;

    assert_eq!(
        *stub.attached.lock().unwrap(),
        [("@my dir/note.md ".to_string(), vec![file("my dir/note.md")])]
    );
}
