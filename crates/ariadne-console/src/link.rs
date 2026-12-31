//! Links in the transcript: a Markdown link and a bare URL draw underlined,
//! and each terminal that knows OSC 8 opens them (sessions-terminals-and-logs,
//! "Underlined terminal links").
//!
//! A ratatui cell has no field for a link, and a span none either. So the
//! text of a link carries its target in the colour of its underline, which
//! nothing else in the console sets: each target has its own colour, from a
//! table that keeps them for the life of the process. When a backend draws,
//! [`mark_cells`] writes each contiguous set of the cells it draws, of that
//! colour, as one OSC 8 link around their symbols, with the width the
//! symbol has, and gives the underline its own colour back. So the wrap and
//! the layout do not move, and a cell that the diff redraws alone is a whole
//! link.

use std::collections::HashMap;
use std::num::NonZeroU16;
use std::ops::Range;
use std::sync::{Mutex, OnceLock};

use ratatui::backend::{Backend, ClearType, WindowSize};
#[cfg(test)]
use ratatui::buffer::Buffer;
use ratatui::buffer::{Cell, CellDiffOption};
use ratatui::layout::{Position, Size};
use ratatui::style::{Color, Modifier, Style};
use unicode_width::UnicodeWidthStr;

/// The schemes a bare URL starts with.
const SCHEMES: [&str; 2] = ["https://", "http://"];
/// The characters that end a URL at the end of a sentence, and are not part
/// of it there.
const TRAILING: &[char] = &['.', ',', ';', ':', '!', '?', '\'', '"'];
/// The most targets the table holds: the colours of 24 bits.
const MOST: usize = 1 << 24;

/// The target of each link and the colour that carries it.
#[derive(Default)]
struct Targets {
    colours: HashMap<String, u32>,
    urls: Vec<String>,
}

fn targets() -> &'static Mutex<Targets> {
    static TARGETS: OnceLock<Mutex<Targets>> = OnceLock::new();
    TARGETS.get_or_init(Mutex::default)
}

/// Whether `url` may be the target of an OSC 8 link: it holds no control
/// character, which could end the sequence early, and no space.
fn safe(url: &str) -> bool {
    !url.is_empty() && !url.contains(|c: char| c.is_control() || c.is_whitespace())
}

/// The style of the text of a link to `url`: underlined, with the colour of
/// the underline that carries the target. A target that is not safe, or a
/// full table, draws the text underlined with no target.
pub(crate) fn style(url: &str) -> Style {
    let style = Style::new().add_modifier(Modifier::UNDERLINED);
    if !safe(url) {
        return style;
    }
    let mut targets = targets().lock().expect("link targets lock");
    let colour = match targets.colours.get(url) {
        Some(colour) => *colour,
        None if targets.urls.len() < MOST => {
            let colour = u32::try_from(targets.urls.len()).unwrap_or(u32::MAX);
            targets.urls.push(url.to_string());
            targets.colours.insert(url.to_string(), colour);
            colour
        }
        None => return style,
    };
    let [_, r, g, b] = colour.to_be_bytes();
    style.underline_color(Color::Rgb(r, g, b))
}

/// The target that the underline colour `colour` carries.
pub(crate) fn target(colour: Color) -> Option<String> {
    let Color::Rgb(r, g, b) = colour else {
        return None;
    };
    let at = usize::try_from(u32::from_be_bytes([0, r, g, b])).ok()?;
    targets()
        .lock()
        .expect("link targets lock")
        .urls
        .get(at)
        .cloned()
}

/// The bare URLs in `text`, as byte ranges: from a scheme at the start of a
/// word to the next space, control character, angle bracket or quote, less a stop or a comma
/// that ends a sentence and a closing bracket that opened before the URL.
pub(crate) fn find(text: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some((start, scheme)) = SCHEMES
        .iter()
        .filter_map(|scheme| Some((from + text[from..].find(scheme)?, scheme.len())))
        .min()
    {
        let word_start = text[..start]
            .chars()
            .next_back()
            .is_none_or(|before| !before.is_alphanumeric());
        let mut end = text[start..]
            .find(|c: char| {
                c.is_whitespace() || c.is_control() || matches!(c, '<' | '>' | '"' | '`')
            })
            .map_or(text.len(), |at| start + at);
        loop {
            let url = &text[start..end];
            let cut = match url.chars().next_back() {
                Some(c) if TRAILING.contains(&c) => true,
                Some(')') => url.matches('(').count() < url.matches(')').count(),
                Some(']') => url.matches('[').count() < url.matches(']').count(),
                _ => false,
            };
            if !cut {
                break;
            }
            end -= 1;
        }
        if word_start && end > start + scheme {
            found.push(start..end);
        }
        from = end.max(start + scheme);
    }
    found
}

/// The cells a backend is about to draw, with each contiguous set of cells
/// of one link written as one OSC 8 link: the target opens before the first
/// cell and closes after the last, so a long URL is written once and not
/// once per cell. Only the cells that are drawn count, so a cell redrawn
/// alone is a whole link of its own, and a skipped cell leaves no link open.
/// Each cell keeps the width of its text, and the underline gets its own
/// colour back.
pub(crate) fn mark_cells<'a>(
    content: impl Iterator<Item = (u16, u16, &'a Cell)>,
) -> Vec<(u16, u16, Cell)> {
    let mut cells: Vec<(u16, u16, Cell, Option<String>)> = content
        .map(|(x, y, cell)| (x, y, cell.clone(), target(cell.underline_color)))
        .collect();
    let mut at = 0;
    while at < cells.len() {
        let Some(url) = cells[at].3.clone() else {
            at += 1;
            continue;
        };
        let mut end = at;
        while let Some(next) = cells.get(end + 1) {
            let (x, y, cell, _) = &cells[end];
            let width = u16::try_from(cell.symbol().width()).unwrap_or(1).max(1);
            if next.1 == *y && next.0 == x.saturating_add(width) && next.3.as_ref() == Some(&url) {
                end += 1;
            } else {
                break;
            }
        }
        let (x, y) = (cells[at].0, cells[at].1);
        for (index, (_, _, cell, _)) in cells.iter_mut().enumerate().take(end + 1).skip(at) {
            let symbol = cell.symbol().to_string();
            let width = NonZeroU16::new(u16::try_from(symbol.width()).unwrap_or(1))
                .unwrap_or(NonZeroU16::MIN);
            let open = if index == at {
                format!("\x1b]8;id={y}-{x};{url}\x1b\\")
            } else {
                String::new()
            };
            let close = if index == end { "\x1b]8;;\x1b\\" } else { "" };
            if !open.is_empty() || !close.is_empty() {
                cell.set_symbol(&format!("{open}{symbol}{close}"));
                cell.set_diff_option(CellDiffOption::ForcedWidth(width));
            }
            cell.underline_color = Color::Reset;
        }
        at = end + 1;
    }
    cells
        .into_iter()
        .map(|(x, y, cell, _)| (x, y, cell))
        .collect()
}

/// `buffer` as a backend draws it whole.
#[cfg(test)]
pub(crate) fn mark(buffer: &mut Buffer) {
    let cells = mark_cells(buffer.content().iter().enumerate().map(|(index, cell)| {
        let (x, y) = buffer.pos_of(index);
        (x, y, cell)
    }));
    for (x, y, cell) in cells {
        buffer[(x, y)] = cell;
    }
}

/// A backend that writes the links of its cells: the backend `inner`, with
/// every draw going through [`mark_cells`].
pub struct LinkBackend<B>(pub B);

impl<B: Backend> Backend for LinkBackend<B> {
    type Error = B::Error;

    fn draw<'a, I>(&mut self, content: I) -> Result<(), Self::Error>
    where
        I: Iterator<Item = (u16, u16, &'a Cell)>,
    {
        let cells = mark_cells(content);
        self.0.draw(cells.iter().map(|(x, y, cell)| (*x, *y, cell)))
    }

    fn hide_cursor(&mut self) -> Result<(), Self::Error> {
        self.0.hide_cursor()
    }

    fn show_cursor(&mut self) -> Result<(), Self::Error> {
        self.0.show_cursor()
    }

    fn get_cursor_position(&mut self) -> Result<Position, Self::Error> {
        self.0.get_cursor_position()
    }

    fn set_cursor_position<P: Into<Position>>(&mut self, position: P) -> Result<(), Self::Error> {
        self.0.set_cursor_position(position)
    }

    fn clear(&mut self) -> Result<(), Self::Error> {
        self.0.clear()
    }

    fn clear_region(&mut self, clear_type: ClearType) -> Result<(), Self::Error> {
        self.0.clear_region(clear_type)
    }

    fn size(&self) -> Result<Size, Self::Error> {
        self.0.size()
    }

    fn window_size(&mut self) -> Result<WindowSize, Self::Error> {
        self.0.window_size()
    }

    fn flush(&mut self) -> Result<(), Self::Error> {
        self.0.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn urls(text: &str) -> Vec<&str> {
        find(text).into_iter().map(|range| &text[range]).collect()
    }

    #[test]
    fn a_bare_url_ends_where_its_sentence_does() {
        assert_eq!(urls("see https://a.test/x."), ["https://a.test/x"]);
        assert_eq!(urls("(https://a.test/x)"), ["https://a.test/x"]);
        assert_eq!(
            urls("https://a.test/w_(b) and http://b.test, then"),
            ["https://a.test/w_(b)", "http://b.test"]
        );
        assert_eq!(urls("<https://a.test/>"), ["https://a.test/"]);
        assert!(urls("xhttps://a.test https:// nothing").is_empty());
        assert_eq!(urls("https://a.test/x\x1b]8;;y"), ["https://a.test/x"]);
        assert_eq!(urls("https://a.test/x\x07y"), ["https://a.test/x"]);
    }

    /// A target with a control character could end the OSC 8 sequence and
    /// start another, so it is no target: the text stays underlined.
    #[test]
    fn a_cell_redrawn_alone_or_after_a_gap_is_a_whole_link() {
        let mut cell = Cell::new("a");
        cell.underline_color = match style("https://a.test/x").underline_color {
            Some(colour) => colour,
            None => unreachable!("a safe target has a colour"),
        };
        let plain = Cell::new("b");
        let open = "\x1b]8;id=0-";
        let close = "\x1b]8;;\x1b\\";
        let alone = mark_cells([(3, 0, &cell)].into_iter());
        assert!(alone[0].2.symbol().starts_with(open), "{:?}", alone[0].2);
        assert!(alone[0].2.symbol().ends_with(close));
        // Two cells with a skipped one between them: two links.
        let gap = mark_cells([(3, 0, &cell), (5, 0, &cell)].into_iter());
        for (_, _, linked) in &gap {
            assert!(linked.symbol().starts_with("\x1b]8;id=0-"));
            assert!(linked.symbol().ends_with(close));
        }
        // Three touching cells: one link, opened once and closed once.
        let run = mark_cells([(3, 0, &cell), (4, 0, &cell), (5, 0, &cell)].into_iter());
        let symbols: Vec<&str> = run.iter().map(|(_, _, cell)| cell.symbol()).collect();
        assert!(symbols[0].starts_with(open) && !symbols[0].ends_with(close));
        assert_eq!(symbols[1], "a");
        assert!(symbols[2].ends_with(close) && !symbols[2].starts_with(open));
        let unlinked = mark_cells([(0, 0, &plain)].into_iter());
        assert_eq!(unlinked[0].2.symbol(), "b");
    }

    #[test]
    fn a_target_with_a_control_character_or_a_space_is_no_link() {
        for url in [
            "https://a.test/\x1b]8;;https://evil",
            "https://a.test/\x07",
            "https://a b",
        ] {
            let style = style(url);
            assert!(style.add_modifier.contains(Modifier::UNDERLINED), "{url:?}");
            assert_eq!(style.underline_color, None, "{url:?}");
        }
        assert!(style("https://a.test/").underline_color.is_some());
    }
}
