//! The sidebar of a wide terminal: what the session is, how full its context
//! is, its plan and its subagents, beside the transcript. It answers
//! questions about the session and is never a second conversation: it has
//! no section with nothing to say, and the status row and the plan line do
//! not say again what it shows (008, rule 64).

use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use ariadne_api::trajectory::{PlanDto, SessionStateDto, SubagentStepDto};

use crate::theme::{self, ACTIVE, DIM, FAIL};
use crate::wrap;

use super::App;
use super::draw::subagent_mark;
use super::status::{Shown, context_style, model_of, usage_size};
use super::tabs::MAIN;

/// The narrowest terminal that shows the sidebar: below it the transcript
/// keeps every column, so its lines stay long enough to read.
pub(super) const FROM: u16 = 140;
/// The columns the sidebar takes: its rule, a gap, and its text.
pub(super) const WIDTH: u16 = 34;
/// The cells of the bar of the context.
const BAR: usize = 20;

/// One row of the sidebar, and the tab a click on it opens: `Some(None)` is
/// `main`, and `None` opens nothing.
pub(super) struct Row {
    pub(super) line: Line<'static>,
    pub(super) tab: Option<Option<String>>,
}

impl Row {
    fn of(line: Line<'static>) -> Self {
        Self { line, tab: None }
    }
}

/// The rows of the sidebar, whether they hold every entry of the plan, and
/// the facts of the status row that they show.
pub(super) struct Sidebar {
    pub(super) rows: Vec<Row>,
    pub(super) plan_whole: bool,
    pub(super) shown: Shown,
}

impl App {
    /// Whether the sidebar shows at `width`.
    pub(super) fn sidebar_shows(&self, width: u16) -> bool {
        self.sidebar && width >= FROM && self.view.is_some()
    }

    /// The sidebar, `width` columns of text wide and at most `height` rows.
    /// The session and the context come first, then the subagents, which
    /// may need a person, then as much of the plan as the rest holds, round
    /// its current entry. A section that does not fit whole says how much
    /// it left out, and a section whose heading and first row do not fit
    /// does not show.
    pub(super) fn sidebar_rows(&self, width: usize, height: usize) -> Sidebar {
        let Some(view) = self.view.as_ref() else {
            return Sidebar {
                rows: Vec::new(),
                plan_whole: true,
                shown: Shown::default(),
            };
        };
        let mut rows = Vec::new();
        let mut shown = Shown::default();
        session_rows(
            view.session(),
            Place {
                model: self.model.as_deref(),
                seat: self.seat.as_deref(),
                host: self.host.as_deref(),
            },
            width,
            height,
            &mut rows,
            &mut shown,
        );
        let room = height.saturating_sub(rows.len());
        shown.context = context_rows(view.session(), width, room, &mut rows);
        let plan = self.plan();
        let subagents = self.subagents();
        // The subagents take their heading and one row first. Then the plan
        // keeps its heading and one entry where it can, and every other
        // subagent row comes before the rest of the plan.
        let left = height.saturating_sub(rows.len());
        let for_agents = match subagents.is_empty() {
            true => 0,
            false => 3 + usize::from(!rows.is_empty()),
        };
        let for_plan = match plan {
            Some(_) if left >= for_agents + 3 => 3,
            _ => 0,
        };
        agent_rows(
            &subagents,
            self.tab.as_deref(),
            width,
            left - for_plan,
            &mut rows,
        );
        let plan_whole = match plan {
            Some(plan) => {
                let room = height.saturating_sub(rows.len());
                plan_rows(plan, width, room, &mut rows)
            }
            None => true,
        };
        rows.truncate(height);
        Sidebar {
            rows,
            plan_whole,
            shown,
        }
    }
}

/// `body` under the heading `word` in at most `room` rows: as many of its
/// rows as fit, and nothing where the heading and its first row do not.
/// How many rows of `body` show.
fn section(word: &str, body: Vec<Row>, room: usize, rows: &mut Vec<Row>) -> usize {
    // The heading, with the blank row before it.
    let head = 1 + usize::from(!rows.is_empty());
    if body.is_empty() || room < head + 1 {
        return 0;
    }
    heading(word, None, rows);
    let shown = body.len().min(room - head);
    rows.extend(body.into_iter().take(shown));
    shown
}

/// A heading: a word in capitals, dim and bold, with what it counts after.
fn heading(word: &str, count: Option<String>, rows: &mut Vec<Row>) {
    if !rows.is_empty() {
        rows.push(Row::of(Line::default()));
    }
    let mut spans = vec![Span::styled(
        word.to_string(),
        DIM.add_modifier(Modifier::BOLD),
    )];
    if let Some(count) = count {
        spans.push(Span::styled(format!("{}{count}", theme::SEPARATOR), DIM));
    }
    rows.push(Row::of(Line::from(spans)));
}

/// What the host read of the session: the model its row stores, its seat
/// and the host it runs on.
struct Place<'a> {
    model: Option<&'a str>,
    seat: Option<&'a str>,
    host: Option<&'a str>,
}

/// The seat and the host, the model and the mode, and the reported cost, in
/// at most `room` rows. Which of the model and the cost show goes in
/// `shown`.
fn session_rows(
    session: &SessionStateDto,
    place: Place<'_>,
    width: usize,
    room: usize,
    rows: &mut Vec<Row>,
    shown: &mut Shown,
) {
    let model = model_of(session, place.model);
    let mode = session.mode.as_ref().and_then(|mode| {
        let current = mode.current_id.as_deref()?;
        Some(
            mode.available
                .iter()
                .find(|held| held.id == current)
                .map_or(current.to_string(), |held| held.name.clone()),
        )
    });
    let named = model.is_some();
    let said: Vec<String> = model.into_iter().chain(mode).collect();
    let mut body = Vec::new();
    // Where the session sits and where it runs, which the status row does
    // not say (rule 57), each on a row of its own, so a long step does not
    // hide the host.
    let at: Vec<String> = place
        .seat
        .map(str::to_string)
        .into_iter()
        .chain(place.host.map(|host| format!("on {host}")))
        .collect();
    for said in &at {
        body.push(Row::of(Line::raw(wrap::clip(said, width))));
    }
    if !said.is_empty() {
        body.push(Row::of(Line::raw(wrap::clip(
            &said.join(theme::SEPARATOR),
            width,
        ))));
    }
    // The cost is what the agent reported, never a sum the console makes.
    if let Some(cost) = &session.cost {
        let said = match cost.currency.as_str() {
            "USD" => format!("${:.2} reported", cost.amount),
            currency => format!("{:.2} {currency} reported", cost.amount),
        };
        body.push(Row::of(Line::styled(wrap::clip(&said, width), DIM)));
    }
    let whole = body.len();
    let model_at = at.len();
    let placed = section("SESSION", body, room, rows);
    shown.model = named && placed > model_at;
    shown.cost = session.cost.is_some() && placed == whole;
}

/// The context the agent last reported: a bar, the share and the tokens, in
/// at most `room` rows. A session whose agent reports none has no section.
/// Whether the share of the context window shows.
fn context_rows(session: &SessionStateDto, width: usize, room: usize, rows: &mut Vec<Row>) -> bool {
    let usage = &session.usage;
    let context = session.context.filter(|context| context.size > 0);
    let spent = usage.input_tokens + usage.output_tokens > 0;
    let mut body = Vec::new();
    if let Some(context) = context {
        let percent = context.used.saturating_mul(100) / context.size;
        let style = context_style(percent);
        let cells = BAR.min(width);
        let filled = usize::try_from(context.used.saturating_mul(cells as u64) / context.size)
            .unwrap_or(cells)
            .min(cells);
        body.push(Row::of(Line::from(vec![
            Span::styled("█".repeat(filled), style.remove_modifier(Modifier::DIM)),
            Span::styled("░".repeat(cells - filled), DIM),
        ])));
        body.push(Row::of(Line::styled(
            wrap::clip(
                &format!(
                    "{percent}%{}{} of {}",
                    theme::SEPARATOR,
                    usage_size(context.used),
                    usage_size(context.size)
                ),
                width,
            ),
            style,
        )));
    }
    // The tokens of the whole session, as the agent reported them, in the
    // figure the desktop app and the CLI show: `↑1.2M 89.1% ↓45k`.
    if spent {
        body.push(Row::of(Line::styled(
            wrap::clip(&crate::usage::usage_cell(usage), width),
            DIM,
        )));
    }
    // The bar and then the share: the status row says the share where the
    // sidebar does not.
    let placed = section("CONTEXT", body, room, rows);
    context.is_some() && placed >= 2
}

/// The checklist of the plan in at most `room` rows, each entry on its own
/// row, cut to the width. Where every entry does not fit, the rows show the
/// entries round the current one and a last row counts the entries above
/// and below them. Whether every entry shows.
fn plan_rows(plan: &PlanDto, width: usize, room: usize, rows: &mut Vec<Row>) -> bool {
    let done = plan
        .entries
        .iter()
        .filter(|entry| entry.status == "completed")
        .count();
    // The heading, with the blank row before it.
    let head = 1 + usize::from(!rows.is_empty());
    if room < head + 1 {
        return false;
    }
    heading("PLAN", Some(format!("{done}/{}", plan.entries.len())), rows);
    let entries = plan.entries.len();
    let fits = room - head >= entries;
    let shown = match fits {
        true => entries,
        false => (room - head).saturating_sub(1).max(1),
    };
    let current = plan
        .entries
        .iter()
        .position(|entry| entry.status == "in_progress")
        .or_else(|| {
            plan.entries
                .iter()
                .position(|entry| entry.status != "completed")
        })
        .unwrap_or_default();
    // The current entry shows, with one done entry above it where two or
    // more entries fit.
    let above = usize::from(shown > 1);
    let first = current
        .saturating_sub(above)
        .min(entries.saturating_sub(shown));
    for entry in plan.entries.iter().skip(first).take(shown) {
        let (mark, style, text) = match entry.status.as_str() {
            "completed" => (theme::PLAN_DONE, DIM, DIM),
            "in_progress" => (theme::PLAN_DOING, ACTIVE, Style::new()),
            _ => (theme::PLAN_TODO, Style::new(), Style::new()),
        };
        let mark = mark.trim_start();
        let room = width.saturating_sub(wrap::width(mark));
        rows.push(Row::of(Line::from(vec![
            Span::styled(mark.to_string(), style),
            Span::styled(
                wrap::clip(entry.content.lines().next().unwrap_or_default(), room),
                text,
            ),
        ])));
    }
    if !fits && room - head > shown {
        let below = entries - first - shown;
        rows.push(Row::of(Line::styled(
            wrap::clip(&format!("↑ {first} · ↓ {below} · ctrl-t lists all"), width),
            DIM,
        )));
    }
    fits
}

/// `main` first, then each subagent of the session: its state mark and its
/// name, with its step count at the right. A click opens its tab, and the
/// open tab is reversed.
fn agent_rows(
    subagents: &[&SubagentStepDto],
    open: Option<&str>,
    width: usize,
    room: usize,
    rows: &mut Vec<Row>,
) {
    // The heading, with the blank row before it, `main` and one subagent.
    let head = 1 + usize::from(!rows.is_empty());
    if subagents.is_empty() || room < head + 2 {
        return;
    }
    let running = subagents
        .iter()
        .filter(|subagent| subagent_mark(subagent).0 == theme::CALL_RUNNING)
        .count();
    let failed = subagents
        .iter()
        .filter(|subagent| subagent.state.as_deref() == Some("failed"))
        .count();
    let mut count = Vec::new();
    if running > 0 {
        count.push(format!("{running} running"));
    }
    if failed > 0 {
        count.push(format!("{failed} failed"));
    }
    heading(
        "AGENTS",
        (!count.is_empty()).then(|| count.join(theme::SEPARATOR)),
        rows,
    );
    // Where every subagent does not fit, the last row counts the rest, and
    // the strip and Ctrl-N still reach each one (rule 53).
    // Where they do not all fit, the last row is the count, also where it is
    // the only row: a lone name would hide that others run.
    // `main` takes the first row, so a click returns to it.
    rows.push(Row {
        line: reversed_if(Line::raw(wrap::clip(MAIN, width)), open.is_none()),
        tab: Some(None),
    });
    let room = room - 1;
    let fits = room - head >= subagents.len();
    let shown = match fits {
        true => subagents.len(),
        false => (room - head).saturating_sub(1),
    };
    for subagent in subagents.iter().take(shown) {
        let (mark, style) = subagent_mark(subagent);
        let steps = match subagent.activity.steps {
            1 => "1 step".to_string(),
            steps => format!("{steps} steps"),
        };
        let name = subagent.title.lines().next().unwrap_or_default();
        let room = width.saturating_sub(wrap::width(mark) + 1 + wrap::width(&steps) + 1);
        let name = wrap::clip(name, room);
        let pad =
            width.saturating_sub(wrap::width(mark) + 1 + wrap::width(&name) + wrap::width(&steps));
        let style_of_name = match subagent.state.as_deref() {
            Some("failed") => FAIL,
            _ => Style::new(),
        };
        let line = Line::from(vec![
            Span::styled(format!("{mark} "), style),
            Span::styled(name, style_of_name),
            Span::raw(" ".repeat(pad)),
            Span::styled(steps, DIM),
        ]);
        rows.push(Row {
            line: reversed_if(line, open == Some(subagent.subagent_id.as_str())),
            tab: Some(Some(subagent.subagent_id.clone())),
        });
    }
    if !fits {
        let said = match shown {
            0 => format!("{} subagents · ctrl-n opens each", subagents.len()),
            shown => format!("… {} more · ctrl-n opens each", subagents.len() - shown),
        };
        rows.push(Row::of(Line::styled(wrap::clip(&said, width), DIM)));
    }
}

/// `line`, reversed where it is the open tab.
fn reversed_if(line: Line<'static>, open: bool) -> Line<'static> {
    match open {
        true => line.style(Style::new().add_modifier(Modifier::REVERSED)),
        false => line,
    }
}
