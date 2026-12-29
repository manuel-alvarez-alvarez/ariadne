//! The live state of the session around the input: the plan line above it,
//! which opens to the checklist, and the two status rows under the input.

use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use ariadne_api::trajectory::{
    PermissionState, PlanDto, PlanVariant, QuestionState, SessionStateDto, StepDto, ToolCallStatus,
    TurnState,
};
use ariadne_core::{Seat, SessionStatus};

use crate::theme::{self, ACCENT, ACTIVE, DIM, FAIL, SUCCESS, WARNING};
use crate::trajectory::View;
use crate::wrap;

use super::draw::{FOLDED, UNFOLDED, WAITS, prompt_line, took};

/// The plan above the input: one line while it is closed, and the line with
/// the checklist under it while it is open, no more than `most` rows. A
/// checklist taller than its room shows the entry lines from `scroll` on,
/// and a last row that counts the lines above and below. The answer holds
/// `scroll` kept in range, and how many entry lines show. A `markdown` plan
/// has its text where a checklist has its entries, and its first line as
/// its head.
pub(super) fn plan_lines(
    plan: &PlanDto,
    open: bool,
    scroll: usize,
    width: usize,
    most: usize,
    memo: &crate::markdown::Memo,
) -> (Vec<Line<'static>>, usize, usize) {
    if most == 0 {
        return (Vec::new(), 0, 0);
    }
    let mut lines = vec![head_of(plan, open, width)];
    if !open {
        return (lines, 0, 0);
    }
    let entries = body_of(plan, width, memo);
    if entries.len() < most {
        let shown = entries.len();
        lines.extend(entries);
        return (lines, 0, shown);
    }
    // The head and the count take two rows; the entries get the rest, and
    // at least one.
    let shown = most.saturating_sub(2).max(1);
    let scroll = scroll.min(entries.len() - shown);
    let below = entries.len() - shown - scroll;
    lines.extend(entries.into_iter().skip(scroll).take(shown));
    if lines.len() < most {
        lines.push(Line::styled(
            wrap::clip(
                &format!("  {scroll} above · {below} below · the wheel scrolls the plan"),
                width,
            ),
            DIM,
        ));
    }
    (lines, scroll, shown)
}

/// The head of a plan's line: its lead, then its counts and current entry;
/// for a `markdown` plan, its first line of words. The title is picked from
/// the text after its trust delimiters go, and it takes no separator when it
/// has no words.
fn head_of(plan: &PlanDto, open: bool, width: usize) -> Line<'static> {
    let fold = if open { UNFOLDED } else { FOLDED };
    match plan.variant {
        PlanVariant::Markdown => {
            let lead = format!("{fold}plan");
            let room = width.saturating_sub(wrap::width(&lead) + wrap::width(theme::SEPARATOR));
            let mut title = crate::markdown::brief_selected(
                plan.markdown.as_deref().unwrap_or_default(),
                room,
                Style::new(),
                prompt_line,
            );
            let lead = match title.width() {
                0 => lead,
                _ => format!("{lead}{}", theme::SEPARATOR),
            };
            title.spans.insert(0, Span::styled(lead, ACCENT));
            title
        }
        PlanVariant::Entries => {
            let done = plan
                .entries
                .iter()
                .filter(|entry| entry.status == "completed")
                .count();
            let current = plan
                .entries
                .iter()
                .find(|entry| entry.status == "in_progress")
                .or_else(|| {
                    plan.entries
                        .iter()
                        .find(|entry| entry.status != "completed")
                })
                .map(|entry| entry.content.clone())
                .unwrap_or_default();
            let lead = format!(
                "{fold}plan {done}/{}{}",
                plan.entries.len(),
                theme::SEPARATOR
            );
            let room = width.saturating_sub(wrap::width(&lead));
            let mut head = crate::markdown::brief(&current, room, Style::new());
            head.spans.insert(0, Span::styled(lead, ACCENT));
            head
        }
    }
}

/// The lines under a plan's line: its markdown, or its checklist's entries.
fn body_of(plan: &PlanDto, width: usize, memo: &crate::markdown::Memo) -> Vec<Line<'static>> {
    if plan.variant == PlanVariant::Markdown {
        return memo.render(plan.markdown.as_deref().unwrap_or_default(), width);
    }
    let mut entries = Vec::new();
    for entry in &plan.entries {
        let (mark, style) = match entry.status.as_str() {
            "completed" => (theme::PLAN_DONE, DIM),
            "in_progress" => (theme::PLAN_DOING, ACTIVE),
            _ => (theme::PLAN_TODO, Style::new()),
        };
        let room = width.saturating_sub(wrap::width(mark));
        for (at, mut line) in crate::markdown::plain(&entry.content, room, style)
            .into_iter()
            .enumerate()
        {
            let lead = if at == 0 {
                mark.to_string()
            } else {
                " ".repeat(wrap::width(mark))
            };
            line.spans.insert(0, Span::styled(lead, style));
            entries.push(line);
        }
    }
    entries
}

/// What the status row says of the session: its mark, its state word and, while a
/// turn runs, the clock of that turn.
struct State {
    mark: &'static str,
    style: Style,
    word: String,
    word_style: Style,
    /// How many tools run, and the title of the newest: `2 tools · Run the
    /// tests`. It is cut to its room first.
    tool: Option<String>,
    /// How many calls of the running turn failed.
    failed: usize,
    clock: Option<String>,
}

/// Whether a person has to answer: a permission is pending or a question is
/// open, in any turn.
fn waiting(view: &View) -> bool {
    view.turns()
        .iter()
        .flat_map(|turn| turn.attention.iter().chain(turn.steps.iter()))
        .any(|step| {
            matches!(
                step,
                StepDto::Permission(permission) if permission.state == PermissionState::Pending
            ) || matches!(
                step,
                StepDto::Question(question) if question.state == QuestionState::Open
            )
        })
}

/// The state of the session as the web console derives it (015, rule 99b):
/// `waiting for you` while a person has to answer; while a turn runs,
/// `running <N tools · title>`: how many calls of the turn have not ended and
/// the title of the newest, else `thinking`; else the status of the session.
/// The calls of the running turn that failed count apart.
fn state_of(view: &View) -> State {
    let session = view.session();
    // Once a snapshot came, a turn runs only where the trajectory names it.
    let busy = session.running_turn_id.is_some();
    let running = view
        .turns()
        .iter()
        .rev()
        .find(|turn| turn.state == TurnState::Running);
    let clock = running
        .filter(|_| busy)
        .and_then(|turn| took(&turn.started_at, None));
    let steps = running.map_or(&[][..], |turn| turn.steps.as_slice());
    let failed = running.map_or(0, |turn| {
        let seen = steps
            .iter()
            .filter(|step| matches!(step, StepDto::ToolCall(call) if call.status == ToolCallStatus::Failed))
            .count();
        seen.max(run_total(turn, |run| run.failed))
    });
    if waiting(view) {
        return State {
            mark: WAITS,
            style: WARNING,
            word: "waiting for you".to_string(),
            word_style: WARNING,
            tool: None,
            failed,
            clock,
        };
    }
    if busy {
        let working: Vec<&String> = steps
            .iter()
            .filter_map(|step| match step {
                StepDto::ToolCall(call)
                    if matches!(
                        call.status,
                        ToolCallStatus::Running | ToolCallStatus::Pending
                    ) =>
                {
                    Some(&call.title)
                }
                _ => None,
            })
            .collect();
        // The runs count the calls before the window of the steps too, and a
        // count with no title is still `running`.
        let all = running.map_or(0, |turn| {
            working.len().max(run_total(turn, |run| run.running))
        });
        let (word, tool) = match all {
            0 => ("thinking", None),
            all => (
                "running",
                Some(tools_said(
                    all,
                    running
                        .and_then(|turn| turn.newest_running_tool_title.as_deref())
                        .or_else(|| working.last().map(|title| title.as_str()))
                        .and_then(|title| title.lines().next())
                        .unwrap_or_default(),
                )),
            ),
        };
        return State {
            mark: theme::CALL_RUNNING,
            style: ACTIVE,
            word: word.to_string(),
            word_style: Style::new(),
            tool,
            failed,
            clock,
        };
    }
    let (mark, style, word, word_style) = match session.status {
        SessionStatus::Starting => (theme::CALL_RUNNING, ACTIVE, "starting", Style::new()),
        SessionStatus::Running => (theme::CALL_RUNNING, ACTIVE, "thinking", Style::new()),
        SessionStatus::Idle => (theme::SESSION_IDLE, SUCCESS, "idle", Style::new()),
        SessionStatus::Failed => (theme::CALL_FAILED, FAIL, "failed", FAIL),
        SessionStatus::Exited => (theme::SESSION_ENDED, DIM, "ended", DIM),
    };
    State {
        mark,
        style,
        word: word.to_string(),
        word_style,
        tool: None,
        failed,
        clock: None,
    }
}

/// The calls of a turn that its runs count, by `of`: the whole turn, not
/// only the steps the console holds.
fn run_total(
    turn: &ariadne_api::trajectory::TurnDto,
    of: fn(&ariadne_api::trajectory::RunSegmentDto) -> u64,
) -> usize {
    turn.segments
        .iter()
        .filter_map(|segment| match segment {
            ariadne_api::trajectory::TurnSegmentDto::Run(run) => Some(of(run)),
            _ => None,
        })
        .sum::<u64>() as usize
}

/// What the running calls say in row 1: `3 tools · Run the tests`, the title
/// of the newest last. The web console says the same.
fn tools_said(tools: usize, title: &str) -> String {
    let count = format!("{tools} {}", if tools == 1 { "tool" } else { "tools" });
    match title {
        "" => count,
        title => format!("{count}{}{title}", theme::SEPARATOR),
    }
}

/// What the console calls a session: the title and the seat that `ariadne
/// session ls` shows, with the workflow column of an agent seat that has
/// one, e.g. `Add the frobnicator · agent · develop`. Both hosts name a
/// session by it.
pub fn session_name(title: Option<&str>, seat: Option<Seat>, step: Option<&str>) -> String {
    let seat = seat_label(seat, step);
    let title = title.filter(|title| !title.is_empty());
    [title.map(str::to_string), seat]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(theme::SEPARATOR)
}

/// The seat as the listing names it, with the workflow column of an agent
/// seat that has one: `agent · develop`, `orchestrator`.
pub(super) fn seat_label(seat: Option<Seat>, step: Option<&str>) -> Option<String> {
    match (seat, step) {
        (Some(Seat::Agent), Some(step)) => Some(format!("agent · {step}")),
        (seat, _) => seat.map(|seat| seat.as_str().to_string()),
    }
}

/// One fact of a row, with its rank: the lowest rank drops first.
#[derive(Clone)]
struct Fact {
    rank: u8,
    /// What stands before the fact, where another fact stands before it.
    gap: &'static str,
    text: String,
    style: Style,
    /// Whether the fact may be cut to its room, with an ellipsis, before it
    /// drops.
    cuts: bool,
}

impl Fact {
    fn new(rank: u8, text: impl Into<String>, style: Style) -> Self {
        Self {
            rank,
            gap: theme::SEPARATOR,
            text: text.into(),
            style,
            cuts: false,
        }
    }

    fn after(mut self, gap: &'static str) -> Self {
        self.gap = gap;
        self
    }

    fn cut(mut self) -> Self {
        self.cuts = true;
        self
    }
}

/// Lay `facts` on one row of `width`, each after its own gap and, where
/// `hint` holds a rank, `? keys` against the right edge. Where the row does
/// not fit, the fact of the lowest rank is cut to its room with an ellipsis,
/// and dropped where it has no room for a letter and the ellipsis. A fact is
/// never cut to a part of its words but by that one cut. The hint drops
/// once the lowest fact left has the rank of the hint or more, and after the
/// last fact where it has none.
fn compose(mut facts: Vec<Fact>, hint: Option<u8>, width: usize) -> Line<'static> {
    let keys = wrap::width(theme::KEYS_HINT);
    let sizes = |facts: &[Fact]| -> usize {
        facts
            .iter()
            .enumerate()
            .map(|(at, fact)| {
                wrap::width(&fact.text) + if at > 0 { wrap::width(fact.gap) } else { 0 }
            })
            .sum()
    };
    let mut hint = hint;
    // A margin on the left, two columns between the sides, and the hint
    // against the right edge.
    let used = |facts: &[Fact], hint: Option<u8>| {
        1 + sizes(facts) + if hint.is_some() { keys + 2 } else { 0 }
    };
    while used(&facts, hint) > width && (hint.is_some() || !facts.is_empty()) {
        // The fact that cuts takes the room the rest leaves, with an
        // ellipsis, and drops where that room holds no letter.
        let at = facts
            .iter()
            .enumerate()
            .min_by_key(|(_, fact)| fact.rank)
            .map(|(at, _)| at);
        let Some(at) = at else {
            hint = None;
            continue;
        };
        if hint.is_some_and(|rank| facts[at].rank >= rank) {
            hint = None;
            continue;
        }
        if facts[at].cuts {
            let mut rest = facts.clone();
            let held = rest.remove(at);
            let room = width.saturating_sub(used(&rest, hint) + wrap::width(held.gap));
            if room >= 2 {
                facts[at].text = wrap::clip(&held.text, room);
                break;
            }
        }
        facts.remove(at);
    }
    let mut spans = vec![Span::raw(" ")];
    for (at, fact) in facts.into_iter().enumerate() {
        if at > 0 {
            spans.push(Span::styled(fact.gap, DIM));
        }
        spans.push(Span::styled(fact.text, fact.style));
    }
    if hint.is_some() {
        let left: usize = spans.iter().map(|span| wrap::width(&span.content)).sum();
        let pad = width.saturating_sub(left + keys);
        spans.push(Span::raw(" ".repeat(pad)));
        spans.push(Span::styled(theme::KEYS_HINT, DIM));
    }
    let line = Line::from(spans);
    match line.width() <= width {
        true => line,
        false => Line::styled(wrap::clip(&line.to_string(), width), DIM),
    }
}

/// The model of the session: the name of the model config option of the
/// agent, else the model of the session state, else the stored model of the
/// session row.
pub(super) fn model_of(session: &SessionStateDto, stored: Option<&str>) -> Option<String> {
    session
        .config_options
        .iter()
        .find(|option| option.category.as_deref() == Some("model"))
        .and_then(|option| {
            let value = option.current_value.as_deref()?;
            Some(
                option
                    .values
                    .iter()
                    .find(|held| held.value == value)
                    .map_or(value.to_string(), |held| held.name.clone()),
            )
        })
        .or_else(|| session.model.clone())
        .or_else(|| stored.map(str::to_string))
}

/// Row 1, directly under the input: the mark of the session's state, the
/// state word with the title of the running tool, the clock of the running
/// turn and the count of the running subagents, with `? keys` on the right.
/// `said` replaces the left side while it applies.
///
/// Where row 2 does not show, `alone` holds, and row 1 also shows the model,
/// the context share and the cost. A narrow row cuts the tool title first.
/// Then it drops whole facts, lowest rank first: the cost, the model, the
/// context, then `? keys`, then the count of the subagents, the clock, the
/// word and the mark. The context shows in the warning colour from 80% and
/// in the danger colour from 95%. `stored_model` is the model of the session
/// row.
pub(super) fn state_row(
    view: Option<&View>,
    stored_model: Option<&str>,
    said: Option<&str>,
    alone: bool,
    width: usize,
) -> Line<'static> {
    if let Some(said) = said {
        return compose(
            vec![Fact::new(3, said, WARNING).cut()],
            Some(u8::MAX),
            width,
        );
    }
    let Some(view) = view else {
        return compose(Vec::new(), Some(u8::MAX), width);
    };
    let state = state_of(view);
    let mut facts = vec![
        Fact::new(7, state.mark, state.style),
        Fact::new(6, state.word, state.word_style).after(" "),
    ];
    facts.extend(
        state
            .tool
            .map(|tool| Fact::new(0, tool, Style::new()).after(" ").cut()),
    );
    facts.extend(state.clock.map(|clock| Fact::new(5, clock, DIM)));
    // The calls of the turn that failed: a closed run hides them.
    if state.failed > 0 {
        facts.push(Fact::new(4, format!("{} failed", state.failed), FAIL));
    }
    // The subagents that run now, so a background agent is never out of
    // sight. The hint drops before them.
    let agents = view
        .subagents()
        .iter()
        .filter(|subagent| super::draw::subagent_mark(subagent).0 == theme::CALL_RUNNING)
        .count();
    if agents > 0 {
        let said = match agents {
            1 => "1 agent running".to_string(),
            agents => format!("{agents} agents running"),
        };
        facts.push(Fact::new(4, said, ACTIVE));
    }
    let session = view.session();
    if alone {
        if let Some(model) = model_of(session, stored_model) {
            facts.push(Fact::new(2, model, DIM));
        }
        if let Some(percent) = context_share(session) {
            facts.push(Fact::new(
                3,
                format!("context {percent}%"),
                context_style(percent),
            ));
        }
        if let Some(cost) = cost_of(session) {
            facts.push(Fact::new(1, cost, DIM));
        }
    }
    compose(facts, Some(4), width)
}

/// The share of the context window that the agent last reported in use, in
/// percent. A session with no context size has none.
fn context_share(session: &SessionStateDto) -> Option<u64> {
    session
        .context
        .filter(|context| context.size > 0)
        .map(|context| context.used.saturating_mul(100) / context.size)
}

/// The cost the agent reported, never a sum the console makes: `$1.42`, or
/// `1.42 EUR` in another currency.
fn cost_of(session: &SessionStateDto) -> Option<String> {
    session
        .cost
        .as_ref()
        .map(|cost| match cost.currency.as_str() {
            "USD" => format!("${:.2}", cost.amount),
            currency => format!("{:.2} {currency}", cost.amount),
        })
}

/// The name of the current mode of the session, else its id.
fn mode_of(session: &SessionStateDto) -> Option<String> {
    let Some(mode) = session
        .mode
        .as_ref()
        .filter(|mode| mode.current_id.is_some())
    else {
        let option = session
            .config_options
            .iter()
            .find(|option| option.category.as_deref() == Some("mode"))?;
        let current = option.current_value.as_deref()?;
        return Some(
            option
                .values
                .iter()
                .find(|held| held.value == current)
                .map_or(current.to_string(), |held| held.name.clone()),
        );
    };
    let current = mode.current_id.as_deref()?;
    Some(
        mode.available
            .iter()
            .find(|held| held.id == current)
            .map_or(current.to_string(), |held| held.name.clone()),
    )
}

/// The cells of the meter of the context.
const METER: usize = 8;

/// The rank of each fact of row 2: the lowest drops first.
const TOKENS: u8 = 1;
const MODE: u8 = 2;
const SIZE: u8 = 3;
const BAR: u8 = 4;
const SEAT: u8 = 5;
const HOST: u8 = 6;
const COST: u8 = 7;
const MODEL: u8 = 8;
const SHARE: u8 = 9;

/// One fact of row 2: its rank, what stands before it where another fact of
/// its side stands before it, and its spans.
struct Piece {
    rank: u8,
    gap: &'static str,
    spans: Vec<Span<'static>>,
}

impl Piece {
    fn new(rank: u8, gap: &'static str, text: String, style: Style) -> Self {
        Self {
            rank,
            gap,
            spans: vec![Span::styled(text, style)],
        }
    }
}

/// The columns of one side of row 2, with the gaps between its facts.
fn side_width(side: &[Piece]) -> usize {
    side.iter()
        .enumerate()
        .map(|(at, piece)| {
            let gap = if at > 0 { wrap::width(piece.gap) } else { 0 };
            gap + piece
                .spans
                .iter()
                .map(|span| wrap::width(&span.content))
                .sum::<usize>()
        })
        .sum()
}

/// What the host read of the session for row 2: its seat with the step, the
/// host it runs on and the model of its row.
pub(super) struct Place<'a> {
    pub(super) seat: Option<&'a str>,
    pub(super) host: Option<&'a str>,
    pub(super) model: Option<&'a str>,
}

/// Row 2, under row 1. Its left side shows the seat with its step, `on
/// <host>`, the model and the mode. Its right side touches the right edge and
/// shows the meter of the context, `▰▰▰▱▱▱▱▱ 42% 84k/200k`, the tokens of the
/// session, `↑1.2M 89.1% ↓45k`, and the cost. Two blank columns at least
/// stand between the sides.
///
/// Where the row does not fit, it drops whole facts in this order: the
/// tokens, the mode, the size of the context, the bar, the seat, the host,
/// the cost, the model and the share. Without the bar, the share reads `ctx
/// 42%`. A row with no fact that fits is `None`.
pub(super) fn session_row(
    session: &SessionStateDto,
    place: Place<'_>,
    width: usize,
) -> Option<Line<'static>> {
    let sep = theme::SEPARATOR;
    let mut left = Vec::new();
    if let Some(seat) = place.seat {
        left.push(Piece::new(SEAT, sep, seat.to_string(), DIM));
    }
    if let Some(host) = place.host {
        left.push(Piece::new(HOST, sep, format!("on {host}"), DIM));
    }
    if let Some(model) = model_of(session, place.model) {
        left.push(Piece::new(MODEL, sep, model, DIM));
    }
    if let Some(mode) = mode_of(session) {
        left.push(Piece::new(MODE, sep, mode, DIM));
    }
    let mut right = Vec::new();
    let context = session.context.filter(|context| context.size > 0);
    if let Some(context) = context {
        let percent = context.used.saturating_mul(100) / context.size;
        let style = context_style(percent);
        let used = usize::try_from(context.used.saturating_mul(METER as u64) / context.size)
            .unwrap_or(METER)
            .min(METER);
        right.push(Piece {
            rank: BAR,
            gap: "",
            spans: vec![
                Span::styled(
                    theme::CONTEXT_USED.repeat(used),
                    style.remove_modifier(Modifier::DIM),
                ),
                Span::styled(theme::CONTEXT_FREE.repeat(METER - used), DIM),
            ],
        });
        right.push(Piece::new(SHARE, " ", format!("{percent}%"), style));
        right.push(Piece::new(
            SIZE,
            " ",
            format!("{}/{}", usage_size(context.used), usage_size(context.size)),
            style,
        ));
    }
    let usage = &session.usage;
    if usage.input_tokens + usage.output_tokens > 0 {
        right.push(Piece::new(
            TOKENS,
            sep,
            crate::usage::usage_cell(usage),
            DIM,
        ));
    }
    if let Some(cost) = cost_of(session) {
        right.push(Piece::new(COST, sep, cost, DIM));
    }
    let used = |left: &[Piece], right: &[Piece]| {
        let (l, r) = (side_width(left), side_width(right));
        match (l, r) {
            (0, r) => r,
            (l, 0) => 1 + l,
            (l, r) => 1 + l + 2 + r,
        }
    };
    while used(&left, &right) > width {
        let lowest = left
            .iter()
            .chain(right.iter())
            .map(|piece| piece.rank)
            .min()?;
        left.retain(|piece| piece.rank != lowest);
        right.retain(|piece| piece.rank != lowest);
        // Without the bar, the share says what it is.
        if lowest == BAR
            && let Some(share) = right.iter_mut().find(|piece| piece.rank == SHARE)
        {
            let text = format!("ctx {}", share.spans[0].content);
            share.spans[0].content = text.into();
        }
    }
    if left.is_empty() && right.is_empty() {
        return None;
    }
    let join = |side: Vec<Piece>| {
        let mut spans = Vec::new();
        for (at, piece) in side.into_iter().enumerate() {
            if at > 0 {
                spans.push(Span::styled(piece.gap, DIM));
            }
            spans.extend(piece.spans);
        }
        spans
    };
    let pad = width - used(&left, &right)
        + if left.is_empty() || right.is_empty() {
            0
        } else {
            2
        };
    let mut spans = Vec::new();
    if !left.is_empty() {
        spans.push(Span::raw(" "));
        spans.extend(join(left));
    }
    spans.push(Span::raw(" ".repeat(pad)));
    spans.extend(join(right));
    Some(Line::from(spans))
}

/// The colour of a context `percent` full: the warning colour from 80% and
/// the danger colour from 95%.
pub(super) fn context_style(percent: u64) -> Style {
    match percent {
        95.. => FAIL,
        80.. => WARNING,
        _ => DIM,
    }
}

/// A count of tokens as a person reads it: `840`, `84k`, `1.2M`.
pub(super) fn usage_size(tokens: u64) -> String {
    match tokens {
        0..1_000 => tokens.to_string(),
        1_000..10_000 => format!("{:.1}k", tokens as f64 / 1_000.0),
        10_000..1_000_000 => format!("{}k", tokens / 1_000),
        _ => format!("{:.1}M", tokens as f64 / 1_000_000.0),
    }
}
