//! Wrapping and cutting text by display width, shared by every renderer: the
//! pane's blocks and banner, the input box, the picker and the markdown
//! writer.
//!
//! Every cut here falls between grapheme clusters, never inside one, so a
//! wide character draws the two columns it takes and a multi-code-point
//! emoji sequence is always kept or dropped whole.

use ratatui::style::{Color, Style};
use ratatui::text::Span;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// The mark a row that a wrap split carries where its text goes on, so a
/// copy of a selection joins it to the row above (sessions-terminals-and-logs,
/// "Joined rows of a copy"): `space` where a space stood at the cut. It draws
/// no cell. It is the colour of the underline of an empty span, which no text
/// has.
pub(crate) fn joined(space: bool) -> Span<'static> {
    Span::styled(
        "",
        Style::new().underline_color(Color::Indexed(u8::from(space))),
    )
}

/// What joins the row of `span` to the row above, where `span` is the mark
/// of [`joined`]: a space or nothing.
pub(crate) fn join_of(span: &Span<'_>) -> Option<&'static str> {
    if !span.content.is_empty() {
        return None;
    }
    match span.style.underline_color {
        Some(Color::Indexed(0)) => Some(""),
        Some(Color::Indexed(1)) => Some(" "),
        _ => None,
    }
}

/// Where the text is in an escape sequence of the source (ECMA-48): a CSI
/// sequence, `ESC [` or C1 `CSI` to its final byte; a control string, `ESC`
/// with `P` (DCS), `]` (OSC), `X` (SOS), `^` (PM) or `_` (APC), or its C1
/// form, to BEL, `ESC \` or C1 `ST`; and any other one, `ESC` and the
/// character after it.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Escape {
    None,
    Started,
    Csi,
    /// In a control string, to its terminator.
    String,
    /// In a control string, after an `ESC` that may start its terminator.
    StringEnding,
}

impl Escape {
    /// Take `grapheme`, and say whether it is text outside every sequence.
    pub(crate) fn next(&mut self, grapheme: &str) -> bool {
        let first = grapheme.chars().next().unwrap_or(' ');
        let (next, text) = match (*self, first) {
            (Self::None, '\x1b') => (Self::Started, false),
            (Self::None, '\u{9b}') => (Self::Csi, false),
            (Self::None, '\u{90}' | '\u{98}' | '\u{9d}' | '\u{9e}' | '\u{9f}') => {
                (Self::String, false)
            }
            (Self::None, _) => (Self::None, true),
            (Self::Started, '[') => (Self::Csi, false),
            (Self::Started, 'P' | ']' | 'X' | '^' | '_') => (Self::String, false),
            (Self::Started, _) => (Self::None, false),
            (Self::Csi, '\x40'..='\x7e') => (Self::None, false),
            (Self::Csi, _) => (Self::Csi, false),
            (Self::String, '\x07' | '\u{9c}') => (Self::None, false),
            (Self::String, '\x1b') => (Self::StringEnding, false),
            (Self::String, _) => (Self::String, false),
            (Self::StringEnding, '\\') => (Self::None, false),
            // An `ESC` that is not the terminator starts a new sequence.
            (Self::StringEnding, _) => {
                *self = Self::Started;
                return self.next(grapheme);
            }
        };
        *self = next;
        text
    }
}

/// `text` without the escape sequences of its source and without the
/// control characters the screen does not draw, but for its line breaks and
/// tabs.
pub(crate) fn strip_escapes(text: &str) -> String {
    let mut escape = Escape::None;
    text.graphemes(true)
        .filter(|grapheme| {
            let text = escape.next(grapheme);
            text && (!grapheme.contains(char::is_control)
                || matches!(*grapheme, "\n" | "\r\n" | "\t"))
        })
        .collect()
}

/// The columns `text` draws.
pub(crate) fn width(text: &str) -> usize {
    text.width()
}

/// The longest prefix of `text` that fits `room` columns, cut at a grapheme
/// boundary. Unlike [`cut`], a grapheme that alone is wider than `room` is
/// left out rather than forced in, so the prefix never overruns `room`.
fn clip_prefix(text: &str, room: usize) -> String {
    let mut cut = String::new();
    let mut used = 0;
    for grapheme in text.graphemes(true) {
        let columns = grapheme.width();
        if used + columns > room.saturating_sub(1) {
            break;
        }
        used += columns;
        cut.push_str(grapheme);
    }
    cut
}

/// `text` cut to `room` columns, saying so. The cut falls between grapheme
/// clusters, each as wide as it draws, so an emoji of several characters is
/// kept or dropped whole.
pub(crate) fn clip(text: &str, room: usize) -> String {
    if text.width() <= room {
        return text.to_string();
    }
    let mut cut = clip_prefix(text, room);
    cut.push('…');
    cut
}

/// `parts`, each with its own style, clipped to `room` columns kept across
/// all of them together — as [`clip`] cuts one string — so a styled run
/// never overruns the room a plain line would have. The prefix that fits,
/// and the style the ellipsis after it takes: the style of the part the cut
/// fell in, or `None` where every one of them already fit.
pub(crate) fn clip_spans<S: Copy>(parts: &[(String, S)], room: usize) -> (String, Option<S>) {
    let full: String = parts.iter().map(|(text, _)| text.as_str()).collect();
    if full.width() <= room {
        return (full, None);
    }
    let prefix = clip_prefix(&full, room);
    let mut style = parts.first().map(|(_, style)| *style);
    let mut offset = 0;
    for (text, part_style) in parts {
        let (start, end) = (offset, offset + text.len());
        if start <= prefix.len() && prefix.len() < end {
            style = Some(*part_style);
        }
        offset = end;
    }
    (prefix, style)
}

/// `text`, with the longest prefix that fits `width` columns split off at a
/// grapheme boundary: the fitting prefix, and the rest where there is one. A
/// grapheme wider than `width` on its own is kept rather than dropped, so a
/// row of calls to `cut` always makes progress.
pub(crate) fn cut(text: &str, width: usize) -> (String, Option<&str>) {
    let mut used = 0;
    let mut end = 0;
    for (at, grapheme) in text.grapheme_indices(true) {
        if used + grapheme.width() > width && end > 0 {
            return (text[..end].to_string(), Some(&text[end..]));
        }
        if used + grapheme.width() > width {
            let end = at + grapheme.len();
            return (text[..end].to_string(), Some(&text[end..]));
        }
        used += grapheme.width();
        end = at + grapheme.len();
    }
    (text.to_string(), None)
}

/// `text`, one line, cut to `width`-column rows at grapheme boundaries
/// alone: no word is kept whole, and a row wider than `width` on its own —
/// one grapheme — is never split. An empty string is one empty row.
pub(crate) fn wrap_exact(text: &str, width: usize) -> Vec<String> {
    if text.is_empty() {
        return vec![String::new()];
    }
    let width = width.max(1);
    let mut out = Vec::new();
    let mut rest = text;
    loop {
        let (part, next) = cut(rest, width);
        out.push(part);
        let Some(next) = next else {
            break;
        };
        rest = next;
    }
    out
}

/// `text` wrapped at its spaces, each line at most `width` columns: a word
/// wider than a line is cut, as [`wrap_exact`] would, rather than let out.
/// Whitespace runs collapse to one space between words, as a markdown table
/// cell's text does.
pub(crate) fn wrap_words(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut out = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let wanted = if line.is_empty() {
            word.width()
        } else {
            line.width() + 1 + word.width()
        };
        if wanted <= width {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
            continue;
        }
        if !line.is_empty() {
            out.push(std::mem::take(&mut line));
        }
        let mut parts = wrap_exact(word, width);
        line = parts.pop().unwrap_or_default();
        out.extend(parts);
    }
    if !line.is_empty() || out.is_empty() {
        out.push(line);
    }
    out
}

/// A line with its tabs as the columns they take, to the next stop of eight.
/// A cell holds one character, so a tab drawn as itself is nothing at all,
/// and the text on either side of it runs together.
fn detab(line: &str) -> String {
    if !line.contains('\t') {
        return line.to_string();
    }
    let mut out = String::new();
    let mut column = 0;
    for grapheme in line.graphemes(true) {
        if grapheme == "\t" {
            let stop = 8 - column % 8;
            out.extend(std::iter::repeat_n(' ', stop));
            column += stop;
        } else {
            out.push_str(grapheme);
            column += grapheme.width();
        }
    }
    out
}

/// Hard-wrap `text` to `width` columns, keeping the line breaks it already
/// has. A word wider than a row is cut between grapheme clusters across
/// rows, so no character of it is lost past the edge. The space after a word
/// takes no room at the end of a row, where it is not drawn.
pub(crate) fn wrap(text: &str, width: usize) -> Vec<String> {
    wrap_joined(text, width)
        .into_iter()
        .map(|(row, _)| row)
        .collect()
}

/// [`wrap`], with how each row joins the row above it: `None` where a line
/// of `text` starts it, else whether a space stood at the cut.
pub(crate) fn wrap_joined(text: &str, width: usize) -> Vec<(String, Option<bool>)> {
    let width = width.max(1);
    let mut out = Vec::new();
    for source in text.split('\n') {
        let source = detab(source);
        let mut line = String::new();
        let mut used = 0usize;
        let mut join = None;
        // A space that a full row had no room for still stands at the cut.
        let mut dropped = false;
        // The row so far ends, and the next one goes on from it.
        let mut cut = |line: &mut String, join: &mut Option<bool>, dropped: &mut bool| {
            let space = line.ends_with(char::is_whitespace) || std::mem::take(dropped);
            out.push((std::mem::take(line).trim_end().to_string(), join.take()));
            *join = Some(space);
        };
        for word in source.split_inclusive(char::is_whitespace) {
            let body = word.trim_end();
            if body.width() <= width && used > 0 && used + body.width() > width {
                cut(&mut line, &mut join, &mut dropped);
                used = 0;
            }
            if body.width() > width {
                for grapheme in body.graphemes(true) {
                    let columns = grapheme.width();
                    if used > 0 && used + columns > width {
                        cut(&mut line, &mut join, &mut dropped);
                        used = 0;
                    }
                    used += columns;
                    line.push_str(grapheme);
                }
                let space = &word[body.len()..];
                if used + space.width() <= width {
                    used += space.width();
                    line.push_str(space);
                } else {
                    dropped = !space.is_empty();
                }
                continue;
            }
            used += word.width();
            line.push_str(word);
        }
        out.push((line.trim_end().to_string(), join));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wide character, counted at its two columns, and never half-kept by
    /// a cut that landed inside it.
    #[test]
    fn a_wide_character_is_counted_at_two_columns_and_never_split() {
        assert_eq!(width("日"), 2);
        assert_eq!(cut("日本", 3), ("日".to_string(), Some("本")));
        assert_eq!(clip("日本語", 3), "日…");
        assert_eq!(wrap_exact("日本語", 3), ["日", "本", "語"]);
    }

    /// A woman scientist, three code points joined into one two-column
    /// grapheme cluster: kept whole by every cut, never split across rows.
    #[test]
    fn an_emoji_of_several_code_points_is_kept_whole() {
        let emoji = "\u{1f469}\u{200d}\u{1f52c}";
        let text = format!("ab{emoji}cd");
        assert_eq!(width(emoji), 2);
        let (first, rest) = cut(&text, 3);
        assert_eq!(first, "ab");
        assert_eq!(rest, Some(format!("{emoji}cd")).as_deref());
        assert_eq!(wrap_exact(&text, 2), ["ab", emoji, "cd"]);
        assert_eq!(clip(&text, 3), "ab…");
    }

    /// A word wider than the width it wraps at is cut rather than let out,
    /// whichever of the wrapping functions cuts it.
    #[test]
    fn a_word_wider_than_the_width_is_cut_not_let_out() {
        assert_eq!(wrap_words("abcdefgh ij", 3), ["abc", "def", "gh", "ij"]);
        assert_eq!(
            wrap("one abcdefgh two", 3),
            ["one", "abc", "def", "gh", "two"]
        );
    }

    /// A long word whose last part fills its row keeps the space after it
    /// in the mark of the next row, so a copy keeps the two words apart.
    #[test]
    fn a_space_that_a_full_row_drops_still_joins_the_next_row() {
        assert_eq!(
            wrap_joined("abcdef gh", 3),
            [
                ("abc".to_string(), None),
                ("def".to_string(), Some(false)),
                ("gh".to_string(), Some(true)),
            ]
        );
        assert_eq!(
            wrap_joined("ab cd", 2),
            [("ab".to_string(), None), ("cd".to_string(), Some(true))]
        );
    }

    /// The space stays pending until a cut takes it, also where the next
    /// word is too long for a row on its own.
    #[test]
    fn a_dropped_space_waits_for_the_cut_of_a_long_next_word() {
        let rows = wrap_joined("abcdef ghijkl", 3);
        assert_eq!(
            rows,
            [
                ("abc".to_string(), None),
                ("def".to_string(), Some(false)),
                ("ghi".to_string(), Some(true)),
                ("jkl".to_string(), Some(false)),
            ]
        );
    }

    /// Each control string goes whole, to its terminator, in its 7-bit and
    /// its 8-bit form, and the text after it stays.
    #[test]
    fn every_control_string_goes_to_its_terminator() {
        for sequence in [
            "\x1bP1$r0m\x1b\\",
            "\x1b]0;title\x07",
            "\x1b]8;;https://a.test\x1b\\",
            "\x1bXsos\x1b\\",
            "\x1b^pm\x1b\\",
            "\x1b_apc\x1b\\",
            "\u{90}dcs\u{9c}",
            "\u{9d}osc\u{9c}",
            "\x1b[1;31m",
            "\u{9b}2J",
            "\x1b7",
        ] {
            assert_eq!(
                strip_escapes(&format!("a{sequence}b")),
                "ab",
                "{sequence:?}"
            );
        }
        assert_eq!(
            strip_escapes("a\x1bPq\x1b[31mb"),
            "ab",
            "an ESC ends a string"
        );
        assert_eq!(strip_escapes("one\ttwo\nthree"), "one\ttwo\nthree");
    }

    /// An empty string wraps and clips to nothing, never a lone ellipsis or
    /// a missing row.
    #[test]
    fn an_empty_string_wraps_to_nothing() {
        assert_eq!(wrap_exact("", 10), [""]);
        assert_eq!(wrap_words("", 10), [""]);
        assert_eq!(wrap("", 10), [""]);
        assert_eq!(clip("", 10), "");
    }
}
