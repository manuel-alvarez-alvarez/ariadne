//! A selection of the transcript (sessions-terminals-and-logs, "Drag
//! selection"): a left drag selects its text, drawn reversed, and the release
//! puts the text on the clipboard through the host. A drag at the top or the
//! bottom edge scrolls the transcript. A row that a wrap split joins the row
//! above it in the copy, and the copy holds the text alone, with no trailing
//! space.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::Line;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use super::{Action, App, Choice, Item};

/// A place in the transcript: a line of the whole transcript and a column
/// of the transcript area.
type Place = (usize, usize);

/// The item a press in the transcript was on: the item, whether the row is
/// its head, and whether the row shows the rest of it. The release acts on
/// it where no drag came between.
pub(super) type Click = (Item, bool, bool);

/// Where a press started a selection, where the drag is now, whether it
/// moved at all, and the item the press was on.
#[derive(Debug, Clone)]
pub(super) struct Selection {
    anchor: Place,
    head: Place,
    dragged: bool,
    click: Option<Click>,
    /// The option of a picker the press was on, which the release picks.
    choice: Option<Choice>,
    /// The width of the transcript when the press came. A transcript of
    /// another width wraps its lines anew, so the places mean nothing.
    width: u16,
}

impl Selection {
    /// The first and the last place of the selection, in reading order.
    fn ends(&self) -> (Place, Place) {
        match self.anchor <= self.head {
            true => (self.anchor, self.head),
            false => (self.head, self.anchor),
        }
    }
}

impl App {
    /// The ends of `selection`, moved out to whole characters: a wide
    /// character that the selection overlaps by one cell is in it whole.
    fn ends(&self, selection: &Selection) -> (Place, Place) {
        let (mut from, mut to) = selection.ends();
        let layout = self.layout.borrow();
        if let Some(line) = layout.lines.get(from.0) {
            from.1 = cell_of(line, from.1).0;
        }
        if let Some(line) = layout.lines.get(to.0) {
            to.1 = cell_of(line, to.1).1;
        }
        (from, to)
    }

    /// The place of the cell `column`, `row` where it is in the transcript.
    fn place(&self, column: u16, row: u16) -> Option<Place> {
        let layout = self.layout.borrow();
        let area = layout.area;
        (row >= area.y && row < area.y + area.height).then(|| {
            let line = layout.top + usize::from(row - area.y);
            (
                line.min(layout.total.saturating_sub(1)),
                usize::from(column.saturating_sub(area.x)),
            )
        })
    }

    /// A press on the cell `column`, `row` of the transcript, on `click` and
    /// on the option `choice`: a selection starts there. The click acts at
    /// the release, so a drag that starts on a head or an option opens,
    /// closes and answers nothing.
    pub(super) fn press(
        &mut self,
        column: u16,
        row: u16,
        click: Option<Click>,
        choice: Option<Choice>,
    ) {
        self.selection = self.place(column, row).map(|at| Selection {
            anchor: at,
            head: at,
            dragged: false,
            click,
            choice,
            width: self.layout.borrow().area.width,
        });
    }

    /// A drag to the cell `column`, `row`. At the top or the bottom row of
    /// the transcript it scrolls one line, and the selection takes it. A
    /// drag is not a click.
    pub(super) fn drag(&mut self, column: u16, row: u16) {
        let area = self.layout.borrow().area;
        let total = self.layout.borrow().total;
        if self.selection.is_none() || area.height == 0 {
            return;
        }
        let row = row.clamp(area.y, area.y + area.height - 1);
        let Some((mut line, column)) = self.place(column, row) else {
            return;
        };
        if row == area.y {
            self.scroll_by(1, false);
            line = line.saturating_sub(1);
        } else if row == area.y + area.height - 1 {
            self.scroll_by(1, true);
            line = (line + 1).min(total.saturating_sub(1));
        }
        if let Some(selection) = self.selection.as_mut() {
            selection.head = (line, column);
            selection.dragged = true;
            selection.click = None;
            selection.choice = None;
        }
    }

    /// The release of the button: the text of a drag goes to the clipboard,
    /// and the selection stays drawn until a new click or a key. A press
    /// with no drag is a click on the option or else the item it was on,
    /// and selects no text.
    pub(super) fn release(&mut self) -> Action {
        match self.selection.take() {
            // The transcript wrapped anew since the press: the selection
            // cancels, and nothing is copied from the wrong rows.
            Some(selection) if selection.width != self.layout.borrow().area.width => Action::None,
            Some(selection) if selection.dragged => {
                let (from, to) = self.ends(&selection);
                let text = copied(&self.layout.borrow().lines, from, to);
                self.selection = Some(selection);
                Action::Copy(text)
            }
            Some(Selection {
                choice: Some(choice),
                ..
            }) => self.choose(choice),
            Some(Selection {
                click: Some(click), ..
            }) => {
                self.click(click);
                Action::None
            }
            _ => Action::None,
        }
    }

    /// Draw the selection reversed on the rows of `area` that show the lines
    /// from `top` on.
    pub(super) fn draw_selection(&self, buffer: &mut Buffer, area: Rect, top: usize) {
        let Some(selection) = self.selection.as_ref().filter(|selection| {
            selection.dragged && selection.width == self.layout.borrow().area.width
        }) else {
            return;
        };
        let (from, to) = self.ends(selection);
        let width = usize::from(area.width);
        for row in 0..area.height {
            let line = top + usize::from(row);
            if line < from.0 || line > to.0 {
                continue;
            }
            let first = if line == from.0 { from.1 } else { 0 };
            let last = if line == to.0 { to.1 } else { width };
            for column in first..=last.min(width.saturating_sub(1)) {
                let x = area.x + u16::try_from(column).unwrap_or(u16::MAX);
                if let Some(cell) = buffer.cell_mut((x, area.y + row)) {
                    cell.modifier.insert(Modifier::REVERSED);
                }
            }
        }
    }
}

/// The text of `lines` from the place `from` to the place `to`, both in it.
/// Each row loses its trailing spaces. A row that a wrap split goes on from
/// the row above, without its indent, and every other row starts a line,
/// with no blank columns left of the column the selection started at.
fn copied(lines: &[Line<'static>], from: Place, to: Place) -> String {
    let mut out = String::new();
    // An escape sequence of the source can go on over the rows a wrap made
    // of its line, so the copy reads it from the first row of that line.
    let mut start = from.0.min(lines.len().saturating_sub(1));
    while start > 0 && lines.get(start).is_some_and(joined) {
        start -= 1;
    }
    let mut escape = crate::wrap::Escape::None;
    let shown = lines.iter().enumerate().take(to.0 + 1).skip(start);
    for (at, line) in shown {
        let mut cells = Vec::new();
        let mut join = None;
        let mut column = 0;
        let continues = joined(line);
        if !continues {
            escape = crate::wrap::Escape::None;
        }
        for span in &line.spans {
            if let Some(gap) = crate::wrap::join_of(span) {
                join = Some((column, gap));
            }
            // The indent before the mark of a row that goes on is not text
            // of the source.
            let source = !continues || join.is_some();
            for grapheme in span.content.graphemes(true) {
                // The screen draws no control character, and the copy holds
                // no part of an escape sequence of the source text.
                let control = grapheme.contains(char::is_control);
                if source && escape.next(grapheme) && !control {
                    cells.push((column, grapheme));
                }
                if !control {
                    column += grapheme.width();
                }
            }
        }
        if at < from.0 {
            continue;
        }
        let mut first = if at == from.0 { from.1 } else { 0 };
        let last = if at == to.0 { to.1 } else { usize::MAX };
        let joined = join.filter(|_| at > from.0);
        match joined {
            Some((start, _)) => first = first.max(start),
            // A row that starts a line keeps no more indent than the row
            // the selection started on.
            None if at > from.0 => {
                first = cells
                    .iter()
                    .find(|(column, grapheme)| *column >= from.1 || !grapheme.trim().is_empty())
                    .map_or(0, |(column, _)| *column);
            }
            None => {}
        }
        let piece: String = cells
            .into_iter()
            .filter(|(column, _)| (first..=last).contains(column))
            .map(|(_, grapheme)| grapheme)
            .collect();
        let piece = piece.trim_end();
        match (at == from.0, joined) {
            (true, _) => out.push_str(piece),
            (false, Some((_, gap))) => {
                out.push_str(gap);
                out.push_str(piece);
            }
            (false, None) => {
                out.push('\n');
                out.push_str(piece);
            }
        }
    }
    out
}

/// The first and the last column of the character of `line` at `column`.
/// A column past the text is its own character.
fn cell_of(line: &Line<'static>, column: usize) -> (usize, usize) {
    let mut at = 0;
    for span in &line.spans {
        for grapheme in span.content.graphemes(true) {
            if grapheme.contains(char::is_control) {
                continue;
            }
            let width = grapheme.width();
            if width > 0 && (at..at + width).contains(&column) {
                return (at, at + width - 1);
            }
            at += width;
        }
    }
    (column, column)
}

/// Whether `line` is a row that goes on from the row above it.
fn joined(line: &Line<'static>) -> bool {
    line.spans
        .iter()
        .any(|span| crate::wrap::join_of(span).is_some())
}
