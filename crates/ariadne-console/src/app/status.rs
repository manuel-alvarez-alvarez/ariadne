//! The live state of the session around the input: the plan line above it,
//! which opens to the checklist, and the two status rows under the input.

use ratatui::style::Style;
use ratatui::text::{Line, Span};

use ariadne_api::trajectory::{
    PermissionState, PlanDto, QuestionState, SessionStateDto, StepDto, ToolCallStatus, TurnState,
};
use ariadne_api::usage::TokenUsageDto;
use ariadne_core::{Seat, SessionStatus};

use crate::theme::{self, AGENT, ASK, DIM, FAIL, PLAN, TOOL, WARNING};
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
    head.spans.insert(0, Span::styled(lead, PLAN));
    let mut lines = vec![head];
    if !open {
        return (lines, 0, 0);
    }
    let mut entries = Vec::new();
    for entry in &plan.entries {
        let (mark, style) = match entry.status.as_str() {
            "completed" => (theme::PLAN_DONE, DIM),
            "in_progress" => (theme::PLAN_DOING, TOOL),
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

/// What row 1 says of the session: its mark, its state word and, while a
/// turn runs, the clock of that turn.
struct State {
    mark: &'static str,
    style: Style,
    word: String,
    word_style: Style,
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
                    Some(call.subject.as_ref().unwrap_or(&call.title))
                }
                _ => None,
            })
        });
        let word = match tool {
            Some(tool) => format!("running {}", tool.lines().next().unwrap_or_default()),
            None => "thinking".to_string(),
        };
        return State {
            mark: theme::CALL_RUNNING,
            style: TOOL,
            word,
            word_style: Style::new(),
            clock,
        };
    }
    let (mark, style, word, word_style) = match session.status {
        SessionStatus::Starting => (theme::CALL_RUNNING, TOOL, "starting", Style::new()),
        SessionStatus::Running => (theme::CALL_RUNNING, TOOL, "thinking", Style::new()),
        SessionStatus::Idle => (theme::SESSION_IDLE, AGENT, "idle", Style::new()),
        SessionStatus::Failed => (theme::CALL_FAILED, FAIL, "failed", FAIL),
        SessionStatus::Exited => (theme::SESSION_ENDED, DIM, "ended", DIM),
    };
    State {
        mark,
        style,
        word: word.to_string(),
        word_style,
        clock: None,
    }
}

/// What the console calls a session: the title and the seat that `ariadne
/// session ls` shows, with the workflow column of an agent seat that has
/// one, e.g. `Add the frobnicator · agent · develop`. Both hosts name a
/// session by it.
pub fn session_name(title: Option<&str>, seat: Option<Seat>, step: Option<&str>) -> String {
    let seat = match (seat, step) {
        (Some(Seat::Agent), Some(step)) => Some(format!("agent · {step}")),
        (seat, _) => seat.map(|seat| seat.as_str().to_string()),
    };
    let title = title.filter(|title| !title.is_empty());
    [title.map(str::to_string), seat]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(theme::SEPARATOR)
}

/// One fact of a row, with its rank: the lowest rank drops first.
#[derive(Clone)]
struct Fact {
    rank: u8,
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
            text: text.into(),
            style,
            cuts: false,
        }
    }

    fn cut(mut self) -> Self {
        self.cuts = true;
        self
    }
}

/// Lay `facts` on one row of `width`, with `gap` between them and, where
/// `hint` is set, `? keys` against the right edge. Where the row does not
/// fit, the fact of the lowest rank is cut to its room with an ellipsis, and
/// dropped where it has no room for a letter and the ellipsis. A fact is
/// never cut to a part of its words but by that one cut, and the hint drops
/// after every fact.
fn compose(mut facts: Vec<Fact>, gap: &str, hint: bool, width: usize) -> Line<'static> {
    let keys = wrap::width(theme::KEYS_HINT);
    let sizes = |facts: &[Fact]| -> usize {
        facts
            .iter()
            .map(|fact| wrap::width(&fact.text))
            .sum::<usize>()
            + wrap::width(gap) * facts.len().saturating_sub(1)
    };
    let mut hint = hint;
    // A margin on the left, and two columns between the sides.
    let used = |facts: &[Fact], hint: bool| 1 + sizes(facts) + if hint { keys + 3 } else { 0 };
    while used(&facts, hint) > width && (hint || !facts.is_empty()) {
        // The fact that cuts takes the room the rest leaves, with an
        // ellipsis, and drops where that room holds no letter.
        let at = facts.iter().position(|fact| fact.cuts).or_else(|| {
            facts
                .iter()
                .enumerate()
                .min_by_key(|(_, fact)| fact.rank)
                .map(|(at, _)| at)
        });
        let Some(at) = at else {
            hint = false;
            continue;
        };
        if facts[at].cuts {
            let mut rest = facts.clone();
            let held = rest.remove(at);
            let room = width.saturating_sub(
                used(&rest, hint) + wrap::width(gap) * usize::from(!rest.is_empty()),
            );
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
            spans.push(Span::styled(gap.to_string(), DIM));
        }
        spans.push(Span::styled(fact.text, fact.style));
    }
    if hint {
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

/// Row 1 under the input: the mark of the session's state, the state word
/// and the clock of the running turn, with `? keys` on the right. `said`
/// replaces the left side while it applies.
pub(super) fn state_row(view: Option<&View>, said: Option<&str>, width: usize) -> Line<'static> {
    let facts = if let Some(said) = said {
        vec![Fact::new(3, said, ASK).cut()]
    } else if let Some(view) = view {
        let state = state_of(view);
        let mut facts = vec![
            Fact::new(1, state.mark, state.style),
            Fact::new(2, state.word, state.word_style).cut(),
        ];
        facts.extend(state.clock.map(|clock| Fact::new(0, clock, DIM)));
        facts
    } else {
        Vec::new()
    };
    compose(facts, " ", true, width)
}

/// The tokens as the counts of the input and of the output: `12.4k in 3.1k out`.
fn counts(tokens: &TokenUsageDto) -> String {
    let count = |count: u64| match count {
        0..1_000 => count.to_string(),
        1_000..1_000_000 => format!("{:.1}k", count as f64 / 1_000.0),
        _ => format!("{:.1}M", count as f64 / 1_000_000.0),
    };
    format!(
        "{} in {} out",
        count(tokens.input_tokens),
        count(tokens.output_tokens)
    )
}

/// Row 2 under the input: the facts of the session, in their place: the
/// seat, the step, the host, the agent, the model, the effort, the mode,
/// the context, the tokens, the cost and the title. Where the row does not
/// fit, it drops whole facts in the order of their rank, lowest first: the
/// title, the host, the agent, the effort, the mode, the cost, the tokens,
/// the step, then the context, the model and the seat. The title is cut to
/// its room, with an ellipsis, before it drops. `title` is the title the host
/// read, else the one the agent gave the session.
pub(super) fn facts_row(
    session: Option<&SessionStateDto>,
    stored_model: Option<&str>,
    title: Option<&str>,
    width: usize,
) -> Line<'static> {
    let Some(session) = session else {
        return Line::default();
    };
    let mut facts = Vec::new();
    if let Some(seat) = session.seat {
        facts.push(Fact::new(10, seat.as_str(), Style::new()));
    }
    if let Some(step) = session.step.as_deref().filter(|step| !step.is_empty()) {
        facts.push(Fact::new(7, step, DIM));
    }
    if !session.host.is_empty() {
        facts.push(Fact::new(1, session.host.as_str(), DIM));
    }
    if !session.agent.is_empty() {
        facts.push(Fact::new(2, session.agent.as_str(), DIM));
    }
    if let Some(model) = session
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
        .or_else(|| stored_model.map(str::to_string))
    {
        facts.push(Fact::new(9, model, DIM));
    }
    if let Some(effort) = session
        .effort
        .as_deref()
        .filter(|effort| !effort.is_empty())
    {
        facts.push(Fact::new(3, effort, DIM));
    }
    if let Some(mode) = session.mode.as_ref().and_then(|mode| {
        let id = mode.current_id.as_deref()?;
        Some(
            mode.available
                .iter()
                .find(|available| available.id == id)
                .map_or(id.to_string(), |available| available.name.clone()),
        )
    }) {
        facts.push(Fact::new(4, mode, DIM));
    }
    if let Some(context) = session.context.filter(|context| context.size > 0) {
        let percent = context.used.saturating_mul(100) / context.size;
        let style = match percent {
            95.. => FAIL,
            80.. => WARNING,
            _ => DIM,
        };
        facts.push(Fact::new(8, format!("context {percent}%"), style));
    }
    facts.push(Fact::new(6, counts(&session.usage), DIM));
    if let Some(cost) = &session.cost {
        let said = match cost.currency.as_str() {
            "USD" => format!("${:.2}", cost.amount),
            currency => format!("{:.2} {currency}", cost.amount),
        };
        facts.push(Fact::new(5, said, DIM));
    }
    let title = title
        .or(session.title.as_deref())
        .filter(|title| !title.is_empty());
    if let Some(title) = title {
        facts.push(Fact::new(0, title, Style::new()).cut());
    }
    compose(facts, theme::SEPARATOR, false, width)
}
