//! Links in the transcript: a Markdown link and a bare URL draw underlined,
//! and each terminal that knows OSC 8 opens them (008, rule 67).
//!
//! A ratatui cell has no field for a link, and a span none either. So the
//! text of a link carries its target in the colour of its underline, which
//! nothing else in the console sets: each target has its own colour, from a
//! table that keeps them for the life of the process. After a draw,
//! [`mark`] writes each cell of that colour as an OSC 8 link around its
//! symbol, with the width the symbol has, and gives the underline its own
//! colour back. So the wrap and the layout do not move, and a backend
//! writes the link as it writes any symbol.

use std::collections::HashMap;
use std::num::NonZeroU16;
use std::ops::Range;
use std::sync::{Mutex, OnceLock};

use ratatui::buffer::{Buffer, CellDiffOption};
use ratatui::layout::Rect;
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
fn target(colour: Color) -> Option<String> {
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

/// Write each cell of `area` whose underline carries a target as an OSC 8
/// link to it. The cells of one run on a row are one link, with an id of
/// their own, so a URL that wraps is one link on each row.
pub(crate) fn mark(buffer: &mut Buffer, area: Rect) {
    let area = area.intersection(buffer.area);
    for y in area.top()..area.bottom() {
        let mut run: Option<(String, u16)> = None;
        for x in area.left()..area.right() {
            let cell = &mut buffer[(x, y)];
            let Some(url) = target(cell.underline_color) else {
                // The trailing column of a wide symbol stays in its run.
                if cell.symbol() != "" {
                    run = None;
                }
                continue;
            };
            let start = match &run {
                Some((held, start)) if *held == url => *start,
                _ => {
                    run = Some((url.clone(), x));
                    x
                }
            };
            let symbol = cell.symbol().to_string();
            let width = NonZeroU16::new(u16::try_from(symbol.width()).unwrap_or(1))
                .unwrap_or(NonZeroU16::MIN);
            cell.set_symbol(&format!(
                "\x1b]8;id={y}-{start};{url}\x1b\\{symbol}\x1b]8;;\x1b\\"
            ));
            cell.set_diff_option(CellDiffOption::ForcedWidth(width));
            cell.underline_color = Color::Reset;
        }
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
