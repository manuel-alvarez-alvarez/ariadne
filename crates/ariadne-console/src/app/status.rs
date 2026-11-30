//! The live state of the session around the input: the plan line above it,
//! which opens to the checklist, and the status row under the input.

use ratatui::style::Style;
use ratatui::text::{Line, Span};

use ariadne_api::trajectory::{
    PermissionState, PlanDto, QuestionState, SessionStateDto, StepDto, ToolCallStatus, TurnState,
};
use ariadne_core::{Seat, SessionStatus};

use crate::theme::{self, ACCENT, ACTIVE, DIM, FAIL, SUCCESS, WARNING};
use crate::trajectory::View;
use crate::wrap;

use super::draw::{FOLDED, UNFOLDED, WAITS, took};

/// The plan above the input: one line while it is closed, and the line with
/// the checklist under it while it is open, no more than `most` rows. A
/// checklist taller than its room shows the entry lines from `scroll` on,
/// and a last row that counts the lines above and below. The answer holds
/// `scroll` kept in range, and how many entry lines show.
pub(super) fn plan_lines(
    plan: &PlanDto,
    open: bool,
    scroll: usize,
    width: usize,
    most: usize,
) -> (Vec<Line<'static>>, usize, usize) {
    if most == 0 {
        return (Vec::new(), 0, 0);
    }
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
        "{}plan {done}/{}{}",
        if open { UNFOLDED } else { FOLDED },
        plan.entries.len(),
        theme::SEPARATOR
    );
    let room = width.saturating_sub(wrap::width(&lead));
    let mut head = crate::markdown::brief(&current, room, Style::new());
    head.spans.insert(0, Span::styled(lead, ACCENT));
    let mut lines = vec![head];
    if !open {
        return (lines, 0, 0);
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

/// What the status row says of the session: its mark, its state word and, while a
/// turn runs, the clock of that turn.
struct State {
    mark: &'static str,
    style: Style,
    word: String,
    word_style: Style,
    /// The title of the tool a running turn waits on, cut to its room first.
    tool: Option<String>,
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
/// `running <tool>` for the last tool call of the turn that has not ended,
/// else `thinking`; else the status of the session.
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
    if waiting(view) {
        return State {
            mark: WAITS,
            style: WARNING,
            word: "waiting for you".to_string(),
            word_style: WARNING,
            tool: None,
            clock,
        };
    }
    if busy {
        let tool = running.and_then(|turn| {
            turn.steps.iter().rev().find_map(|step| match step {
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
        });
        let (word, tool) = match tool {
            Some(tool) => (
                "running",
                Some(tool.lines().next().unwrap_or_default().to_string()).filter(|t| !t.is_empty()),
            ),
            None => ("thinking", None),
        };
        return State {
            mark: theme::CALL_RUNNING,
            style: ACTIVE,
            word: word.to_string(),
            word_style: Style::new(),
            tool,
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
        clock: None,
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
    // A margin on the left, and two columns between the sides.
    let used = |facts: &[Fact], hint: Option<u8>| {
        1 + sizes(facts) + if hint.is_some() { keys + 3 } else { 0 }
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
        let pad = width.saturating_sub(left + keys + 1);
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

/// The row under the input, the one status row: the mark of the session's
/// state, the state word with the title of the running tool, the clock of
/// the running turn, the model, the context and the cost, with `? keys` on
/// the right. `said` replaces the left side while it applies.
///
/// A narrow row cuts the tool title first. Then it drops whole facts, lowest
/// rank first: the cost, the model, the context, then `? keys`, then the
/// clock, the word and the mark. The context shows in the warning colour from
/// 80% and in the danger colour from 95%. `stored_model` is the model of the
/// session row. The row does not say again a fact that `shown` says the
/// sidebar shows.
pub(super) fn state_row(
    view: Option<&View>,
    stored_model: Option<&str>,
    said: Option<&str>,
    shown: Shown,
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
    if let Some(model) = model_of(session, stored_model).filter(|_| !shown.model) {
        facts.push(Fact::new(2, model, DIM));
    }
    if let Some(context) = session
        .context
        .filter(|context| context.size > 0 && !shown.context)
    {
        let percent = context.used.saturating_mul(100) / context.size;
        facts.push(Fact::new(
            3,
            format!("context {percent}%"),
            context_style(percent),
        ));
    }
    if let Some(cost) = session.cost.as_ref().filter(|_| !shown.cost) {
        let said = match cost.currency.as_str() {
            "USD" => format!("${:.2}", cost.amount),
            currency => format!("{:.2} {currency}", cost.amount),
        };
        facts.push(Fact::new(1, said, DIM));
    }
    compose(facts, Some(4), width)
}

/// The facts of the status row that the sidebar shows, so the row does not
/// say them again.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Shown {
    pub(super) model: bool,
    pub(super) context: bool,
    pub(super) cost: bool,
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
