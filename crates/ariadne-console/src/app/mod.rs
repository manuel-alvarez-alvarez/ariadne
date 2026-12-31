//! The full-screen console: a session's trajectory (trajectory) drawn as turns
//! on the whole screen, with the input box under it.
//!
//! The screen has two zones. The transcript zone is every turn of the
//! trajectory: whole actor messages and questions, with one fold for each
//! run of tools between them. A run keeps its live steps outside its fold. A step opens in place to its
//! detail. A subagent is one summary row, and its steps are in a tab of
//! their own, under the bar of the tabs on the top row. The input zone is the
//! box the next prompt is typed into, with the plan, a pending permission or
//! an open question above it and two status rows under it. One zone at a time
//! has the keys, and Tab moves them (sessions-terminals-and-logs, "Terminal
//! modes of the console" to "Screen after the overlay").
//!
//! The console draws from the client [`View`] of the trajectory and nothing
//! else, so a frame never adds a line twice: a reconnect's snapshot replaces
//! the view, and the screen is drawn again from it. The same is why a resize
//! loses no line. The whole screen is the view drawn at the new size.
//!
//! Nothing here dials a daemon or owns a process terminal. [`drive`] takes a stream of [`Frame`]s, a [`Host`] for what the
//! console sends and reads, a stream of terminal events and a ratatui
//! terminal on any backend. The host takes the alternate screen and gives it
//! back, and prints [`App::farewell`] after it.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fmt::Display;
use std::future::Future;
use std::time::Duration;

use anyhow::Result;
use chrono::TimeZone;
use crossterm::event::{
    Event as TermEvent, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent,
    MouseEventKind,
};
use futures_util::{Stream, StreamExt};
use ratatui::Terminal;
use ratatui::backend::Backend;
use ratatui::layout::Rect;
use ratatui::text::Line;
use tokio::time::interval;

use ariadne_api::sessions::{AnswerQuestionRequest, InputAttachment, InputDelivery, QuestionDto};
use ariadne_api::trajectory::{
    MAIN_LANE, PermissionState, PermissionStepDto, PlanDto, PlanVariant, QuestionState,
    QuestionStepDto, QueuedMessageDto, StepDto, SubagentStepDto, ToolCallDetailDto, ToolDetailDto,
    TrajectorySnapshotDto, TrajectoryUpdateDto, TurnDto, TurnSegmentDto, TurnState,
};

use ariadne_core::Seat;

use crate::fields::{self, FormField};
use crate::trajectory::{Printer, Touched, View, step_id};

mod attach;
mod commands;
mod detail;
mod draw;
mod form;
mod history;
mod input;
mod login;
mod queue;
mod reads;
mod runs;
mod scroll;
mod select;
mod settings;
mod status;
mod tabs;

#[cfg(test)]
mod tests;

pub use attach::Attached;
use form::FormState;
pub use history::{PAGE as HISTORY_PAGE, reach_back};
use history::{from_console, prompt_text, typed};
use input::Input;
use login::LoginView;
pub use login::{LoginReport, login_report};
use scroll::{Anchor, Blocks};
pub use status::session_name;
use tabs::Place;

/// How often the spinner of a running turn turns.
const TICK: Duration = Duration::from_millis(120);

/// How many lines one notch of the wheel scrolls.
const WHEEL: usize = 3;

/// The most turns the console prints on the way out.
const FAREWELL_TURNS: usize = 20;

/// One frame of the trajectory stream (trajectory), whichever transport carries
/// it.
#[derive(Debug, Clone)]
pub enum Frame {
    /// The trajectory as it stands: what every stream opens with, and what
    /// a redial brings again. The optional prompt history comes from the host
    /// when the trajectory page leaves older turns out ([`reach_back`]).
    Snapshot(Box<TrajectorySnapshotDto>, Option<Vec<String>>),
    /// One revision of the trajectory.
    Update(TrajectoryUpdateDto),
    /// The stream dropped. The source dials it again, and the next snapshot
    /// is what says it is back.
    Dropped,
}

/// What the console sends to the session and reads from it, over whichever
/// transport the host has. Each method takes `&self`: the reads of the host
/// run while the console takes keys and sends (sessions-terminals-and-logs,
/// "Reads beside the loop").
pub trait Host {
    /// Post a typed prompt, or the id of the option a permission was
    /// answered with. `delivery` says when a turn that runs takes a prompt.
    /// The error is what the console says about a post that did not arrive,
    /// in words a person reads.
    fn send(
        &self,
        text: String,
        delivery: InputDelivery,
    ) -> impl Future<Output = Result<(), String>> + Send;

    /// Whether this host takes attachments (sessions-terminals-and-logs, "No
    /// attachments on the terminal route"). The console of a host that takes
    /// none offers none.
    fn attaches(&self) -> bool {
        false
    }

    /// Post a typed prompt with its images and files.
    fn send_attached(
        &self,
        text: String,
        attachments: Vec<InputAttachment>,
        delivery: InputDelivery,
    ) -> impl Future<Output = Result<(), String>> + Send {
        let _ = (text, attachments, delivery);
        std::future::ready(Err(NO_ATTACHMENTS.to_string()))
    }

    /// The paths of the working directory of the session that match `query`.
    fn files(&self, query: &str) -> impl Future<Output = Result<Vec<String>, String>> + Send {
        let _ = query;
        std::future::ready(Err(NO_ATTACHMENTS.to_string()))
    }

    /// The image file at `path`, on the machine of the terminal.
    fn image(&self, path: &str) -> impl Future<Output = Result<InputAttachment, String>> + Send {
        let _ = path;
        std::future::ready(Err(NO_ATTACHMENTS.to_string()))
    }

    /// Take the queued message `id` out of the queue, and give it back.
    fn remove_queued(
        &self,
        id: &str,
    ) -> impl Future<Output = Result<QueuedMessageDto, String>> + Send {
        let _ = id;
        std::future::ready(Err(NO_QUEUE.to_string()))
    }

    /// Move the queued message `id` to `position` in the queue.
    fn move_queued(
        &self,
        id: &str,
        position: usize,
    ) -> impl Future<Output = Result<(), String>> + Send {
        let _ = (id, position);
        std::future::ready(Err(NO_QUEUE.to_string()))
    }

    /// Send the queued message `id` now.
    fn send_queued(&self, id: &str) -> impl Future<Output = Result<(), String>> + Send {
        let _ = id;
        std::future::ready(Err(NO_QUEUE.to_string()))
    }

    /// The queue as the session holds it now, for a refused change.
    fn queued(&self) -> impl Future<Output = Result<Vec<QueuedMessageDto>, String>> + Send {
        std::future::ready(Err(NO_QUEUE.to_string()))
    }

    /// Answer the agent's question `question_id` (acp-runtime).
    fn answer(
        &self,
        question_id: &str,
        answer: AnswerQuestionRequest,
    ) -> impl Future<Output = Result<(), String>> + Send;

    /// Start the login method `method_id` of the agent, or retry the blocked
    /// action with no method (acp-runtime). The error is what the console says
    /// about a login that the daemon refused.
    fn login(&self, method_id: Option<String>) -> impl Future<Output = Result<(), String>> + Send;

    /// The newest report that the session needs a login, which holds why
    /// the last attempt failed. A host that cannot read it gives none.
    fn login_report(&self) -> impl Future<Output = Result<Option<LoginReport>, String>> + Send {
        std::future::ready(Ok(None))
    }

    /// Choose the value of the mode (`option_id` none) or of a config
    /// option of the session. A host that cannot says so.
    fn choose(
        &self,
        option_id: Option<String>,
        value: String,
    ) -> impl Future<Output = Result<(), String>> + Send {
        let _ = (option_id, value);
        std::future::ready(Err("this console changes no session settings".to_string()))
    }

    /// Cancel the running turn. A turn that ended between the key and the
    /// post has nothing to cancel, and that is not a failure.
    fn cancel(&self) -> impl Future<Output = ()> + Send;

    /// Cancel the subagent `subagent_id` of the session, and leave the
    /// session's own turn as it is (acp-runtime). A host must cancel it, or say
    /// why it cannot: the key that asks for it is offered wherever this host
    /// shows subagent tabs.
    fn cancel_subagent(&self, subagent_id: &str) -> impl Future<Output = ()> + Send;

    /// Every step of a closed turn, oldest first: the view holds the steps
    /// of the running turn alone.
    fn steps(&self, turn_id: &str) -> impl Future<Output = Result<Vec<StepDto>, String>> + Send;

    /// One page of a lane, oldest first, before the supplied cursor.
    fn step_page(
        &self,
        turn_id: &str,
        before: Option<String>,
        lane: &str,
        limit: u32,
    ) -> impl Future<Output = Result<ariadne_api::trajectory::TrajectoryStepsDto, String>> + Send
    {
        let read = if lane == MAIN_LANE {
            futures_util::future::Either::Left(self.steps(turn_id))
        } else {
            futures_util::future::Either::Right(self.subagent_steps(turn_id, lane))
        };
        async move {
            let steps = read.await?;
            // The daemon pages by place in the lane: the steps before the
            // one `before` names, and none where it names no step.
            let mut steps: Vec<_> = steps
                .into_iter()
                .filter(|step| lane_of(step) == lane)
                .collect();
            if let Some(before) = before.as_deref() {
                steps.truncate(
                    steps
                        .iter()
                        .position(|step| step_id(step) == before)
                        .unwrap_or_default(),
                );
            }
            let earlier_steps = steps.len().saturating_sub(limit as usize);
            steps.drain(..earlier_steps);
            Ok(ariadne_api::trajectory::TrajectoryStepsDto {
                steps,
                earlier_steps: earlier_steps as u64,
            })
        }
    }

    /// The trajectory header of a subagent lane, where the host supports it.
    fn lane_turn(
        &self,
        turn_id: &str,
        lane: &str,
    ) -> impl Future<Output = Result<Option<TurnDto>, String>> + Send {
        let _ = (turn_id, lane);
        std::future::ready(Ok(None))
    }

    /// Every step of the subagent `subagent_id` in the turn `turn_id`,
    /// oldest first. A host that cannot read them says so, and the
    /// subagent opens to the steps the view holds.
    fn subagent_steps(
        &self,
        turn_id: &str,
        subagent_id: &str,
    ) -> impl Future<Output = Result<Vec<StepDto>, String>> + Send {
        let _ = (turn_id, subagent_id);
        std::future::ready(Err("this console reads no subagent steps".to_string()))
    }

    /// The typed detail of the tool call step `step_id`, with its raw input
    /// and raw output where `raw` asks for them (trajectory). A host that
    /// cannot read it says so, and the step opens to its preview.
    fn detail(
        &self,
        step_id: &str,
        raw: bool,
    ) -> impl Future<Output = Result<ToolCallDetailDto, String>> + Send {
        let _ = (step_id, raw);
        std::future::ready(Err("this console reads no step detail".to_string()))
    }

    /// The open questions of the session, with the form each one asks.
    fn questions(&self) -> impl Future<Output = Result<Vec<QuestionDto>, String>> + Send;

    /// Put `text` on the clipboard of the terminal.
    fn copy(&self, text: String);
}

/// What a host that takes no attachments says.
const NO_ATTACHMENTS: &str = "this console attaches nothing";

/// What a host that holds no queue says to a change of it.
const NO_QUEUE: &str = "this console changes no queue";

/// What a key or a click asked the console to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Nothing the host needs to hear about.
    None,
    /// Post this text to the session: a typed prompt, or the id of the
    /// option a permission was answered with.
    Send(String),
    /// Post this typed prompt for the turn that runs to take now.
    SendNow(String),
    /// Post this typed prompt with the images and files of the draft.
    SendAttached {
        text: String,
        attachments: Vec<Attached>,
        delivery: InputDelivery,
    },
    /// Read the image at this path and attach it. `pasted` is the paste that
    /// named it, which is text for the box where the image cannot be read.
    AttachImage {
        path: String,
        pasted: Option<String>,
    },
    /// Send the queued message of this id now.
    SendQueued(String),
    /// Take the queued message of this id out of the queue.
    RemoveQueued(String),
    /// Take the queued message of this id back into the input box.
    EditQueued(String),
    /// Move a queued message to this position in the queue.
    MoveQueued { id: String, position: usize },
    /// Answer the agent's question of this id (acp-runtime).
    Answer {
        question_id: String,
        answer: AnswerQuestionRequest,
    },
    /// Start this login method, or retry with none.
    Login(Option<String>),
    /// Choose the value of the mode (`option_id` none) or of a config
    /// option.
    Choose {
        option_id: Option<String>,
        value: String,
    },
    /// Cancel the running turn.
    Cancel,
    /// Cancel the subagent of this id, which the open tab shows.
    CancelSubagent(String),
    /// Put this text on the clipboard.
    Copy(String),
    /// Leave the console. The session stays alive.
    Quit,
}

/// The zone that has the keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    Input,
    Transcript,
    /// The queued messages above the input box.
    Queue,
    /// The attachments of the draft, above the input box.
    Attachments,
}

/// One item of the transcript: a turn, or one step or group of steps of an
/// open turn. A group is named by the id of its first step.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Item {
    Text {
        turn: String,
        brief: bool,
    },
    Turn(String),
    Run {
        turn: String,
        lane: String,
        first: String,
    },
    /// The prompt line of a turn that the daemon sent.
    Prompt(String),
    Step {
        turn: String,
        step: String,
    },
    Group {
        turn: String,
        first: String,
    },
}

impl Item {
    fn turn(&self) -> &str {
        match self {
            Item::Turn(turn)
            | Item::Prompt(turn)
            | Item::Run { turn, .. }
            | Item::Step { turn, .. }
            | Item::Group { turn, .. }
            | Item::Text { turn, .. } => turn,
        }
    }
}

/// An option of the picker of the live question or a pending permission,
/// which a click on one of its rows picks.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Choice {
    /// The choice at this index of the current field of the open question
    /// with this request id. The index past the last choice is the
    /// own-answer entry.
    Question(String, usize),
    /// The option at this index of the pending permission with this id, and
    /// whether the bar showed its whole call.
    Permission(String, usize, bool),
    /// The option at this index of the login view.
    Login(usize),
}

/// A row of an open turn: one step, at its depth, or a group of consecutive
/// read and search steps (sessions-terminals-and-logs, "Group of read and
/// search steps").
enum Entry<'a> {
    Step(usize, &'a StepDto),
    Group(Vec<&'a StepDto>),
}

impl Entry<'_> {
    /// The item a click or the cursor reaches on the row of the entry.
    fn item(&self, turn: &str) -> Item {
        match self {
            Entry::Step(_, step) => Item::Step {
                turn: turn.to_string(),
                step: step_id(step).to_string(),
            },
            Entry::Group(steps) => Item::Group {
                turn: turn.to_string(),
                first: step_id(steps[0]).to_string(),
            },
        }
    }
}

/// Whether a step is a tool call of a kind that folds into a group.
fn folds(step: &StepDto) -> bool {
    matches!(step, StepDto::ToolCall(call)
        if matches!(call.kind.as_deref(), Some("read" | "search")))
}

/// Fold each run of two or more consecutive read and search calls at depth
/// zero into a group. A step of another kind ends the run.
fn grouped<'a>(steps: Vec<(usize, &'a StepDto)>) -> Vec<Entry<'a>> {
    let mut entries = Vec::new();
    let mut run: Vec<&'a StepDto> = Vec::new();
    fn flush<'a>(run: &mut Vec<&'a StepDto>, entries: &mut Vec<Entry<'a>>) {
        match run.len() {
            0 => {}
            1 => entries.push(Entry::Step(0, run[0])),
            _ => entries.push(Entry::Group(std::mem::take(run))),
        }
        run.clear();
    }
    for (depth, step) in steps {
        if depth == 0 && folds(step) {
            run.push(step);
        } else {
            flush(&mut run, &mut entries);
            entries.push(Entry::Step(depth, step));
        }
    }
    flush(&mut run, &mut entries);
    entries
}

/// Where the last draw put the transcript, so that a key or a click reads
/// the screen that the person sees.
#[derive(Debug, Default)]
struct Layout {
    /// The rows of the transcript zone.
    area: Rect,
    /// The first line of the transcript on the screen.
    top: usize,
    /// How many lines the whole transcript takes.
    total: usize,
    /// The item of each line of the whole transcript.
    items: Vec<Option<Item>>,
    /// Whether a click toggles the block on each row.
    heads: Vec<bool>,
    /// Whether a click shows the whole detail.
    more: Vec<bool>,
    /// The option of a picker on each line, which a click picks.
    choices: Vec<Option<Choice>>,
    /// The blocks of the whole transcript, with their first lines.
    blocks: Blocks,
    /// The row of the sign of new lines below the view, while it shows.
    sign: Option<u16>,
    item_waiting: Option<u16>,
    /// The rows of the plan above the input.
    plan: Rect,
    /// The row of the strip of subagent links, and the columns of each link
    /// with the tab it opens: `None` is `main`.
    strip: (u16, Vec<(u16, u16, Option<String>)>),
    /// The line of each row of the whole transcript, which a selection
    /// copies from.
    lines: Vec<Line<'static>>,
}

impl Layout {
    /// The first line a screen at the end of the transcript shows.
    fn bottom(&self) -> usize {
        self.total.saturating_sub(usize::from(self.area.height))
    }
}

/// A turn's answer as last drawn: the width and the text it was drawn
/// for, and its lines.
type Drawn = (usize, String, Vec<Line<'static>>);

/// The form of an open question, as the host listed it: the agent's message
/// and the fields of its schema.
type Form = (String, Vec<FormField>);

/// The detail of a tool call step as the host read it, or why it could not.
#[derive(Debug, Clone)]
enum Detail {
    Read(Box<ToolCallDetailDto>),
    Failed(String),
}

/// A read of the detail of a step: its id, and whether it asks for the raw
/// input and output.
type DetailLoad = (String, bool);

/// A subagent of a turn: the turn id and the subagent id.
type Lane = (String, String);

/// Everything the full-screen console shows, and everything a key changes.
///
/// No terminal in here: [`App::render`] draws it into a ratatui frame, which
/// a `TestBackend` gives as readily as the real one.
pub struct App {
    /// The session, which the hint on the way out names.
    id: String,
    view: Option<View>,
    /// Whether the stream is up. False from a drop to the next snapshot.
    live: bool,
    zone: Zone,
    /// The item at the cursor of the transcript zone.
    cursor: Option<Item>,
    /// The turns and steps that are open.
    open: HashSet<Item>,
    /// The steps of closed turns, as the host read them.
    loaded: HashMap<String, Vec<StepDto>>,
    runs: HashMap<Item, runs::Read>,
    lane_turns: HashMap<Lane, TurnDto>,
    asked_runs: HashMap<Item, ariadne_api::trajectory::RunSegmentDto>,
    run_loads: VecDeque<(Item, ariadne_api::trajectory::RunSegmentDto)>,
    visible_runs: RefCell<HashSet<Item>>,
    /// The turns whose steps the host is asked for, in that order.
    loads: VecDeque<String>,
    /// The turns whose steps were asked for once already.
    asked_steps: HashSet<String>,
    /// The steps of the subagents of turns, as the host read them.
    lanes: HashMap<Lane, Vec<StepDto>>,
    /// The subagents whose steps the host is asked for, in that order.
    lane_loads: VecDeque<Lane>,
    /// The subagents asked for once, at the step count they had then and
    /// whether their turn still ran, so a turn that ends reads them again.
    asked_lanes: HashSet<(Lane, u64, bool)>,
    /// The detail of tool call steps, by step id.
    details: HashMap<String, Detail>,
    /// The details the host is asked for, in that order.
    detail_loads: VecDeque<DetailLoad>,
    /// The details asked for once, at the `detail_rev` of their step.
    asked_details: HashSet<(String, u64, bool)>,
    /// Why the raw read of a call failed, by step id.
    raw_errors: HashMap<String, String>,
    /// The tool call steps that show their raw input and output.
    raw: HashSet<String>,
    /// The open steps that show their detail whole, with no fold.
    whole: HashSet<Item>,
    /// The plan above the input shows its checklist.
    plan_open: bool,
    /// The first entry line of the checklist on the screen. The wheel over
    /// the plan moves it, and the draw keeps it in range.
    plan_scroll: Cell<usize>,
    /// How many entry lines the open checklist showed at the last draw: the
    /// most one notch of the wheel moves it, so no entry is skipped.
    plan_shown: Cell<usize>,
    /// The model the session was launched with, as the host read it: what
    /// the status row names where the agent reports no model option.
    model: Option<String>,
    /// The seat of the session as the listing names it, `agent · develop`,
    /// and the host it runs on, as the host read them: row 2 under the input
    /// shows both (sessions-terminals-and-logs, "Seat and host in both console
    /// hosts").
    seat: Option<String>,
    host: Option<String>,
    /// The blocks that hold the view of the transcript. `None` follows the
    /// end of the transcript.
    scroll: RefCell<Option<Anchor>>,
    /// The item whose head row the next draw keeps on this screen row.
    pin: RefCell<Option<(Item, usize)>>,
    /// The block the reader opened, and the screen row of its head, until
    /// its body shows whole or the reader moves the view
    /// (sessions-terminals-and-logs, "Body that arrives after the open").
    unfold: RefCell<Option<(Item, usize)>>,
    /// The end of the transcript when the view left it.
    left_at: RefCell<Option<scroll::Tail>>,
    /// The items of the transcript as the last settle saw them, so that a
    /// cursor on an item gone moves to the nearest one drawn.
    seen_items: Vec<Item>,
    /// The next draw scrolls the item at the cursor into sight.
    reveal: Cell<bool>,
    layout: RefCell<Layout>,
    /// The drawn answers of turns, by turn id: the width and the text they
    /// were drawn for, and their lines.
    answers: RefCell<HashMap<String, Drawn>>,
    /// The markdown of the blocks drawn, by text and width.
    markdown: crate::markdown::Memo,
    input: Input,
    /// The pick of the slash-command suggestion list.
    suggested: usize,
    /// The first match the suggestion list draws.
    scrolled: Cell<usize>,
    /// Escape closed the suggestion list until the box is empty again.
    dismissed: bool,
    /// The option of the pending permission that Enter sends, if one is
    /// picked, and the permission it is for.
    picked: (String, Option<usize>),
    /// Whether the last draw showed the whole call of the pending
    /// permission and its picked option, so that Enter may answer it.
    answerable: Cell<bool>,
    permission_budget: Cell<usize>,
    /// The answers and picks of each open question.
    form: HashMap<String, FormState>,
    /// The selected question or permission, retained when the input takes focus.
    live_item: Option<String>,
    reveal_item: Cell<bool>,
    /// The lane and the step of a live item shown before its lane was read.
    unread_reveal: Option<(Lane, String)>,
    /// What the console holds about the login the session waits for.
    login: LoginView,
    /// The forms of the open questions, by question id.
    forms: HashMap<String, QuestionDto>,
    /// The questions the host was asked about once already.
    asked_questions: HashSet<String>,
    /// The questions whose answer the console sent. They stay open in the
    /// trajectory until the daemon has taken the answer, and wait no more.
    answered_questions: HashSet<String>,
    /// The permissions whose answer the console sent, with the option sent.
    answered_permissions: HashMap<String, String>,
    question_failures: u8,
    /// The prompts sent that neither a turn nor the daemon's queue holds
    /// yet, oldest first.
    pending: VecDeque<String>,
    /// The entries of the daemon's queue seen: each takes one pending prompt
    /// away, once.
    adopted: HashSet<String>,
    /// The selected queued message: its id, and where it stood.
    queue_pick: Option<(String, usize)>,
    /// The turns the console has seen: only a turn new to it takes a pending
    /// prompt away.
    known: HashSet<String>,
    /// What the console says about a post that did not arrive.
    notices: Vec<String>,
    /// Every turn this attach showed, as it last saw it.
    shown: BTreeMap<String, TurnDto>,
    /// The picker of the mode and the config options, while it is open.
    picker: Option<settings::Picker>,
    /// The refused choices the reader has put away, by their ids.
    dismissed_choices: HashSet<String>,
    /// One Ctrl-C has been seen: the next one leaves.
    armed: bool,
    /// The list of keys is open over the screen.
    keys_open: bool,
    /// The first line of the list of keys on the screen.
    keys_scroll: Cell<usize>,
    /// The text a left drag selected in the transcript, drawn reversed
    /// until a new click or a key.
    selection: Option<select::Selection>,
    /// The subagent whose tab is on the screen. `None` is `main`.
    tab: Option<String>,
    /// Where each tab not on the screen was left.
    places: HashMap<Option<String>, Place>,
    tick: usize,
    /// Whether the host takes attachments.
    attaches: bool,
    /// The images and files of the draft, in order.
    attached: Vec<Attached>,
    /// The attachment at the cursor of their list.
    attached_pick: usize,
    /// The query the host answered last, and its paths.
    files: Option<(String, Vec<String>)>,
    /// The query the host was asked about last.
    asked_files: Option<String>,
    /// The `@` word whose list Escape closed: its row and its start.
    closed_files: Option<(usize, usize)>,
}

impl App {
    /// A console for the session `id`.
    pub fn new(id: &str) -> Self {
        Self {
            id: id.to_string(),
            view: None,
            live: true,
            zone: Zone::Input,
            cursor: None,
            open: HashSet::new(),
            loaded: HashMap::new(),
            runs: HashMap::new(),
            lane_turns: HashMap::new(),
            asked_runs: HashMap::new(),
            run_loads: VecDeque::new(),
            visible_runs: RefCell::new(HashSet::new()),
            loads: VecDeque::new(),
            asked_steps: HashSet::new(),
            lanes: HashMap::new(),
            lane_loads: VecDeque::new(),
            asked_lanes: HashSet::new(),
            details: HashMap::new(),
            detail_loads: VecDeque::new(),
            asked_details: HashSet::new(),
            raw_errors: HashMap::new(),
            raw: HashSet::new(),
            whole: HashSet::new(),
            plan_open: false,
            plan_scroll: Cell::new(0),
            plan_shown: Cell::new(WHEEL),
            model: None,
            seat: None,
            host: None,
            scroll: RefCell::new(None),
            pin: RefCell::new(None),
            unfold: RefCell::new(None),
            left_at: RefCell::new(None),
            seen_items: Vec::new(),
            reveal: Cell::new(false),
            layout: RefCell::new(Layout::default()),
            answers: RefCell::new(HashMap::new()),
            markdown: crate::markdown::Memo::default(),
            input: Input::default(),
            suggested: 0,
            scrolled: Cell::new(0),
            dismissed: false,
            picked: (String::new(), None),
            answerable: Cell::new(false),
            permission_budget: Cell::new(0),
            form: HashMap::new(),
            live_item: None,
            reveal_item: Cell::new(false),
            unread_reveal: None,
            login: LoginView::default(),
            forms: HashMap::new(),
            asked_questions: HashSet::new(),
            answered_questions: HashSet::new(),
            answered_permissions: HashMap::new(),
            question_failures: 0,
            pending: VecDeque::new(),
            adopted: HashSet::new(),
            queue_pick: None,
            known: HashSet::new(),
            notices: Vec::new(),
            shown: BTreeMap::new(),
            picker: None,
            dismissed_choices: HashSet::new(),
            armed: false,
            keys_open: false,
            keys_scroll: Cell::new(0),
            selection: None,
            tab: None,
            places: HashMap::new(),
            tick: 0,
            attaches: false,
            attached: Vec::new(),
            attached_pick: 0,
            files: None,
            asked_files: None,
            closed_files: None,
        }
    }

    /// The model the session was launched with, `<agent>:<model>`, which
    /// the status row names where the agent reports no model option.
    pub fn stored_model(&mut self, model: &str) {
        let model = model.split_once(':').map_or(model, |(_, model)| model);
        self.model = (!model.is_empty()).then(|| model.to_string());
    }

    /// The seat of the session and its workflow column, which row 2 names as the listing does: `agent · develop`.
    pub fn seat(&mut self, seat: Option<Seat>, step: Option<&str>) {
        self.seat = status::seat_label(seat, step);
    }

    /// The host the session runs on, which row 2 names: `local` for
    /// the daemon itself, else the name of a host (hosts).
    pub fn host(&mut self, host: &str) {
        self.host = (!host.is_empty()).then(|| host.to_string());
    }

    /// The zone that has the keys.
    pub fn zone(&self) -> Zone {
        self.zone
    }

    /// Whether the session has ended as the console last heard of it.
    pub fn has_ended(&self) -> bool {
        self.view.as_ref().is_some_and(View::ended)
    }

    /// Take one frame of the stream. `true` once the session has ended,
    /// which is the loop's cue to leave.
    pub fn frame(&mut self, frame: Frame) -> bool {
        match frame {
            Frame::Snapshot(snapshot, history) => {
                self.lane_turns.clear();
                self.asked_lanes.clear();
                self.runs.clear();
                self.asked_runs.clear();
                self.run_loads.clear();
                self.question_failures = 0;
                self.asked_questions.clear();
                self.asked_files = None;
                let view = View::new(*snapshot);
                self.live = true;
                let ids: Vec<String> = view.turns().iter().map(|turn| turn.id.clone()).collect();
                self.input
                    .sync_history(history.unwrap_or_else(|| typed(view.turns())));
                self.view = Some(view);
                for id in ids {
                    self.saw(&id);
                }
            }
            Frame::Update(update) => {
                let Some(view) = self.view.as_mut() else {
                    return false;
                };
                match view.apply(update) {
                    Ok(touched) => {
                        for touched in touched {
                            match touched {
                                Touched::Turn(id) => self.saw(&id),
                                Touched::Subagent(id) => {
                                    self.asked_lanes.retain(|((_, lane), _, _)| lane != &id)
                                }
                                Touched::Item(step) => {
                                    self.saw_message(&step);
                                    self.update_run_step(&step);
                                    let lane = lane_of(&step);
                                    if lane != MAIN_LANE
                                        && (matches!(
                                            step.as_ref(),
                                            StepDto::Message(_) | StepDto::Question(_)
                                        ) || !is_live(&step))
                                    {
                                        self.asked_lanes.retain(|((_, held), _, _)| held != lane);
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    // A revision went missing: the source dials again, and
                    // its snapshot is what the console shows next.
                    Err(_) => self.live = false,
                }
            }
            Frame::Dropped => self.live = false,
        }
        self.adopt_queued();
        self.settle();
        self.has_ended()
    }

    /// Note a turn of the view: what this attach showed, and the pending
    /// prompt it takes away when it is new.
    fn saw(&mut self, id: &str) {
        let Some(turn) = self.view.as_ref().and_then(|view| view.turn(id)) else {
            return;
        };
        let turn = turn.clone();
        if self.known.insert(turn.id.clone())
            && from_console(&turn)
            && let Some(text) = prompt_text(&turn)
        {
            self.held(&text);
        }
        for step in turn.shown.iter().chain(&turn.steps) {
            self.saw_message(step);
        }
        self.shown.insert(turn.id.clone(), turn);
    }

    /// Let the daemon's queue stand for each prompt it lists, so that the
    /// prompt shows once.
    fn adopt_queued(&mut self) {
        let Some(view) = &self.view else { return };
        for message in &view.session().queued {
            if self.adopted.insert(message.id.clone())
                && let Some(at) = self.pending.iter().position(|text| *text == message.text)
            {
                self.pending.remove(at);
            }
        }
    }

    /// A message sent into a turn takes its pending prompt away, when it is
    /// new to the console.
    fn saw_message(&mut self, step: &StepDto) {
        if let Some(message) = history::steered(step)
            && self.known.insert(message.id.clone())
        {
            self.held(&crate::trajectory::text(&message.content));
        }
    }

    /// A turn holds `text`: its oldest pending prompt is pending no more.
    fn held(&mut self, text: &str) {
        if let Some(at) = self.pending.iter().position(|pending| pending == text) {
            self.pending.remove(at);
        }
    }

    /// Keep the state that hangs off the view in step with it: a cursor on
    /// an item gone goes to the nearest item drawn, and an open turn with no
    /// steps to show asks the host for them.
    fn settle(&mut self) {
        self.settle_queue();
        self.settle_runs();
        self.settle_login();
        // The tab of a subagent the session no longer lists goes back to
        // main.
        if self.tab.is_some() && self.shown_subagent().is_none() {
            self.show(None);
            return;
        }
        let items = self.items();
        if let Some(cursor) = &self.cursor
            && !items.contains(cursor)
        {
            self.cursor = nearest(&self.seen_items, cursor, &items);
        }
        self.seen_items = items;
        let wanted: Vec<String> = self
            .open
            .iter()
            .filter_map(|item| match item {
                Item::Turn(id) => Some(id.clone()),
                Item::Run { .. } => None,
                Item::Text { .. } | Item::Prompt(_) | Item::Step { .. } | Item::Group { .. } => {
                    None
                }
            })
            .filter(|id| self.wants_steps(id))
            .collect();
        for id in wanted {
            if self.asked_steps.insert(id.clone()) {
                self.loads.push_back(id);
            }
        }
        let open_steps: Vec<(String, String)> = self
            .open
            .iter()
            .filter_map(|item| match item {
                Item::Step { turn, step } => Some((turn.clone(), step.clone())),
                Item::Text { .. }
                | Item::Run { .. }
                | Item::Turn(_)
                | Item::Prompt(_)
                | Item::Group { .. } => None,
            })
            .collect();
        for (turn, step) in open_steps {
            if let Some(StepDto::ToolCall(call)) = self.step(&turn, &step).cloned() {
                // A generic call shows its input above its output, so it reads
                // the raw input too once its kind is known.
                // A call whose detail draws no lines shows its raw payload.
                let generic = matches!(
                    self.details.get(&call.id),
                    Some(Detail::Read(detail)) if matches!(detail.detail, ToolDetailDto::Generic(_))
                        || detail::is_empty(&self.markdown, detail)
                );
                let raw = self.raw.contains(&call.id) || generic;
                let held = match self.details.get(&call.id) {
                    Some(Detail::Read(detail)) => {
                        detail.detail_rev >= call.detail_rev && (!raw || detail.raw.is_some())
                    }
                    Some(Detail::Failed(_)) | None => false,
                };
                if !held
                    && self
                        .asked_details
                        .insert((call.id.clone(), call.detail_rev, raw))
                {
                    self.detail_loads.push_back((call.id.clone(), raw));
                }
            }
        }
        if let Some(subagent) = self.shown_subagent() {
            let running = self
                .view
                .as_ref()
                .and_then(|view| view.turn(&subagent.turn_id))
                .is_some_and(|turn| turn.state == TurnState::Running);
            let lane = (subagent.turn_id.clone(), subagent.subagent_id.clone());
            let asked = (lane.clone(), subagent.activity.steps, running);
            if self.asked_lanes.insert(asked) {
                self.lane_loads.push_back(lane);
            }
        }
        if let Some(permission) = self.permission()
            && permission.id != self.picked.0
        {
            self.picked = (permission.id.clone(), safe_pick(permission));
            // A new request is answered only once a draw has shown it.
            self.answerable.set(false);
        }
    }

    /// Whether a turn is closed and the console holds none of its steps.
    fn wants_steps(&self, id: &str) -> bool {
        let Some(turn) = self.view.as_ref().and_then(|view| view.turn(id)) else {
            return false;
        };
        turn.state != TurnState::Running && !self.loaded.contains_key(id)
    }

    /// The next turn whose steps the host should read.
    fn next_load(&mut self) -> Option<String> {
        self.loads.pop_front()
    }

    /// The steps the host read for a closed turn.
    fn steps_read(&mut self, turn_id: String, steps: Vec<StepDto>) {
        self.loaded.insert(turn_id, steps);
        self.settle();
    }

    /// The next subagent whose steps the host should read.
    fn next_lane(&mut self) -> Option<Lane> {
        self.lane_loads.pop_front()
    }

    /// The steps the host read for a subagent of a turn.
    fn lane_read(&mut self, lane: Lane, steps: Vec<StepDto>) {
        self.lanes.insert(lane, steps);
        self.settle();
    }

    /// The next step whose detail the host should read.
    fn next_detail(&mut self) -> Option<DetailLoad> {
        self.detail_loads.pop_front()
    }

    /// The detail the host read for a step, or why it could not. `raw` says
    /// the read asked for the raw input and output.
    fn detail_read(
        &mut self,
        step_id: String,
        raw: bool,
        detail: Result<ToolCallDetailDto, String>,
    ) {
        let detail = match detail {
            Ok(mut detail) => {
                // The reads with and without raw run side by side. A read
                // of an older revision changes nothing, and a read without
                // raw keeps the raw input and output of its revision.
                if let Some(Detail::Read(held)) = self.details.get(&step_id) {
                    if held.detail_rev > detail.detail_rev {
                        self.settle();
                        return;
                    }
                    if detail.raw.is_none() && held.detail_rev == detail.detail_rev {
                        detail.raw = held.raw.clone();
                    }
                }
                if detail.raw.is_some() {
                    self.raw_errors.remove(&step_id);
                }
                Detail::Read(Box::new(detail))
            }
            // A failed raw read says why in the raw view, also while the
            // typed detail is still on its way.
            Err(reason) if raw => {
                self.raw_errors.insert(step_id.clone(), reason.clone());
                if matches!(self.details.get(&step_id), Some(Detail::Read(_))) {
                    self.settle();
                    return;
                }
                Detail::Failed(reason)
            }
            // A later read that fails leaves the detail already held on screen.
            Err(_) if matches!(self.details.get(&step_id), Some(Detail::Read(_))) => {
                self.settle();
                return;
            }
            Err(reason) => Detail::Failed(reason),
        };
        self.details.insert(step_id, detail);
        self.settle();
    }

    /// Whether an open question waits whose form the console has not read:
    /// true once for each such question.
    fn wants_questions(&mut self) -> bool {
        if self.question_failures >= 3 {
            return false;
        }
        let fresh: Vec<String> = self
            .open_questions()
            .into_iter()
            .map(|question| question.request_id.clone())
            .filter(|id| !self.forms.contains_key(id) && !self.asked_questions.contains(id))
            .collect();
        let wants = !fresh.is_empty();
        self.asked_questions.extend(fresh);
        wants
    }

    /// The open questions the host read.
    fn questions_read(&mut self, questions: Vec<QuestionDto>) {
        for question in questions {
            self.forms.insert(question.id.clone(), question);
        }
    }

    /// The answer of an open question is on its way: it waits no more.
    fn answer_sent(&mut self, request_id: &str) {
        self.answered_questions.insert(request_id.to_string());
        self.layout.borrow_mut().item_waiting = None;
    }

    /// The answer of a pending permission goes out as `sent`, its id and the
    /// option: the permission waits no more.
    fn permission_sent(&mut self, sent: Option<(String, String)>) -> Action {
        let Some((id, option)) = sent else {
            return Action::None;
        };
        self.answered_permissions.insert(id, option.clone());
        self.layout.borrow_mut().item_waiting = None;
        Action::Send(option)
    }

    /// The answer of a question did not arrive: it waits again.
    fn answer_refused(&mut self, request_id: &str) {
        self.answered_questions.remove(request_id);
    }

    /// Something the console sent did not arrive, or something it read did
    /// not come. It is said under the transcript.
    pub fn failed(&mut self, text: &str) {
        self.notices.push(text.to_string());
    }

    /// The post of `sent` was refused: a prompt it was is no longer pending.
    fn refused(&mut self, sent: &str, reason: &str) {
        self.answered_permissions.retain(|_, option| option != sent);
        if let Some(at) = self.pending.iter().rposition(|pending| pending == sent) {
            self.pending.remove(at);
            // A prompt goes back to the box it was typed in
            // (sessions-terminals-and-logs, "Refused prompt with attachments").
            self.input.pull(sent);
        }
        self.failed(reason);
    }

    pub fn tick(&mut self) {
        self.settle_runs();
        self.tick = self.tick.wrapping_add(1);
    }

    /// The turns of the view, oldest first.
    fn turns(&self) -> &[TurnDto] {
        self.view.as_ref().map_or(&[], View::turns)
    }

    /// Whether a turn runs.
    fn running(&self) -> bool {
        self.view.as_ref().is_some_and(|view| {
            view.session().running_turn_id.is_some()
                || view
                    .turns()
                    .iter()
                    .any(|turn| turn.state == TurnState::Running)
        })
    }

    /// The steps an open turn shows: the steps the view holds while it
    /// runs, and those the host read once it closed. `None` while they are
    /// read.
    fn steps_of<'a>(&'a self, turn: &'a TurnDto) -> Option<&'a [StepDto]> {
        match turn.state {
            TurnState::Running => Some(&turn.steps),
            _ => self.loaded.get(&turn.id).map(Vec::as_slice),
        }
    }

    /// The steps of a subagent of a turn: those the host read, with the
    /// live steps of its lane that the view holds while the turn runs.
    fn lane_steps<'a>(&'a self, turn: &'a TurnDto, subagent: &str) -> Vec<&'a StepDto> {
        let mut steps: Vec<&StepDto> = self
            .lanes
            .get(&(turn.id.clone(), subagent.to_string()))
            .map(|steps| steps.iter().collect())
            .unwrap_or_default();
        if turn.state == TurnState::Running {
            for live in turn.steps.iter().filter(|step| lane_of(step) == subagent) {
                match steps.iter().position(|held| step_id(held) == step_id(live)) {
                    Some(at) => steps[at] = live,
                    None => steps.push(live),
                }
            }
        }
        steps
    }

    /// The step rows an open turn shows: the steps of the session's own
    /// lane. A subagent's steps are in its tab.
    fn shown_steps<'a>(&'a self, turn: &'a TurnDto) -> Option<Vec<(usize, &'a StepDto)>> {
        let steps = self.steps_of(turn)?;
        let announced: HashSet<&str> = steps
            .iter()
            .filter_map(|step| match step {
                StepDto::Subagent(subagent) => Some(subagent.subagent_id.as_str()),
                _ => None,
            })
            .collect();
        // The notices the turn carries show above its steps
        // (sessions-terminals-and-logs, "No second row for a notice step"), so
        // a step that is one of them has no second row.
        let noticed: HashSet<&str> = turn.notices.iter().map(step_id).collect();
        let top: Vec<&StepDto> = steps
            .iter()
            .filter(|step| {
                let lane = lane_of(step);
                lane == MAIN_LANE || !(announced.contains(lane) || self.has_tab(lane))
            })
            .filter(|step| !noticed.contains(step_id(step)))
            // The answer of the turn shows under it, not as a row (trajectory,
            // "Answer beside the segments").
            .filter(|step| turn.answer_step_id.as_deref() != Some(step_id(step)))
            .collect();
        Some(unmarked(top).into_iter().map(|step| (0, step)).collect())
    }

    /// The steps of a subagent, as its tab shows them.
    fn tab_steps<'a>(&'a self, subagent: &SubagentStepDto) -> Vec<&'a StepDto> {
        let turn = self
            .view
            .as_ref()
            .and_then(|view| view.turn(&subagent.turn_id));
        let steps = match turn {
            Some(turn) => self.lane_steps(turn, &subagent.subagent_id),
            None => self
                .lanes
                .get(&(subagent.turn_id.clone(), subagent.subagent_id.clone()))
                .map(|steps| steps.iter().collect())
                .unwrap_or_default(),
        };
        unmarked(steps)
    }

    /// The rows of a subagent's tab, with the read and search calls folded
    /// into groups as in main.
    fn tab_entries<'a>(&'a self, subagent: &SubagentStepDto) -> Vec<Entry<'a>> {
        self.grouped(
            self.tab_steps(subagent)
                .into_iter()
                .map(|step| (0, step))
                .collect(),
        )
    }

    /// The rows of an open turn: its shown steps, with the read and search
    /// calls folded into groups.
    fn entries<'a>(&'a self, turn: &'a TurnDto) -> Option<Vec<Entry<'a>>> {
        Some(self.grouped(self.shown_steps(turn)?))
    }

    /// Every item the cursor can be on, in screen order: each turn, and the
    /// steps of each open turn under it. In a subagent's tab, its steps.
    fn items(&self) -> Vec<Item> {
        if self.turns().iter().any(segmented)
            || !self.lane_turns.is_empty()
            || self.permission().is_some()
        {
            return self.transcript_items();
        }
        let mut items = Vec::new();
        if let Some(subagent) = self.shown_subagent() {
            self.entry_items(&subagent.turn_id, self.tab_entries(subagent), &mut items);
            return items;
        }
        for turn in self.turns() {
            let item = Item::Turn(turn.id.clone());
            let open = self.open.contains(&item);
            if turn.prompt.is_some() && !from_console(turn) {
                items.push(Item::Prompt(turn.id.clone()));
            }
            items.push(item);
            // A turn's notices are rows of their own, open or folded, oldest
            // first, as the transcript draws them.
            for notice in turn.notices.iter().rev() {
                items.push(Item::Step {
                    turn: turn.id.clone(),
                    step: step_id(notice).to_string(),
                });
            }
            if open {
                self.entry_items(&turn.id, self.entries(turn).unwrap_or_default(), &mut items);
            }
        }
        items
    }

    /// The items of the rows of `entries` of the turn `turn`, with the
    /// steps of each open group.
    fn entry_items(&self, turn: &str, entries: Vec<Entry<'_>>, items: &mut Vec<Item>) {
        for entry in entries {
            let item = entry.item(turn);
            let open = self.open.contains(&item);
            items.push(item);
            match &entry {
                Entry::Group(steps) if open => {
                    for step in steps {
                        items.push(Item::Step {
                            turn: turn.to_string(),
                            step: step_id(step).to_string(),
                        });
                    }
                }
                _ => {}
            }
        }
    }

    /// A step of a turn, of its own lane or of one of its subagents. A
    /// subagent's steps are found also where the view holds no turn of
    /// them.
    fn step(&self, turn: &str, step: &str) -> Option<&StepDto> {
        self.held_steps(turn).find(|held| step_id(held) == step)
    }

    /// Every step the console holds of the turn `turn`: its notices, its
    /// own steps and the steps read of its subagents.
    fn held_steps<'a>(&'a self, turn: &str) -> impl Iterator<Item = &'a StepDto> + use<'a> {
        let shown = self.view.as_ref().and_then(|view| view.turn(turn));
        let turn = turn.to_string();
        let own = shown.into_iter().flat_map(|shown| {
            shown
                .notices
                .iter()
                .chain(self.steps_of(shown).unwrap_or_default())
                .chain(shown.steps.iter())
                .chain(shown.attention.iter())
                .chain(shown.shown.iter())
        });
        let lanes = self
            .lanes
            .iter()
            .filter({
                let turn = turn.clone();
                move |((held, _), _)| *held == turn
            })
            .flat_map(|(_, steps)| steps.iter());
        let lane_entries = self
            .lane_turns
            .iter()
            .filter({
                let turn = turn.clone();
                move |((held, _), _)| *held == turn
            })
            .flat_map(|(_, turn)| {
                turn.steps
                    .iter()
                    .chain(turn.shown.iter())
                    .chain(turn.notices.iter())
                    .chain(turn.attention.iter())
            });
        own.chain(lanes).chain(lane_entries).chain(
            self.runs
                .iter()
                .filter(move |(item, _)| item.turn() == turn)
                .flat_map(|(_, read)| read.result.as_ref().ok().into_iter().flatten()),
        )
    }

    /// The permission that asked about a call, where the turn holds it.
    fn permission_of<'a>(&'a self, turn: &str, id: &str) -> Option<&'a PermissionStepDto> {
        self.held_steps(turn).find_map(|step| match step {
            StepDto::Permission(permission) if permission.id == id => Some(permission),
            _ => None,
        })
    }

    /// The plan above the input: the newest plan with an entry still open, or a
    /// markdown plan with text, which never closes.
    fn plan(&self) -> Option<&PlanDto> {
        self.view
            .as_ref()?
            .plans()
            .iter()
            .filter(|plan| {
                !plan.removed
                    && match plan.variant {
                        PlanVariant::Entries => {
                            plan.entries.iter().any(|entry| entry.status != "completed")
                        }
                        PlanVariant::Markdown => plan
                            .markdown
                            .as_deref()
                            .is_some_and(|text| !text.trim().is_empty()),
                    }
            })
            .max_by(|a, b| a.updated_at.cmp(&b.updated_at))
    }

    fn pending_for_step<'a>(
        &'a self,
        turn: &str,
        step: &'a StepDto,
    ) -> Option<&'a PermissionStepDto> {
        let permission = match step {
            StepDto::Permission(p) => Some(p),
            StepDto::ToolCall(call) => call
                .permission
                .as_deref()
                .and_then(|id| self.permission_of(turn, id)),
            _ => None,
        };
        permission.filter(|p| p.state == PermissionState::Pending)
    }

    fn grouped<'a>(&self, steps: Vec<(usize, &'a StepDto)>) -> Vec<Entry<'a>> {
        let mut entries = Vec::new();
        let mut ordinary = Vec::new();
        for (depth, step) in steps {
            if self
                .pending_for_step(crate::trajectory::step_turn(step), step)
                .is_some()
            {
                entries.extend(grouped(std::mem::take(&mut ordinary)));
                entries.push(Entry::Step(depth, step));
            } else {
                ordinary.push((depth, step));
            }
        }
        entries.extend(grouped(ordinary));
        entries
    }

    fn pending_permissions(&self) -> Vec<&PermissionStepDto> {
        let mut permissions: Vec<_> = self
            .turns()
            .iter()
            .flat_map(|turn| self.held_steps(&turn.id))
            .filter_map(|step| match step {
                StepDto::Permission(p) if p.state == PermissionState::Pending => Some(p),
                _ => None,
            })
            .collect();
        permissions.sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)));
        permissions.dedup_by(|a, b| a.id == b.id);
        permissions
    }

    /// Whether the live question or permission still waits for an answer:
    /// one whose answer is sent waits no more, though it stays drawn.
    fn live_waits(&self) -> bool {
        match self.question_has_keys() {
            true => self.question().is_some(),
            false => self
                .permission()
                .is_some_and(|p| !self.answered_permissions.contains_key(&p.id)),
        }
    }

    fn live_step(&self) -> Option<(String, String, String)> {
        if !self.question_has_keys()
            && let Some(p) = self.permission()
        {
            let (lane, id) = self
                .held_steps(&p.turn_id)
                .find_map(|step| match step {
                    StepDto::ToolCall(call) if call.permission.as_deref() == Some(&p.id) => {
                        Some((call.lane.clone(), call.id.clone()))
                    }
                    _ => None,
                })
                .unwrap_or_else(|| (p.lane.clone(), p.id.clone()));
            return Some((p.turn_id.clone(), lane, id));
        }
        let (q, _) = self.question()?;
        Some((q.turn_id.clone(), q.lane.clone(), q.id.clone()))
    }

    /// The pending permission, while the session can still be answered.
    fn permission(&self) -> Option<&PermissionStepDto> {
        if self.has_ended() {
            return None;
        }
        let permissions = self.pending_permissions();
        permissions
            .iter()
            .copied()
            .find(|p| self.live_item.as_deref() == Some(&p.id))
            .or_else(|| permissions.first().copied())
    }

    /// The open questions of the session, oldest first.
    fn open_questions(&self) -> Vec<&QuestionStepDto> {
        if self.has_ended() {
            return Vec::new();
        }
        let mut questions: Vec<&QuestionStepDto> = self
            .turns()
            .iter()
            .flat_map(|turn| self.held_steps(&turn.id))
            .filter_map(|step| match step {
                StepDto::Question(question)
                    if question.state == QuestionState::Open
                        && !self.answered_questions.contains(&question.request_id) =>
                {
                    Some(question)
                }
                _ => None,
            })
            .collect();
        questions.sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)));
        questions.dedup_by(|a, b| a.id == b.id);
        questions
    }

    /// The live question, or the oldest open question.
    fn question(&self) -> Option<(&QuestionStepDto, Option<Form>)> {
        let questions = self.open_questions();
        let question = questions
            .iter()
            .copied()
            .find(|q| self.live_item.as_deref() == Some(&q.request_id))
            .or_else(|| questions.first().copied())?;
        let form = self.forms.get(&question.request_id).map(|form| {
            (
                form.message.clone(),
                fields::form_fields(&form.schema, &form.message),
            )
        });
        Some((question, form))
    }

    /// A pending permission keeps its keys until the user selects an open question.
    fn question_has_keys(&self) -> bool {
        self.question().is_some_and(|(question, _)| {
            self.permission().is_none()
                || self.live_item.as_deref() == Some(question.request_id.as_str())
        })
    }

    /// Keep the selected question or permission live when the cursor leaves it.
    fn activate_item(&mut self) {
        self.layout.borrow_mut().item_waiting = None;
        let Some(Item::Step { turn, step }) = &self.cursor else {
            return;
        };
        if let Some(id) = self.pending_permissions().into_iter().find_map(|p| {
            let on_call = self.held_steps(turn).any(|held| matches!(held,
                StepDto::ToolCall(call) if &call.id == step && call.permission.as_deref() == Some(&p.id)));
            (&p.id == step || on_call).then(|| p.id.clone())
        }) {
            self.live_item = Some(id);
            if let Some(p) = self.permission() {
                self.picked = (p.id.clone(), safe_pick(p));
            }
        } else if let Some(q) = self.open_questions().into_iter().find(|q| &q.id == step) {
            self.live_item = Some(q.request_id.clone());
        }
    }

    /// Return to the tab and turn that contain the live item.
    fn reveal_live_item(&mut self) {
        let Some((turn, lane, _)) = self.live_step() else {
            return;
        };
        let tab = (lane != MAIN_LANE && self.has_tab(&lane)).then(|| lane.clone());
        let in_tab = tab.is_some();
        self.show(tab);
        // The call is in the fold of its run: showing it opens the run.
        let (_, _, id) = self.live_step().unwrap_or_default();
        let key = (turn.clone(), lane.clone());
        self.unread_reveal =
            (in_tab && !self.lane_turns.contains_key(&key)).then(|| (key, id.clone()));
        let runs: Vec<Item> = self
            .turns()
            .iter()
            .find(|held| held.id == turn && lane == MAIN_LANE)
            .or_else(|| self.lane_turns.get(&(turn.clone(), lane.clone())))
            .map(|turn| {
                turn.segments
                    .iter()
                    .filter_map(|segment| match segment {
                        TurnSegmentDto::Run(run) => Some(run),
                        _ => None,
                    })
                    .filter(|run| {
                        self.run_steps(turn, run)
                            .iter()
                            .any(|step| crate::trajectory::step_id(step) == id)
                    })
                    .map(|run| Self::run_item(turn, run))
                    .collect()
            })
            .unwrap_or_default();
        self.open.extend(runs);
        self.open.insert(Item::Turn(turn));
        self.reveal.set(false);
        self.reveal_item.set(true);
    }

    /// Finish the reveal that waited for the read of `lane`, while its tab
    /// still shows and its item is still live.
    fn lane_arrived(&mut self, lane: &Lane) {
        let Some((_, id)) = self.unread_reveal.take_if(|(held, _)| held == lane) else {
            return;
        };
        if self.tab.as_ref() == Some(&lane.1) && self.live_step().is_some_and(|live| live.2 == id) {
            self.reveal_live_item();
        }
    }

    /// Handle one terminal event other than a resize. The caller does what
    /// the answer asks for.
    pub fn event(&mut self, event: TermEvent) -> Action {
        match event {
            TermEvent::Key(key) => self.key(key),
            TermEvent::Paste(_) if self.keys_open => Action::None,
            TermEvent::Paste(text) => {
                self.armed = false;
                self.zone = Zone::Input;
                if let Some(action) = self.pasted_image(&text) {
                    return action;
                }
                self.input.paste(&text);
                self.edited();
                Action::None
            }
            TermEvent::Mouse(mouse) => self.mouse(mouse),
            _ => Action::None,
        }
    }

    /// Handle one key press.
    pub fn key(&mut self, key: KeyEvent) -> Action {
        if key.kind == KeyEventKind::Release {
            return Action::None;
        }
        self.selection = None;
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        // Ctrl-C twice, so that one of them cannot throw away a half-typed
        // prompt. Ctrl-D leaves only when the input box is empty.
        if ctrl && key.code == KeyCode::Char('c') {
            return match std::mem::replace(&mut self.armed, true) {
                true => Action::Quit,
                false => Action::None,
            };
        }
        self.armed = false;
        if ctrl && key.code == KeyCode::Char('d') {
            return if self.input.is_empty() {
                Action::Quit
            } else {
                Action::None
            };
        }
        if ctrl && key.code == KeyCode::Char('t') {
            self.plan_open = !self.plan_open && self.plan().is_some();
            return Action::None;
        }
        if ctrl && key.code == KeyCode::Char('o') {
            let run = self
                .transcript_items()
                .into_iter()
                .rev()
                .find(|item| matches!(item, Item::Run { .. }));
            if let Some(item) =
                run.or_else(|| self.turns().last().map(|turn| Item::Turn(turn.id.clone())))
            {
                self.toggle(item);
            }
            return Action::None;
        }
        // The picker and the list of keys each take every key until they
        // close, and the screen under them stays as it was.
        if ctrl && key.code == KeyCode::Char('g') && !self.keys_open {
            self.toggle_settings();
            return Action::None;
        }
        if self.picker.is_some() {
            return self.settings_key(key);
        }
        if !self.keys_open && ctrl && matches!(key.code, KeyCode::Char('n' | 'p')) {
            self.cycle(key.code == KeyCode::Char('n'));
            return Action::None;
        }
        if self.keys_open {
            let at = self.keys_scroll.get();
            match key.code {
                KeyCode::Esc | KeyCode::Char('?') => self.keys_open = false,
                KeyCode::Up | KeyCode::Char('k') => self.keys_scroll.set(at.saturating_sub(1)),
                KeyCode::Down | KeyCode::Char('j') => self.keys_scroll.set(at + 1),
                KeyCode::PageUp => self.keys_scroll.set(at.saturating_sub(10)),
                KeyCode::PageDown => self.keys_scroll.set(at + 10),
                KeyCode::Home => self.keys_scroll.set(0),
                KeyCode::End => self.keys_scroll.set(usize::MAX),
                _ => {}
            }
            return Action::None;
        }
        let plain = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        if key.code == KeyCode::Char('?')
            && plain
            && (self.zone == Zone::Transcript || self.input.is_empty())
        {
            self.keys_open = true;
            self.keys_scroll.set(0);
            return Action::None;
        }
        if key.code == KeyCode::Esc {
            let dismissed = self.dismiss_refused();
            if dismissed || !self.notices.is_empty() {
                self.notices.clear();
                return Action::None;
            }
        }
        if key.code == KeyCode::Esc && self.tab.is_some() {
            self.show(None);
            return Action::None;
        }
        if queue::opens_queue(key) {
            match self.zone {
                Zone::Queue => self.zone = Zone::Input,
                _ => self.focus_queue(),
            }
            return Action::None;
        }
        if attach::opens_attached(key) {
            self.focus_attached();
            return Action::None;
        }
        if self.zone == Zone::Queue {
            return self.queue_key(key);
        }
        if self.zone == Zone::Attachments && !sends_now(key) {
            return self.attached_key(key);
        }
        // The key that sends now is the same in both zones.
        if sends_now(key) {
            return self.input_key(key);
        }
        match key.code {
            KeyCode::PageUp => {
                self.page(false);
                return Action::None;
            }
            KeyCode::PageDown => {
                self.page(true);
                return Action::None;
            }
            _ => {}
        }
        // End with an empty box returns the transcript to its newest line.
        if key.code == KeyCode::End
            && self.zone == Zone::Input
            && self.input.is_empty()
            && self.question().is_none()
        {
            self.unfold.replace(None);
            self.follow();
            return Action::None;
        }
        if ctrl
            && key.code == KeyCode::Char('x')
            && let Some(subagent_id) = self.cancellable_subagent()
        {
            return Action::CancelSubagent(subagent_id);
        }
        match self.zone {
            Zone::Input | Zone::Queue | Zone::Attachments => self.input_key(key),
            Zone::Transcript => {
                let action = self.transcript_key(key);
                self.activate_item();
                action
            }
        }
    }

    fn input_key(&mut self, key: KeyEvent) -> Action {
        // The key that sends now does what Enter does, and marks a prompt.
        let now = sends_now(key);
        let key = match now {
            true => KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
            false => key,
        };
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let modified_enter = key
            .modifiers
            .intersects(KeyModifiers::SHIFT | KeyModifiers::ALT);

        if let Some(action) = self.form_key(key) {
            self.edited();
            return action;
        }

        if !self.question_has_keys()
            && let Some(permission) = self.permission()
        {
            if matches!(
                key.code,
                KeyCode::Up | KeyCode::Down | KeyCode::Char('1'..='9') | KeyCode::Enter
            ) && self.layout.borrow().item_waiting.is_some()
            {
                self.reveal_live_item();
                return Action::None;
            }
            let count = permission.options.len();
            let picked = self.picked.1;
            match key.code {
                KeyCode::Up => {
                    self.picked.1 = Some(picked.unwrap_or_default().saturating_sub(1));
                    return Action::None;
                }
                KeyCode::Down => {
                    let next = picked.map_or(0, |at| at + 1);
                    self.picked.1 = Some(next.min(count.saturating_sub(1)));
                    return Action::None;
                }
                KeyCode::Char(digit @ '1'..='9') => {
                    let index = digit as usize - '1' as usize;
                    if index < count {
                        self.picked.1 = Some(index);
                    }
                    return Action::None;
                }
                KeyCode::Enter => {
                    // The daemon holds one receiver for the session and an answer
                    // names no request, so two pending permissions cannot be told apart.
                    if !self.answerable.get() || self.pending_permissions().len() > 1 {
                        return Action::None;
                    }
                    let sent = picked
                        .and_then(|at| permission.options.get(at))
                        .map(|option| (permission.id.clone(), option.id.clone()));
                    return self.permission_sent(sent);
                }
                _ => {}
            }
        }

        // A login takes its keys only in an empty box, where the key that
        // sends now does nothing.
        if !now && let Some(action) = self.login_key(key) {
            return action;
        }

        if ctrl && key.code == KeyCode::Char('v') && self.takes_attachments() {
            return self.attach_typed();
        }

        if let Some(action) = self.file_key(key) {
            return action;
        }
        if let Some(action) = self.suggest_key(key) {
            return action;
        }
        let action = match key.code {
            KeyCode::Tab => {
                self.focus_transcript();
                Action::None
            }
            KeyCode::Esc if self.running() => Action::Cancel,
            KeyCode::Enter if modified_enter => {
                self.input.newline();
                Action::None
            }
            KeyCode::Char('j' | '\n') if ctrl => {
                self.input.newline();
                Action::None
            }
            KeyCode::Enter if self.input.remove_trailing_backslash() => {
                self.input.newline();
                Action::None
            }
            KeyCode::Enter
                if !now && !self.attached.is_empty() && self.input.joined().trim().is_empty() =>
            {
                self.say(attach::NEEDS_TEXT);
                Action::None
            }
            KeyCode::Enter => match self.input.take() {
                Some(text) => {
                    self.pending.push_back(text.clone());
                    self.follow();
                    self.submitted(text, now)
                }
                None if now && self.login().is_none() => self.send_first_queued(),
                None => Action::None,
            },
            _ => {
                self.input.key(key);
                Action::None
            }
        };
        self.edited();
        action
    }

    /// What sends the prompt `text`, with the attachments of the draft.
    fn submitted(&mut self, text: String, now: bool) -> Action {
        if self.attached.is_empty() {
            return match now {
                true => Action::SendNow(text),
                false => Action::Send(text),
            };
        }
        self.zone = Zone::Input;
        Action::SendAttached {
            text,
            attachments: std::mem::take(&mut self.attached),
            delivery: match now {
                true => InputDelivery::Now,
                false => InputDelivery::Queue,
            },
        }
    }

    /// Give the keys to the transcript, its cursor on the newest turn where
    /// it is on no item, or in a subagent's tab on its newest step.
    fn focus_transcript(&mut self) {
        self.zone = Zone::Transcript;
        let items = self.items();
        if self
            .cursor
            .as_ref()
            .is_none_or(|cursor| !items.contains(cursor))
        {
            self.cursor = self.end(true);
        }
        self.activate_item();
        self.reveal.set(true);
    }

    /// The first or the last item a cursor goes to: a turn in main, and a
    /// step in a subagent's tab.
    fn end(&self, last: bool) -> Option<Item> {
        if self.tab.is_some() || self.turns().iter().any(segmented) {
            let items = self.items();
            return match last {
                true => items.last().cloned(),
                false => items.first().cloned(),
            };
        }
        let turn = match last {
            true => self.turns().last(),
            false => self.turns().first(),
        };
        turn.map(|turn| Item::Turn(turn.id.clone()))
    }

    fn transcript_key(&mut self, key: KeyEvent) -> Action {
        let plain = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        match key.code {
            KeyCode::Up | KeyCode::Char('k') if plain => self.walk(false),
            KeyCode::Down | KeyCode::Char('j') if plain => self.walk(true),
            KeyCode::Enter if matches!(self.cursor, Some(Item::Run { .. })) => {
                if let Some(item) = self.cursor.clone() {
                    self.toggle(item);
                }
            }
            KeyCode::Enter | KeyCode::Right => {
                if let Some(tab) = self.cursor.as_ref().and_then(|item| self.tab_of(item)) {
                    self.show(Some(tab));
                } else if let Some(cursor) = self.cursor.clone() {
                    // An open step shows its detail whole at the second
                    // press.
                    if matches!(cursor, Item::Step { .. }) && self.open.contains(&cursor) {
                        self.whole.insert(cursor.clone());
                    }
                    self.open_item(cursor);
                }
            }
            KeyCode::Char('r') if plain => {
                if let Some(Item::Step { turn, step }) = self.cursor.clone()
                    && let Some(StepDto::ToolCall(call)) = self.step(&turn, &step)
                {
                    let id = call.id.clone();
                    if !self.raw.remove(&id) {
                        self.raw.insert(id);
                    }
                    self.open_item(Item::Step { turn, step });
                }
            }
            KeyCode::Left => match self.cursor.clone() {
                // A click on the more-lines row shows an item whole without
                // opening it, so Left folds either.
                Some(cursor) if self.open.contains(&cursor) || self.whole.contains(&cursor) => {
                    self.pin(&cursor);
                    self.unfold.replace(None);
                    self.open.remove(&cursor);
                    self.whole.remove(&cursor);
                }
                Some(item @ Item::Step { .. }) => {
                    // The cursor goes to the run or the turn of the step,
                    // where it is drawn.
                    let items = self.items();
                    let turn = Item::Turn(item.turn().to_string());
                    let parent = items
                        .iter()
                        .position(|held| held == &item)
                        .and_then(|at| {
                            items[..at].iter().rev().find(|held| {
                                matches!(held, Item::Run { .. })
                                    || (self.tab.is_none() && **held == turn)
                            })
                        })
                        .cloned();
                    if let Some(parent) = parent {
                        self.cursor = Some(parent);
                        self.reveal.set(true);
                    }
                }
                _ => {}
            },
            KeyCode::Home => {
                self.unfold.replace(None);
                self.cursor = self.end(false);
                self.reveal.set(true);
            }
            KeyCode::End => {
                self.unfold.replace(None);
                self.cursor = self.end(true);
                self.follow();
            }
            KeyCode::Char('y') if plain => {
                if let Some(text) = self.cursor.as_ref().and_then(|item| self.copied(item)) {
                    return Action::Copy(text);
                }
            }
            KeyCode::Tab | KeyCode::Esc => self.zone = Zone::Input,
            KeyCode::Char(_) if plain => {
                // A typed character is the start of a prompt.
                self.zone = Zone::Input;
                self.input.key(key);
                self.edited();
            }
            _ => {}
        }
        Action::None
    }

    /// Move the cursor to the next item, or the one before it.
    fn walk(&mut self, down: bool) {
        self.unfold.replace(None);
        let items = self.items();
        let at = self
            .cursor
            .as_ref()
            .and_then(|cursor| items.iter().position(|item| item == cursor));
        let next = match (at, down) {
            (None, _) => items.len().checked_sub(1),
            (Some(at), true) => Some((at + 1).min(items.len().saturating_sub(1))),
            (Some(at), false) => Some(at.saturating_sub(1)),
        };
        self.cursor = next.and_then(|at| items.get(at).cloned());
        self.activate_item();
        self.reveal.set(true);
    }

    fn open_item(&mut self, item: Item) {
        self.unfold(&item);
        self.open.insert(item);
        self.settle();
        self.reveal.set(true);
    }

    fn toggle(&mut self, item: Item) {
        if let Some(tab) = self.tab_of(&item) {
            self.show(Some(tab));
        } else if self.open.contains(&item) {
            self.pin(&item);
            self.unfold.replace(None);
            self.open.remove(&item);
            self.whole.remove(&item);
        } else {
            self.open_item(item);
        }
    }

    /// The plain text of an item: a turn as `ariadne session logs` prints
    /// it, with the steps it shows, and a step as it prints under its turn.
    fn copied(&self, item: &Item) -> Option<String> {
        let printer = Printer::new(chrono::Local);
        match item {
            Item::Text { turn, brief } => {
                let prompt = self.view.as_ref()?.turn(turn)?.prompt.as_ref()?;
                if *brief {
                    prompt.brief.clone()
                } else {
                    Some(
                        prompt
                            .text
                            .clone()
                            .unwrap_or_else(|| crate::trajectory::text(&prompt.content)),
                    )
                }
            }
            Item::Run { turn, .. } => Some(printer.turn(
                self.view.as_ref()?.turn(turn)?,
                self.loaded.get(turn).map(Vec::as_slice),
            )),
            Item::Turn(id) => {
                let turn = self.view.as_ref()?.turn(id)?;
                let steps = self
                    .open
                    .contains(item)
                    .then(|| self.steps_of(turn))
                    .flatten();
                Some(printer.turn(turn, steps))
            }
            Item::Prompt(id) => {
                let prompt = self.view.as_ref()?.turn(id)?.prompt.as_ref()?;
                Some(
                    prompt
                        .text
                        .clone()
                        .unwrap_or_else(|| crate::trajectory::text(&prompt.content)),
                )
            }
            Item::Step { turn, step } => Some(match self.step(turn, step)? {
                StepDto::Message(message) => crate::trajectory::text(&message.content),
                StepDto::Question(question) => question.question.clone(),
                step => printer.step(step),
            }),
            Item::Group { turn, first } => {
                let entries = match self.shown_subagent() {
                    Some(subagent) => self.tab_entries(subagent),
                    None => self.entries(self.view.as_ref()?.turn(turn)?)?,
                };
                let steps = entries.iter().find_map(|entry| match entry {
                    Entry::Group(steps) if step_id(steps[0]) == first => Some(steps),
                    _ => None,
                })?;
                Some(steps.iter().map(|step| printer.step(step)).collect())
            }
        }
    }

    /// Whether `row` is on the open checklist of the plan.
    fn over_plan(&self, row: u16) -> bool {
        let plan = self.layout.borrow().plan;
        self.plan_open && row >= plan.y && row < plan.y + plan.height
    }

    fn mouse(&mut self, mouse: MouseEvent) -> Action {
        if self.keys_open || self.picker.is_some() {
            return Action::None;
        }
        match mouse.kind {
            // The wheel over an open checklist scrolls the plan, and
            // anywhere else the transcript.
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown if self.over_plan(mouse.row) => {
                let at = self.plan_scroll.get();
                let notch = WHEEL.min(self.plan_shown.get()).max(1);
                self.plan_scroll.set(match mouse.kind {
                    MouseEventKind::ScrollUp => at.saturating_sub(notch),
                    _ => at + notch,
                });
            }
            MouseEventKind::ScrollUp => self.scroll_by(WHEEL, false),
            MouseEventKind::ScrollDown => self.scroll_by(WHEEL, true),
            MouseEventKind::Drag(MouseButton::Left) => self.drag(mouse.column, mouse.row),
            MouseEventKind::Up(MouseButton::Left) => return self.release(),
            MouseEventKind::Down(MouseButton::Left) => {
                // A new click clears the selection, and one in the
                // transcript starts the next.
                self.selection = None;
                let link = {
                    let layout = self.layout.borrow();
                    let (row, links) = &layout.strip;
                    links
                        .iter()
                        .filter(|_| mouse.row == *row)
                        .find(|(from, to, _)| (*from..*to).contains(&mouse.column))
                        .map(|(_, _, tab)| tab.clone())
                };
                if let Some(tab) = link {
                    self.show(tab);
                    return Action::None;
                }
                if self.layout.borrow().item_waiting == Some(mouse.row) {
                    self.reveal_live_item();
                    return Action::None;
                }
                // A click on the sign of new lines returns to the end.
                if self.layout.borrow().sign == Some(mouse.row) {
                    self.unfold.replace(None);
                    self.follow();
                    return Action::None;
                }
                let plan = self.layout.borrow().plan;
                if mouse.row >= plan.y && mouse.row < plan.y + plan.height {
                    self.plan_open = !self.plan_open;
                    return Action::None;
                }
                let pressed = {
                    let layout = self.layout.borrow();
                    let area = layout.area;
                    (mouse.row >= area.y && mouse.row < area.y + area.height).then(|| {
                        let line = layout.top + usize::from(mouse.row - area.y);
                        let item = layout
                            .items
                            .get(line)
                            .cloned()
                            .flatten()
                            .map(|item| (item, layout.heads[line], layout.more[line]));
                        (item, layout.choices.get(line).cloned().flatten())
                    })
                };
                match pressed {
                    // The press starts a selection, and the release clicks.
                    Some((click, choice)) => self.press(mouse.column, mouse.row, click, choice),
                    // A click under the transcript is a click on the input.
                    None => self.zone = Zone::Input,
                }
            }
            _ => {}
        }
        Action::None
    }

    /// A click on an item of the transcript: it selects the block, and only
    /// a click on its head toggles it.
    fn click(&mut self, (item, head, more): select::Click) {
        self.zone = Zone::Transcript;
        self.cursor = Some(item.clone());
        self.activate_item();
        if more {
            self.unfold(&item);
            self.whole.insert(item);
        } else if head {
            self.toggle(item);
        }
    }

    /// A click on an option of a picker. On a permission it answers with the
    /// option, as Enter does on its pick. On a question it picks the choice,
    /// answers a single one and checks a multi-select one, as its number and
    /// Space do. With text in the box, it only picks: Enter then decides.
    fn choose(&mut self, choice: Choice) -> Action {
        self.zone = Zone::Input;
        self.layout.borrow_mut().item_waiting = None;
        match choice {
            Choice::Permission(id, at, whole) => {
                self.live_item = Some(id.clone());
                self.picked = (id.clone(), Some(at));
                // A permission whose call is out of view scrolls back first,
                // as its keys do.
                if !self.live_item_visible() {
                    self.reveal_live_item();
                    return Action::None;
                }
                // An answer names no request: with two pending, it cannot
                // tell them apart, as Enter cannot.
                if !whole || self.pending_permissions().len() > 1 {
                    return Action::None;
                }
                let sent = self
                    .permission()
                    .filter(|permission| permission.id == id)
                    .and_then(|permission| permission.options.get(at))
                    .map(|option| (id, option.id.clone()));
                self.permission_sent(sent)
            }
            Choice::Question(id, at) => self.form_click(id, at),
            Choice::Login(at) => self.login_pick(at),
        }
    }

    /// What the console prints as it closes: the turns this attach showed,
    /// folded, the newest [`FAREWELL_TURNS`] of them, and where the rest is.
    pub fn farewell<Tz>(&self, printer: &Printer<Tz>) -> String
    where
        Tz: TimeZone,
        Tz::Offset: Display,
    {
        let skip = self.shown.len().saturating_sub(FAREWELL_TURNS);
        let mut out: String = self
            .shown
            .values()
            .skip(skip)
            .map(|turn| printer.turn(turn, None))
            .collect();
        out.push_str(&format!(
            "every turn of the session, with its steps: ariadne session logs {} --steps\n",
            self.id
        ));
        out
    }
}

/// The option a new permission starts on: the first that allows once, else
/// the first that grants nothing for good, else none. Enter on a new
/// request never gives a lasting allow by itself.
fn safe_pick(permission: &PermissionStepDto) -> Option<usize> {
    let kind = |at: &usize| permission.options[*at].kind.as_deref();
    let options = 0..permission.options.len();
    options
        .clone()
        .find(|at| kind(at) == Some("allow_once"))
        .or_else(|| options.clone().find(|at| kind(at) != Some("allow_always")))
}

/// The lane a step is in: the session's own, or a subagent's id.
fn lane_of(step: &StepDto) -> &str {
    match step {
        StepDto::Message(step) => &step.lane,
        StepDto::Thought(step) => &step.lane,
        StepDto::ToolCall(step) => &step.lane,
        StepDto::Permission(step) => &step.lane,
        StepDto::Question(step) => &step.lane,
        StepDto::Note(step) => &step.lane,
        StepDto::Error(step) => &step.lane,
        StepDto::Subagent(step) => &step.lane,
        StepDto::Compaction(step) => &step.lane,
    }
}

/// `steps` without each permission whose call carries its picker or answer mark.
fn unmarked(steps: Vec<&StepDto>) -> Vec<&StepDto> {
    let calls: HashSet<&str> = steps
        .iter()
        .filter_map(|step| match step {
            StepDto::ToolCall(call) => call.permission.as_deref(),
            _ => None,
        })
        .collect();
    steps
        .into_iter()
        .filter(|step| {
            !matches!(step, StepDto::Permission(permission)
                if calls.contains(permission.id.as_str()))
        })
        .collect()
}

/// The item nearest to `gone` in `seen` that `items` still holds: the one
/// above it first, then the one below, at each distance. An item that
/// `seen` lacks goes to an item of its turn.
fn nearest(seen: &[Item], gone: &Item, items: &[Item]) -> Option<Item> {
    let drawn = |item: &Item| items.contains(item);
    let Some(at) = seen.iter().position(|item| item == gone) else {
        return items
            .iter()
            .find(|item| item.turn() == gone.turn())
            .cloned();
    };
    (1..=seen.len())
        .flat_map(|distance| [at.checked_sub(distance), Some(at + distance)])
        .flatten()
        .filter_map(|at| seen.get(at))
        .find(|item| drawn(item))
        .cloned()
}

/// Older hosts omit segments. Keep their summaries when they carry activity.
fn segmented(turn: &TurnDto) -> bool {
    !turn.segments.is_empty()
        || (turn.activity.steps == 0 && turn.answer.is_empty() && turn.steps.is_empty())
}

/// Whether a step is still under way.
fn is_live(step: &StepDto) -> bool {
    !crate::trajectory::settled(step)
        || matches!(step, StepDto::Permission(permission) if permission.state == PermissionState::Pending)
}

/// One turn of the loop: whichever of the things the console waits on
/// happened first.
enum Step {
    /// A read of the host ended, with its number.
    Read(u64, reads::Read),
    Frame(Frame),
    Ended,
    Event(TermEvent),
    Closed,
    Tick,
}

/// Run the console until the session ends, the source ends, or the user
/// leaves.
///
/// The source, the host and the event stream are arguments, so a test
/// scripts all three, and the terminal is any ratatui backend: the process
/// terminal, a socket, or a test buffer.
pub async fn drive<B, S, H, E>(
    terminal: &mut Terminal<B>,
    source: S,
    host: &mut H,
    events: E,
    app: &mut App,
) -> Result<()>
where
    B: Backend,
    B::Error: Send + Sync + 'static,
    S: Stream<Item = Result<Frame>>,
    H: Host + Sync,
    E: Stream<Item = std::io::Result<TermEvent>> + Unpin,
{
    app.attaches = host.attaches();
    let mut source = std::pin::pin!(source);
    let mut ticker = interval(TICK);

    // The stream opens with its snapshot. Take it before any key, so the
    // first thing drawn is the trajectory as it stands. A session that had
    // already ended is over here: the host prints its turns on the way out.
    let ended = match source.next().await {
        Some(frame) => app.frame(frame?),
        None => false,
    };
    if ended {
        return Ok(());
    }

    // The frames and the terminal events in turn, so a stream that sends
    // with no pause leaves room for each key and click.
    let frames = source
        .map(|frame| frame.map(Step::Frame))
        .chain(futures_util::stream::once(async { Ok(Step::Ended) }));
    let events = events
        .map(|event| match event {
            Ok(event) => Ok(Step::Event(event)),
            Err(_) => Ok(Step::Closed),
        })
        .chain(futures_util::stream::once(async { Ok(Step::Closed) }));
    let mut steps = std::pin::pin!(futures_util::stream::select(frames, events));
    let host: &H = host;
    let mut reads = reads::Reads::new();

    // Each pass draws the screen one time, starts the reads it asks for,
    // and takes one event: a read that ended, a frame, a terminal event or
    // a tick. A read that has ended goes first, and one still under way
    // holds back nothing.
    loop {
        terminal.draw(|frame| app.render(frame))?;
        app.settle_runs();
        reads.start(app, host);

        let step = tokio::select! {
            biased;
            Some((number, read)) = reads.under_way().next() => Step::Read(number, read),
            step = steps.next() => step.unwrap_or(Ok(Step::Ended))?,
            _ = ticker.tick() => Step::Tick,
        };

        match step {
            Step::Read(number, read) => {
                if let Some(read) = reads.ended(number, read) {
                    app.took(read);
                }
            }
            Step::Frame(frame) => {
                if matches!(frame, Frame::Snapshot(..)) {
                    reads.reconnected();
                }
                if app.frame(frame) {
                    return Ok(());
                }
            }
            // A resize draws the whole screen again, from the view, at the
            // new size.
            Step::Event(TermEvent::Resize(..)) => {
                terminal.autoresize()?;
                terminal.clear()?;
            }
            Step::Event(event) => match app.event(event) {
                Action::None => {}
                Action::Quit => return Ok(()),
                Action::Send(text) => post(app, host, text, InputDelivery::Queue).await,
                Action::SendNow(text) => post(app, host, text, InputDelivery::Now).await,
                Action::SendAttached {
                    text,
                    attachments,
                    delivery,
                } => {
                    let sent = attachments.iter().map(|one| one.attachment.clone());
                    if let Err(reason) = host
                        .send_attached(text.clone(), sent.collect(), delivery)
                        .await
                    {
                        app.refused(&text, &reason);
                        app.attached = attachments;
                    }
                }
                Action::AttachImage { path, pasted } => match host.image(&path).await {
                    Ok(image) => app.image_read(&path, pasted.is_none(), image),
                    Err(reason) => app.image_refused(pasted, &reason),
                },
                Action::SendQueued(id) => {
                    if let Err(reason) = host.send_queued(&id).await {
                        queue::refused(app, host, &reason).await;
                    }
                }
                Action::RemoveQueued(id) => queue::remove(app, host, &id, false).await,
                Action::EditQueued(id) => queue::remove(app, host, &id, true).await,
                Action::MoveQueued { id, position } => {
                    if let Err(reason) = host.move_queued(&id, position).await {
                        queue::refused(app, host, &reason).await;
                    }
                }
                Action::Answer {
                    question_id,
                    answer,
                } => {
                    app.answer_sent(&question_id);
                    if let Err(reason) = host.answer(&question_id, answer).await {
                        app.answer_refused(&question_id);
                        app.failed(&reason);
                    }
                }
                // A refused request leaves an earlier one as it is, and
                // the methods on the screen.
                Action::Login(method_id) => match host.login(method_id).await {
                    Ok(()) => app.login_sent(),
                    Err(reason) => app.failed(&reason),
                },
                Action::Choose { option_id, value } => {
                    if let Err(reason) = host.choose(option_id, value).await {
                        app.failed(&reason);
                    }
                }
                Action::Cancel => host.cancel().await,
                Action::CancelSubagent(subagent_id) => host.cancel_subagent(&subagent_id).await,
                Action::Copy(text) => host.copy(text),
            },
            Step::Ended | Step::Closed => return Ok(()),
            Step::Tick => app.tick(),
        }
    }
}

/// Whether `key` is the one that sends the draft now: Ctrl-S, which every
/// terminal can send in raw mode.
fn sends_now(key: KeyEvent) -> bool {
    key.code == KeyCode::Char('s') && key.modifiers == KeyModifiers::CONTROL
}

/// Post `text`. A refused prompt is said under the transcript rather than
/// thrown: a console that closed itself on one bad post would take a
/// half-typed conversation with it.
async fn post<H: Host>(app: &mut App, host: &H, text: String, delivery: InputDelivery) {
    if let Err(reason) = host.send(text.clone(), delivery).await {
        app.refused(&text, &reason);
    }
}
