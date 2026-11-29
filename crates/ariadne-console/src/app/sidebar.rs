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
use super::status::{context_style, model_of, usage_size};

/// The narrowest terminal that shows the sidebar: below it the transcript
/// keeps every column, so its lines stay long enough to read.
pub(super) const FROM: u16 = 140;
/// The columns the sidebar takes: its rule, a gap, and its text.
pub(super) const WIDTH: u16 = 34;
/// The cells of the bar of the context.
const BAR: usize = 20;

/// One row of the sidebar, and the tab a click on it opens.
pub(super) struct Row {
    pub(super) line: Line<'static>,
    pub(super) tab: Option<String>,
}

impl Row {
    fn of(line: Line<'static>) -> Self {
        Self { line, tab: None }
    }
}

impl App {
    /// Whether the sidebar shows at `width`.
    pub(super) fn sidebar_shows(&self, width: u16) -> bool {
        self.sidebar && width >= FROM && self.view.is_some()
    }

    /// Every row of the sidebar, `width` columns of text wide, at most
    /// `height` rows.
    pub(super) fn sidebar_rows(&self, width: usize, height: usize) -> Vec<Row> {
        let Some(view) = self.view.as_ref() else {
            return Vec::new();
        };
        let mut rows = Vec::new();
        session_rows(view.session(), self.model.as_deref(), width, &mut rows);
        context_rows(view.session(), width, &mut rows);
        if let Some(plan) = self.plan() {
            plan_rows(plan, width, &mut rows);
        }
        agent_rows(&self.subagents(), self.tab.as_deref(), width, &mut rows);
        rows.truncate(height);
        rows
    }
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

fn session_rows(
    session: &SessionStateDto,
    stored_model: Option<&str>,
    width: usize,
    rows: &mut Vec<Row>,
) {
    let model = model_of(session, stored_model);
    let mode = session.mode.as_ref().and_then(|mode| {
        let current = mode.current_id.as_deref()?;
        Some(
            mode.available
                .iter()
                .find(|held| held.id == current)
                .map_or(current.to_string(), |held| held.name.clone()),
        )
    });
    let said: Vec<String> = model.into_iter().chain(mode).collect();
    if said.is_empty() && session.cost.is_none() {
        return;
    }
    heading("SESSION", None, rows);
    if !said.is_empty() {
        rows.push(Row::of(Line::raw(wrap::clip(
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
        rows.push(Row::of(Line::styled(wrap::clip(&said, width), DIM)));
    }
}

/// The context the agent last reported: a bar, the share and the tokens. A
/// session whose agent reports none has no section.
fn context_rows(session: &SessionStateDto, width: usize, rows: &mut Vec<Row>) {
    let usage = &session.usage;
    let context = session.context.filter(|context| context.size > 0);
    let spent = usage.input_tokens + usage.output_tokens > 0;
    if context.is_none() && !spent {
        return;
    }
    heading("CONTEXT", None, rows);
    if let Some(context) = context {
        let percent = context.used.saturating_mul(100) / context.size;
        let style = context_style(percent);
        let cells = BAR.min(width);
        let filled = usize::try_from(context.used.saturating_mul(cells as u64) / context.size)
            .unwrap_or(cells)
            .min(cells);
        rows.push(Row::of(Line::from(vec![
            Span::styled("█".repeat(filled), style.remove_modifier(Modifier::DIM)),
            Span::styled("░".repeat(cells - filled), DIM),
        ])));
        rows.push(Row::of(Line::styled(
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
    // The tokens of the whole session, as the agent reported them.
    if spent {
        let mut said = format!(
            "{} in{}{} out",
            usage_size(usage.input_tokens),
            theme::SEPARATOR,
            usage_size(usage.output_tokens)
        );
        if usage.cached_input_tokens > 0 {
            said.push_str(&format!(
                "{}{} cached",
                theme::SEPARATOR,
                usage_size(usage.cached_input_tokens)
            ));
        }
        rows.push(Row::of(Line::styled(wrap::clip(&said, width), DIM)));
    }
}

/// The checklist of the plan, each entry on its own row, cut to the width.
fn plan_rows(plan: &PlanDto, width: usize, rows: &mut Vec<Row>) {
    let done = plan
        .entries
        .iter()
        .filter(|entry| entry.status == "completed")
        .count();
    heading("PLAN", Some(format!("{done}/{}", plan.entries.len())), rows);
    for entry in &plan.entries {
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
}

/// Each subagent of the session: its state mark and its name, with its step
/// count at the right. A click opens its tab, and the open tab is reversed.
fn agent_rows(
    subagents: &[&SubagentStepDto],
    open: Option<&str>,
    width: usize,
    rows: &mut Vec<Row>,
) {
    if subagents.is_empty() {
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
    for subagent in subagents {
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
        let mut line = Line::from(vec![
            Span::styled(format!("{mark} "), style),
            Span::styled(name, style_of_name),
            Span::raw(" ".repeat(pad)),
            Span::styled(steps, DIM),
        ]);
        if open == Some(subagent.subagent_id.as_str()) {
            line = line.style(Style::new().add_modifier(Modifier::REVERSED));
        }
        rows.push(Row {
            line,
            tab: Some(subagent.subagent_id.clone()),
        });
    }
}
