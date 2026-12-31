//! `ariadne attach` on a terminal: the full-screen console of
//! [`ariadne_console::app`] on the process terminal, driven from the
//! daemon's trajectory stream (trajectory).
//!
//! The screen, its keys and its loop are ariadne-console's. What is here is
//! what only the CLI has. The terminal: [`Screen`] takes the alternate
//! screen, raw mode and the mouse, and [`Held`] gives them back on every way
//! out. And the daemon: [`frames`] is the trajectory stream as the loop's
//! source, dialled again when it drops or skips a revision, and [`Posts`]
//! is the session's routes as its host.

use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::Result;
use base64::Engine;
use crossterm::event::{
    DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    EventStream, KeyboardEnhancementFlags, PopKeyboardEnhancementFlags,
    PushKeyboardEnhancementFlags,
};
use crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen};
use futures_util::{Stream, stream};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use tokio::time::{Instant, sleep_until};

use ariadne_api::events::AgentEventDto;
use ariadne_api::goals::GoalDto;
use ariadne_api::pull_requests::PullRequestDto;
use ariadne_api::sessions::{
    AnswerQuestionRequest, ConsoleCancelRequest, ConsoleFilesDto, ConsoleInputRequest,
    ConsoleLoginRequest, InputAttachment, InputDelivery, MoveQueuedMessageRequest, QuestionDto,
    SessionDto, SetSessionConfigRequest,
};
use ariadne_api::tasks::TaskDto;
use ariadne_api::trajectory::{
    QueuedMessageDto, StepDto, ToolCallDetailDto, TrajectoryItemQuery, TrajectoryQuery,
    TrajectorySnapshotDto, TrajectoryStreamQuery,
};
use ariadne_client::{Client, SseStream};
use ariadne_console::LinkBackend;
use ariadne_console::ansi::{TITLE_RESTORE, title};
use ariadne_console::app::{
    App, Frame, HISTORY_PAGE, Host, LoginReport, drive, login_report, reach_back, session_name,
};
use ariadne_console::trajectory::Printer;

use super::terminal::{Held, Terminals};
use crate::commands::{follow, transcript};
use crate::output::note;

/// Open the full-screen console on the process terminal.
pub(super) async fn attach(client: &Client, id: &str) -> Result<()> {
    let mut app = App::new(id);
    let row = session_row(client, id).await;
    if let Some(row) = &row {
        app.stored_model(&row.model);
        app.seat(row.seat, row.step.as_deref());
        app.host(&session_host(client, row).await);
    }
    let name = match &row {
        Some(row) => session_name_of(client, row).await,
        None => Default::default(),
    };
    // The terminal is held before the screen is drawn, so a terminal that
    // cannot be drawn on at all is still given back.
    let held = Held::take(Screen::default().titled(&name))?;
    let mut terminal = Terminal::new(LinkBackend(CrosstermBackend::new(std::io::stdout())))?;
    let outcome = drive(
        &mut terminal,
        frames(client, id),
        &mut Posts { client, id },
        EventStream::new(),
        &mut app,
    )
    .await;
    drop(terminal);
    drop(held);

    // The alternate screen took its lines with it: the turns this attach
    // showed go into the scrollback, folded, on the main screen. Ignore write
    // errors so a closed terminal never panics before a revived session ends.
    let _ = write!(
        std::io::stdout(),
        "{}",
        app.farewell(&Printer::new(chrono::Local))
    );
    let _ = std::io::stdout().flush();
    note(&farewell(&app, id));
    outcome
}

/// The session row. Its model is what the bottom row names where the agent
/// reports no model option. A session the daemon will not describe costs the
/// bottom row its model and its name, and nothing else.
async fn session_row(client: &Client, id: &str) -> Option<SessionDto> {
    client
        .get_json::<SessionDto>(&format!("/v1/sessions/{id}"))
        .await
        .ok()
}

/// The name of the session, which titles the window: as `ariadne session ls`
/// shows it, the title of the task, the goal or the pull request behind it,
/// then its seat and step.
async fn session_name_of(client: &Client, row: &SessionDto) -> String {
    let title = session_title(client, row).await;
    session_name(title.as_deref(), row.seat, row.step.as_deref())
}

/// The host the session runs on: the host of its task, `local` for a task on
/// this daemon and for a session with no task.
async fn session_host(client: &Client, row: &SessionDto) -> String {
    let host = match &row.task_id {
        Some(id) => titled::<TaskDto>(client, "tasks", id, |task| task.host).await,
        None => None,
    };
    host.unwrap_or_else(|| ariadne_api::tasks::LOCAL_HOST.to_string())
}

/// The title `ariadne session ls` shows, found as the daemon finds it: the
/// pull request's title with its URL where the session has a pull request
/// the daemon can read, else the task's title, else the goal's.
async fn session_title(client: &Client, row: &SessionDto) -> Option<String> {
    if let Some(id) = &row.pull_request_id
        && let Some(pull) = pull_of(client, id).await
    {
        return Some(format!("{} ({})", pull.title, pull.url));
    }
    if let Some(id) = &row.task_id
        && let Some(title) = titled::<TaskDto>(client, "tasks", id, |task| task.title).await
    {
        return Some(title);
    }
    let id = row.goal_id.as_ref()?;
    titled::<GoalDto>(client, "goals", id, |goal| goal.title).await
}

async fn pull_of(client: &Client, id: &str) -> Option<PullRequestDto> {
    client
        .get_json(&format!("/v1/pull-requests/{id}"))
        .await
        .ok()
}

async fn titled<T: serde::de::DeserializeOwned>(
    client: &Client,
    route: &str,
    id: &str,
    title: fn(T) -> String,
) -> Option<String> {
    client
        .get_json::<T>(&format!("/v1/{route}/{id}"))
        .await
        .ok()
        .map(title)
}

/// What is said as the console closes: that the session is still running,
/// or that it has ended.
fn farewell(app: &App, id: &str) -> String {
    match app.has_ended() {
        true => format!("the session has ended; revive it with: ariadne session resume {id}"),
        false => format!(
            "left the console — the session is still running; attach again with: ariadne attach {id}"
        ),
    }
}

/// Where the trajectory stream stands, between one frame and the next.
enum Link {
    /// Not dialled yet. A refusal here ends the console.
    First,
    /// Open, and the revision of the last frame it gave.
    Open(SseStream, Option<u64>),
    /// Dropped: the wait before the next dial, and when it is due.
    Down { wait: Duration, at: Instant },
    /// Nothing more: the first dial was refused, or a frame could not be read.
    Ended,
}

/// The daemon's trajectory stream as the loop's source: the snapshot, then
/// each revision, dialled again on the backoff of every other follow.
///
/// A drop, a `resync` and an update that does not follow the last revision
/// are each one [`Frame::Dropped`], and the fresh stream's snapshot is what
/// says it is back.
fn frames<'a>(client: &'a Client, id: &'a str) -> impl Stream<Item = Result<Frame>> + 'a {
    stream::unfold(Link::First, move |link| step(client, id, link))
}

/// A dropped stream: the frame that says so, and the wait before the dial.
fn dropped(wait: Option<Duration>) -> Option<(Result<Frame>, Link)> {
    let wait = follow::backoff(wait);
    let at = Instant::now() + wait;
    Some((Ok(Frame::Dropped), Link::Down { wait, at }))
}

/// The next frame of the stream, and where it stands after it.
async fn step(client: &Client, id: &str, mut link: Link) -> Option<(Result<Frame>, Link)> {
    let query = TrajectoryStreamQuery {
        limit: Some(transcript::TURN_PAGE),
    };
    loop {
        link = match link {
            Link::First => match client.trajectory_stream(id, &query).await {
                Ok(stream) => Link::Open(stream, None),
                Err(e) => return Some((Err(e.into()), Link::Ended)),
            },
            Link::Open(mut stream, rev) => match stream.next().await {
                Some(Ok(event)) => match super::frame(&event) {
                    Ok(super::Frame::Snapshot(snapshot)) => {
                        let rev = Some(snapshot.rev);
                        let history = if snapshot.has_older {
                            Some(prompt_history(client, id, &snapshot).await)
                        } else {
                            None
                        };
                        return Some((
                            Ok(Frame::Snapshot(snapshot, history)),
                            Link::Open(stream, rev),
                        ));
                    }
                    Ok(super::Frame::Update(update))
                        if rev.is_some_and(|rev| update.rev == rev + 1) =>
                    {
                        let rev = Some(update.rev);
                        return Some((Ok(Frame::Update(update)), Link::Open(stream, rev)));
                    }
                    Ok(super::Frame::Update(_) | super::Frame::Resync) => return dropped(None),
                    Ok(super::Frame::Other) => Link::Open(stream, rev),
                    Err(e) => return Some((Err(e), Link::Ended)),
                },
                Some(Err(_)) | None => return dropped(None),
            },
            Link::Down { wait, at } => {
                sleep_until(at).await;
                match client.trajectory_stream(id, &query).await {
                    Ok(stream) => Link::Open(stream, None),
                    Err(_) => {
                        let wait = follow::backoff(Some(wait));
                        let at = Instant::now() + wait;
                        Link::Down { wait, at }
                    }
                }
            }
            Link::Ended => return None,
        };
    }
}

/// The prompts typed at the console, read back through the pages of turns
/// older than the snapshot's.
async fn prompt_history(
    client: &Client,
    id: &str,
    snapshot: &TrajectorySnapshotDto,
) -> Vec<String> {
    reach_back(snapshot, |before| async move {
        let query = TrajectoryQuery {
            before: Some(before),
            limit: Some(HISTORY_PAGE),
            subagent: None,
        };
        client.trajectory(id, &query).await.ok()
    })
    .await
}

/// The session's routes as the console's host.
struct Posts<'a> {
    client: &'a Client,
    id: &'a str,
}

impl Host for Posts<'_> {
    async fn send(&self, text: String, delivery: InputDelivery) -> Result<(), String> {
        self.send_attached(text, Vec::new(), delivery).await
    }

    fn attaches(&self) -> bool {
        true
    }

    async fn send_attached(
        &self,
        text: String,
        attachments: Vec<InputAttachment>,
        delivery: InputDelivery,
    ) -> Result<(), String> {
        self.client
            .send_no_content(
                http::Method::POST,
                &format!("/v1/sessions/{}/console/input", self.id),
                Some(&ConsoleInputRequest {
                    text,
                    delivery,
                    attachments,
                }),
            )
            .await
            .map_err(|e| e.human())
    }

    async fn files(&self, query: &str) -> Result<Vec<String>, String> {
        let query = serde_urlencoded::to_string([("query", query)]).map_err(|e| e.to_string())?;
        self.client
            .get_json::<ConsoleFilesDto>(&format!("/v1/sessions/{}/console/files?{query}", self.id))
            .await
            .map(|files| files.paths)
            .map_err(|e| e.human())
    }

    async fn image(&self, path: &str) -> Result<InputAttachment, String> {
        image(path).await
    }

    async fn remove_queued(&self, id: &str) -> Result<QueuedMessageDto, String> {
        self.client
            .request::<QueuedMessageDto, ()>(
                http::Method::DELETE,
                &format!("/v1/sessions/{}/console/queue/{id}", self.id),
                None,
            )
            .await
            .map_err(|e| e.human())
    }

    async fn move_queued(&self, id: &str, position: usize) -> Result<(), String> {
        self.client
            .send_no_content(
                http::Method::POST,
                &format!("/v1/sessions/{}/console/queue/{id}/move", self.id),
                Some(&MoveQueuedMessageRequest { position }),
            )
            .await
            .map_err(|e| e.human())
    }

    async fn send_queued(&self, id: &str) -> Result<(), String> {
        self.client
            .send_no_content::<()>(
                http::Method::POST,
                &format!("/v1/sessions/{}/console/queue/{id}/send", self.id),
                None,
            )
            .await
            .map_err(|e| e.human())
    }

    async fn queued(&self) -> Result<Vec<QueuedMessageDto>, String> {
        let query = TrajectoryQuery {
            before: None,
            limit: Some(1),
            subagent: None,
        };
        self.client
            .trajectory(self.id, &query)
            .await
            .map(|snapshot| snapshot.session.queued)
            .map_err(|e| e.human())
    }

    async fn answer(&self, question_id: &str, answer: AnswerQuestionRequest) -> Result<(), String> {
        self.client
            .send_no_content(
                http::Method::POST,
                &format!("/v1/sessions/{}/questions/{question_id}/answer", self.id),
                Some(&answer),
            )
            .await
            .map_err(|e| e.human())
    }

    async fn login(&self, method_id: Option<String>) -> Result<(), String> {
        self.client
            .send_no_content(
                http::Method::POST,
                &format!("/v1/sessions/{}/console/login", self.id),
                Some(&ConsoleLoginRequest { method_id }),
            )
            .await
            .map_err(|e| e.human())
    }

    async fn choose(&self, option_id: Option<String>, value: String) -> Result<(), String> {
        self.client
            .send_no_content(
                http::Method::POST,
                &format!("/v1/sessions/{}/config", self.id),
                Some(&SetSessionConfigRequest { option_id, value }),
            )
            .await
            .map_err(|e| e.human())
    }

    async fn login_report(&self) -> Result<Option<LoginReport>, String> {
        let events: Vec<AgentEventDto> = self
            .client
            .get_json(&format!(
                "/v1/events?session={}&order=desc&limit=50",
                self.id
            ))
            .await
            .map_err(|e| e.human())?;
        Ok(login_report(&events))
    }

    async fn cancel(&self) {
        // A turn that ended between the key and the post has nothing to
        // cancel, and says so with a 409: not a failure of the console.
        let _ = self
            .client
            .send_no_content::<()>(
                http::Method::POST,
                &format!("/v1/sessions/{}/console/cancel", self.id),
                None,
            )
            .await;
    }

    async fn cancel_subagent(&self, subagent_id: &str) {
        // The daemon refuses a subagent that ended or cannot be cancelled
        // with a 409. The console shows nothing for it, as for the turn.
        let _ = self
            .client
            .send_no_content(
                http::Method::POST,
                &format!("/v1/sessions/{}/console/cancel", self.id),
                Some(&ConsoleCancelRequest {
                    subagent_id: Some(subagent_id.to_string()),
                }),
            )
            .await;
    }

    async fn steps(&self, turn_id: &str) -> Result<Vec<StepDto>, String> {
        transcript::all_steps(self.client, self.id, turn_id)
            .await
            .map_err(|e| format!("the steps of the turn could not be read: {e}"))
    }

    async fn subagent_steps(
        &self,
        turn_id: &str,
        subagent_id: &str,
    ) -> Result<Vec<StepDto>, String> {
        transcript::all_steps_of(self.client, self.id, turn_id, Some(subagent_id))
            .await
            .map_err(|e| format!("the steps of the subagent could not be read: {e}"))
    }

    async fn lane_turn(
        &self,
        turn_id: &str,
        lane: &str,
    ) -> Result<Option<ariadne_api::trajectory::TurnDto>, String> {
        let mut before = None;
        loop {
            let snapshot = self
                .client
                .trajectory(
                    self.id,
                    &ariadne_api::trajectory::TrajectoryQuery {
                        before,
                        limit: Some(50),
                        subagent: Some(lane.to_string()),
                    },
                )
                .await
                .map_err(|error| error.human())?;
            if let Some(turn) = snapshot.turns.iter().find(|turn| turn.id == turn_id) {
                return Ok(Some(turn.clone()));
            }
            if !snapshot.has_older {
                return Ok(None);
            }
            let Some(first) = snapshot.turns.first() else {
                return Ok(None);
            };
            before = Some(first.id.clone());
        }
    }

    async fn step_page(
        &self,
        turn_id: &str,
        before: Option<String>,
        lane: &str,
        limit: u32,
    ) -> Result<ariadne_api::trajectory::TrajectoryStepsDto, String> {
        self.client
            .trajectory_steps(
                self.id,
                turn_id,
                &ariadne_api::trajectory::TrajectoryStepsQuery {
                    before,
                    limit: Some(limit),
                    subagent: (lane != ariadne_api::trajectory::MAIN_LANE)
                        .then(|| lane.to_string()),
                },
            )
            .await
            .map_err(|error| format!("the steps could not be read: {}", error.human()))
    }

    async fn detail(&self, step_id: &str, raw: bool) -> Result<ToolCallDetailDto, String> {
        self.client
            .trajectory_item(self.id, step_id, &TrajectoryItemQuery { raw })
            .await
            .map_err(|e| format!("the detail of the step could not be read: {}", e.human()))
    }

    async fn questions(&self) -> Result<Vec<QuestionDto>, String> {
        self.client
            .get_json(&format!("/v1/sessions/{}/questions", self.id))
            .await
            .map_err(|e| e.human())
    }

    fn copy(&self, text: String) {
        let mut out = std::io::stdout();
        let _ = out.write_all(osc52(&text).as_bytes());
        let _ = out.flush();
    }
}

/// The largest image file: its base64 takes the 1 MiB the daemon accepts
/// (sessions-terminals-and-logs, "Shape of an image attachment").
const MAX_IMAGE: u64 = 768 * 1024;

/// The image file at `path` on this machine, `~/` being the home of the user.
async fn image(path: &str) -> Result<InputAttachment, String> {
    let unread = |error: std::io::Error| format!("cannot read {path}: {error}");
    let file = match (path.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => PathBuf::from(path),
    };
    // A pipe or a device would hold the console for as long as it gives bytes.
    let metadata = tokio::fs::metadata(&file).await.map_err(unread)?;
    if !metadata.is_file() {
        return Err(format!("{path} is not a file"));
    }
    if metadata.len() > MAX_IMAGE {
        return Err(format!("{path} is over 768 KiB, the largest image"));
    }
    let subtype = match file
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_lowercase)
        .as_deref()
    {
        Some("jpg" | "jpeg") => "jpeg",
        Some("gif") => "gif",
        Some("webp") => "webp",
        _ => "png",
    };
    let bytes = tokio::fs::read(&file).await.map_err(unread)?;
    Ok(InputAttachment::Image {
        mime_type: format!("image/{subtype}"),
        data: base64::engine::general_purpose::STANDARD.encode(bytes),
    })
}

/// The sequence that puts `text` on the terminal's clipboard: OSC 52, which
/// reaches the clipboard of the machine the terminal runs on, over SSH too.
fn osc52(text: &str) -> String {
    format!(
        "\x1b]52;c;{}\x07",
        base64::engine::general_purpose::STANDARD.encode(text)
    )
}

/// The process terminal as the full-screen console takes it: raw mode, the
/// alternate screen, the mouse, bracketed paste, and the key protocol that
/// tells Shift+Enter from Enter where the terminal can report it.
///
/// The modes are switched by escape sequences written to `out`, which is
/// stdout on the real terminal and a buffer in a test.
pub(super) struct Screen<W: Write = std::io::Stdout> {
    out: W,
    enhanced: bool,
    /// The window title the console set, which it puts back on leaving.
    titled: bool,
    name: String,
}

impl Default for Screen {
    fn default() -> Self {
        Self::on(std::io::stdout())
    }
}

impl<W: Write> Screen<W> {
    fn on(out: W) -> Self {
        Self {
            out,
            enhanced: false,
            titled: false,
            name: String::new(),
        }
    }

    /// The console names the terminal window `name` while it is open.
    fn titled(mut self, name: &str) -> Self {
        self.name = name.to_string();
        self
    }

    /// Write the modes the console needs, raw mode aside.
    fn modes(&mut self) -> std::io::Result<()> {
        crossterm::execute!(
            self.out,
            EnterAlternateScreen,
            EnableMouseCapture,
            EnableBracketedPaste
        )?;
        if !self.name.is_empty() {
            self.out.write_all(&title(&self.name))?;
            self.titled = true;
        }
        Ok(())
    }
}

impl<W: Write> Terminals for Screen<W> {
    fn enter(&mut self) -> Result<()> {
        crossterm::terminal::enable_raw_mode()?;
        self.modes()?;
        self.enhanced = crossterm::terminal::supports_keyboard_enhancement().unwrap_or(false)
            && crossterm::execute!(
                self.out,
                PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES)
            )
            .is_ok();
        Ok(())
    }

    fn leave(&mut self) {
        if self.titled {
            let _ = self.out.write_all(TITLE_RESTORE);
        }
        if self.enhanced {
            let _ = crossterm::execute!(self.out, PopKeyboardEnhancementFlags);
        }
        let _ = crossterm::execute!(self.out, DisableBracketedPaste);
        let _ = crossterm::execute!(self.out, DisableMouseCapture);
        let _ = crossterm::execute!(self.out, LeaveAlternateScreen);
        let _ = crossterm::terminal::disable_raw_mode();
        let _ = crossterm::execute!(self.out, crossterm::cursor::Show);
        let _ = self.out.flush();
    }
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    use axum::Router;
    use axum::extract::State;
    use axum::response::sse::{Event as SseFrame, Sse};
    use axum::routing::get;
    use crossterm::event::{Event as TermEvent, KeyCode, KeyEvent, KeyModifiers};
    use futures_util::StreamExt;
    use ratatui::backend::TestBackend;
    use serde_json::json;

    use super::*;

    /// The sequences that take the alternate screen and the mouse, and give
    /// them back.
    const ALTERNATE_ON: &[u8] = b"\x1b[?1049h";
    const ALTERNATE_OFF: &[u8] = b"\x1b[?1049l";
    const MOUSE_ON: &[u8] = b"\x1b[?1000h";
    const MOUSE_OFF: &[u8] = b"\x1b[?1000l";
    const PASTE_OFF: &[u8] = b"\x1b[?2004l";

    fn holds(bytes: &[u8], sequence: &[u8]) -> bool {
        bytes
            .windows(sequence.len())
            .any(|window| window == sequence)
    }

    #[test]
    fn the_console_takes_the_alternate_screen_and_the_mouse_and_gives_both_back() {
        let mut screen = Screen::on(Vec::new());
        screen.modes().unwrap();
        assert!(holds(&screen.out, ALTERNATE_ON), "{:?}", screen.out);
        assert!(holds(&screen.out, MOUSE_ON), "{:?}", screen.out);

        let mut screen = Screen::on(Vec::new());
        screen.leave();
        for sequence in [ALTERNATE_OFF, MOUSE_OFF, PASTE_OFF] {
            assert!(
                holds(&screen.out, sequence),
                "{sequence:?} in {:?}",
                String::from_utf8_lossy(&screen.out)
            );
        }
    }

    /// A terminal that only counts how often it was given back.
    #[derive(Clone, Default)]
    struct Recorder(Arc<AtomicUsize>);

    impl Terminals for Recorder {
        fn enter(&mut self) -> Result<()> {
            Ok(())
        }

        fn leave(&mut self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// A host that takes everything and reads nothing.
    struct Quiet;

    impl Host for Quiet {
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
            Ok(Vec::new())
        }

        async fn questions(&self) -> Result<Vec<QuestionDto>, String> {
            Ok(Vec::new())
        }

        fn copy(&self, _: String) {}
    }

    fn snapshot(rev: u64) -> serde_json::Value {
        json!({
            "rev": rev,
            "session": {
                "status": "running", "attention_reason": null, "running_turn_id": null,
                "title": null, "mode": null, "config_options": [], "context": null,
                "usage": {"input_tokens": 0, "cached_input_tokens": 0, "output_tokens": 0},
                "cost": null, "commands": []
            },
            "turns": [], "has_older": false, "subagents": [], "plans": []
        })
    }

    #[tokio::test]
    async fn an_image_file_is_read_as_an_image_attachment() {
        let dir = std::env::temp_dir().join(format!("ariadne-image-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("shot.JPG");
        std::fs::write(&path, b"abc").unwrap();

        let read = image(path.to_str().unwrap()).await;
        let large = dir.join("large.png");
        std::fs::write(&large, vec![0; 786_433]).unwrap();
        let large = image(large.to_str().unwrap()).await;
        let directory = image(dir.to_str().unwrap()).await;
        std::fs::remove_dir_all(&dir).unwrap();

        assert_eq!(
            read,
            Ok(InputAttachment::Image {
                mime_type: "image/jpeg".into(),
                data: "YWJj".into(),
            })
        );
        assert!(directory.is_err(), "{directory:?}");
        assert!(large.is_err_and(|reason| reason.contains("over 768 KiB")));
    }

    #[tokio::test]
    async fn the_terminal_is_given_back_when_ctrl_c_leaves_the_console_and_on_an_error() {
        let left = Recorder::default();
        let ctrl_c = TermEvent::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
        {
            let _held = Held::take(left.clone()).unwrap();
            let mut terminal = Terminal::new(TestBackend::new(40, 12)).unwrap();
            let source = stream::once(async {
                Ok(Frame::Snapshot(
                    Box::new(serde_json::from_value(snapshot(1)).unwrap()),
                    None,
                ))
            })
            .chain(stream::pending());
            let keys = stream::iter([Ok(ctrl_c.clone()), Ok(ctrl_c)]).chain(stream::pending());
            drive(
                &mut terminal,
                source,
                &mut Quiet,
                Box::pin(keys),
                &mut App::new("s1"),
            )
            .await
            .unwrap();
        }
        assert_eq!(left.0.load(Ordering::SeqCst), 1, "Ctrl-C");

        let failed = Recorder::default();
        let outcome: Result<()> = async {
            let _held = Held::take(failed.clone())?;
            let mut terminal = Terminal::new(TestBackend::new(40, 12)).unwrap();
            let source = stream::iter([Err(anyhow::anyhow!("the daemon went away"))]);
            drive(
                &mut terminal,
                source,
                &mut Quiet,
                Box::pin(stream::pending()),
                &mut App::new("s1"),
            )
            .await
        }
        .await;
        assert!(outcome.is_err());
        assert_eq!(failed.0.load(Ordering::SeqCst), 1, "an error");
    }

    #[tokio::test]
    async fn the_terminal_is_given_back_when_setup_or_drive_panics() {
        use futures_util::FutureExt;
        use std::panic::{AssertUnwindSafe, catch_unwind};

        struct PanicDuringSetup(Recorder);
        impl Terminals for PanicDuringSetup {
            fn enter(&mut self) -> Result<()> {
                panic!("after changing terminal modes");
            }

            fn leave(&mut self) {
                self.0.leave();
            }
        }

        let setup = Recorder::default();
        assert!(catch_unwind(|| Held::take(PanicDuringSetup(setup.clone()))).is_err());

        let running = Recorder::default();
        let outcome = AssertUnwindSafe(async {
            let _held = Held::take(running.clone()).unwrap();
            let mut terminal = Terminal::new(TestBackend::new(40, 12)).unwrap();
            let source = stream::poll_fn(|_| panic!("while driving the console"));
            drive(
                &mut terminal,
                source,
                &mut Quiet,
                Box::pin(stream::pending()),
                &mut App::new("s1"),
            )
            .await
        })
        .catch_unwind()
        .await;
        assert!(outcome.is_err());
        assert_eq!(running.0.load(Ordering::SeqCst), 1, "drive panic");
        assert_eq!(setup.0.load(Ordering::SeqCst), 1, "setup panic");
    }

    #[test]
    fn terminal_restore_continues_after_a_failed_write() {
        #[derive(Default)]
        struct FailFirstWrite(Vec<u8>, bool);

        impl Write for FailFirstWrite {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                if !std::mem::replace(&mut self.1, true) {
                    return Err(std::io::Error::other("first write failed"));
                }
                self.0.write(bytes)
            }

            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }

        let mut screen = Screen::on(FailFirstWrite::default());
        screen.leave();
        assert!(holds(&screen.out.0, MOUSE_OFF));
        assert!(holds(&screen.out.0, ALTERNATE_OFF));
    }

    /// A closed turn whose prompt `prompt n` was typed at a console.
    fn typed_turn(n: u32) -> serde_json::Value {
        json!({
            "id": format!("t{n}"), "lane": "main",
            "prompt": {"id": format!("t{n}"), "source": "console", "prompt_kind": null,
                       "text": format!("prompt {n}"), "content": []},
            "state": "completed", "stop_reason": "end_turn",
            "started_at": "2026-11-27T10:00:00Z", "ended_at": "2026-11-27T10:00:01Z",
            "activity": {"steps": 0, "tool_calls": 0, "files_changed": 0, "failed": 0,
                         "cancelled": 0, "thoughts": 0, "subagents": 0},
            "steps": [], "earlier_steps": 0, "attention": [], "attention_more": 0,
            "notices": [], "notices_more": 0, "answer": []
        })
    }

    #[tokio::test]
    async fn prompt_history_reaches_past_the_trajectory_page() {
        let router = Router::new()
            .route(
                "/v1/sessions/s1/trajectory/stream",
                get(|| async {
                    let mut first = snapshot(1);
                    first["has_older"] = json!(true);
                    first["turns"] = json!([typed_turn(52)]);
                    Sse::new(stream::iter([Ok::<_, Infallible>(
                        SseFrame::default()
                            .event("snapshot")
                            .data(first.to_string()),
                    )]))
                }),
            )
            .route(
                "/v1/sessions/s1/trajectory",
                get(|request: axum::extract::Request| async move {
                    let query = request.uri().query().unwrap_or_default().to_string();
                    assert!(query.contains("before=t52"), "{query}");
                    let mut older = snapshot(0);
                    older["turns"] = json!((1..=51).map(typed_turn).collect::<Vec<_>>());
                    axum::Json(older)
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let client = Client::tcp(format!("http://{address}"));
        let mut source = Box::pin(frames(&client, "s1"));
        let mut console = App::new("s1");
        console.frame(source.next().await.unwrap().unwrap());
        server.abort();

        for _ in 0..52 {
            console.key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        }
        assert!(matches!(
            console.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
            ariadne_console::app::Action::Send(text) if text == "prompt 1"
        ));
    }

    /// The host posts the picked method, or a null method for the retry, and
    /// reads the newest login report of the session from its events.
    #[tokio::test]
    async fn the_host_posts_the_login_and_reads_its_newest_report() {
        let posted = Arc::new(Mutex::new(Vec::new()));
        let seen = posted.clone();
        let router = Router::new()
            .route(
                "/v1/sessions/s1/console/login",
                axum::routing::post(move |axum::Json(body): axum::Json<serde_json::Value>| {
                    seen.lock().unwrap().push(body);
                    async { axum::http::StatusCode::NO_CONTENT }
                }),
            )
            .route(
                "/v1/events",
                get(|request: axum::extract::Request| async move {
                    let query = request.uri().query().unwrap_or_default();
                    assert_eq!(query, "session=s1&order=desc&limit=50");
                    let event = |id: &str, kind: &str, reason: &str| {
                        json!({"id": id, "session_id": "s1", "task_id": null, "kind": kind,
                               "payload": {"reason": reason}, "summary": "",
                               "created_at": "2026-11-27T10:00:00Z"})
                    };
                    axum::Json(json!([
                        event("e3", "notice", "other"),
                        event("e2", "session.login_required", "declined"),
                        event("e1", "session.login_required", "first"),
                    ]))
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let client = Client::tcp(format!("http://{address}"));
        let host = Posts {
            client: &client,
            id: "s1",
        };

        host.login(Some("browser".into())).await.unwrap();
        host.login(None).await.unwrap();
        let report = host.login_report().await.unwrap().unwrap();
        server.abort();

        assert_eq!(
            *posted.lock().unwrap(),
            [json!({"method_id": "browser"}), json!({"method_id": null})]
        );
        assert_eq!(
            (report.id.as_str(), report.reason.as_str()),
            ("e2", "declined")
        );
    }

    /// The host reads a step's detail from the detail route, raw where the
    /// console asks for it, and a subagent's steps from the steps route of
    /// its turn, by its lane.
    #[tokio::test]
    async fn the_host_reads_a_detail_and_the_steps_of_a_subagent_from_their_routes() {
        let asked: Arc<Mutex<Vec<String>>> = Arc::default();
        let seen = asked.clone();
        let step_queries: Arc<Mutex<Vec<String>>> = Arc::default();
        let step_seen = step_queries.clone();
        let router = Router::new()
            .route(
                "/v1/sessions/s1/trajectory/items/c1",
                get(move |request: axum::extract::Request| async move {
                    seen.lock()
                        .unwrap()
                        .push(request.uri().query().unwrap_or_default().to_string());
                    axum::Json(json!({
                        "id": "c1", "tool_call_id": "c1", "title": "Run", "kind": "execute",
                        "status": "completed", "detail_rev": 2,
                        "detail": {"type": "command", "command": "ls", "cwd": null,
                                   "output": "a", "exit_code": 0, "truncated": false}
                    }))
                }),
            )
            .route(
                "/v1/sessions/s1/trajectory/turns/t1/steps",
                get(move |request: axum::extract::Request| {
                    let step_seen = step_seen.clone();
                    async move {
                        let query = request.uri().query().unwrap_or_default().to_string();
                        step_seen.lock().unwrap().push(query.clone());
                        let steps = match query.contains("subagent=sub1") {
                            true => vec![json!({
                                "type": "note", "id": "n1", "turn_id": "t1", "lane": "sub1",
                                "created_at": "2026-11-27T10:00:00Z", "origin": "x",
                                "severity": "info", "text": "inside"
                            })],
                            false => vec![],
                        };
                        axum::Json(json!({"steps": steps, "earlier_steps": 0}))
                    }
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let client = Client::tcp(format!("http://{address}"));
        let host = Posts {
            client: &client,
            id: "s1",
        };

        let detail = host.detail("c1", true).await.unwrap();
        let steps = host.subagent_steps("t1", "sub1").await.unwrap();
        let page = host
            .step_page("t1", Some("m9".into()), "sub1", 17)
            .await
            .unwrap();
        server.abort();

        assert_eq!(detail.detail_rev, 2);
        assert_eq!(*asked.lock().unwrap(), vec!["raw=true".to_string()]);
        assert_eq!(steps.len(), 1);
        assert_eq!(page.steps.len(), 1);
        assert_eq!(
            step_queries.lock().unwrap().last().unwrap(),
            "before=m9&limit=17&subagent=sub1"
        );
    }

    #[tokio::test]
    async fn the_host_reads_the_subagent_header_through_the_lane_query() {
        let queries: Arc<Mutex<Vec<String>>> = Arc::default();
        let seen = queries.clone();
        let router = Router::new().route("/v1/sessions/s1/trajectory", get(move |request: axum::extract::Request| {
            let seen = seen.clone();
            async move {
                seen.lock().unwrap().push(request.uri().query().unwrap_or_default().to_string());
                let mut value = snapshot(1);
                value["turns"] = json!([{
                    "id":"t1","lane":"sub1","prompt":null,"state":"completed","stop_reason":null,
                    "started_at":"2026-11-27T10:00:00Z","ended_at":"2026-11-27T10:00:01Z",
                    "activity":{"steps":0,"tool_calls":0,"files_changed":0,"failed":0,"cancelled":0,"thoughts":0,"subagents":0},
                    "steps":[],"earlier_steps":0,"attention":[],"attention_more":0,"notices":[],"notices_more":0,"answer":[],"segments":[],"shown":[]
                }]);
                axum::Json(value)
            }
        }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let client = Client::tcp(format!("http://{address}"));
        let host = Posts {
            client: &client,
            id: "s1",
        };
        let turn = host.lane_turn("t1", "sub1").await.unwrap().unwrap();
        server.abort();
        assert_eq!(turn.lane, "sub1");
        assert_eq!(*queries.lock().unwrap(), ["limit=50&subagent=sub1"]);
    }

    /// The stored model is the session row's, and a session the daemon does
    /// not describe has none.
    #[tokio::test]
    async fn the_stored_model_is_read_from_the_session_row() {
        let router = Router::new().route(
            "/v1/sessions/s1",
            get(|| async {
                axum::Json(json!({
                    "id": "s1", "goal_id": null, "task_id": null, "seat": "agent",
                    "worktree": "/w", "model": "claude-acp:opus", "effort": null,
                    "agent_session_id": null, "status": "running",
                    "created_at": "2026-11-27T10:00:00Z", "updated_at": "2026-11-27T10:00:00Z",
                    "usage": {"input_tokens": 0, "cached_input_tokens": 0, "output_tokens": 0}
                }))
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let client = Client::tcp(format!("http://{address}"));

        let known = session_row(&client, "s1").await;
        let unknown = session_row(&client, "s2").await;
        server.abort();

        assert_eq!(
            known.map(|row| row.model).as_deref(),
            Some("claude-acp:opus")
        );
        assert!(unknown.is_none());
    }

    /// The name is what `ariadne session ls` shows: the title of the task
    /// behind the session, then its seat and its column.
    #[tokio::test]
    async fn the_session_is_named_by_its_task_title_seat_and_step() {
        let router = Router::new().route(
            "/v1/tasks/t1",
            get(|| async { axum::Json(crate::commands::fixtures::task("t1", "g1")) }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let client = Client::tcp(format!("http://{address}"));
        let row = crate::commands::fixtures::session("s1", "g1", Some("t1"));

        let name = session_name_of(&client, &row).await;
        server.abort();

        assert_eq!(name, "task t1 · agent · develop");
    }

    /// The host that row 2 names is the host of the session's task, and a
    /// session with no task runs on this daemon.
    #[tokio::test]
    async fn the_host_of_the_session_is_the_host_of_its_task() {
        let mut task = serde_json::to_value(crate::commands::fixtures::task("t1", "g1")).unwrap();
        task["host"] = json!("build");
        let router =
            Router::new().route("/v1/tasks/t1", get(move || async move { axum::Json(task) }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let client = Client::tcp(format!("http://{address}"));
        let tasked = crate::commands::fixtures::session("s1", "g1", Some("t1"));
        let untasked = crate::commands::fixtures::session("s2", "g1", None);

        let tasked = session_host(&client, &tasked).await;
        let untasked = session_host(&client, &untasked).await;
        server.abort();

        assert_eq!(tasked, "build");
        assert_eq!(untasked, "local");
    }

    /// A pull request session reads as `ariadne session ls` titles it: the
    /// request's title with its URL, ahead of the task's. A task the daemon
    /// cannot read falls back to the goal, as the daemon's own lookup does.
    #[tokio::test]
    async fn a_pull_request_session_is_named_with_its_url_and_a_lost_task_falls_back_to_its_goal() {
        let pull = json!({
            "id": "p1", "repository_id": "r1", "number": 7,
            "url": "https://forge.test/r/pull/7", "title": "Fix the lint",
            "author_login": "me", "state": "open", "draft": false,
            "head_branch": "fix", "head_sha": "abc", "head_repo": null,
            "base_branch": "main", "checks": "passing", "review_decision": "",
            "opened_at": "2026-11-27T10:00:00Z", "updated_at": "2026-11-27T10:00:00Z",
            "role": "author", "dependency_updates": [], "reviews": [], "comments": []
        });
        let goal = crate::commands::fixtures::goal("g1", "Ship the UI");
        let router = Router::new()
            .route(
                "/v1/pull-requests/p1",
                get(move || async move { axum::Json(pull) }),
            )
            .route("/v1/goals/g1", get(move || async move { axum::Json(goal) }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let client = Client::tcp(format!("http://{address}"));
        let mut pulled = crate::commands::fixtures::session("s1", "g1", Some("t1"));
        pulled.pull_request_id = Some("p1".into());
        pulled.seat = Some(ariadne_core::Seat::Keeper);
        pulled.step = None;
        let lost = crate::commands::fixtures::session("s2", "g1", Some("gone"));

        let pulled = session_name_of(&client, &pulled).await;
        let lost = session_name_of(&client, &lost).await;
        server.abort();

        assert_eq!(
            pulled,
            "Fix the lint (https://forge.test/r/pull/7) · keeper"
        );
        assert_eq!(lost, "Ship the UI · agent · develop");
    }

    #[test]
    fn the_window_is_titled_with_the_session_name_and_the_title_is_put_back() {
        let mut screen = Screen::on(Vec::new()).titled("task t1 · agent · develop");
        screen.modes().unwrap();
        assert!(
            holds(
                &screen.out,
                "\x1b]0;task t1 · agent · develop\x07".as_bytes()
            ),
            "{:?}",
            String::from_utf8_lossy(&screen.out)
        );
        let set = screen.out.len();
        screen.leave();
        assert!(holds(&screen.out[set..], b"\x1b[23;0t"));

        let mut unnamed = Screen::on(Vec::new());
        unnamed.modes().unwrap();
        unnamed.leave();
        assert!(!holds(&unnamed.out, b"\x1b]0;") && !holds(&unnamed.out, b"\x1b[23;0t"));
    }

    #[test]
    fn y_puts_the_text_on_the_clipboard_through_osc_52() {
        assert_eq!(osc52("hi"), "\x1b]52;c;aGk=\x07");
    }

    /// A daemon that sends a snapshot, then an update of each of `revs`,
    /// on every stream it opens, and counts the streams.
    #[derive(Clone)]
    struct Stub {
        revs: Vec<u64>,
        opened: Arc<Mutex<usize>>,
    }

    async fn trajectory(
        State(stub): State<Stub>,
    ) -> Sse<impl futures_util::Stream<Item = Result<SseFrame, Infallible>>> {
        *stub.opened.lock().unwrap() += 1;
        let first = SseFrame::default()
            .event("snapshot")
            .data(snapshot(1).to_string());
        let updates = stub.revs.into_iter().map(|rev| {
            Ok(SseFrame::default()
                .event("update")
                .data(json!({"rev": rev, "ops": []}).to_string()))
        });
        Sse::new(
            stream::once(async move { Ok(first) })
                .chain(stream::iter(updates))
                .chain(stream::pending()),
        )
    }

    /// What a frame reads as.
    fn kind_of(frame: &Frame) -> String {
        match frame {
            Frame::Snapshot(snapshot, _) => format!("snapshot {}", snapshot.rev),
            Frame::Update(update) => format!("update {}", update.rev),
            Frame::Dropped => "dropped".into(),
        }
    }

    /// An update that skips a revision drops the stream, and the stream is
    /// dialled again after the backoff. Real time, as the redial it
    /// tests.
    #[tokio::test]
    async fn an_update_that_skips_a_revision_dials_the_stream_again() {
        let stub = Stub {
            revs: vec![2, 4],
            opened: Arc::new(Mutex::new(0)),
        };
        let app = Router::new()
            .route("/v1/sessions/s1/trajectory/stream", get(trajectory))
            .with_state(stub.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let client = Client::tcp(format!("http://{address}"));

        let frames: Vec<String> = frames(&client, "s1")
            .take(4)
            .map(|frame| kind_of(&frame.unwrap()))
            .collect()
            .await;
        server.abort();

        assert_eq!(frames, ["snapshot 1", "update 2", "dropped", "snapshot 1"]);
        assert_eq!(*stub.opened.lock().unwrap(), 2);
    }

    #[test]
    fn the_console_closing_says_whether_the_session_still_runs() {
        let mut ended = snapshot(1);
        ended["session"]["status"] = json!("exited");
        let mut gone = App::new("s1");
        gone.frame(Frame::Snapshot(
            Box::new(serde_json::from_value(ended).unwrap()),
            None,
        ));
        let mut live = App::new("s1");
        live.frame(Frame::Snapshot(
            Box::new(serde_json::from_value(snapshot(1)).unwrap()),
            None,
        ));

        assert!(farewell(&live, "s1").contains("still running"));
        assert!(farewell(&gone, "s1").contains("has ended"));
    }
}
