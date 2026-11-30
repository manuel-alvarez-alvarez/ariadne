//! A selection of the transcript (008, rule 68): a left drag selects its
//! text, drawn reversed, and the release puts the text on the clipboard
//! through the host. A drag at the top or the bottom edge scrolls the
//! transcript. A row that a wrap split joins the row above it in the copy,
//! and the copy holds the text alone, with no trailing space.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::Line;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use super::{Action, App};

/// A place in the transcript: a line of the whole transcript and a column
/// of the transcript area.
type Place = (usize, usize);

/// Where a press started a selection, where the drag is now, and whether it
/// moved at all.
#[derive(Debug, Clone, Copy)]
pub(super) struct Selection {
    anchor: Place,
    head: Place,
    dragged: bool,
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

    /// A press on the cell `column`, `row`: a selection starts there where it
    /// is in the transcript.
    pub(super) fn press(&mut self, column: u16, row: u16) {
        self.selection = self.place(column, row).map(|at| Selection {
            anchor: at,
            head: at,
            dragged: false,
        });
    }

    /// A drag to the cell `column`, `row`. At the top or the bottom row of
    /// the transcript it scrolls one line, and the selection takes it.
    pub(super) fn drag(&mut self, column: u16, row: u16) {
        let Some(mut selection) = self.selection else {
            return;
        };
        let (area, total) = {
            let layout = self.layout.borrow();
            (layout.area, layout.total)
        };
        if area.height == 0 {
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
        selection.head = (line, column);
        selection.dragged = true;
        self.selection = Some(selection);
    }

    /// The release of the button: the text of a drag goes to the clipboard,
    /// and the selection stays drawn until a new click or a key. A press
    /// with no drag selects nothing.
    pub(super) fn release(&mut self) -> Action {
        match self.selection {
            Some(selection) if selection.dragged => {
                let (from, to) = selection.ends();
                Action::Copy(copied(&self.layout.borrow().lines, from, to))
            }
            _ => {
                self.selection = None;
                Action::None
            }
        }
    }

    /// Draw the selection reversed on the rows of `area` that show the lines
    /// from `top` on.
    pub(super) fn draw_selection(&self, buffer: &mut Buffer, area: Rect, top: usize) {
        let Some(selection) = self.selection.filter(|selection| selection.dragged) else {
            return;
        };
        let (from, to) = selection.ends();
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
    let shown = lines.iter().enumerate().take(to.0 + 1).skip(from.0);
    for (at, line) in shown {
        let mut cells = Vec::new();
        let mut join = None;
        let mut column = 0;
        for span in &line.spans {
            if let Some(gap) = crate::wrap::join_of(span) {
                join = Some((column, gap));
            }
            for grapheme in span.content.graphemes(true) {
                cells.push((column, grapheme));
                column += grapheme.width();
            }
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
