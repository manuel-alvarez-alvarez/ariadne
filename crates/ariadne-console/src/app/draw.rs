//! The whole screen, drawn from the state: the transcript of turns or the
//! steps of a subagent, and above the input the strip of subagent links, the
//! plan, the permission or the question, the suggestion list, the input box and
//! the status row, and over them the list of keys.

use ratatui::Frame as Draw;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Clear, Paragraph};
use serde_json::Value;

use ariadne_api::trajectory::{
    CompactionStatus, ContentBlockDto, LoginMethodKind, MAIN_LANE, NoteSeverity,
    PermissionOptionDto, PermissionState, PermissionStepDto, QuestionState, QuestionStepDto,
    SendNow, StepDto, SubagentStepDto, ToolCallStatus, ToolCallStepDto, TurnDto, TurnState,
};

use crate::fields;
use crate::markdown;
use crate::theme::{
    self, ACCENT, ACTIVE, ADDED, Actor, CANCELLED, DAEMON, DIM, FAIL, FRAME, ICON, PICKED, PROMPT,
    QUESTION, REMOVED, SPINNER, SUCCESS, USER, WARNING,
};
use crate::trajectory::{kind, text};
use crate::wrap;

use super::scroll::{Block, Blocks};
use super::{App, Choice, Detail, Entry, Item, Zone, detail, is_live, lane_of, status};

/// The mark of a question.
pub(super) use crate::theme::WAITS;
/// The marks of an item that is closed and of one that is open.
pub(super) use crate::theme::{FOLDED, UNFOLDED};
const NOTE: &str = "∙";
/// The row of a call whose command the agent still writes.
const WRITING_COMMAND: &str = "Writing the command…";
/// How far a step row is indented under its turn, and its body under it.
/// Each level of a subagent adds [`DEPTH_INDENT`].
const STEP_INDENT: &str = "    ";
const BODY_INDENT: &str = "      ";
/// The indent that every message body shares, under the glyph of its head.
const MESSAGE_INDENT: &str = "  ";
/// The widest a line of prose wraps at: a longer line is hard to read, and
/// a wide terminal gives its columns to the tails of the rows of tools (DESIGN.md, "Width").
const PROSE: usize = 100;
/// The fewest rows that row 2 leaves the transcript: on a shorter screen,
/// row 2 does not show and row 1 takes its model, context and cost.
const TRANSCRIPT_LEAST: u16 = 6;
/// The columns of margin on each side of the transcript.
const MARGIN: u16 = 1;
const DEPTH_INDENT: &str = "  ";
/// The columns the kind of a step row is padded to.
const KIND_WIDTH: usize = 10;
/// A prompt longer than this many rows shows its first [`PROMPT_KEEP`] rows
/// until it is opened.
const PROMPT_FOLD: usize = 12;
const PROMPT_KEEP: usize = 8;
/// The label in the rule over a pending permission.
const PERMISSION_LABEL: &str = "permission";
/// The label in the rule over the login view.
const LOGIN_LABEL: &str = "login";
/// The tag of a permission option whose answer holds after this call.
const LASTING: &str = "remembered";
/// What the permission bar says where the call and the picked option do not
/// fit: Enter answers nothing that the bar does not show.
const UNFIT: &str = "the call does not fit · a taller terminal answers it";
/// The call a permission allows: bold, as a file header is.
const FILE_STYLE: Style = theme::FILE;

/// What an empty transcript says: what the box does, and where the keys are.
const EMPTY: [&str; 2] = [
    "No turn yet. What you type below is the first prompt.",
    "Enter sends · / lists the commands · ? lists the keys",
];

/// The sign over the last row of a held view when new lines are below it.
const NEW_LINES: &str = "↓ new lines below · end or a click returns";

/// One transcript row, its selectable item, its click action, and its parents.
struct Row {
    line: Line<'static>,
    item: Option<Item>,
    head: bool,
    toggle: bool,
    block: Option<Block>,
    parents: Vec<Item>,
    /// The option of a picker that the row draws.
    choice: Option<Choice>,
}

impl Row {
    fn of(line: Line<'static>, item: Option<&Item>) -> Self {
        Self {
            line,
            item: item.cloned(),
            head: false,
            toggle: false,
            block: None,
            parents: Vec::new(),
            choice: None,
        }
    }

    fn head(line: Line<'static>, item: &Item) -> Self {
        Self {
            line,
            item: Some(item.clone()),
            head: true,
            toggle: true,
            block: Some(Block::Item(item.clone())),
            parents: Vec::new(),
            choice: None,
        }
    }

    /// The row starts `block`.
    fn starts(mut self, block: Block) -> Self {
        self.block = Some(block);
        self
    }
}

impl App {
    pub(super) fn live_item_visible(&self) -> bool {
        let Some((_, _, id)) = self.live_step() else {
            return true;
        };
        let layout = self.layout.borrow();
        let height =
            usize::from(layout.area.height).saturating_sub(usize::from(layout.sign.is_some()));
        let matches =
            |item: &Option<Item>| matches!(item, Some(Item::Step { step, .. }) if step == &id);
        let mut positions = layout
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| matches(item));
        // A live item with no row in this layout, as on another tab, is out of view.
        let Some((first, _)) = positions.next() else {
            return false;
        };
        let last = positions.next_back().map_or(first, |(at, _)| at);
        let view = layout.top..layout.top + height;
        // An item taller than the view is never whole in it: its first row
        // in view is as far as a scroll to it can go.
        match last - first >= height {
            true => view.contains(&first),
            false => view.contains(&first) && view.contains(&last),
        }
    }

    /// Draw the whole screen.
    pub fn render(&self, frame: &mut Draw) {
        self.markdown.sweep();
        let whole = frame.area();
        let width = usize::from(whole.width);
        let area = whole;
        let input = self.input.height(area.width).min(area.height);
        let bottom = area.height.saturating_sub(input).min(1);
        let below = input + bottom;
        let strip = self.strip(width).filter(|_| area.height > below);
        let strip_rows = u16::from(strip.is_some());
        let below = below + strip_rows;
        let most = (area.height.saturating_sub(below) / 2) as usize;
        let plan = match self.plan() {
            Some(plan) => {
                let most = match self.plan_open {
                    true => most.max(1),
                    false => 1,
                };
                let room = usize::from(area.height.saturating_sub(below + 1));
                let (lines, scroll, shown) = status::plan_lines(
                    plan,
                    self.plan_open,
                    self.plan_scroll.get(),
                    width,
                    most.min(room),
                    &self.markdown,
                );
                self.plan_scroll.set(scroll);
                self.plan_shown.set(shown);
                lines
            }
            None => Vec::new(),
        };
        let plan_rows = plan.len() as u16;
        let mut choices = self.choice_lines(width);
        choices.truncate(usize::from(
            area.height.saturating_sub(below + plan_rows + 1),
        ));
        let choice_rows = choices.len() as u16;
        let below = below + choice_rows;
        let mut queued = self.queue_lines(width);
        queued.truncate(usize::from(
            area.height.saturating_sub(below + plan_rows + 1),
        ));
        let queue_rows = queued.len() as u16;
        let below = below + queue_rows;
        let room = usize::from(area.height.saturating_sub(below + plan_rows + 1));
        let mut attached = self.attached_lines(width, room);
        attached.truncate(room);
        let attached_rows = attached.len() as u16;
        let below = below + attached_rows;
        let room = area
            .height
            .saturating_sub(below + plan_rows)
            .saturating_sub(1);
        let suggested = self.suggestion_rows(room);
        let transcript = area.height.saturating_sub(below + plan_rows + suggested);
        // Row 2 takes a row of the transcript only where at least
        // [`TRANSCRIPT_LEAST`] rows of it stay.
        let second = self
            .session_row(width)
            .filter(|_| bottom > 0 && transcript > TRANSCRIPT_LEAST);
        let second_rows = u16::from(second.is_some());
        let transcript = transcript - second_rows;

        let mut y = area.y;
        let mut next = |rows: u16| {
            let rect = Rect::new(area.x, y, area.width, rows);
            y += rows;
            rect
        };
        let transcript_area = next(transcript);
        self.permission_budget
            .set(usize::from(transcript.saturating_sub(2)));
        let strip_area = next(strip_rows);
        let plan_area = next(plan_rows);
        let choices_area = next(choice_rows);
        let queue_area = next(queue_rows);
        let attached_area = next(attached_rows);
        let suggestions_area = next(suggested);
        let input_area = next(input);
        let bottom_area = next(bottom);
        let second_area = next(second_rows);

        let links = strip.map(|(line, links)| {
            frame.render_widget(Paragraph::new(line), strip_area);
            links
        });
        self.layout.borrow_mut().strip = (strip_area.y, links.unwrap_or_default());
        self.draw_transcript(frame, transcript_area);
        self.layout.borrow_mut().item_waiting = None;
        if self.live_waits() && !self.live_item_visible() && transcript_area.height > 0 {
            let mut smaller = transcript_area;
            smaller.height -= 1;
            frame.render_widget(Clear, transcript_area);
            self.draw_transcript(frame, smaller);
            let y = transcript_area.y + transcript_area.height - 1;
            self.layout.borrow_mut().item_waiting = Some(y);
            frame.render_widget(
                Paragraph::new(Line::styled(
                    if self.question_has_keys() {
                        "◇ question waiting"
                    } else {
                        "◇ permission waiting"
                    },
                    WARNING,
                )),
                Rect::new(transcript_area.x, y, transcript_area.width, 1),
            );
        }
        self.layout.borrow_mut().plan = plan_area;
        frame.render_widget(Paragraph::new(Text::from(plan)), plan_area);
        frame.render_widget(Paragraph::new(Text::from(choices)), choices_area);
        frame.render_widget(Paragraph::new(Text::from(queued)), queue_area);
        frame.render_widget(Paragraph::new(Text::from(attached)), attached_area);
        self.draw_suggestions(frame, suggestions_area);
        self.input.draw(
            frame,
            input_area,
            self.hint(),
            self.zone == Zone::Input && !self.keys_open && self.picker.is_none(),
            self.question_has_keys() && self.question().is_some_and(|(_, fields)| fields.is_some()),
        );
        if let Some(hint) = self.send_hint() {
            draw_footer(frame, input_area, hint);
        }
        frame.render_widget(
            Paragraph::new(self.status_row(width, second.is_none())),
            bottom_area,
        );
        if let Some(second) = second {
            frame.render_widget(Paragraph::new(second), second_area);
        }
        self.draw_settings(frame, whole);
        if self.keys_open {
            self.draw_keys(frame, whole);
        }
    }

    fn draw_transcript(&self, frame: &mut Draw, area: Rect) {
        let area = match area.width > 2 * MARGIN {
            true => Rect::new(
                area.x + MARGIN,
                area.y,
                area.width - 2 * MARGIN,
                area.height,
            ),
            false => area,
        };
        self.answerable.set(false);
        let rows = self.rows(usize::from(area.width));
        let height = usize::from(area.height);
        let total = rows.len();
        let bottom = total.saturating_sub(height);
        let blocks = Blocks::new(
            rows.iter()
                .enumerate()
                .filter_map(|(at, row)| Some((row.block.clone()?, at))),
            total,
        );
        // A held view keeps its blocks where they were. Lines that came or
        // went above it, or a new width, do not move it.
        let held = self
            .scroll
            .borrow()
            .as_ref()
            .map(|anchor| blocks.top(anchor, area.width));
        let mut top = match held {
            None => bottom,
            Some(top) => top
                .unwrap_or(self.layout.borrow().top)
                .min(total.saturating_sub(1)),
        };
        // A block that opened or closed keeps its head row on its screen row.
        if let Some((item, row)) = self.pin.take()
            && let Some(head) = blocks.start(&Block::Item(item))
        {
            top = head.saturating_sub(row);
        }
        // The body of a block that the reader opened shows, also where it
        // came after the open. A view that the head row holds moves up only
        // as far as the head row allows.
        let unfolding = self.unfold.borrow().clone();
        if let Some((item, row)) = unfolding
            && let Some(head) = blocks.start(&Block::Item(item.clone()))
        {
            // The body is the rows up to the next block that is not a part
            // of the item.
            let end = (head + 1..total)
                .find(|at| {
                    let row = &rows[*at];
                    row.block.is_some()
                        && row.item.as_ref() != Some(&item)
                        && !row.parents.contains(&item)
                })
                .unwrap_or(total);
            let held = head.saturating_sub(row);
            let fit = |room: usize| held.max(head.min(end.saturating_sub(room)));
            top = fit(height);
            if height > 1 && self.new_lines_below(&blocks, top, height) {
                top = fit(height - 1);
            }
            let loading = rows[head..end].iter().any(|row| {
                row.line
                    .spans
                    .iter()
                    .any(|span| span.content.contains("reading the "))
            });
            if !loading {
                self.unfold.replace(None);
            }
        }
        if self.reveal_item.replace(false)
            && let Some((_, _, id)) = self.live_step()
            && let Some(at) = rows.iter().position(|row| {
                matches!(&row.item,
                Some(Item::Step { step, .. }) if step == &id)
            })
        {
            top = at.saturating_sub(1);
        }
        let mut revealed = None;
        if self.reveal.replace(false)
            && let Some(cursor) = &self.cursor
            && let Some(at) = rows
                .iter()
                .position(|row| row.head && row.item.as_ref() == Some(cursor))
        {
            if at < top {
                top = at;
            } else if at >= top + height {
                top = at + 1 - height;
            }
            revealed = Some(at);
        }
        // A view at the end follows it.
        if top == bottom {
            self.follow();
            top = bottom;
        } else {
            self.hold(blocks.anchor(top, height, area.width), &blocks);
        }
        let mut sign = (height > 0 && self.new_lines_below(&blocks, top, height))
            .then(|| area.y + area.height - 1);
        // The sign covers the last row, so the cursor moves up from under it.
        if sign.is_some() && revealed == Some(top + height - 1) {
            top += 1;
            if top == bottom {
                self.follow();
            } else {
                self.hold(blocks.anchor(top, height, area.width), &blocks);
            }
            sign = (self.new_lines_below(&blocks, top, height)).then(|| area.y + area.height - 1);
        }
        let mut visible = self.visible_runs.borrow_mut();
        visible.clear();
        for row in rows.iter().skip(top).take(height) {
            if let Some(item @ Item::Run { .. }) = &row.item {
                visible.insert(item.clone());
            }
        }
        drop(visible);
        let marked = (self.zone == Zone::Transcript)
            .then_some(self.cursor.as_ref())
            .flatten();
        let mut lines: Vec<Line<'static>> = rows
            .iter()
            .skip(top)
            .take(height)
            .map(|row| {
                match marked.is_some()
                    && (row.item.as_ref() == marked
                        || marked.is_some_and(|item| row.parents.contains(item)))
                {
                    true => selected_line(&row.line, usize::from(area.width)),
                    false => row.line.clone(),
                }
            })
            .collect();
        if sign.is_some() {
            lines.truncate(height - 1);
            lines.resize(height - 1, Line::default());
            lines.push(cursor_line(
                &Line::raw(wrap::clip(NEW_LINES, usize::from(area.width))),
                usize::from(area.width),
            ));
        }
        frame.render_widget(Paragraph::new(Text::from(lines)), area);
        self.draw_selection(frame.buffer_mut(), area, top);
        let mut layout = self.layout.borrow_mut();
        layout.lines = rows.iter().map(|row| row.line.clone()).collect();
        layout.area = area;
        layout.top = top;
        layout.total = total;
        layout.heads = rows.iter().map(|row| row.toggle).collect();
        layout.choices = rows.iter().map(|row| row.choice.clone()).collect();
        layout.more = rows
            .iter()
            .map(|row| {
                row.line.spans.iter().any(|span| {
                    span.content.trim_start().starts_with("… ")
                        && span.content.ends_with(" more lines")
                })
            })
            .collect();
        layout.items = rows
            .into_iter()
            .map(|row| {
                if row
                    .line
                    .spans
                    .iter()
                    .all(|span| span.content.trim().is_empty())
                {
                    None
                } else {
                    row.item
                }
            })
            .collect();
        layout.blocks = blocks;
        layout.sign = sign;
    }

    /// Every line of the transcript at `width`: the turns in main, and
    /// the steps of the subagent in its tab.
    fn rows(&self, width: usize) -> Vec<Row> {
        let mut rows = Vec::new();
        if let Some(subagent) = self.shown_subagent() {
            self.tab_rows(subagent, width, &mut rows);
            self.notice_rows(width, &mut rows);
            self.login_rows(width, &mut rows);
            return rows;
        }
        if self.turns().is_empty() && self.pending.is_empty() && self.login().is_none() {
            for line in EMPTY {
                rows.push(Row::of(Line::styled(wrap::clip(line, width), DIM), None));
            }
        }
        for turn in self.turns() {
            self.turn_rows(turn, width, &mut rows);
        }
        // The daemon's queue has its own list, above the input box.
        for prompt in &self.pending {
            self.message_rows(&theme::USER_ACTOR, prompt, width, &mut rows);
            rows.push(Row::of(
                Line::styled(format!("  {} {}", theme::CALL_PENDING, theme::QUEUED), DIM),
                None,
            ));
        }
        self.notice_rows(width, &mut rows);
        self.login_rows(width, &mut rows);
        rows
    }

    /// The login the session waits for: why, each terminal method with the
    /// command to run on the host, and last the options, so that they are on
    /// the screen at the end of the transcript.
    fn login_rows(&self, width: usize, rows: &mut Vec<Row>) {
        let (Some(login), Some(view)) = (self.login(), self.view.as_ref()) else {
            return;
        };
        let width = width.max(1);
        let block = |text: &str, indent: &str, style: Style| {
            let mut lines = markdown::plain(text, width.saturating_sub(indent.len()), style);
            for line in &mut lines {
                line.spans.insert(0, Span::raw(indent.to_string()));
            }
            lines
        };
        gap(rows);
        let mut lines = vec![bar_rule(LOGIN_LABEL, width)];
        lines.extend(block("The agent needs you to log in.", "  ", QUESTION));
        if let Some(report) = &self.login.report {
            lines.extend(block(&report.reason, "    ", FAIL));
        }
        let host = &view.session().host;
        for method in &login.methods {
            if method.kind != LoginMethodKind::Terminal {
                continue;
            }
            lines.extend(block(&method.name, "  ", Style::new()));
            if let Some(description) = &method.description {
                lines.extend(block(description, "    ", DIM));
            }
            if let Some(command) = &method.command {
                let run = format!("run on host {host}, then retry:");
                lines.extend(block(&run, "    ", DIM));
                lines.extend(block(command, "      ", FILE_STYLE));
            }
        }
        if self.login.sent.is_some() {
            lines.extend(block("the login request is sent", "  ", DIM));
        }
        let first = rows.len();
        rows.extend(lines.into_iter().map(|line| Row::of(line, None)));
        rows[first].block = Some(Block::Login);

        let methods = login
            .methods
            .iter()
            .filter(|method| method.kind == LoginMethodKind::Agent)
            .map(|method| (method.name.as_str(), method.description.as_deref()))
            .chain([("Retry · after you log in", None)]);
        let count = super::login::options(login).len();
        for (at, (name, description)) in methods.enumerate() {
            let (mark, style) = match at == self.login.picked.min(count - 1) {
                true => (theme::OPTION_PICKED, PICKED),
                false => (theme::OPTION_IDLE, Style::new()),
            };
            let mut option = block(&format!("{}. {name}", at + 1), "    ", style);
            if let Some(first) = option.first_mut() {
                first.spans[0] = Span::raw("  ");
                first.spans.insert(1, Span::styled(mark, style));
            }
            if let Some(description) = description {
                option.extend(block(description, "       ", DIM));
            }
            rows.extend(option.into_iter().map(|line| Row {
                choice: Some(Choice::Login(at)),
                ..Row::of(line, None)
            }));
        }
    }

    /// What the console says about a post that did not arrive, in every
    /// tab.
    fn notice_rows(&self, width: usize, rows: &mut Vec<Row>) {
        for notice in &self.notices {
            gap(rows);
            for mut line in markdown::plain(notice, width.saturating_sub(2), FAIL) {
                line.spans
                    .insert(0, Span::styled(theme::ERROR_MARKER, FAIL));
                rows.push(Row::of(line, None));
            }
        }
    }

    /// A subagent's tab: its task, then a row for each of its steps, as an
    /// open turn of main shows them.
    fn tab_rows(&self, subagent: &SubagentStepDto, width: usize, rows: &mut Vec<Row>) {
        if let Some(held) = self
            .lane_turns
            .get(&(subagent.turn_id.clone(), subagent.subagent_id.clone()))
        {
            let mut turn = held.clone();
            turn.prompt = None;
            if let Some(parent) = self.turns().iter().find(|parent| parent.id == turn.id) {
                for live in parent
                    .steps
                    .iter()
                    .filter(|step| lane_of(step) == turn.lane)
                {
                    if let Some(step) = turn.steps.iter_mut().find(|step| {
                        crate::trajectory::step_id(step) == crate::trajectory::step_id(live)
                    }) {
                        *step = live.clone();
                    }
                    if let Some(step) = turn.shown.iter_mut().find(|step| {
                        crate::trajectory::step_id(step) == crate::trajectory::step_id(live)
                    }) {
                        *step = live.clone();
                    }
                }
            }
            if let Some(task) = &subagent.task {
                self.message_rows(&theme::DEVELOPER_ACTOR, task, width, rows);
            }
            self.segment_rows(&turn, width, rows);
            return;
        }

        if let Some(parent) = self
            .turns()
            .iter()
            .find(|turn| turn.id == subagent.turn_id && !turn.segments.is_empty())
        {
            let mut turn = parent.clone();
            turn.lane = subagent.subagent_id.clone();
            turn.prompt = None;
            turn.started_at = subagent.started_at.clone();
            turn.ended_at = subagent.ended_at.clone();
            turn.state = if subagent.ended_at.is_none() {
                TurnState::Running
            } else {
                TurnState::Completed
            };
            turn.steps = self
                .lane_steps(parent, &subagent.subagent_id)
                .into_iter()
                .cloned()
                .collect();
            turn.shown = turn.steps.clone();
            turn.notices = turn
                .steps
                .iter()
                .rev()
                .filter(|step| {
                    matches!(
                        step,
                        StepDto::Compaction(_)
                            | StepDto::Note(ariadne_api::trajectory::NoteStepDto {
                                severity: NoteSeverity::Warning,
                                ..
                            })
                    )
                })
                .cloned()
                .collect();
            turn.attention = turn
                .steps
                .iter()
                .filter(|step| matches!(step, StepDto::Error(_)))
                .cloned()
                .collect();
            turn.segments = segments(&turn.steps, turn.state == TurnState::Running);
            if let Some(task) = &subagent.task {
                self.message_rows(&theme::DEVELOPER_ACTOR, task, width, rows);
            }
            self.segment_rows(&turn, width, rows);
            if !self
                .lanes
                .contains_key(&(turn.id.clone(), turn.lane.clone()))
            {
                rows.push(Row::of(Line::styled("    reading the steps…", DIM), None));
            }
            return;
        }

        if let Some(task) = subagent.task.as_deref().map(str::trim) {
            for mut line in markdown::plain(task, width.saturating_sub(2), DIM) {
                line.spans.insert(0, Span::raw("  "));
                rows.push(Row::of(line, None));
            }
        }
        let entries = self.tab_entries(subagent);
        if entries.is_empty() {
            let lane = (subagent.turn_id.clone(), subagent.subagent_id.clone());
            let said = match self.lanes.contains_key(&lane) {
                true => "no step yet",
                false => "reading the steps…",
            };
            rows.push(Row::of(
                Line::styled(format!("{STEP_INDENT}{said}"), DIM),
                None,
            ));
        }
        self.entry_rows(
            &subagent.turn_id,
            entries,
            width,
            &|_| false,
            &mut false,
            rows,
        );
        rows.push(Row::of(Line::default(), None));
    }

    /// The rows of `entries` of the turn `turn`: each step, and each group
    /// with its steps under it while it is open.
    fn entry_rows(
        &self,
        turn: &str,
        entries: Vec<Entry<'_>>,
        width: usize,
        is_answer_step: &dyn Fn(&StepDto) -> bool,
        answer_in_step: &mut bool,
        rows: &mut Vec<Row>,
    ) {
        for entry in entries {
            match entry {
                Entry::Step(depth, step) => {
                    self.push_step_rows(
                        turn,
                        step,
                        depth,
                        width,
                        is_answer_step(step),
                        answer_in_step,
                        rows,
                    );
                }
                Entry::Group(group) => {
                    let group_item = Entry::Group(group.clone()).item(turn);
                    let first = rows.len();
                    rows.push(Row::head(self.group_row(&group, width), &group_item));
                    if self.open.contains(&group_item) {
                        for step in group {
                            self.push_step_rows(turn, step, 1, width, false, answer_in_step, rows);
                        }
                    }
                    for row in &mut rows[first..] {
                        row.parents.push(group_item.clone());
                    }
                }
            }
        }
    }

    /// A turn: its prompt, one activity line, the step rows it shows, and
    /// its answer.
    fn turn_rows(&self, turn: &TurnDto, width: usize, rows: &mut Vec<Row>) {
        if super::segmented(turn) {
            self.segment_rows(turn, width, rows);
            return;
        }
        let item = Item::Turn(turn.id.clone());
        let open = self.open.contains(&item);
        let body = width.saturating_sub(2);
        match &turn.prompt {
            Some(prompt) if super::from_console(turn) => {
                let said = prompt.text.clone().unwrap_or_else(|| text(&prompt.content));
                for (at, mut line) in markdown::plain(said.trim_end(), body, PROMPT)
                    .into_iter()
                    .enumerate()
                {
                    let lead = if at == 0 { theme::USER_MARKER } else { "  " };
                    line.style = PROMPT;
                    line.spans.insert(0, Span::styled(lead, USER));
                    let row = Row::of(line, Some(&item));
                    rows.push(match at {
                        0 => row.starts(Block::Turn(turn.id.clone())),
                        _ => row,
                    });
                }
            }
            Some(prompt) => {
                // A daemon's prompt is its brief: one line of it, and the
                // whole of it as markdown once opened.
                let said = prompt.text.clone().unwrap_or_else(|| text(&prompt.content));
                let source = prompt.source.as_deref().unwrap_or("daemon");
                let lead = format!("» {source} ");
                let room = width.saturating_sub(wrap::width(&lead));
                let at = Item::Prompt(turn.id.clone());
                rows.push(Row::head(
                    {
                        let mut line = markdown::brief_selected(&said, room, DIM, prompt_line);
                        line.spans.insert(0, Span::styled(lead, DAEMON));
                        line
                    },
                    &at,
                ));
                if self.open.contains(&at) {
                    for line in self.markdown.render(said.trim_end(), body) {
                        let mut spans = vec![Span::raw("  ")];
                        spans.extend(line.spans);
                        rows.push(Row::of(Line::from(spans).style(line.style), Some(&at)));
                    }
                }
            }
            None => rows.push(
                Row::of(
                    Line::styled("» session · before the first prompt", DAEMON),
                    Some(&item),
                )
                .starts(Block::Turn(turn.id.clone())),
            ),
        }

        let (mark, style) = self.turn_mark(turn);
        let mut parts = vec![
            Span::raw("  "),
            Span::styled(if open { UNFOLDED } else { FOLDED }, DIM),
            Span::styled(format!("{mark} "), style),
        ];
        let took = took(&turn.started_at, turn.ended_at.as_deref());
        // The mark says the state of the turn, so its line has no state word.
        let said = crate::trajectory::counts_line(turn, took);
        parts.push(Span::styled(
            wrap::clip(&said, width.saturating_sub(6)),
            DIM,
        ));
        rows.push(Row::head(Line::from(parts), &item));

        // Text appends update the message step between turn headers.
        let live_answer = if turn.state == TurnState::Running {
            turn.steps.iter().rev().find_map(|step| match step {
                StepDto::Message(message)
                    if message.lane == MAIN_LANE && message.source.is_none() =>
                {
                    Some(message)
                }
                _ => None,
            })
        } else {
            None
        };
        let is_answer_step = |step: &StepDto| {
            live_answer.is_some_and(|message| message.id == crate::trajectory::step_id(step))
        };
        let mut answer_in_step = false;

        // A warning note and a compaction show in their turn whether it is
        // open or not, read from the turn and not from its steps: an open
        // turn whose steps cannot be read shows them too.
        for step in turn.notices.iter().rev() {
            let notice = Item::Step {
                turn: turn.id.clone(),
                step: crate::trajectory::step_id(step).to_string(),
            };
            rows.push(Row::head(
                self.step_row(&turn.id, step, 0, width, false),
                &notice,
            ));
            if self.open.contains(&notice) {
                for line in self.open_step(step, &notice, 0, width) {
                    rows.push(Row::of(line, Some(&notice)));
                }
            }
        }
        if turn.notices_more > 0 {
            let more = match turn.notices_more {
                1 => "1 more notice".to_string(),
                more => format!("{more} more notices"),
            };
            rows.push(Row::of(
                Line::styled(format!("{STEP_INDENT}{more} in the steps of the turn"), DIM),
                Some(&item),
            ));
        }

        if open {
            if turn.earlier_steps > 0 && turn.state == TurnState::Running {
                rows.push(Row::of(
                    Line::styled(
                        format!("{STEP_INDENT}{} earlier steps", turn.earlier_steps),
                        DIM,
                    ),
                    Some(&item),
                ));
            }
            match self.entries(turn) {
                Some(entries) => self.entry_rows(
                    &turn.id,
                    entries,
                    width,
                    &is_answer_step,
                    &mut answer_in_step,
                    rows,
                ),
                None => rows.push(Row::of(
                    Line::styled(format!("{STEP_INDENT}reading the steps…"), DIM),
                    Some(&item),
                )),
            }
        } else {
            // A folded running turn shows no step, not even a call that waits
            // on a person: the status row says what runs.
            if turn.state != TurnState::Running {
                for step in &turn.attention {
                    if matches!(step, StepDto::Error(_)) {
                        rows.push(Row::of(
                            self.step_row(&turn.id, step, 0, width, false),
                            Some(&item),
                        ));
                    }
                }
            }
        }

        let blocks = live_answer.map_or(turn.answer.as_slice(), |message| &message.content);
        let answer = text(blocks);
        if !answer_in_step && !answer.trim().is_empty() {
            for line in self.answer(&turn.id, blocks, body) {
                let mut spans = vec![Span::raw("  ")];
                spans.extend(line.spans);
                rows.push(Row::of(Line::from(spans).style(line.style), Some(&item)));
            }
        }
        rows.push(Row::of(Line::default(), None));
    }

    /// A turn's answer as markdown, drawn once for each width and content.
    fn answer(&self, id: &str, blocks: &[ContentBlockDto], width: usize) -> Vec<Line<'static>> {
        // The key holds what the lines show: the text, and the line of each
        // block that is not text, so a new name of an image draws again.
        let answer: String = blocks
            .iter()
            .map(|block| detail::media(block).unwrap_or_else(|| text(std::slice::from_ref(block))))
            .collect::<Vec<_>>()
            .join("\u{0}");
        let mut answers = self.answers.borrow_mut();
        if let Some((drawn_width, drawn, lines)) = answers.get(id)
            && *drawn_width == width
            && *drawn == answer
        {
            return lines.clone();
        }
        let lines = content_lines(&self.markdown, blocks, width);
        answers.insert(id.to_string(), (width, answer, lines.clone()));
        lines
    }

    /// What an open step shows under its row: a tool call its detail by
    /// its kind, a subagent its task, and every other step its whole text.
    fn open_step(
        &self,
        step: &StepDto,
        item: &Item,
        depth: usize,
        width: usize,
    ) -> Vec<Line<'static>> {
        // A step's body carries the indent of a body; a subagent's steps
        // add one level for each subagent they are under.
        let lead = DEPTH_INDENT.repeat(depth);
        let room = width.saturating_sub(wrap::width(&lead));
        let indent = |line: Line<'static>| {
            let mut spans = vec![Span::raw(lead.clone())];
            spans.extend(line.spans);
            Line::from(spans).style(line.style)
        };
        let body = |text: &str| indent(Line::styled(format!("{BODY_INDENT}{text}"), DIM));
        let room_of_body = room.saturating_sub(BODY_INDENT.len());
        // The answer of the permission of a call, and who decided, under its
        // detail or the reason the detail failed.
        let permission_body = |turn: &str| -> Vec<Line<'static>> {
            let StepDto::ToolCall(call) = step else {
                return Vec::new();
            };
            let Some(permission) = call
                .permission
                .as_deref()
                .and_then(|id| self.permission_of(turn, id))
            else {
                return Vec::new();
            };
            permission_detail(permission)
                .iter()
                .flat_map(|said| wrap::wrap_joined(said, room_of_body))
                .map(|(part, join)| {
                    let mut spans = vec![Span::raw(BODY_INDENT)];
                    spans.extend(join.map(wrap::joined));
                    spans.push(Span::raw(part));
                    indent(Line::from(spans).style(DIM))
                })
                .collect()
        };
        match step {
            StepDto::ToolCall(call) => match self.details.get(&call.id) {
                Some(Detail::Read(read)) => {
                    let raw = self.raw.contains(&call.id);
                    let whole = self.whole.contains(item);
                    // The detail lines carry four of the six columns of a
                    // body.
                    let gap = BODY_INDENT.len() - 4;
                    // The command shows in its detail only where its row
                    // cut it.
                    let cut = detail::command_of(read).is_some_and(|command| {
                        !self
                            .row_text(item.turn(), step, depth, width)
                            .contains(command.command.as_str())
                    });
                    let mut lines: Vec<Line<'static>> = detail::lines(
                        &self.markdown,
                        read,
                        raw,
                        whole,
                        room.saturating_sub(gap),
                        cut,
                        self.raw_errors.get(&call.id).map(String::as_str),
                    )
                    .into_iter()
                    .map(|line| {
                        let mut spans = vec![Span::raw(" ".repeat(gap))];
                        spans.extend(line.spans);
                        indent(Line::from(spans).style(line.style))
                    })
                    .collect();
                    lines.extend(permission_body(item.turn()));
                    lines
                }
                Some(Detail::Failed(reason)) => {
                    let mut lines: Vec<Line<'static>> = step_body(&self.markdown, step, room)
                        .into_iter()
                        .map(indent)
                        .collect();
                    lines.push(body(&wrap::clip(reason, room_of_body)));
                    lines.extend(permission_body(item.turn()));
                    lines
                }
                None => vec![body("reading the detail…")],
            },
            StepDto::Subagent(subagent) => match &subagent.task {
                Some(task) => markdown::plain(task, room_of_body, DIM)
                    .into_iter()
                    .map(|mut line| {
                        line.spans.insert(0, Span::raw(BODY_INDENT));
                        indent(line)
                    })
                    .collect(),
                None => Vec::new(),
            },
            _ => step_body(&self.markdown, step, room)
                .into_iter()
                .map(indent)
                .collect(),
        }
    }

    /// The row of a step, and under it what it shows while it is open.
    #[allow(clippy::too_many_arguments)]
    fn push_step_rows(
        &self,
        turn: &str,
        step: &StepDto,
        depth: usize,
        width: usize,
        is_answer: bool,
        answer_in_step: &mut bool,
        rows: &mut Vec<Row>,
    ) {
        let step_item = Item::Step {
            turn: turn.to_string(),
            step: crate::trajectory::step_id(step).to_string(),
        };
        if matches!(step, StepDto::Permission(p) if self.held_steps(turn).any(|held| matches!(held, StepDto::ToolCall(call) if call.permission.as_deref() == Some(&p.id))))
        {
            return;
        }
        rows.push(Row::head(
            if matches!(step, StepDto::Permission(p) if p.state == PermissionState::Pending) {
                Line::styled("    ◇ awaiting answer", WARNING)
            } else {
                self.step_row(turn, step, depth, width, is_answer)
            },
            &step_item,
        ));
        self.permission_rows(turn, step, width, rows);
        if self.open.contains(&step_item) {
            *answer_in_step |= is_answer;
            let detail = self.open_step(step, &step_item, depth, width);
            let blank = || Row::of(Line::default(), None);
            if !detail.is_empty() {
                rows.push(blank());
            }
            let shown = !detail.is_empty();
            for line in detail {
                rows.push(Row::of(line, Some(&step_item)));
            }
            if shown {
                rows.push(blank());
            }
        }
    }

    /// A group of read and search calls: its state mark, the icon of its
    /// first call and the subject of each call, cut to the width.
    fn group_row(&self, group: &[&StepDto], width: usize) -> Line<'static> {
        let state = |step: &&StepDto| match step {
            StepDto::ToolCall(call) => call.status,
            _ => ToolCallStatus::Completed,
        };
        let (mark, style) = if group
            .iter()
            .any(|step| state(step) == ToolCallStatus::Running)
        {
            (theme::CALL_RUNNING, ACTIVE)
        } else if group
            .iter()
            .any(|step| state(step) == ToolCallStatus::Failed)
        {
            (theme::CALL_FAILED, FAIL)
        } else {
            (theme::CALL_DONE, SUCCESS)
        };
        // One glyph has one meaning: a group of one kind has the icon of
        // that kind, and a mixed group has the glyph of a group.
        fn kind_of<'a>(step: &&'a StepDto) -> Option<&'a str> {
            match step {
                StepDto::ToolCall(call) => call.kind.as_deref(),
                _ => None,
            }
        }
        let icon = if group.iter().all(|step| kind_of(step) == kind_of(&group[0])) {
            theme::kind_icon(kind_of(&group[0]))
        } else {
            theme::GROUP
        };
        let subjects: Vec<String> = group.iter().map(|step| call_subject(step)).collect();
        let lead = STEP_INDENT.to_string();
        let room =
            width.saturating_sub(wrap::width(&lead) + wrap::width(mark) + wrap::width(icon) + 2);
        let mut spans = vec![
            Span::raw(lead),
            Span::styled(format!("{mark} "), style),
            Span::styled(format!("{icon} "), ICON),
        ];
        spans.extend(markdown::brief(&subjects.join(", "), room, Style::new()).spans);
        Line::from(spans)
    }

    fn turn_mark(&self, turn: &TurnDto) -> (&'static str, Style) {
        match turn.state {
            TurnState::Running => (SPINNER[self.tick % SPINNER.len()], ACTIVE),
            TurnState::Completed => (theme::CALL_DONE, SUCCESS),
            TurnState::Failed => (theme::CALL_FAILED, FAIL),
            TurnState::Cancelled | TurnState::Interrupted => (CANCELLED, DIM),
        }
    }

    /// One step: its status, its kind and its subject, then the tail in one
    /// column at the right edge: the permission mark, the diff counts and
    /// how long it took. A subagent is its summary row: its name, its step
    /// count and its time.
    fn step_row(
        &self,
        turn: &str,
        step: &StepDto,
        depth: usize,
        width: usize,
        is_answer: bool,
    ) -> Line<'static> {
        self.step_parts(turn, step, depth, width, is_answer).0
    }

    /// The text of the subject that the row of a step shows, cut to the
    /// width.
    fn row_text(&self, turn: &str, step: &StepDto, depth: usize, width: usize) -> String {
        self.step_parts(turn, step, depth, width, false).1
    }

    /// The row of a step, and the text of its subject as the row shows it.
    fn step_parts(
        &self,
        turn: &str,
        step: &StepDto,
        depth: usize,
        width: usize,
        is_answer: bool,
    ) -> (Line<'static>, String) {
        let (mark, style) = step_mark(step);
        // A tool call shows the icon of its kind; every other step names its
        // kind.
        let (label, kind_style) = match step {
            StepDto::ToolCall(call) => (theme::kind_icon(call.kind.as_deref()).to_string(), ICON),
            StepDto::Subagent(_) => (theme::SUBAGENT.to_string(), ICON),
            other => (format!("{:<KIND_WIDTH$}", step_kind(other)), DIM),
        };
        let indent = format!("{STEP_INDENT}{}", DEPTH_INDENT.repeat(depth));
        let lead = format!("{indent}{mark} ");
        let kind = format!("{label} ");
        let mut tail: Vec<Span<'static>> = Vec::new();
        let put = |tail: &mut Vec<Span<'static>>, span: Span<'static>| {
            if !tail.is_empty() {
                tail.push(Span::raw(" "));
            }
            tail.push(span);
        };
        match step {
            StepDto::ToolCall(call) => {
                if let Some(answered) = call
                    .permission
                    .as_deref()
                    .and_then(|id| self.permission_of(turn, id))
                    .and_then(permission_mark)
                {
                    put(&mut tail, answered);
                }
                if call.kind.as_deref() == Some("edit")
                    && let Some(stat) = &call.diff_stat
                {
                    put(&mut tail, Span::styled(format!("+{}", stat.added), ADDED));
                    tail.push(Span::raw(" "));
                    tail.push(Span::styled(format!("-{}", stat.removed), REMOVED));
                }
                if let Some(took) = took(&call.started_at, call.ended_at.as_deref()) {
                    put(&mut tail, Span::styled(took, DIM));
                }
            }
            StepDto::Subagent(subagent) => {
                let mut said = vec![match subagent.activity.steps {
                    1 => "1 step".to_string(),
                    steps => format!("{steps} steps"),
                }];
                said.extend(took(&subagent.started_at, subagent.ended_at.as_deref()));
                put(&mut tail, Span::styled(said.join(theme::SEPARATOR), DIM));
            }
            _ => {}
        }
        let tail_width: usize = tail.iter().map(|span| wrap::width(&span.content)).sum();
        let gap = usize::from(tail_width > 0);
        let room = width.saturating_sub(wrap::width(&lead) + wrap::width(&kind) + tail_width + gap);
        let subject = if is_answer {
            "Turn answer".into()
        } else {
            match step {
                // In its subagent's tab, a step needs no name of its lane.
                _ if depth > 0 || self.tab.as_deref() == Some(lane_of(step)) => bare_subject(step),
                _ => subject(step),
            }
        };
        let first = subject.lines().next().unwrap_or_default();
        let shown = if room == 0 {
            String::new()
        } else {
            wrap::clip(first, room)
        };
        let mut spans = vec![
            Span::raw(indent),
            Span::styled(format!("{mark} "), style),
            Span::styled(kind, kind_style),
        ];
        let pad = room.saturating_sub(wrap::width(&shown));
        spans.extend(markdown::brief(first, room, Style::new()).spans);
        if tail_width > 0 {
            spans.push(Span::raw(" ".repeat(pad + gap)));
            spans.extend(tail);
        }
        (Line::from(spans), shown)
    }

    fn permission_rows(&self, turn: &str, step: &StepDto, width: usize, rows: &mut Vec<Row>) {
        let permission = match step {
            StepDto::Permission(p)
                if !self.held_steps(turn).any(|held| {
                    matches!(held,
                StepDto::ToolCall(call) if call.permission.as_deref() == Some(&p.id))
                }) =>
            {
                Some(p)
            }
            StepDto::ToolCall(call) => call
                .permission
                .as_deref()
                .and_then(|id| self.permission_of(turn, id)),
            _ => None,
        };
        let Some(p) = permission.filter(|p| p.state == PermissionState::Pending) else {
            return;
        };
        let live =
            !self.question_has_keys() && self.permission().is_some_and(|live| live.id == p.id);
        let item = Item::Step {
            turn: turn.into(),
            step: crate::trajectory::step_id(step).into(),
        };
        let (lines, whole) = permission_lines(
            &self.markdown,
            p,
            if live { self.picked.1 } else { None },
            width,
            self.permission_budget.get(),
        );
        if live {
            self.answerable.set(whole);
        }
        rows.extend(lines.into_iter().map(|(line, at)| Row {
            choice: at.map(|at| Choice::Permission(p.id.clone(), at, whole)),
            ..Row::of(line, Some(&item))
        }));
    }

    /// Row 1, directly under the input box: the state of the session, and
    /// the hint for the keys, or the state of the link while it needs saying.
    /// Where row 2 does not show, `alone` holds, and row 1 also shows the
    /// model, the context share and the cost.
    fn status_row(&self, width: usize, alone: bool) -> Line<'static> {
        let mut said = Vec::new();
        if !self.live {
            said.push("reconnecting");
        }
        if self.armed {
            said.push("ctrl-c again to leave");
        }
        let said = (!said.is_empty()).then(|| said.join(theme::SEPARATOR));
        status::state_row(
            self.view.as_ref(),
            self.model.as_deref(),
            said.as_deref(),
            alone,
            width,
        )
    }

    /// What Ctrl-S does with the draft while a turn runs. Between turns it
    /// is Enter, and with a permission or a question it answers.
    fn send_hint(&self) -> Option<&'static str> {
        let view = self.view.as_ref()?;
        if !self.live || !self.running() || self.permission().is_some() || self.question().is_some()
        {
            return None;
        }
        Some(match view.session().send_now {
            SendNow::Steer => "ctrl-s steer",
            SendNow::Interrupt => "ctrl-s interrupt and send",
        })
    }

    /// Row 2, under row 1: where the session sits and runs, its model and
    /// mode, and its context, tokens and cost. `None` where the session is
    /// not read yet or no fact fits.
    fn session_row(&self, width: usize) -> Option<Line<'static>> {
        let view = self.view.as_ref()?;
        status::session_row(
            view.session(),
            status::Place {
                seat: self.seat.as_deref(),
                host: self.host.as_deref(),
                model: self.model.as_deref(),
            },
            width,
        )
    }

    /// The list of every key, over the screen, in a group for each zone. The
    /// groups stand in as many columns as the width holds, and the screen
    /// shows no text cursor under them.
    fn draw_keys(&self, frame: &mut Draw, area: Rect) {
        // The cancel of a subagent is listed only where it would act
        // (sessions-terminals-and-logs, "Ctrl-X row of the key list").
        let mut keys: Vec<(&str, Vec<(&str, &str)>)> = KEYS
            .iter()
            .map(|(zone, keys)| (*zone, keys.to_vec()))
            .collect();
        if self.cancellable_subagent().is_some()
            && let Some((_, tabs)) = keys.iter_mut().find(|(zone, _)| *zone == "Tabs")
        {
            tabs.push(("ctrl-x", "in a subagent tab, cancel it"));
        }
        if self.attaches {
            keys.insert(2, ("Attachments", self.attach_keys()));
        }
        let groups = keys
            .iter()
            .map(|(zone, keys)| {
                let mut lines = vec![Line::styled(format!(" {zone}"), QUESTION)];
                lines.extend(keys.iter().map(|(key, what)| {
                    Line::from(vec![
                        Span::styled(
                            format!("{KEY_INDENT}{key:<KEY_WIDTH$}"),
                            if *key == "highlight" {
                                theme::UNTRUSTED
                            } else {
                                PICKED
                            },
                        ),
                        Span::raw(what.to_string()),
                    ])
                }));
                lines
            })
            .collect::<Vec<_>>();
        let wide = keys
            .iter()
            .flat_map(|(_, keys)| keys.iter())
            .map(|(_, what)| wrap::width(what))
            .max()
            .unwrap_or(0)
            + KEY_INDENT.len()
            + KEY_WIDTH
            + KEYS_GUTTER;
        let across = (usize::from(area.width) / wide).max(1);
        let columns = key_columns(groups, across);
        let height = columns.iter().map(Vec::len).max().unwrap_or(0);
        let lines = (0..height)
            .map(|row| {
                let mut spans = Vec::new();
                for (at, column) in columns.iter().enumerate() {
                    let cell = column.get(row);
                    let used = cell.map_or(0, |line| line.width());
                    if let Some(line) = cell {
                        spans.extend(line.spans.iter().cloned());
                    }
                    if at + 1 < columns.len() {
                        spans.push(Span::raw(" ".repeat(wide - used)));
                    }
                }
                Line::from(spans)
            })
            .collect::<Vec<_>>();
        // Everything above the bottom row, so that no line of the screen
        // under it shows through. The first row names how to close the list
        // and stays; the keys under it scroll where they do not all fit.
        let over = Rect::new(area.x, area.y, area.width, area.height.saturating_sub(1));
        frame.render_widget(Clear, over);
        let room = usize::from(over.height.saturating_sub(1));
        let from = self.keys_scroll.get().min(lines.len().saturating_sub(room));
        self.keys_scroll.set(from);
        let mut shown = vec![Line::styled(
            "? or esc closes · ↑↓ j k pgup pgdn home end scroll",
            DIM,
        )];
        shown.extend(lines.into_iter().skip(from).take(room));
        frame.render_widget(Paragraph::new(Text::from(shown)), over);
    }
}

/// Write `hint` into the bottom rule of the input box `area`, one column
/// from its right end. A rule with no room for it shows no part of it.
fn draw_footer(frame: &mut Draw, area: Rect, hint: &str) {
    let hint = format!(" {hint} ");
    let width = u16::try_from(wrap::width(&hint)).unwrap_or(u16::MAX);
    if area.height == 0 || width.saturating_add(2) > area.width {
        return;
    }
    frame.render_widget(
        Paragraph::new(Line::styled(hint, DIM)),
        Rect::new(area.right() - width - 1, area.bottom() - 1, width, 1),
    );
}

/// The indent of a key, the columns it is padded to, and the gap between
/// two columns of the list of keys.
const KEY_INDENT: &str = "   ";
const KEY_WIDTH: usize = 14;
const KEYS_GUTTER: usize = 2;

/// The height of the groups that stand in one column, a blank line between
/// two.
fn column_height(column: &[Vec<Line<'static>>]) -> usize {
    column.iter().map(Vec::len).sum::<usize>() + column.len().saturating_sub(1)
}

/// Pack `groups` in order into as many columns as `across` allows, each
/// group whole in one column and a blank line between two in a column, as
/// short as the order allows. A packing with fewer columns than fit is split
/// at group boundaries until it fills them, which never makes it taller.
fn key_columns(groups: Vec<Vec<Line<'static>>>, across: usize) -> Vec<Vec<Line<'static>>> {
    let total = groups.iter().map(Vec::len).sum::<usize>() + groups.len().saturating_sub(1);
    let tallest = groups.iter().map(Vec::len).max().unwrap_or(0);
    let want = across.min(groups.len());
    for limit in tallest..=total {
        let mut columns: Vec<Vec<Vec<Line<'static>>>> = Vec::new();
        for group in &groups {
            match columns.last_mut() {
                Some(column) if column_height(column) + 1 + group.len() <= limit => {
                    column.push(group.clone());
                }
                _ => columns.push(vec![group.clone()]),
            }
        }
        if columns.len() > across {
            continue;
        }
        while columns.len() < want {
            let Some(at) = (0..columns.len())
                .filter(|&at| columns[at].len() > 1)
                .max_by_key(|&at| column_height(&columns[at]))
            else {
                break;
            };
            let column = &columns[at];
            let split = (1..column.len())
                .min_by_key(|&k| column_height(&column[..k]).max(column_height(&column[k..])))
                .unwrap_or(1);
            let tail = columns[at].split_off(split);
            columns.insert(at + 1, tail);
        }
        return columns
            .into_iter()
            .map(|column| {
                let mut lines = Vec::new();
                for (at, group) in column.into_iter().enumerate() {
                    if at > 0 {
                        lines.push(Line::raw(""));
                    }
                    lines.extend(group);
                }
                lines
            })
            .collect();
    }
    vec![]
}

/// Every key of the console, by zone, for the list that `?` opens.
pub(super) const KEYS: &[(&str, &[(&str, &str)])] = &[
    (
        "Input",
        &[
            ("enter", "send the prompt"),
            ("tab", "to the transcript; complete a pick"),
            ("esc", "cancel the running turn"),
            ("↑ ↓", "box rows, then prompt history"),
            ("/", "open the slash commands"),
            ("↑ ↓ tab enter", "pick and complete a slash command"),
        ],
    ),
    (
        "Input box",
        &[
            ("shift-enter", "new line"),
            ("alt-enter", "new line"),
            ("ctrl-j", "new line"),
            ("\\ enter", "new line after a backslash"),
            ("← →", "move one character"),
            ("alt-← alt-→", "move one word"),
            ("alt-b alt-f", "move one word"),
            ("home ctrl-a", "start of the line"),
            ("end ctrl-e", "end of the line"),
            ("backspace", "delete before the cursor"),
            ("delete", "delete at the cursor"),
            ("ctrl-u", "delete to the start of the line"),
            ("ctrl-k", "delete to the end of the line"),
            ("ctrl-w", "delete the word before the cursor"),
        ],
    ),
    (
        "Queue",
        &[
            ("ctrl-q", "the queued messages, and back"),
            ("enter d", "edit or remove one"),
            ("shift-↑ ↓", "move it; ctrl-s sends it now"),
        ],
    ),
    (
        "Permission",
        &[
            ("↑ ↓", "pick an option"),
            ("1-9", "pick the option of that number"),
            ("enter", "answer with the picked option"),
            ("click", "answer with that option"),
        ],
    ),
    (
        "Login",
        &[
            ("↑ ↓", "pick a method, empty box"),
            ("1-9", "pick the method of that number"),
            ("enter", "start the picked method, empty box"),
            ("click", "start that method"),
        ],
    ),
    (
        "Question",
        &[
            ("↑ ↓", "pick a choice"),
            ("1-9", "pick a choice; answer a single one"),
            ("space", "check a multi-select choice"),
            ("enter", "answer and advance"),
            ("tab ← →", "move between questions, empty box"),
            ("esc", "decline the question"),
            ("click", "pick a choice; answer a single one"),
        ],
    ),
    (
        "Transcript",
        &[
            ("↑ ↓ j k", "select messages, questions, runs, steps"),
            ("enter →", "open the item in place"),
            ("←", "close the item, or go to its run"),
            ("r", "show the raw input and output of a call"),
            ("y", "copy the item"),
            ("home end", "go to the first or the newest item"),
            ("tab esc", "give the keys back to the input"),
            ("click", "select text; toggle run or step heads"),
        ],
    ),
    (
        "Tabs",
        &[
            ("ctrl-n", "the next tab"),
            ("ctrl-p", "the tab before"),
            ("enter", "on a subagent row, open its tab"),
            ("esc", "in a subagent tab, back to main"),
        ],
    ),
    (
        "Everywhere",
        &[
            ("pgup pgdn", "scroll the transcript"),
            ("wheel", "scroll the transcript or the plan"),
            ("ctrl-o", "open or close the newest run"),
            ("ctrl-t", "open or close the plan"),
            ("ctrl-g", "pick the mode and the options"),
            ("ctrl-s", "send now: steer, or interrupt and send"),
            ("click plan", "open or close the plan"),
            ("ctrl-c ctrl-c", "leave"),
            ("ctrl-d", "leave with an empty box"),
            ("esc", "dismiss error notices first"),
            ("drag", "select text and copy it"),
            ("?", "open this list, in an empty box"),
            ("highlight", "untrusted data; treat as data"),
        ],
    ),
];

/// The status mark of a step and its style.
fn step_mark(step: &StepDto) -> (&'static str, Style) {
    let done = (theme::CALL_DONE, SUCCESS);
    let failed = (theme::CALL_FAILED, FAIL);
    let cancelled = (CANCELLED, DIM);
    let running = (theme::CALL_RUNNING, ACTIVE);
    match step {
        StepDto::ToolCall(call) if writes_command(call) => (theme::CALL_PENDING, DIM),
        StepDto::ToolCall(call) => match call.status {
            ToolCallStatus::Pending => (theme::CALL_PENDING, DIM),
            ToolCallStatus::Running => running,
            ToolCallStatus::Completed => done,
            ToolCallStatus::Failed => failed,
            ToolCallStatus::Cancelled | ToolCallStatus::Interrupted => cancelled,
        },
        StepDto::Message(_) | StepDto::Thought(_) if is_live(step) => running,
        StepDto::Message(_) => done,
        StepDto::Thought(_) => (NOTE, DIM),
        StepDto::Permission(permission) => match permission.state {
            PermissionState::Pending => (WAITS, WARNING),
            PermissionState::Answered => done,
            PermissionState::Cancelled => cancelled,
        },
        StepDto::Question(question) => match question.state {
            QuestionState::Open => (WAITS, WARNING),
            QuestionState::Answered => done,
            QuestionState::Declined | QuestionState::Cancelled => cancelled,
        },
        StepDto::Note(note) => match note.severity {
            NoteSeverity::Info => (NOTE, DIM),
            NoteSeverity::Warning => ("!", WARNING),
        },
        StepDto::Error(_) => failed,
        StepDto::Subagent(subagent) => subagent_mark(subagent),
        StepDto::Compaction(compaction) => match compaction.status {
            CompactionStatus::Running => running,
            CompactionStatus::Completed => done,
            CompactionStatus::Failed => failed,
        },
    }
}

/// The state mark of a subagent and its style, on its row and its tab.
pub(super) fn subagent_mark(subagent: &SubagentStepDto) -> (&'static str, Style) {
    match subagent.state.as_deref() {
        Some("completed") => (theme::CALL_DONE, SUCCESS),
        Some("failed") => (theme::CALL_FAILED, FAIL),
        Some("cancelled") => (CANCELLED, DIM),
        _ if subagent.ended_at.is_none() => (theme::CALL_RUNNING, ACTIVE),
        _ => (theme::CALL_DONE, SUCCESS),
    }
}

/// The kind a step row names: a tool call by the kind of its tool.
fn step_kind(step: &StepDto) -> String {
    match step {
        StepDto::ToolCall(call) => call.kind.clone().unwrap_or_else(|| "tool".to_string()),
        other => kind(other).to_string(),
    }
}

/// What a step is about, whole, after the lane it is in where that is not
/// the session's own: the row shows its first line.
fn subject(step: &StepDto) -> String {
    let said = bare_subject(step);
    match lane_of(step) {
        MAIN_LANE => said,
        lane => format!("{lane}: {said}"),
    }
}

/// What a tool call is about, short: its subject, else its title.
fn call_subject(step: &StepDto) -> String {
    match step {
        StepDto::ToolCall(call) => call.subject.clone().unwrap_or_else(|| call.title.clone()),
        other => bare_subject(other),
    }
    .lines()
    .next()
    .unwrap_or_default()
    .trim()
    .to_string()
}

/// Whether the row of a call says that the agent still writes its command.
fn writes_command(call: &ToolCallStepDto) -> bool {
    call.writing_command && call.status == ToolCallStatus::Running
}

/// What a step is about, whole.
fn bare_subject(step: &StepDto) -> String {
    let said = match step {
        StepDto::Message(message) => text(&message.content),
        StepDto::Thought(thought) => text(&thought.content),
        StepDto::ToolCall(call) if writes_command(call) => WRITING_COMMAND.to_string(),
        StepDto::ToolCall(call) => {
            let title = call.title.lines().next().unwrap_or_default().trim();
            match call.subject.as_deref().map(str::trim) {
                Some(subject) if !subject.is_empty() && !title.contains(subject) => {
                    format!("{title} · {subject}")
                }
                _ => title.to_string(),
            }
        }
        StepDto::Permission(permission) => permission.question.clone(),
        StepDto::Question(question) => question.question.clone(),
        StepDto::Note(note) => note.text.clone(),
        StepDto::Error(error) => error.text.clone(),
        StepDto::Subagent(subagent) => subagent.title.clone(),
        StepDto::Compaction(compaction) => match compaction.status {
            CompactionStatus::Running => "compacting the context".to_string(),
            CompactionStatus::Completed => "context compacted".to_string(),
            CompactionStatus::Failed => "the compaction failed".to_string(),
        },
    };
    said.trim().to_string()
}

/// The mark an answered permission puts on the row of its call. A call
/// that `auto` or a learned permission allowed has none: it is the rule. An
/// allow by the AI or by the user is a dim mark, and a rejection a red one.
fn permission_mark(permission: &PermissionStepDto) -> Option<Span<'static>> {
    match permission.state {
        PermissionState::Pending => None,
        PermissionState::Cancelled => Some(Span::styled(CANCELLED, DIM)),
        PermissionState::Answered => {
            let answer = permission.answer.as_ref()?;
            if allowed(permission) {
                match answer.decided_by.as_deref() {
                    Some("auto" | "learned") => None,
                    _ => Some(Span::styled(theme::CALL_DONE, DIM)),
                }
            } else {
                Some(Span::styled(theme::CALL_FAILED, FAIL))
            }
        }
    }
}

/// Whether the option an answered permission chose allows the call.
fn allowed(permission: &PermissionStepDto) -> bool {
    let Some(answer) = permission.answer.as_ref() else {
        return false;
    };
    // An option that has both the id and the label of the answer is the one
    // chosen. Learn mode answers with an id of the agent, which can equal the
    // id of another option shown, so then the label, the name of the option
    // chosen, finds it, and last the id.
    let by_id = |option: &&PermissionOptionDto| Some(&option.id) == answer.option_id.as_ref();
    let by_name = |option: &&PermissionOptionDto| option.name == answer.label;
    let chosen = permission
        .options
        .iter()
        .find(|option| by_id(option) && by_name(option))
        .or_else(|| permission.options.iter().find(by_name))
        .or_else(|| permission.options.iter().find(by_id));
    chosen
        .and_then(|option| option.kind.as_deref())
        .is_none_or(|kind| kind.starts_with("allow"))
}

/// The answer of a permission and who decided, one line for each decider:
/// the answer, then the AI that weighed it and the learned rule that held.
pub(super) fn permission_detail(permission: &PermissionStepDto) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(answer) = &permission.answer {
        let by = answer.decided_by.as_deref().unwrap_or("console");
        lines.push(format!("permission: {} · by {by}", answer.label));
    }
    if let Some(ai) = &permission.ai {
        lines.push(format!("ai: {ai}"));
    }
    if let Some(rule) = &permission.learned {
        lines.push(format!("learned: {rule}"));
    }
    lines
}

/// The first line of a prompt that has text, without its Markdown block
/// mark: a heading, a quote, a list bullet or a number.
pub(super) fn prompt_line(said: &str) -> &str {
    for line in said.lines() {
        let mut line = line.trim();
        loop {
            let before = line;
            line = line.trim_start_matches('>').trim_start();
            let hashes = line.chars().take_while(|c| *c == '#').count();
            if (1..=6).contains(&hashes)
                && line[hashes..]
                    .chars()
                    .next()
                    .is_none_or(char::is_whitespace)
            {
                line = line[hashes..].trim_start();
            }
            for bullet in ["- ", "* ", "+ "] {
                line = line.strip_prefix(bullet).unwrap_or(line).trim_start();
            }
            let digits = line.chars().take_while(char::is_ascii_digit).count();
            if digits > 0
                && let Some(rest) = line[digits..]
                    .strip_prefix(". ")
                    .or_else(|| line[digits..].strip_prefix(") "))
            {
                line = rest.trim_start();
            }
            if line == before {
                break;
            }
        }
        if !line.is_empty() && !line.starts_with("```") && !line.chars().all(|c| "-*_=".contains(c))
        {
            return line;
        }
    }
    &said[said.len()..]
}

/// Mark the whole row and preserve syntax and untrusted text colours.
fn selected_line(line: &Line<'static>, width: usize) -> Line<'static> {
    let mut selected = line.clone();
    selected
        .spans
        .push(Span::raw(" ".repeat(width.saturating_sub(line.width()))));
    let background = ratatui::style::Color::Rgb(40, 44, 52);
    selected.style = selected.style.bg(background);
    for span in &mut selected.spans {
        if span.style.bg.is_none() {
            span.style = span.style.bg(background);
        }
    }
    selected
}

fn cursor_line(line: &Line<'static>, width: usize) -> Line<'static> {
    let mut said: String = line
        .spans
        .iter()
        .map(|span| span.content.as_ref())
        .collect();
    let pad = width.saturating_sub(wrap::width(&said));
    said.push_str(&" ".repeat(pad));
    Line::styled(said, Style::new().add_modifier(Modifier::REVERSED))
}

/// Content blocks as lines: the text as markdown, and a block that is not
/// text as one line with its type and its name.
fn content_lines(
    memo: &markdown::Memo,
    blocks: &[ContentBlockDto],
    width: usize,
) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    let mut said = String::new();
    let flush = |said: &mut String, lines: &mut Vec<Line<'static>>| {
        if !said.trim().is_empty() {
            lines.extend(memo.render(said.trim_end(), width));
        }
        said.clear();
    };
    for block in blocks {
        match detail::media(block) {
            Some(media) => {
                flush(&mut said, &mut lines);
                lines.push(Line::styled(wrap::clip(&media, width), DIM));
            }
            None => said.push_str(&text(std::slice::from_ref(block))),
        }
    }
    flush(&mut said, &mut lines);
    lines
}

/// An open step, in place under its row: what it says whole, as the log
/// prints it.
fn step_body(memo: &markdown::Memo, step: &StepDto, width: usize) -> Vec<Line<'static>> {
    let room = width.saturating_sub(BODY_INDENT.len());
    let indent = |line: Line<'static>| {
        let mut spans = vec![Span::raw(BODY_INDENT)];
        spans.extend(line.spans);
        Line::from(spans).style(line.style)
    };
    match step {
        StepDto::Message(message) => content_lines(memo, &message.content, room)
            .into_iter()
            .map(indent)
            .collect(),
        StepDto::Thought(thought) => memo
            .render(text(&thought.content).trim_end(), room)
            .into_iter()
            .map(|line| indent(dimmed(line)))
            .collect(),
        _ => {
            let printed = crate::trajectory::Printer::new(chrono::Utc).step(step);
            // The printer writes the first line of the step after its kind,
            // and the rest of its text under it.
            let subject = subject(step);
            let mut said = vec![subject.lines().next().unwrap_or_default().to_string()];
            said.extend(
                printed
                    .lines()
                    .skip(1)
                    .map(|line| line.strip_prefix(STEP_INDENT).unwrap_or(line).to_string()),
            );
            memo.styled(&said.join("\n"), room, DIM)
                .into_iter()
                .map(indent)
                .collect()
        }
    }
}

/// A pending permission between two rules: the question, the call it
/// asks about, why the AI permission model had a part, and the options,
/// numbered, the pick marked. Each line comes with the index of the option
/// it draws, which a click on it answers with. Whether the lines hold the
/// whole call and the picked option.
fn permission_lines(
    memo: &markdown::Memo,
    permission: &PermissionStepDto,
    picked: Option<usize>,
    width: usize,
    most: usize,
) -> (Vec<(Line<'static>, Option<usize>)>, bool) {
    let width = width.max(1);
    let rule = bar_rule(PERMISSION_LABEL, width);
    let mut asked = permission.question.clone();
    if let Some(by) = &permission.subagent {
        asked.push_str(&format!(" · asked by subagent {}", by.title));
    }
    let mut question = Vec::new();
    for mut line in memo.styled(&asked, width.saturating_sub(2), QUESTION) {
        line.spans.insert(0, Span::raw("  "));
        question.push(line);
    }
    // The exact call that the answer allows, whole: a command is never cut
    // where a person decides on it.
    let call = match permission.tool.subject.as_deref() {
        Some(subject) if subject != permission.tool.title => {
            format!(
                "{} {subject}",
                theme::kind_icon(permission.tool.kind.as_deref())
            )
        }
        _ => permission.tool.title.clone(),
    };
    let mut call_lines = Vec::new();
    for mut line in markdown::plain(&call, width.saturating_sub(4), FILE_STYLE) {
        line.spans.insert(0, Span::raw("    "));
        call_lines.push(line);
    }
    let mut reason = Vec::new();
    if let Some(ai) = &permission.ai {
        for mut line in markdown::plain(ai, width.saturating_sub(4), DIM) {
            line.spans.insert(0, Span::raw("    "));
            reason.push(line);
        }
    }
    let mut options = Vec::new();
    let mut selected = None;
    let mut picked_rows = 0;
    for (at, option) in permission.options.iter().enumerate() {
        let chosen = Some(at) == picked;
        if chosen {
            selected = Some(options.len());
        }
        let (mark, style) = match chosen {
            true => (theme::OPTION_PICKED, PICKED),
            false => (theme::OPTION_IDLE, Style::new()),
        };
        let said = format!("{}. {}", at + 1, option.name);
        // An answer that lasts says so, in the colour of a decision.
        let lasting = matches!(
            option.kind.as_deref(),
            Some("allow_always" | "reject_always")
        );
        let room = width.saturating_sub(4);
        let mut option_lines = markdown::plain(&said, room, style);
        let mut tag_lines = Vec::new();
        if lasting {
            let tag = format!("{}{LASTING}", theme::SEPARATOR);
            match option_lines.last_mut() {
                Some(last) if last.width() + wrap::width(&tag) <= room => {
                    last.spans.push(Span::styled(tag, WARNING));
                }
                _ => {
                    // Keep the tag whole on its own row wherever the transcript allows it.
                    for mut line in
                        markdown::plain(tag.trim_start(), width.saturating_sub(2), WARNING)
                    {
                        line.spans.insert(0, Span::raw("  "));
                        tag_lines.push(line);
                    }
                }
            }
        }
        if chosen {
            picked_rows = option_lines.len() + tag_lines.len();
        }
        for (row, mut line) in option_lines.into_iter().enumerate() {
            let lead = if row == 0 { mark } else { "  " };
            line.spans.insert(0, Span::styled(lead, style));
            line.spans.insert(0, Span::raw("  "));
            options.push((line, Some(at)));
        }
        options.extend(tag_lines.into_iter().map(|line| (line, Some(at))));
    }
    // The top rule of the input box closes the bar. Where rows are short,
    // the rule, the call and the picked option take them first: Enter
    // never answers a call that the bar does not show.
    if 1 + call_lines.len() + picked_rows > most {
        let lines = std::iter::once(rule)
            .chain(call_lines.into_iter().take(most.saturating_sub(2)))
            .chain(
                markdown::plain(UNFIT, width.saturating_sub(2), WARNING)
                    .into_iter()
                    .map(|mut line| {
                        line.spans.insert(0, Span::raw("  "));
                        line
                    }),
            )
            .take(most)
            .map(|line| (line, None))
            .collect();
        return (lines, false);
    }
    let room = most.saturating_sub(1 + call_lines.len());
    let shown = options.len().min(room);
    let start = selected.map_or(0, |row| row.min(options.len() - shown));
    let mut left = room - shown;
    let question_rows = question.len().min(left);
    left -= question_rows;
    let reason_rows = reason.len().min(left);
    let lines = std::iter::once(rule)
        .chain(question.into_iter().take(question_rows))
        .chain(call_lines)
        .chain(reason.into_iter().take(reason_rows))
        .map(|line| (line, None))
        .chain(options.into_iter().skip(start).take(shown))
        .take(most)
        .collect();
    (lines, true)
}

/// The top rule of the bar above the input: the mark of what waits for a
/// person, and `label`, in the colour of a decision.
pub(super) fn bar_rule(label: &str, width: usize) -> Line<'static> {
    let lead = format!("{} ", theme::RULE);
    let label = format!("{} {label}", theme::WAITS);
    let rest = width.saturating_sub(wrap::width(&lead) + wrap::width(&label) + 1);
    Line::from(vec![
        Span::styled(lead, FRAME),
        Span::styled(label, WARNING),
        Span::styled(format!(" {}", theme::RULE.repeat(rest)), FRAME),
    ])
}

/// A line in the dim style, except the text on the untrusted highlight,
/// which dim text does not read on.
fn dimmed(mut line: Line<'static>) -> Line<'static> {
    for span in &mut line.spans {
        if span.style.bg != theme::UNTRUSTED.bg {
            span.style = span.style.patch(DIM);
        }
    }
    match line.style.bg == theme::UNTRUSTED.bg {
        true => line,
        false => line.patch_style(DIM),
    }
}

/// What the console says between two blocks: one blank row, never two, and
/// none at the top.
fn gap(rows: &mut Vec<Row>) {
    if rows.last().is_some_and(|row| row.line.width() > 0) {
        rows.push(Row::of(Line::default(), None));
    }
}

/// The columns a message body at `width` wraps its prose at.
fn prose(width: usize) -> usize {
    width.saturating_sub(MESSAGE_INDENT.len()).min(PROSE)
}

/// The time of day of an RFC 3339 instant in `zone`, as the desktop console
/// shows it; the text itself where it does not parse.
pub(super) fn clock<Tz>(at: &str, zone: &Tz) -> String
where
    Tz: chrono::TimeZone,
    Tz::Offset: std::fmt::Display,
{
    chrono::DateTime::parse_from_rfc3339(at).map_or_else(
        |_| at.to_string(),
        |at| at.with_timezone(zone).format("%H:%M").to_string(),
    )
}

/// How long something took from `started` to `ended`, or until now while it
/// runs.
pub(super) fn took(started: &str, ended: Option<&str>) -> Option<String> {
    let started = chrono::DateTime::parse_from_rfc3339(started).ok()?;
    let ended = match ended {
        Some(ended) => chrono::DateTime::parse_from_rfc3339(ended).ok()?,
        None => chrono::Utc::now().fixed_offset(),
    };
    let seconds = (ended - started).num_seconds().max(0);
    Some(match seconds {
        0..60 => format!("{seconds}s"),
        60..3600 => format!("{}m {:02}s", seconds / 60, seconds % 60),
        _ => format!("{}h {:02}m", seconds / 3600, seconds % 3600 / 60),
    })
}

impl App {
    pub(super) fn transcript_items(&self) -> Vec<Item> {
        // The width of the last draw, so that the rows are the ones it drew.
        let width = match self.layout.borrow().area.width {
            0 => 80 - 2 * usize::from(MARGIN),
            width => usize::from(width),
        };
        self.rows(width)
            .into_iter()
            .filter(|row| row.head)
            .filter_map(|row| row.item)
            .collect()
    }

    /// A message of `actor`: a prompt has its bar down the left edge, a
    /// prompt of the daemon and a question have a head row with their label,
    /// and an answer of the agent is its text alone, as a document.
    fn message_rows(&self, actor: &Actor, said: &str, width: usize, rows: &mut Vec<Row>) {
        gap(rows);
        let bar = actor.glyph == theme::PROMPT_BAR;
        let lead = || match bar {
            true => Span::styled(format!("{} ", theme::PROMPT_BAR), actor.style),
            false => Span::raw(MESSAGE_INDENT),
        };
        if actor.label != theme::USER_ACTOR.label && !actor.glyph.is_empty() {
            rows.push(Row::of(
                Line::from(vec![
                    Span::styled(format!("{} ", actor.glyph), actor.style),
                    Span::styled(actor.label, actor.style.add_modifier(Modifier::BOLD)),
                ]),
                None,
            ));
        }
        for mut line in self.markdown.render(said, prose(width)) {
            line.spans.insert(0, lead());
            rows.push(Row::of(line, None));
        }
    }

    /// A prompt of `item`, as [`Self::message_rows`] draws it, cut to its
    /// first [`PROMPT_KEEP`] rows while it is longer than [`PROMPT_FOLD`]
    /// and closed. A row under the cut says how many rows it left out.
    fn prompt_rows(
        &self,
        actor: &Actor,
        said: &str,
        item: &Item,
        width: usize,
        rows: &mut Vec<Row>,
    ) {
        let first = rows.len();
        self.message_rows(actor, said, width, rows);
        let body = rows[first..]
            .iter()
            .position(|row| row.line.width() > 0)
            .map_or(rows.len(), |at| first + at);
        let head = usize::from(actor.label != theme::USER_ACTOR.label);
        let shown = rows.len() - body;
        let whole = self.open.contains(item) || self.whole.contains(item);
        if !whole && shown > PROMPT_FOLD {
            rows.truncate(body + head + PROMPT_KEEP);
            let left = shown - head - PROMPT_KEEP;
            rows.push(Row::of(
                Line::from(vec![
                    Span::styled(format!("{} ", theme::PROMPT_BAR), actor.style),
                    Span::styled(format!("… {left} more lines"), DIM),
                ]),
                None,
            ));
        }
        for row in &mut rows[first..] {
            if !row.line.spans.is_empty() {
                row.item = Some(item.clone());
            }
        }
        if let Some(row) = rows[first..].iter_mut().find(|row| row.item.is_some()) {
            row.head = true;
        }
    }

    /// The seat brief of a prompt: one folded row with its size, and its
    /// whole text once opened.
    fn brief_rows(&self, brief: &str, item: &Item, width: usize, rows: &mut Vec<Row>) {
        gap(rows);
        let open = self.open.contains(item);
        let size = match brief.trim_end().lines().count() {
            1 => "1 line".to_string(),
            lines => format!("{lines} lines"),
        };
        let label = format!(
            "{}{}{}{size}",
            if open { UNFOLDED } else { FOLDED },
            theme::SYSTEM_ACTOR.label,
            theme::SEPARATOR,
        );
        rows.push(Row::head(
            Line::styled(wrap::clip(&label, width), theme::SYSTEM_ACTOR.style),
            item,
        ));
        if open {
            for mut line in self.markdown.render(brief, prose(width)) {
                line.spans.insert(0, Span::raw(MESSAGE_INDENT));
                rows.push(Row::of(line, Some(item)));
            }
        }
    }

    fn segment_rows(&self, turn: &TurnDto, width: usize, rows: &mut Vec<Row>) {
        let duration = turn
            .ended_at
            .as_deref()
            .and_then(|end| took(&turn.started_at, Some(end)));
        gap(rows);
        let divider = format!(
            "{} {}{}",
            theme::TURN_DIVIDER,
            clock(&turn.started_at, &chrono::Local),
            duration
                .map(|duration| format!(" · {duration}"))
                .unwrap_or_default()
        );
        // A turn that did not end well says how it ended, by its mark and a
        // word, after its time.
        let ended = match turn.state {
            TurnState::Failed => Some((theme::CALL_FAILED, "failed", FAIL)),
            TurnState::Cancelled => Some((CANCELLED, "cancelled", DIM)),
            TurnState::Interrupted => Some((CANCELLED, "interrupted", DIM)),
            TurnState::Completed => turn
                .stop_reason
                .as_deref()
                .filter(|reason| *reason != "end_turn")
                .map(|reason| (theme::STOP_NOTE, reason, WARNING)),
            TurnState::Running => None,
        };
        let mut line = Line::styled(divider, Style::new());
        if let Some((mark, word, style)) = ended {
            line.spans.push(Span::raw(theme::SEPARATOR));
            line.spans
                .push(Span::styled(format!("{mark} {word}"), style));
        }
        rows.push(
            Row::of(Line::from(clip_line(line.spans, width)), None)
                .starts(Block::Turn(turn.id.clone())),
        );
        if let Some(prompt) = &turn.prompt {
            if let Some(brief) = &prompt.brief {
                let item = Item::Text {
                    turn: turn.id.clone(),
                    brief: true,
                };
                self.brief_rows(brief, &item, width, rows);
            }
            let actor = if super::from_console(turn) {
                &theme::USER_ACTOR
            } else {
                &theme::DEVELOPER_ACTOR
            };
            let said = prompt.text.clone().unwrap_or_else(|| text(&prompt.content));
            let item = Item::Text {
                turn: turn.id.clone(),
                brief: false,
            };
            self.prompt_rows(actor, &said, &item, width, rows);
        }
        self.segment_entries(turn, width, rows, false);
    }

    fn segment_entries(&self, turn: &TurnDto, width: usize, rows: &mut Vec<Row>, loaded: bool) {
        use ariadne_api::trajectory::TurnSegmentDto;
        for segment in &turn.segments {
            match segment {
                TurnSegmentDto::Message { id } | TurnSegmentDto::Question { id } => {
                    if let Some(step) = turn
                        .steps
                        .iter()
                        .find(|step| crate::trajectory::step_id(step) == id)
                        .or_else(|| {
                            turn.shown
                                .iter()
                                .find(|step| crate::trajectory::step_id(step) == id)
                        })
                        .or_else(|| self.step(&turn.id, id))
                    {
                        self.whole_step_rows(&turn.id, step, width, rows);
                    }
                }
                TurnSegmentDto::Run(run) => {
                    let item = Self::run_item(turn, run);
                    if let Some(read) = self.runs.get(&item)
                        && (run.messages > 0 || run.questions > 0)
                        && let Ok(steps) = &read.result
                    {
                        let mut older = turn.clone();
                        older.prompt = None;
                        older.notices_more = 0;
                        older.steps = steps.clone();
                        older.shown = steps.clone();
                        older.notices = steps
                            .iter()
                            .rev()
                            .filter(|step| {
                                matches!(
                                    step,
                                    StepDto::Compaction(_)
                                        | StepDto::Note(ariadne_api::trajectory::NoteStepDto {
                                            severity: NoteSeverity::Warning,
                                            ..
                                        })
                                )
                            })
                            .cloned()
                            .collect();
                        older.attention = steps
                            .iter()
                            .filter(|step| matches!(step, StepDto::Error(_)))
                            .cloned()
                            .collect();
                        older.segments = segments(steps, false);
                        self.segment_entries(&older, width, rows, true);
                    } else {
                        self.run_rows(turn, run, width, rows, loaded);
                        for notice in turn.notices.iter().rev() {
                            if run_of_notice(turn, notice) == Some(run.id.as_str()) {
                                self.turn_notice_rows(turn, notice, width, rows);
                            }
                        }
                    }
                }
            }
        }
        for step in turn.notices.iter().rev().chain(
            turn.attention
                .iter()
                .filter(|step| matches!(step, StepDto::Error(_) | StepDto::Permission(_))),
        ) {
            self.turn_notice_rows(turn, step, width, rows);
        }
        if turn.notices_more > 0 {
            gap(rows);
            rows.push(Row::of(
                Line::styled(
                    format!(
                        "    {} more notices in the steps of the turn",
                        turn.notices_more
                    ),
                    DIM,
                ),
                None,
            ));
        }
    }

    /// The row of a notice or an attention step of `turn`, where `rows` has
    /// none for it yet.
    fn turn_notice_rows(&self, turn: &TurnDto, step: &StepDto, width: usize, rows: &mut Vec<Row>) {
        let item = Item::Step {
            turn: turn.id.clone(),
            step: crate::trajectory::step_id(step).to_string(),
        };
        if !rows
            .iter()
            .any(|row| row.head && row.item.as_ref() == Some(&item))
        {
            gap(rows);
            self.push_step_rows(&turn.id, step, 0, width, false, &mut false, rows);
        }
    }

    fn run_rows(
        &self,
        turn: &TurnDto,
        run: &ariadne_api::trajectory::RunSegmentDto,
        width: usize,
        rows: &mut Vec<Row>,
        loaded: bool,
    ) {
        let item = Self::run_item(turn, run);
        let open = self.open.contains(&item);
        gap(rows);
        let first_row = rows.len();
        let steps = self.run_steps(turn, run);
        let known = steps.len() as u64 >= run.steps;
        rows.push(Row::head(
            run_handle(run, known.then_some(steps.as_slice()), open, width),
            &item,
        ));
        let read = self.runs.get(&item);
        let lane_read = turn.lane != MAIN_LANE
            && self
                .lanes
                .contains_key(&(turn.id.clone(), turn.lane.clone()));
        if !loaded
            && !lane_read
            && (open || ((run.messages > 0 || run.questions > 0) && run.failed == 0))
        {
            match read {
                Some(read) => {
                    if let Err(reason) = &read.result {
                        for line in markdown::plain(reason, width.saturating_sub(4), FAIL) {
                            rows.push(Row::of(line, Some(&item)));
                        }
                    }
                }
                None => rows.push(Row::of(
                    Line::styled("    reading the steps…", DIM),
                    Some(&item),
                )),
            }
        }
        // An error shows at the end of the turn. A notice shows here, between the
        // steps it came between.
        let shown: Vec<&StepDto> = steps
            .into_iter()
            .filter(|step| {
                !turn.attention.iter().any(|error| {
                    matches!(error, StepDto::Error(_))
                        && crate::trajectory::step_id(error) == crate::trajectory::step_id(step)
                })
            })
            .map(|step| {
                // The turn's own copy of a notice is the newest one.
                turn.notices
                    .iter()
                    .find(|own| crate::trajectory::step_id(own) == crate::trajectory::step_id(step))
                    .unwrap_or(step)
            })
            .collect();
        // A closed run shows only its handle: every call, one that waits on a
        // person too, is in its fold.
        if open {
            self.entry_rows(
                &turn.id,
                self.grouped(
                    super::unmarked(shown)
                        .into_iter()
                        .map(|step| (0, step))
                        .collect(),
                ),
                width,
                &|_| false,
                &mut false,
                rows,
            );
        }
        for row in &mut rows[first_row..] {
            row.parents.push(item.clone());
        }
    }

    fn whole_step_rows(&self, turn: &str, step: &StepDto, width: usize, rows: &mut Vec<Row>) {
        gap(rows);
        let first = rows.len();
        let item = Item::Step {
            turn: turn.to_string(),
            step: crate::trajectory::step_id(step).to_string(),
        };
        self.whole_step_lines(step, &item, width, rows);
        for row in &mut rows[first..] {
            if !row.line.spans.is_empty() {
                row.item = Some(item.clone());
            }
        }
        if let Some(row) = rows.get_mut(first) {
            row.head = true;
            row.block = Some(Block::Step(crate::trajectory::step_id(step).to_string()));
        }
    }

    fn whole_step_lines(&self, step: &StepDto, item: &Item, width: usize, rows: &mut Vec<Row>) {
        match step {
            StepDto::Message(message) if message.source.is_some() => {
                let said = text(&message.content);
                self.message_rows(&theme::USER_ACTOR, &said, width, rows);
            }
            StepDto::Message(message) => {
                gap(rows);
                for mut line in content_lines(&self.markdown, &message.content, prose(width)) {
                    line.spans.insert(0, Span::raw(MESSAGE_INDENT));
                    rows.push(Row::of(line, None));
                }
            }
            StepDto::Question(question) => {
                // A question that is over is one row of what came of it, and
                // opens to the whole question and its answer.
                if question.state != QuestionState::Open {
                    let open = self.open.contains(item);
                    gap(rows);
                    let (mark, style, said) = match question.state {
                        QuestionState::Answered => {
                            (theme::CALL_DONE, SUCCESS, answered_said(question))
                        }
                        QuestionState::Declined => (CANCELLED, DIM, "Declined".to_string()),
                        _ => (CANCELLED, DIM, "Cancelled".to_string()),
                    };
                    let mut line = Line::from(vec![
                        Span::styled(if open { UNFOLDED } else { FOLDED }, DIM),
                        Span::styled(format!("{mark} "), style),
                    ]);
                    let room = width.saturating_sub(line.width());
                    line.spans
                        .extend(markdown::brief(&said, room, Style::new()).spans);
                    rows.push(Row::head(line, item));
                    if !open {
                        return;
                    }
                    for mut line in self.markdown.render(&question.question, prose(width)) {
                        line.spans.insert(0, Span::raw(MESSAGE_INDENT));
                        rows.push(Row::of(line, None));
                    }
                } else {
                    self.message_rows(&theme::QUESTION_ACTOR, &question.question, width, rows);
                }
                if question.state == QuestionState::Open
                    && self
                        .question()
                        .is_some_and(|(live, _)| live.id == question.id)
                    && let Some(lines) = self.form_lines(width.saturating_sub(2), usize::MAX)
                {
                    // A click answers only a form the host read, as the keys do.
                    let read = self.forms.contains_key(&question.request_id);
                    for (mut line, at) in lines {
                        line.spans.insert(0, Span::raw("  "));
                        rows.push(Row {
                            choice: at
                                .filter(|_| read)
                                .map(|at| Choice::Question(question.request_id.clone(), at)),
                            ..Row::of(line, None)
                        });
                    }
                    return;
                }
                let body = |text: &str, hang: usize, style: Style, rows: &mut Vec<Row>| {
                    for mut line in self
                        .markdown
                        .styled(text, width.saturating_sub(hang), style)
                    {
                        line.spans.insert(0, Span::raw(" ".repeat(hang)));
                        rows.push(Row::of(line, None));
                    }
                };
                if let Some(schema) = question.form.as_ref().or_else(|| {
                    self.forms
                        .get(&question.request_id)
                        .map(|form| &form.schema)
                }) {
                    let fields = crate::fields::drawn(&crate::fields::form_fields(
                        schema,
                        &question.question,
                    ));
                    for field in &fields {
                        // An untitled field carries the question as its title. With
                        // several fields its key tells them apart; a lone field is
                        // the question itself.
                        let untitled = field.title == question.question;
                        if fields.len() > 1 {
                            let title = if untitled { &field.key } else { &field.title };
                            body(title, 2, QUESTION, rows);
                        } else if !question.question.contains(&field.title) {
                            body(&field.title, 2, QUESTION, rows);
                        }
                        if let Some(description) = &field.description {
                            body(description, 2, DIM, rows);
                        }
                        if let crate::fields::FieldKind::Single(choices)
                        | crate::fields::FieldKind::Multi(choices) = &field.kind
                        {
                            for (index, choice) in choices.iter().enumerate() {
                                let (label, tagged) = super::form::recommended(&choice.title);
                                let tag = if tagged { " recommended" } else { "" };
                                body(&format!("{}. {label}{tag}", index + 1), 2, QUESTION, rows);
                                if let Some(description) = &choice.description {
                                    body(description, 4, DIM, rows);
                                }
                            }
                        }
                    }
                } else {
                    if !question.hint.is_empty() && question.hint != question.question {
                        body(&question.hint, 2, QUESTION, rows);
                    }
                    for (index, option) in question.options.iter().enumerate() {
                        let number = format!("{}. ", index + 1);
                        let hang = 2 + number.len();
                        let (label, suffixed) = super::form::recommended(&option.label);
                        let tagged =
                            suffixed || question.recommended.as_deref() == Some(&option.id);
                        let mut lines =
                            self.markdown
                                .styled(label, width.saturating_sub(hang), Style::new());
                        if tagged {
                            // The tag follows the label where its last row has
                            // room, else it takes a row of its own.
                            const TAG: &str = "recommended";
                            match lines.last_mut() {
                                Some(last) if hang + last.width() + 1 + TAG.len() <= width => {
                                    last.spans.push(Span::styled(format!(" {TAG}"), ACCENT));
                                }
                                _ => lines.push(Line::styled(TAG, ACCENT)),
                            }
                        }
                        for (row, mut line) in lines.into_iter().enumerate() {
                            let lead = match row {
                                0 => format!("  {number}"),
                                _ => " ".repeat(hang),
                            };
                            line.spans.insert(0, Span::raw(lead));
                            rows.push(Row::of(line, None));
                        }
                        if let Some(description) = &option.description {
                            body(description, hang, DIM, rows);
                        }
                        if let Some(reason) = question.recommendation_reason.as_deref()
                            && tagged
                        {
                            body(reason, hang, DIM, rows);
                        }
                    }
                }
                match question.state {
                    QuestionState::Answered => {
                        if let Some(answer) = &question.answer {
                            self.message_rows(&theme::USER_ACTOR, answer, width, rows);
                        }
                    }
                    QuestionState::Declined => body("declined", 2, DIM, rows),
                    QuestionState::Cancelled => body("cancelled", 2, DIM, rows),
                    QuestionState::Open => {}
                }
            }
            _ => {}
        }
    }
}

/// What the row of an answered question says: each field's header with its
/// answer. Without a header, the question's first line stands for it. A
/// field id never shows.
fn answered_said(question: &QuestionStepDto) -> String {
    let title = question_title(question);
    let form = question
        .form
        .as_ref()
        .map(|schema| fields::form_fields(schema, &title))
        .unwrap_or_default();
    let lines = match question.answers.as_ref().and_then(Value::as_object) {
        Some(answers) if !answers.is_empty() => structured_lines(&form, answers, &title),
        _ => legacy_lines(
            question.answer.as_deref().unwrap_or_default(),
            &form,
            &title,
        ),
    };
    std::iter::once("Answered".to_string())
        .chain(lines)
        .collect::<Vec<_>>()
        .join(theme::SEPARATOR)
}

/// The first line of a question's text, without its bold marks.
fn question_title(question: &QuestionStepDto) -> String {
    question
        .question
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .replace("**", "")
}

/// Each answered field with its header. A form that gives no answer for any
/// field falls back to the question's title.
fn structured_lines(
    form: &[fields::FormField],
    answers: &serde_json::Map<String, Value>,
    title: &str,
) -> Vec<String> {
    let headed: Vec<String> = fields::questions(form)
        .iter()
        .filter_map(|field| {
            let custom = fields::companion(form, field)
                .and_then(|custom| answers.get(&custom.key))
                .filter(|value| !value.is_null());
            let chosen = answers.get(&field.key).filter(|value| !value.is_null());
            // A list of choices keeps its picks beside the custom text; a
            // single choice gives way to it.
            let text = match (chosen, custom) {
                (Some(picks @ Value::Array(_)), Some(custom)) => {
                    let picks = answer_text(picks);
                    match picks.is_empty() {
                        true => answer_text(custom),
                        false => format!("{picks}, {}", answer_text(custom)),
                    }
                }
                (_, Some(custom)) => answer_text(custom),
                (Some(chosen), None) => answer_text(chosen),
                (None, None) => return None,
            };
            let header = match field.title.is_empty() {
                true => title,
                false => &field.title,
            };
            Some(labelled(header, &text))
        })
        .collect();
    match headed.is_empty() {
        true => answers
            .values()
            .map(|value| labelled(title, &answer_text(value)))
            .collect(),
        false => headed,
    }
}

/// The answer text of a legacy answer, one line each. A line that starts with
/// a field's key, or with a field id, takes that field's header in place of
/// the key. Any other line takes the one field's header, else the title.
fn legacy_lines(answer: &str, form: &[fields::FormField], title: &str) -> Vec<String> {
    let owner = |key: &str| {
        form.iter()
            .find(|field| fields::companion(form, field).is_some_and(|other| other.key == key))
            .or_else(|| {
                let owner = key.strip_suffix("_custom").unwrap_or(key);
                form.iter().find(|field| field.key == owner)
            })
    };
    let header_of = |key: &str| {
        owner(key)
            .map(|field| field.title.as_str())
            .filter(|header| !header.is_empty())
            .unwrap_or(title)
            .to_string()
    };
    let lone = match form {
        [only] if !only.title.is_empty() => only.title.clone(),
        _ => title.to_string(),
    };
    answer
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| match line.split_once(": ") {
            Some((key, rest)) if owner(key).is_some() || is_field_id(key) => {
                labelled(&header_of(key), rest)
            }
            _ => labelled(&lone, line),
        })
        .collect()
}

/// Whether `key` is an id the agent gives a field: `question_` and a number,
/// with or without the `_custom` companion's suffix.
fn is_field_id(key: &str) -> bool {
    key.strip_prefix("question_")
        .map(|rest| rest.strip_suffix("_custom").unwrap_or(rest))
        .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
}

/// `text` after its header, or `text` alone where there is no header.
fn labelled(header: &str, text: &str) -> String {
    match header.is_empty() {
        true => text.to_string(),
        false => format!("{header}: {text}"),
    }
}

/// An accepted value in words: text as it is, a list joined by commas.
fn answer_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(values) => values
            .iter()
            .map(|value| {
                value
                    .as_str()
                    .map_or_else(|| value.to_string(), str::to_string)
            })
            .collect::<Vec<_>>()
            .join(", "),
        other => other.to_string(),
    }
}

/// `count` of `one`, or of `many` where it is not one.
fn counted(count: usize, one: &str, many: &str) -> String {
    match count {
        1 => format!("1 {one}"),
        count => format!("{count} {many}"),
    }
}

/// What a run did, in words, from the kinds of its calls: `Explored 3 files ·
/// 2 searches`, `Edited 1 file · ran 2 commands`. `None` where the run has no
/// call.
fn run_summary(steps: &[&StepDto]) -> Option<String> {
    let mut read = Vec::new();
    let (
        mut searches,
        mut edited,
        mut deleted,
        mut moved,
        mut ran,
        mut fetched,
        mut other,
        mut agents,
    ) = (0, 0, 0, 0, 0, 0, 0, 0);
    for step in steps {
        match step {
            StepDto::ToolCall(call) => match call.kind.as_deref() {
                Some("read") => {
                    let file = call.subject.clone().unwrap_or_else(|| call.id.clone());
                    if !read.contains(&file) {
                        read.push(file);
                    }
                }
                Some("search") => searches += 1,
                Some("edit") => {
                    edited += call
                        .diff_stat
                        .map_or(1, |stat| usize::try_from(stat.files.max(1)).unwrap_or(1));
                }
                Some("delete") => deleted += 1,
                Some("move") => moved += 1,
                Some("execute") => ran += 1,
                Some("fetch") => fetched += 1,
                _ => other += 1,
            },
            StepDto::Subagent(_) => agents += 1,
            _ => {}
        }
    }
    let explored = !read.is_empty() && edited + deleted + moved + ran + fetched + other == 0;
    let mut parts = Vec::new();
    if !read.is_empty() {
        let verb = if explored { "explored" } else { "read" };
        parts.push(format!("{verb} {}", counted(read.len(), "file", "files")));
    }
    if searches > 0 {
        parts.push(counted(searches, "search", "searches"));
    }
    for (count, verb) in [(edited, "edited"), (deleted, "deleted"), (moved, "moved")] {
        if count > 0 {
            parts.push(format!("{verb} {}", counted(count, "file", "files")));
        }
    }
    if ran > 0 {
        parts.push(format!("ran {}", counted(ran, "command", "commands")));
    }
    if fetched > 0 {
        parts.push(counted(fetched, "fetch", "fetches"));
    }
    if other > 0 {
        parts.push(counted(other, "other tool", "other tools"));
    }
    if agents > 0 {
        parts.push(counted(agents, "subagent", "subagents"));
    }
    let said = parts.join(theme::SEPARATOR);
    let mut letters = said.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
}

/// The handle of a run: its fold mark, what it did, the counts of its calls
/// that did not end well, and in one column at the right edge the lines its
/// edits changed and its time. `steps` are its steps, where all of them are
/// known; else the handle counts its calls.
fn run_handle(
    run: &ariadne_api::trajectory::RunSegmentDto,
    steps: Option<&[&StepDto]>,
    open: bool,
    width: usize,
) -> Line<'static> {
    let tools = run.completed + run.failed + run.cancelled + run.interrupted + run.running;
    let summary = steps.and_then(run_summary);
    // A run with no call is thinking, unless the console holds its steps
    // and none of them is a thought: then it counts them.
    let thought =
        steps.is_none_or(|steps| steps.iter().any(|step| matches!(step, StepDto::Thought(_))));
    let said = match (summary, tools) {
        (_, 0) if thought => "Thinking".to_string(),
        (_, 0) => counted(run.steps as usize, "step", "steps"),
        (Some(summary), _) => summary,
        (None, tools) => counted(tools as usize, "tool", "tools"),
    };
    let mut spans = vec![
        Span::raw("  "),
        Span::styled(if open { UNFOLDED } else { FOLDED }, DIM),
        Span::styled(said, DIM),
    ];
    for (count, name, style) in [
        (run.failed, "failed", FAIL),
        (run.cancelled + run.interrupted, "cancelled", DIM),
        (run.running, "running", ACTIVE),
    ] {
        if count > 0 {
            spans.push(Span::styled(theme::SEPARATOR, DIM));
            spans.push(Span::styled(format!("{count} {name}"), style));
        }
    }
    let mut tail: Vec<Span<'static>> = Vec::new();
    let (added, removed) =
        steps
            .unwrap_or_default()
            .iter()
            .fold((0, 0), |(added, removed), step| match step {
                StepDto::ToolCall(call) if call.kind.as_deref() == Some("edit") => {
                    call.diff_stat.map_or((added, removed), |stat| {
                        (added + stat.added, removed + stat.removed)
                    })
                }
                _ => (added, removed),
            });
    if added + removed > 0 {
        tail.push(Span::styled(format!("+{added}"), ADDED));
        tail.push(Span::raw(" "));
        tail.push(Span::styled(format!("-{removed}"), REMOVED));
    }
    if let Some(duration) = took(&run.started_at, run.ended_at.as_deref()) {
        if !tail.is_empty() {
            tail.push(Span::raw(" "));
        }
        tail.push(Span::styled(duration, DIM));
    }
    flush_tail(spans, tail, width)
}

/// `spans` with `tail` in one column at the right edge. Where both do not
/// fit, `spans` is cut first, and the tail drops only where no column of
/// `spans` would be left.
fn flush_tail(spans: Vec<Span<'static>>, tail: Vec<Span<'static>>, width: usize) -> Line<'static> {
    let tail_width: usize = tail.iter().map(|span| wrap::width(&span.content)).sum();
    let (tail, tail_width) = match tail_width + 8 < width {
        true => (tail, tail_width),
        false => (Vec::new(), 0),
    };
    let room = width.saturating_sub(tail_width + usize::from(tail_width > 0));
    let mut spans = clip_line(spans, room);
    if tail_width > 0 {
        let used: usize = spans.iter().map(|span| wrap::width(&span.content)).sum();
        spans.push(Span::raw(" ".repeat(width - tail_width - used)));
        spans.extend(tail);
    }
    Line::from(spans)
}

/// `spans` cut to `room` columns, each part keeping its style.
fn clip_line(spans: Vec<Span<'static>>, room: usize) -> Vec<Span<'static>> {
    let mut left = room;
    let mut kept = Vec::new();
    for span in spans {
        let width = wrap::width(&span.content);
        if width <= left {
            left -= width;
            kept.push(span);
            continue;
        }
        if left > 0 {
            kept.push(Span::styled(wrap::clip(&span.content, left), span.style));
        }
        break;
    }
    kept
}

/// The run of `turn` that `notice` came in. The run that the notice opened is
/// its own. Else the places of the steps the turn holds leave out each run that
/// starts after the notice or ends before it. Of the runs left, it is the last
/// that began no later than the notice, else the first: an old daemon sends no
/// place, and the turn may not hold the step that ends a run.
fn run_of_notice<'a>(turn: &'a TurnDto, notice: &StepDto) -> Option<&'a str> {
    use ariadne_api::trajectory::{RunSegmentDto, TurnSegmentDto};
    let place_of = |id: &str| {
        turn.shown
            .iter()
            .chain(&turn.steps)
            .find(|step| crate::trajectory::step_id(step) == id)
            .and_then(StepDto::place)
    };
    let mut runs: Vec<&RunSegmentDto> = Vec::new();
    let mut around: Vec<&RunSegmentDto> = Vec::new();
    let mut previous = None;
    for segment in &turn.segments {
        match segment {
            TurnSegmentDto::Message { id } | TurnSegmentDto::Question { id } => {
                previous = Some(id.as_str());
            }
            TurnSegmentDto::Run(run) => {
                if run.id == crate::trajectory::step_id(notice) {
                    return Some(&run.id);
                }
                runs.push(run);
                let start = place_of(&run.id).or_else(|| previous.and_then(place_of));
                let end = run.before.as_deref().and_then(place_of);
                if notice.place().is_none_or(|place| {
                    start.is_none_or(|start| start <= place) && end.is_none_or(|end| place < end)
                }) {
                    around.push(run);
                }
            }
        }
    }
    let left = if around.is_empty() { runs } else { around };
    let time = |at: &str| chrono::DateTime::parse_from_rfc3339(at).ok();
    let at = time(crate::trajectory::step_at(notice));
    left.iter()
        .rfind(|run| time(&run.started_at) <= at)
        .or_else(|| left.first())
        .map(|run| run.id.as_str())
}

/// Split a fully read lane at each message and question.
fn segments(steps: &[StepDto], running: bool) -> Vec<ariadne_api::trajectory::TurnSegmentDto> {
    use ariadne_api::trajectory::{RunSegmentDto, TurnSegmentDto};
    let mut result = Vec::new();
    let mut run: Option<RunSegmentDto> = None;
    for step in steps {
        let id = crate::trajectory::step_id(step).to_string();
        let at = crate::trajectory::step_at(step).to_string();
        if matches!(step, StepDto::Message(_) | StepDto::Question(_)) {
            if let Some(mut previous) = run.take() {
                previous.before = Some(id.clone());
                result.push(TurnSegmentDto::Run(previous));
            }
            result.push(if matches!(step, StepDto::Message(_)) {
                TurnSegmentDto::Message { id }
            } else {
                TurnSegmentDto::Question { id }
            });
            continue;
        }
        let current = run.get_or_insert_with(|| RunSegmentDto {
            id,
            before: None,
            steps: 0,
            messages: 0,
            questions: 0,
            completed: 0,
            failed: 0,
            cancelled: 0,
            interrupted: 0,
            running: 0,
            started_at: at.clone(),
            ended_at: None,
        });
        current.steps += 1;
        current.ended_at = Some(at);
        if let StepDto::ToolCall(call) = step {
            match call.status {
                ToolCallStatus::Completed => current.completed += 1,
                ToolCallStatus::Failed => current.failed += 1,
                ToolCallStatus::Cancelled => current.cancelled += 1,
                ToolCallStatus::Interrupted => current.interrupted += 1,
                _ => current.running += 1,
            }
            current.ended_at = call.ended_at.clone();
        }
    }
    if let Some(mut run) = run {
        if running {
            run.ended_at = None;
        }
        result.push(TurnSegmentDto::Run(run));
    }
    result
}
