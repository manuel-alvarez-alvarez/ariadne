//! Agent markdown as styled terminal lines.
//!
//! This renderer is a pure function of text and width. It measures terminal
//! columns rather than bytes and cuts only between grapheme clusters.
//!
//! A fenced block in a language that syntect has a grammar for is coloured by
//! the scopes of that grammar, mapped onto the pane's ANSI palette. No theme
//! is loaded, so the terminal's own theme decides every hue.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;

use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use syntect::parsing::{ParseState, Scope, ScopeStack, SyntaxSet};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::theme::{
    CODE, CODE_COMMENT, CODE_CONTINUATION, CODE_KEYWORD, CODE_NUMBER, CODE_PLAIN, CODE_STRING,
    CODE_TYPE, HEADING, LIST_BULLETS, MARK, QUOTE_BAR, RULE, TABLE_HEADER, TASK_DONE, TASK_TODO,
};
use crate::wrap::{cut, wrap_exact, wrap_words};

/// Render `text` as markdown, wrapped to `width` columns.
pub fn render(text: &str, width: usize) -> Vec<Line<'static>> {
    #[cfg(test)]
    RENDERS.with(|renders| renders.set(renders.get() + 1));
    let (prepared, regions) = trust_regions(text);
    Writer::new(width.max(1)).run_prose(&prepared, &regions)
}

#[cfg(test)]
thread_local! {
    /// How many times this thread rendered markdown.
    pub(crate) static RENDERS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Markdown drawn once for each text and width. [`render`] is a pure
/// function of both, so the lines of a text drawn before at the same width
/// are the same lines.
#[derive(Default)]
pub(crate) struct Memo {
    /// The lines rendered or reused since the last [`Memo::sweep`], by width
    /// and text.
    now: RefCell<Lines>,
    /// The lines of the pass before it, which a lookup moves to `now`.
    last: RefCell<Lines>,
}

type Lines = HashMap<usize, HashMap<String, Vec<Line<'static>>>>;

impl Memo {
    /// [`render`], from the lines of an earlier call where it had them.
    pub(crate) fn render(&self, text: &str, width: usize) -> Vec<Line<'static>> {
        if let Some(lines) = self.now.borrow().get(&width).and_then(|at| at.get(text)) {
            return lines.clone();
        }
        let lines = self
            .last
            .borrow_mut()
            .get_mut(&width)
            .and_then(|at| at.remove(text))
            .unwrap_or_else(|| render(text, width));
        self.now
            .borrow_mut()
            .entry(width)
            .or_default()
            .insert(text.to_string(), lines.clone());
        lines
    }

    /// The markdown of `text` with `style` under each span, so a lead span
    /// put before a line is not drawn in it.
    pub(crate) fn styled(&self, text: &str, width: usize, style: Style) -> Vec<Line<'static>> {
        let mut lines = self.render(text, width);
        for line in &mut lines {
            for span in &mut line.spans {
                span.style = style.patch(span.style);
            }
        }
        lines
    }

    /// Forget each text that no call asked for since the sweep before, so
    /// the memo holds no more than two passes of the screen.
    pub(crate) fn sweep(&self) {
        *self.last.borrow_mut() = std::mem::take(&mut *self.now.borrow_mut());
    }
}

/// Wrap prose without interpreting its Markdown. Delimiters affect only style.
pub(crate) fn plain(text: &str, width: usize, style: Style) -> Vec<Line<'static>> {
    let (text, regions) = trust_regions(text);
    if regions.is_empty() && crate::link::find(&text).is_empty() {
        return crate::wrap::wrap_joined(&text, width)
            .into_iter()
            .map(|(line, join)| joined(Line::styled(line, style), join))
            .collect();
    }
    // Expand tabs before wrapping, as wrap::wrap does. Keep source trust
    // offsets aligned with the expanded text, including indentation.
    let mut expanded = String::new();
    let mut expanded_regions: Vec<std::ops::Range<usize>> = Vec::new();
    let mut column = 0;
    for (at, grapheme) in text.grapheme_indices(true) {
        let start = expanded.len();
        if grapheme == "\t" {
            let spaces = 8 - column % 8;
            expanded.push_str(&" ".repeat(spaces));
            column += spaces;
        } else {
            expanded.push_str(grapheme);
            if grapheme.contains('\n') {
                column = 0;
            } else {
                column += grapheme.width();
            }
        }
        if regions
            .iter()
            .any(|region| region.start < at + grapheme.len() && at < region.end)
        {
            if let Some(previous) = expanded_regions
                .last_mut()
                .filter(|region| region.end == start)
            {
                previous.end = expanded.len();
            } else {
                expanded_regions.push(start..expanded.len());
            }
        }
    }
    // A bare URL is a link to itself, also where a wrap cuts it.
    let urls = crate::link::find(&expanded);
    let mut offset = 0;
    crate::wrap::wrap_joined(&expanded, width)
        .into_iter()
        .map(|(part, join)| {
            // Wrapped rows are contiguous slices; only trailing whitespace is
            // omitted. Search from the previous row to skip that whitespace.
            let start = offset
                + expanded[offset..]
                    .find(&part)
                    .expect("wrapped row comes from its source");
            let end = start + part.len();
            offset = end;
            let mut cuts = vec![start, end];
            for region in expanded_regions.iter().chain(&urls) {
                cuts.extend(
                    [region.start, region.end]
                        .into_iter()
                        .filter(|at| start < *at && *at < end),
                );
            }
            cuts.sort_unstable();
            cuts.dedup();
            let spans: Vec<_> = cuts
                .windows(2)
                .map(|pair| {
                    let mut style = if expanded_regions
                        .iter()
                        .any(|region| region.contains(&pair[0]))
                    {
                        style.patch(crate::theme::UNTRUSTED)
                    } else {
                        style
                    };
                    if let Some(url) = urls.iter().find(|url| url.contains(&pair[0])) {
                        style = style.patch(crate::link::style(&expanded[url.clone()]));
                    }
                    Span::styled(expanded[pair[0]..pair[1]].to_string(), style)
                })
                .collect();
            joined(Line::from(spans), join)
        })
        .collect()
}

/// `line`, with the mark of the row above it that it goes on from, where
/// it does.
fn joined(mut line: Line<'static>, join: Option<bool>) -> Line<'static> {
    if let Some(space) = join {
        line.spans.insert(0, crate::wrap::joined(space));
    }
    line
}

/// The first line of prose, clipped after removing presentation delimiters.
pub(crate) fn brief(text: &str, width: usize, style: Style) -> Line<'static> {
    if width == 0 {
        return Line::default();
    }
    brief_selected(text, width, style, |clean| {
        clean
            .lines()
            .find(|line| !line.trim().is_empty())
            .unwrap_or(&clean[clean.len()..])
    })
}

pub(crate) fn brief_selected(
    text: &str,
    width: usize,
    style: Style,
    select: impl FnOnce(&str) -> &str,
) -> Line<'static> {
    if width == 0 {
        return Line::default();
    }
    let (clean, regions) = trust_regions(text);
    let first = select(&clean);
    let start = first.as_ptr() as usize - clean.as_ptr() as usize;
    let regions: Vec<_> = regions
        .into_iter()
        .filter_map(|r| {
            let a = r.start.max(start);
            let b = r.end.min(start + first.len());
            (a < b).then_some(a.saturating_sub(start)..b.saturating_sub(start))
        })
        .collect();
    let clean = first;
    let clipped = crate::wrap::clip(clean, width);
    let shortened = clipped != clean;
    let end = if shortened {
        clipped.len() - '…'.len_utf8()
    } else {
        clipped.len()
    };
    let mut cuts = vec![0, end];
    for region in &regions {
        cuts.extend(
            [region.start, region.end]
                .into_iter()
                .filter(|at| *at < end),
        );
    }
    cuts.sort_unstable();
    cuts.dedup();
    let mut spans = Vec::new();
    for pair in cuts.windows(2) {
        let style = if regions.iter().any(|region| region.contains(&pair[0])) {
            style.patch(crate::theme::UNTRUSTED)
        } else {
            style
        };
        spans.push(Span::styled(clean[pair[0]..pair[1]].to_string(), style));
    }
    if shortened {
        let style = if regions.iter().any(|region| region.contains(&end)) {
            style.patch(crate::theme::UNTRUSTED)
        } else {
            style
        };
        spans.push(Span::styled("…", style));
    }
    Line::from(spans)
}

// Parse code ranges first so examples retain literal delimiters. Trust ranges
// refer to the cleaned source, which the Markdown parser sees without markers.
fn trust_regions(text: &str) -> (String, Vec<std::ops::Range<usize>>) {
    let mut protected = Vec::new();
    let mut start = None;
    for (event, range) in Parser::new(text).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(_)) => start = Some(range.start),
            Event::End(TagEnd::CodeBlock) => {
                if let Some(start) = start.take() {
                    protected.push(start..range.end);
                }
            }
            Event::Code(_) => protected.push(range),
            _ => {}
        }
    }
    let mut out = String::new();
    let mut regions = Vec::new();
    let mut opening = None;
    let mut at = 0;
    while at < text.len() {
        let rest = &text[at..];
        let literal = protected.iter().any(|range| range.contains(&at));
        if !literal && rest.starts_with("<<<untrusted>>>") {
            opening.get_or_insert(out.len());
            at += "<<<untrusted>>>".len();
        } else if !literal && rest.starts_with("<<<end untrusted>>>") {
            if let Some(start) = opening.take() {
                regions.push(start..out.len());
            }
            at += "<<<end untrusted>>>".len();
        } else {
            let ch = rest.chars().next().unwrap();
            out.push(ch);
            at += ch.len_utf8();
        }
    }
    if let Some(start) = opening {
        regions.push(start..out.len());
    }
    (out, regions)
}

#[derive(Default)]
struct Writer {
    width: usize,
    untrusted: bool,
    lines: Vec<Line<'static>>,
    pending: Vec<Span<'static>>,
    style: Style,
    quote: String,
    lists: Vec<Option<u64>>,
    items: Vec<Item>,
    code: bool,
    highlight: Option<Highlight>,
    table: Option<Table>,
    links: Vec<Link>,
    /// How the next row of a paragraph joins the row above it: whether a
    /// space stood at the cut. `None` where it starts its paragraph.
    join: Option<bool>,
}

struct Item {
    first: String,
    rest: String,
}

struct Link {
    destination: String,
    text: String,
}

struct Table {
    alignments: Vec<Alignment>,
    header: Vec<Cell>,
    rows: Vec<Vec<Cell>>,
    row: Vec<Cell>,
    cell: Option<Cell>,
    header_open: bool,
}

#[derive(Default)]
struct Cell {
    text: String,
    regions: Vec<std::ops::Range<usize>>,
    /// The text of each link of the cell, and its target.
    links: Vec<(std::ops::Range<usize>, String)>,
}

impl Cell {
    /// Add `text` to the cell: the text of a link to `link` where it has
    /// one, else text whose bare URLs link to themselves.
    fn append(&mut self, text: &str, untrusted: bool, link: Option<&str>) {
        let start = self.text.len();
        self.text.push_str(text);
        if untrusted {
            self.regions.push(start..self.text.len());
        }
        match link {
            Some(link) => self.links.push((start..self.text.len(), link.to_string())),
            None => self.links.extend(
                crate::link::find(text)
                    .into_iter()
                    .map(|url| (start + url.start..start + url.end, text[url].to_string())),
            ),
        }
    }

    fn wrapped(&self, width: usize, base: Style) -> Vec<Line<'static>> {
        let mut offset = 0;
        wrap_words(&self.text, width)
            .into_iter()
            .map(|part| {
                let mut spans: Vec<Span<'static>> = Vec::new();
                for ch in part.chars() {
                    if ch != ' ' {
                        offset += self.text[offset..].find(ch).unwrap_or(0);
                    }
                    let mut style = if self.regions.iter().any(|range| range.contains(&offset)) {
                        base.patch(crate::theme::UNTRUSTED)
                    } else {
                        base
                    };
                    if let Some((_, url)) =
                        self.links.iter().find(|(range, _)| range.contains(&offset))
                    {
                        style = style.patch(crate::link::style(url));
                    }
                    if spans.last().is_some_and(|span| span.style == style) {
                        spans.last_mut().unwrap().content.to_mut().push(ch);
                    } else {
                        spans.push(Span::styled(ch.to_string(), style));
                    }
                    if ch == ' ' {
                        while let Some(ch) = self.text[offset..]
                            .chars()
                            .next()
                            .filter(|ch| ch.is_whitespace())
                        {
                            offset += ch.len_utf8();
                        }
                    } else {
                        offset += ch.len_utf8();
                    }
                }
                Line::from(spans)
            })
            .collect()
    }
}

impl Writer {
    fn new(width: usize) -> Self {
        Self {
            width,
            ..Self::default()
        }
    }

    fn run_prose(mut self, text: &str, regions: &[std::ops::Range<usize>]) -> Vec<Line<'static>> {
        let options =
            Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS;
        let inside = |range: &std::ops::Range<usize>| {
            regions.iter().any(|region| {
                range.start < region.start && region.start < range.end
                    || range.start < region.end && region.end < range.end
            })
        };
        let trusted = |at: usize| regions.iter().any(|region| region.contains(&at));
        // The parser splits one run of text at an entity, as `&amp;` in a
        // URL. Text events that touch, in one state of trust, are one, so a
        // bare URL keeps its whole target.
        let mut events: Vec<(Event<'_>, std::ops::Range<usize>)> = Vec::new();
        for (event, range) in Parser::new_ext(text, options).into_offset_iter() {
            if let (Event::Text(next), Some((Event::Text(held), last))) =
                (&event, events.last_mut())
                && last.end == range.start
                && !inside(last)
                && !inside(&range)
                && trusted(last.start) == trusted(range.start)
            {
                *held = format!("{held}{next}").into();
                last.end = range.end;
                continue;
            }
            events.push((event, range));
        }
        for (event, range) in events {
            self.untrusted = regions.iter().any(|region| region.contains(&range.start));
            if let Event::Text(value) | Event::Html(value) | Event::InlineHtml(value) = &event
                && value.as_ref() == &text[range.clone()]
            {
                let mut cuts = vec![range.start, range.end];
                for region in regions {
                    cuts.extend(
                        [region.start, region.end]
                            .into_iter()
                            .filter(|at| range.start < *at && *at < range.end),
                    );
                }
                cuts.sort_unstable();
                cuts.dedup();
                for pair in cuts.windows(2) {
                    self.untrusted = regions.iter().any(|region| region.contains(&pair[0]));
                    self.event(Event::Text(text[pair[0]..pair[1]].into()));
                }
                continue;
            }
            self.untrusted = regions
                .iter()
                .any(|region| region.start < range.end && range.start < region.end);
            self.event(event);
        }
        self.flush();
        if let Some(table) = self.table.take() {
            self.draw_table(table);
        }
        while self.lines.last().is_some_and(Line::is_blank) {
            self.lines.pop();
        }
        self.lines
    }

    fn event(&mut self, event: Event<'_>) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(text) | Event::Html(text) | Event::InlineHtml(text) => {
                if let Some(link) = self.links.last_mut() {
                    link.text.push_str(&text);
                }
                if self.in_table_cell(&text) {
                    return;
                }
                if self.code {
                    for line in text.lines() {
                        self.verbatim(line);
                    }
                } else if self.links.is_empty() {
                    // A bare URL is a link to itself.
                    let mut at = 0;
                    for url in crate::link::find(&text) {
                        self.push(&text[at..url.start], self.style);
                        let linked = self.style.patch(crate::link::style(&text[url.clone()]));
                        self.push(&text[url.clone()], linked);
                        at = url.end;
                    }
                    self.push(&text[at..], self.style);
                } else {
                    self.push(&text, self.style);
                }
            }
            Event::Code(code) => {
                if let Some(link) = self.links.last_mut() {
                    link.text.push_str(&code);
                }
                // A code span keeps its backticks in a table cell as in text.
                if self.in_table_cell(&format!("`{code}`")) {
                    return;
                }
                self.push(&format!("`{code}`"), CODE);
            }
            Event::SoftBreak | Event::HardBreak if self.in_table_cell(" ") => {}
            Event::SoftBreak => self.push(" ", self.style),
            Event::HardBreak => self.flush(),
            Event::Rule => self.rule(),
            Event::TaskListMarker(done) => {
                self.push(if done { TASK_DONE } else { TASK_TODO }, MARK)
            }
            Event::FootnoteReference(name) => self.push(&format!("[^{name}]"), MARK),
            Event::InlineMath(math) | Event::DisplayMath(math) => self.push(&math, CODE),
        }
    }

    fn start(&mut self, tag: Tag<'_>) {
        match tag {
            Tag::Table(alignments) => {
                self.blank();
                self.table = Some(Table {
                    alignments,
                    header: Vec::new(),
                    rows: Vec::new(),
                    row: Vec::new(),
                    cell: None,
                    header_open: false,
                });
            }
            Tag::TableHead => {
                self.table
                    .as_mut()
                    .expect("a table head has a table")
                    .header_open = true
            }
            Tag::TableRow => self
                .table
                .as_mut()
                .expect("a table row has a table")
                .row
                .clear(),
            Tag::TableCell => {
                self.table.as_mut().expect("a table cell has a table").cell = Some(Cell::default())
            }
            Tag::Heading { level, .. } => {
                self.blank();
                self.style = HEADING;
                self.push(&format!("{} ", "#".repeat(heading_depth(level))), MARK);
            }
            Tag::Paragraph => self.blank(),
            Tag::BlockQuote(_) => {
                self.blank();
                self.quote.push_str(QUOTE_BAR);
            }
            Tag::CodeBlock(kind) => {
                self.blank();
                if let CodeBlockKind::Fenced(language) = kind
                    && !language.is_empty()
                {
                    self.draw_wrapped(&language, MARK);
                    self.highlight = Highlight::new(&language);
                }
                self.code = true;
            }
            Tag::List(first) => {
                if self.lists.is_empty() {
                    self.blank();
                } else {
                    self.flush();
                }
                self.lists.push(first);
            }
            Tag::Item => {
                self.flush();
                let marker = match self.lists.last_mut() {
                    Some(Some(number)) => {
                        let marker = format!("{number}. ");
                        *number += 1;
                        marker
                    }
                    _ => LIST_BULLETS[(self.lists.len().saturating_sub(1)).min(2)].to_string(),
                };
                let base = format!(
                    "{}{}",
                    self.quote,
                    "  ".repeat(self.lists.len().saturating_sub(1))
                );
                self.items.push(Item {
                    first: format!("{base}{marker}"),
                    rest: format!("{base}{}", " ".repeat(marker.width())),
                });
            }
            Tag::Emphasis => self.style = self.style.add_modifier(Modifier::ITALIC),
            Tag::Strong => self.style = self.style.add_modifier(Modifier::BOLD),
            Tag::Strikethrough => self.style = self.style.add_modifier(Modifier::CROSSED_OUT),
            Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. } => self.links.push(Link {
                destination: dest_url.to_string(),
                text: String::new(),
            }),
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::TableCell => {
                let table = self.table.as_mut().expect("a table cell has a table");
                table.row.push(table.cell.take().unwrap_or_default());
            }
            TagEnd::TableHead => {
                let table = self.table.as_mut().expect("a table head has a table");
                table.header = std::mem::take(&mut table.row);
                table.header_open = false;
            }
            TagEnd::TableRow => {
                let table = self.table.as_mut().expect("a table row has a table");
                if !table.header_open {
                    table.rows.push(std::mem::take(&mut table.row));
                }
            }
            TagEnd::Table => {
                let table = self.table.take().expect("a table end has a table");
                self.draw_table(table);
            }
            TagEnd::Heading(_) | TagEnd::Paragraph => {
                self.style = Style::new();
                self.flush();
            }
            TagEnd::BlockQuote(_) => {
                self.flush();
                self.remove_quote();
            }
            TagEnd::CodeBlock => {
                self.code = false;
                self.highlight = None;
            }
            TagEnd::List(_) => {
                self.flush();
                self.lists.pop();
            }
            TagEnd::Item => {
                self.flush();
                self.items.pop();
            }
            TagEnd::Emphasis => self.style = self.style.remove_modifier(Modifier::ITALIC),
            TagEnd::Strong => self.style = self.style.remove_modifier(Modifier::BOLD),
            TagEnd::Strikethrough => self.style = self.style.remove_modifier(Modifier::CROSSED_OUT),
            TagEnd::Link | TagEnd::Image => {
                let Some(link) = self.links.pop() else {
                    return;
                };
                if link.text == link.destination {
                    return;
                }
                // In a table the destination goes in the cell, as a link.
                if let Some(cell) = self.table.as_mut().and_then(|table| table.cell.as_mut()) {
                    cell.append(" ", self.untrusted, None);
                    let shown = format!("({})", link.destination);
                    cell.append(&shown, self.untrusted, Some(&link.destination));
                } else {
                    self.push(" ", MARK);
                    let linked = MARK.patch(crate::link::style(&link.destination));
                    self.push(&format!("({})", link.destination), linked);
                }
            }
            _ => {}
        }
    }

    fn in_table_cell(&mut self, text: &str) -> bool {
        let Some(table) = &mut self.table else {
            return false;
        };
        let Some(cell) = &mut table.cell else {
            return false;
        };
        let link = self.links.last().map(|link| link.destination.as_str());
        cell.append(text, self.untrusted, link);
        true
    }

    fn push(&mut self, text: &str, style: Style) {
        // The text of a link draws as a link to its target.
        let style = match self.links.last() {
            Some(link) => style.patch(crate::link::style(&link.destination)),
            None => style,
        };
        if !text.is_empty() {
            self.pending.push(Span::styled(
                text.to_string(),
                if self.untrusted {
                    style.patch(crate::theme::UNTRUSTED)
                } else {
                    style
                },
            ));
        }
    }

    fn rule(&mut self) {
        self.flush();
        self.lines
            .push(Line::from(Span::styled(RULE.repeat(self.width), MARK)));
    }

    fn verbatim(&mut self, text: &str) {
        let base = self.block_prefix();
        let first = format!("{base}  ");
        let continued = format!("{base}{CODE_CONTINUATION}");
        let runs = match self
            .highlight
            .as_mut()
            .map(|highlight| highlight.line(text))
        {
            Some(Some(runs)) => runs,
            Some(None) => {
                // A grammar that fails on a line leaves the rest of the
                // block plain, rather than coloured from a broken state.
                self.highlight = None;
                vec![(0, CODE)]
            }
            None => vec![(0, CODE)],
        };
        let mut rest = text;
        let mut first_line = true;
        loop {
            let prefix = if first_line { &first } else { &continued };
            let start = text.len() - rest.len();
            let (part, next) = cut(rest, self.width.saturating_sub(prefix.width()).max(1));
            let mut spans = vec![Span::styled(prefix.clone(), MARK)];
            if !first_line {
                spans.push(crate::wrap::joined(false));
            }
            spans.extend(
                styled(text, start..start + part.len(), &runs)
                    .into_iter()
                    .map(|span| {
                        if self.untrusted {
                            span.patch_style(crate::theme::UNTRUSTED)
                        } else {
                            span
                        }
                    }),
            );
            self.lines.push(Line::from(spans));
            let Some(next) = next else {
                break;
            };
            rest = next;
            first_line = false;
        }
    }

    fn flush(&mut self) {
        self.join = None;
        if self.pending.is_empty() {
            return;
        }
        let (first, rest) = self.prefixes();
        let mut spans = Vec::new();
        let mut used = 0;
        let mut first_line = true;
        // A word is the text between spaces, whatever spans it crosses: a
        // link and the stop after it wrap as one word.
        for mut word in tokens(std::mem::take(&mut self.pending)) {
            if word.iter().all(|(text, _)| text.trim().is_empty()) {
                let prefix = if first_line { &first } else { &rest };
                let width = parts_width(&word);
                if used > 0 && width <= self.room(prefix, used) {
                    used += width;
                    spans.extend(
                        word.into_iter()
                            .map(|(text, style)| Span::styled(text, style)),
                    );
                }
                continue;
            }
            loop {
                let prefix = if first_line { &first } else { &rest };
                let room = self.room(prefix, used);
                let width = parts_width(&word);
                if used > 0 && (width > room || used + prefix.width() >= self.width) {
                    trim_space(&mut spans);
                    self.emit(&mut spans, prefix);
                    self.join = Some(true);
                    used = 0;
                    first_line = false;
                    continue;
                }
                if width <= room {
                    used += width;
                    spans.extend(
                        word.into_iter()
                            .map(|(text, style)| Span::styled(text, style)),
                    );
                    break;
                }
                let (head, tail) = cut_parts(word, room);
                spans.extend(head);
                self.emit(&mut spans, prefix);
                self.join = Some(false);
                used = 0;
                first_line = false;
                word = tail;
            }
        }
        trim_space(&mut spans);
        if !spans.is_empty() {
            self.emit(&mut spans, if first_line { &first } else { &rest });
        }
        self.join = None;
    }

    fn blank(&mut self) {
        self.flush();
        if !self.lines.is_empty() && !self.lines.last().is_some_and(Line::is_blank) {
            self.lines.push(Line::default());
        }
    }

    fn remove_quote(&mut self) {
        let mut end = self.quote.len();
        for _ in QUOTE_BAR.graphemes(true) {
            let start = self.quote[..end]
                .grapheme_indices(true)
                .next_back()
                .map(|(at, _)| at)
                .unwrap_or(0);
            end = start;
        }
        self.quote.truncate(end);
    }

    fn prefixes(&self) -> (String, String) {
        self.items
            .last()
            .map(|item| (item.first.clone(), item.rest.clone()))
            .unwrap_or_else(|| (self.quote.clone(), self.quote.clone()))
    }

    fn block_prefix(&self) -> String {
        self.items
            .last()
            .map(|item| item.rest.clone())
            .unwrap_or_else(|| self.quote.clone())
    }

    fn room(&self, prefix: &str, used: usize) -> usize {
        self.width
            .saturating_sub(prefix.width())
            .saturating_sub(used)
            .max(1)
    }

    fn emit(&mut self, spans: &mut Vec<Span<'static>>, prefix: &str) {
        let mut line = Vec::new();
        if !prefix.is_empty() {
            line.push(Span::styled(prefix.to_string(), MARK));
        }
        if let Some(space) = self.join.take() {
            line.push(crate::wrap::joined(space));
        }
        line.append(spans);
        self.lines.push(Line::from(line));
    }

    fn line(&mut self, prefix: &str, text: &str, style: Style) {
        let mut spans = Vec::new();
        if !prefix.is_empty() {
            spans.push(Span::styled(prefix.to_string(), MARK));
        }
        spans.push(Span::styled(text.to_string(), style));
        self.lines.push(Line::from(spans));
    }

    fn draw_wrapped(&mut self, text: &str, style: Style) {
        let prefix = self.block_prefix();
        for part in wrap_exact(text, self.width.saturating_sub(prefix.width()).max(1)) {
            self.line(&prefix, &part, style);
        }
    }

    fn draw_table(&mut self, table: Table) {
        let columns = table
            .alignments
            .len()
            .max(table.header.len())
            .max(table.rows.iter().map(Vec::len).max().unwrap_or(0));
        if columns == 0 {
            return;
        }
        let prefix = self.block_prefix();
        let width = self.width.saturating_sub(prefix.width()).max(1);
        let separator = " | ";
        let natural: Vec<usize> = (0..columns)
            .map(|column| {
                std::iter::once(table.header.get(column))
                    .chain(table.rows.iter().map(|row| row.get(column)))
                    .flatten()
                    .map(|cell| cell.text.width())
                    .max()
                    .unwrap_or(0)
            })
            .collect();
        let natural_width =
            natural.iter().sum::<usize>() + separator.width() * columns.saturating_sub(1);
        let widths = if natural_width <= width {
            natural
        } else if width
            < columns
                .saturating_mul(8)
                .saturating_add(separator.width() * columns.saturating_sub(1))
        {
            self.draw_pairs(&prefix, width, &table, columns);
            return;
        } else {
            fit_columns(
                &natural,
                width.saturating_sub(separator.width() * columns.saturating_sub(1)),
            )
        };
        let drawn = widths.iter().sum::<usize>() + separator.width() * columns.saturating_sub(1);
        self.draw_row(&prefix, &table.header, &widths, &table.alignments, true);
        self.line(&prefix, &RULE.repeat(drawn), MARK);
        for row in &table.rows {
            self.draw_row(&prefix, row, &widths, &table.alignments, false);
        }
    }

    fn draw_row(
        &mut self,
        prefix: &str,
        row: &[Cell],
        widths: &[usize],
        aligns: &[Alignment],
        header: bool,
    ) {
        let base = if header { TABLE_HEADER } else { Style::new() };
        let cells: Vec<_> = widths
            .iter()
            .enumerate()
            .map(|(i, width)| {
                row.get(i)
                    .map(|cell| cell.wrapped(*width, base))
                    .unwrap_or_else(|| vec![Line::default()])
            })
            .collect();
        let height = cells.iter().map(Vec::len).max().unwrap_or(1);
        for at in 0..height {
            let mut spans = vec![Span::styled(prefix.to_string(), MARK)];
            for i in 0..widths.len() {
                if i > 0 {
                    spans.push(Span::styled(" | ", base));
                }
                let cell = cells[i].get(at).cloned().unwrap_or_default();
                let text = cell.to_string();
                let padded = pad(
                    &text,
                    widths[i],
                    aligns.get(i).copied().unwrap_or(Alignment::None),
                );
                let left = if text.is_empty() {
                    0
                } else {
                    padded.find(&text).unwrap_or(0)
                };
                spans.push(Span::styled(padded[..left].to_string(), base));
                spans.extend(cell.spans);
                spans.push(Span::styled(padded[left + text.len()..].to_string(), base));
            }
            self.lines.push(Line::from(spans));
        }
    }

    fn draw_pairs(&mut self, prefix: &str, width: usize, table: &Table, columns: usize) {
        for row in &table.rows {
            for i in 0..columns {
                let mut cell = Cell::default();
                for (part, separator) in [(table.header.get(i), ": "), (row.get(i), "")] {
                    if let Some(part) = part {
                        let offset = cell.text.len();
                        cell.text.push_str(&part.text);
                        cell.regions.extend(
                            part.regions
                                .iter()
                                .map(|range| range.start + offset..range.end + offset),
                        );
                    }
                    cell.text.push_str(separator);
                }
                for mut line in cell.wrapped(width, Style::new()) {
                    line.spans.insert(0, Span::styled(prefix.to_string(), MARK));
                    self.lines.push(line);
                }
            }
        }
    }
}

/// The grammars fenced code is coloured by, and the style of each scope.
/// A file's text as its lines, coloured by the grammar of `language` as a
/// fenced block is, and plain where no grammar is bundled. A line longer
/// than `width` goes on under a continuation mark.
pub(crate) fn code(text: &str, language: Option<&str>, width: usize) -> Vec<Line<'static>> {
    code_marked(text, language, width, &[])
}

/// As `code`, with the byte ranges of `text` in `untrusted` drawn over the
/// colours with the untrusted background.
fn code_marked(
    text: &str,
    language: Option<&str>,
    width: usize,
    untrusted: &[std::ops::Range<usize>],
) -> Vec<Line<'static>> {
    let mut highlight = language.and_then(Highlight::new);
    let mut lines = Vec::new();
    let text = text.trim_end_matches('\n');
    for line in text.lines() {
        let base = line.as_ptr() as usize - text.as_ptr() as usize;
        let runs = match highlight.as_mut().map(|highlight| highlight.line(line)) {
            Some(Some(runs)) => runs,
            Some(None) => {
                highlight = None;
                vec![(0, CODE_PLAIN)]
            }
            None => vec![(0, CODE_PLAIN)],
        };
        let runs = mark_untrusted(runs, line.len(), base, untrusted);
        let mut rest = line;
        let mut first = true;
        loop {
            let room = width.saturating_sub(usize::from(!first)).max(1);
            let start = line.len() - rest.len();
            let (part, next) = cut(rest, room);
            let mut spans = Vec::new();
            if !first {
                spans.push(Span::styled(CODE_CONTINUATION, MARK));
            }
            spans.extend(styled(line, start..start + part.len(), &runs));
            lines.push(Line::from(spans));
            let Some(next) = next else {
                break;
            };
            rest = next;
            first = false;
        }
    }
    lines
}

/// `value` as indented JSON, coloured as a fenced `json` block is. Text
/// between untrusted markers once decoded keeps its colours and takes the
/// untrusted background.
pub(crate) fn json(value: &serde_json::Value, width: usize) -> Vec<Line<'static>> {
    let pretty = serde_json::to_string_pretty(value).unwrap_or_default();
    if !pretty.contains("<<<untrusted>>>") && !pretty.contains("<<<end untrusted>>>") {
        return code(&pretty, Some("json"), width);
    }
    let (text, regions) = trust_regions_raw(&pretty);
    code_marked(&text, Some("json"), width, &regions)
}

/// The colour runs of one line, cut at the edges of the untrusted ranges and
/// patched with the untrusted background inside them. `base` is the byte
/// where the line starts in the text the ranges refer to.
fn mark_untrusted(
    runs: Vec<(usize, Style)>,
    len: usize,
    base: usize,
    untrusted: &[std::ops::Range<usize>],
) -> Vec<(usize, Style)> {
    if untrusted.is_empty() {
        return runs;
    }
    let mut cuts: Vec<usize> = runs.iter().map(|&(at, _)| at).collect();
    for region in untrusted {
        for edge in [region.start, region.end] {
            if (base..base + len).contains(&edge) {
                cuts.push(edge - base);
            }
        }
    }
    cuts.sort_unstable();
    cuts.dedup();
    let mut out = Vec::new();
    for at in cuts {
        let style = runs
            .iter()
            .rev()
            .find(|&&(start, _)| start <= at)
            .map_or(CODE_PLAIN, |&(_, style)| style);
        let inside = untrusted.iter().any(|region| region.contains(&(base + at)));
        let style = if inside {
            style.patch(crate::theme::UNTRUSTED)
        } else {
            style
        };
        mark(&mut out, at, style);
    }
    out
}

/// The text without its untrusted markers, and the byte ranges they held.
/// Every marker counts, as no Markdown wraps JSON text.
fn trust_regions_raw(text: &str) -> (String, Vec<std::ops::Range<usize>>) {
    let mut out = String::new();
    let mut regions = Vec::new();
    let mut opening = None;
    let mut rest = text;
    while let Some(ch) = rest.chars().next() {
        if rest.starts_with("<<<untrusted>>>") {
            opening.get_or_insert(out.len());
            rest = &rest["<<<untrusted>>>".len()..];
        } else if rest.starts_with("<<<end untrusted>>>") {
            if let Some(start) = opening.take() {
                regions.push(start..out.len());
            }
            rest = &rest["<<<end untrusted>>>".len()..];
        } else {
            out.push(ch);
            rest = &rest[ch.len_utf8()..];
        }
    }
    if let Some(start) = opening {
        regions.push(start..out.len());
    }
    (out, regions)
}

/// `text` as coloured, indented JSON where the whole of it parses as JSON.
/// None where it does not.
pub(crate) fn json_text(text: &str, width: usize) -> Option<Vec<Line<'static>>> {
    let value = serde_json::from_str(text.trim()).ok()?;
    Some(json(&value, width))
}

struct Grammars {
    syntaxes: SyntaxSet,
    styles: Vec<(Scope, Style)>,
}

#[cfg(test)]
pub(crate) static GRAMMARS_BUILT: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

/// Built once for the process: the daemon hosts many consoles, and building
/// the set for each would cost every one of them the same work.
fn grammars() -> &'static Grammars {
    static GRAMMARS: OnceLock<Grammars> = OnceLock::new();
    GRAMMARS.get_or_init(|| {
        #[cfg(test)]
        GRAMMARS_BUILT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let styles = [
            ("comment", CODE_COMMENT),
            ("string", CODE_STRING),
            ("constant.numeric", CODE_NUMBER),
            ("keyword", CODE_KEYWORD),
            ("storage", CODE_KEYWORD),
            ("entity", CODE_TYPE),
            ("support.type", CODE_TYPE),
            ("support.class", CODE_TYPE),
        ];
        Grammars {
            syntaxes: SyntaxSet::load_defaults_nonewlines(),
            styles: styles
                .into_iter()
                .map(|(name, style)| (Scope::new(name).expect("a scope name parses"), style))
                .collect(),
        }
    })
}

/// The parse of one fenced block, carried from line to line: a string or a
/// comment that spans lines keeps its colour on the next.
struct Highlight {
    state: ParseState,
    stack: ScopeStack,
}

impl Highlight {
    /// None where the label names no grammar, so the block draws as before.
    fn new(language: &str) -> Option<Self> {
        let syntax = grammars().syntaxes.find_syntax_by_token(language)?;
        Some(Self {
            state: ParseState::new(syntax),
            stack: ScopeStack::new(),
        })
    }

    /// Where each style of `line` starts, by byte, or None where the grammar
    /// fails on it.
    fn line(&mut self, line: &str) -> Option<Vec<(usize, Style)>> {
        let ops = self.state.parse_line(line, &grammars().syntaxes).ok()?;
        let mut runs = Vec::new();
        mark(&mut runs, 0, self.style());
        for (at, op) in ops {
            self.stack.apply(&op).ok()?;
            mark(&mut runs, at, self.style());
        }
        Some(runs)
    }

    /// The style of the innermost scope the palette has a colour for.
    fn style(&self) -> Style {
        let styles = &grammars().styles;
        self.stack
            .as_slice()
            .iter()
            .rev()
            .find_map(|scope| {
                styles
                    .iter()
                    .find(|(prefix, _)| prefix.is_prefix_of(*scope))
                    .map(|(_, style)| *style)
            })
            .unwrap_or(CODE_PLAIN)
    }
}

/// Start a run of `style` at `at`, over one that started there too, and
/// merged into the run before where it has the same style.
fn mark(runs: &mut Vec<(usize, Style)>, at: usize, style: Style) {
    if runs.last().is_some_and(|&(last, _)| last == at) {
        runs.pop();
    }
    if runs.last().is_none_or(|&(_, last)| last != style) {
        runs.push((at, style));
    }
}

/// The spans of `text` within `range`, each in the style of its run. An empty
/// range is one empty span in the style it falls in.
fn styled(
    text: &str,
    range: std::ops::Range<usize>,
    runs: &[(usize, Style)],
) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    for (i, &(at, style)) in runs.iter().enumerate() {
        let end = runs.get(i + 1).map_or(text.len(), |&(next, _)| next);
        let (from, to) = (at.max(range.start), end.min(range.end));
        if from < to {
            spans.push(Span::styled(text[from..to].to_string(), style));
        }
    }
    if spans.is_empty() {
        let style = runs
            .iter()
            .rev()
            .find(|&&(at, _)| at <= range.start)
            .map_or(CODE, |&(_, style)| style);
        spans.push(Span::styled(String::new(), style));
    }
    spans
}

/// Column widths for a table wider than `room`: a column that fits its fair
/// share keeps its natural width, and the columns that do not share what the
/// others left, so a narrow `#` column does not take a third of the row.
fn fit_columns(natural: &[usize], room: usize) -> Vec<usize> {
    let mut order: Vec<usize> = (0..natural.len()).collect();
    order.sort_by_key(|&column| natural[column]);
    let mut widths = natural.to_vec();
    let mut left = room;
    for (at, &column) in order.iter().enumerate() {
        let rest = &order[at..];
        if natural[column] <= left / rest.len() {
            left -= natural[column];
            continue;
        }
        for (&column, share) in rest.iter().zip(distribute(left, rest.len())) {
            widths[column] = share.max(1);
        }
        break;
    }
    widths
}

fn distribute(width: usize, columns: usize) -> Vec<usize> {
    let base = width / columns;
    let extra = width % columns;
    (0..columns)
        .map(|i| base + usize::from(i < extra))
        .collect()
}

fn pad(text: &str, width: usize, alignment: Alignment) -> String {
    let space = width.saturating_sub(text.width());
    match alignment {
        Alignment::Right => format!("{}{}", " ".repeat(space), text),
        Alignment::Center => format!(
            "{}{}{}",
            " ".repeat(space / 2),
            text,
            " ".repeat(space - space / 2)
        ),
        Alignment::None | Alignment::Left => format!("{}{}", text, " ".repeat(space)),
    }
}

fn trim_space(spans: &mut Vec<Span<'static>>) {
    while spans
        .last()
        .is_some_and(|span| span.content.trim().is_empty())
    {
        spans.pop();
    }
}

/// The words of `spans`, each with the styled parts it is made of: a run of
/// text with no space, or a run of spaces, across the edges of the spans.
fn tokens(spans: Vec<Span<'static>>) -> Vec<Vec<(String, Style)>> {
    let mut tokens: Vec<Vec<(String, Style)>> = Vec::new();
    let mut last_space = None;
    for span in spans {
        for word in words(&span.content) {
            let space = word.starts_with(char::is_whitespace);
            match tokens.last_mut() {
                Some(token) if last_space == Some(space) => token.push((word, span.style)),
                _ => tokens.push(vec![(word, span.style)]),
            }
            last_space = Some(space);
        }
    }
    tokens
}

/// The columns the parts of a word draw.
fn parts_width(parts: &[(String, Style)]) -> usize {
    parts.iter().map(|(text, _)| text.width()).sum()
}

/// The parts of a word wider than `room`, cut between graphemes: the spans
/// that fit `room`, and the parts left. A first grapheme wider than `room`
/// is kept, so each cut makes progress.
fn cut_parts(
    parts: Vec<(String, Style)>,
    room: usize,
) -> (Vec<Span<'static>>, Vec<(String, Style)>) {
    let mut head = Vec::new();
    let mut used = 0;
    let mut parts = parts.into_iter();
    while let Some((text, style)) = parts.next() {
        if used + text.width() <= room {
            used += text.width();
            head.push(Span::styled(text, style));
            continue;
        }
        let mut tail = Vec::new();
        if room > used || head.is_empty() {
            let (part, rest) = cut(&text, room.saturating_sub(used));
            let rest = rest.map(str::to_string);
            if !part.is_empty() {
                head.push(Span::styled(part, style));
            }
            tail.extend(rest.map(|rest| (rest, style)));
        } else {
            tail.push((text, style));
        }
        tail.extend(parts);
        return (head, tail);
    }
    (head, Vec::new())
}

fn words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut space = false;
    for character in text.chars() {
        let now_space = character.is_whitespace();
        if !word.is_empty() && now_space != space {
            words.push(std::mem::take(&mut word));
        }
        space = now_space;
        word.push(character);
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

fn heading_depth(level: HeadingLevel) -> usize {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

trait Blank {
    fn is_blank(&self) -> bool;
}
impl Blank for Line<'_> {
    fn is_blank(&self) -> bool {
        self.spans.iter().all(|span| span.content.trim().is_empty())
    }
}

#[cfg(test)]
mod tests {
    use ratatui::style::Color;

    use super::*;

    fn text(lines: &[Line<'static>]) -> Vec<String> {
        lines.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn a_code_span_in_a_table_cell_keeps_its_backticks_as_in_text() {
        let lines = text(&render(
            "Run `cargo test`.\n\n| Key | Does |\n|---|---|\n| `enter` | send |\n",
            60,
        ));

        assert!(
            lines.iter().any(|line| line.contains("`cargo test`")),
            "{lines:?}"
        );
        assert!(
            lines.iter().any(|line| line.contains("`enter`")),
            "{lines:?}"
        );
    }
    fn styles(lines: &[Line<'static>], wanted: &str) -> Option<Style> {
        lines
            .iter()
            .flat_map(|line| &line.spans)
            .find(|span| span.content.contains(wanted))
            .map(|span| span.style)
    }
    fn widest(lines: &[Line<'static>]) -> usize {
        lines
            .iter()
            .map(|line| line.to_string().width())
            .max()
            .unwrap_or(0)
    }

    #[test]
    fn a_heading_a_code_block_and_a_list_each_keep_their_own_style() {
        let lines = render(
            "# Report\n\nRan **all** the `cargo` tests:\n\n```sh\ncargo nextest run\n```\n\n- one\n- two",
            60,
        );
        let rendered = text(&lines);
        assert!(rendered.contains(&"sh".to_string()));
        assert!(rendered.contains(&"  cargo nextest run".to_string()));
        assert!(!rendered.iter().any(|line| line.contains("```")));
        assert_eq!(styles(&lines, "Report"), Some(HEADING));
        assert_eq!(styles(&lines, "`cargo`"), Some(CODE));
    }

    #[test]
    fn a_table_aligns_wide_cells_under_its_headers() {
        let lines = render(
            "| name | place | count |\n| --- | --- | --- |\n| 日本 | Madrid | 2 |",
            40,
        );
        assert_eq!(text(&lines)[0], "name | place  | count");
        assert_eq!(text(&lines)[1], RULE.repeat(21));
        assert_eq!(text(&lines)[2], "日本 | Madrid | 2    ");
        // One line under the header: the rule, not an underline as well.
        assert_eq!(styles(&lines, "name"), Some(TABLE_HEADER));
    }

    #[test]
    fn a_right_aligned_table_column_is_flush_right() {
        let lines = render("| item | total |\n| --- | ---: |\n| tea | 12 |", 20);
        assert_eq!(text(&lines)[2], "tea  |    12");
    }

    #[test]
    fn a_wide_table_wraps_each_cell_without_losing_text() {
        let source = "| first | second | third |\n| --- | --- | --- |\n| aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa | bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb | cccccccccccccccccccccccccccccccccccccccccccccc |";
        let lines = render(source, 80);
        let rendered = text(&lines).join("");
        assert!(widest(&lines) <= 80);
        assert_eq!(rendered.matches('a').count(), 46);
        assert_eq!(rendered.matches('b').count(), 46);
        assert_eq!(rendered.matches('c').count(), 47);
    }

    #[test]
    fn a_wide_table_keeps_short_columns_whole_and_wraps_long_cells_at_spaces() {
        let task = "Repositories graph with a sidebar entry and pickers";
        let source =
            format!("| # | Task | Depends on |\n| --- | --- | --- |\n| A | {task} | B, E |");
        let lines = render(&source, 40);
        let rendered = text(&lines);
        assert!(widest(&lines) <= 40, "{rendered:?}");
        assert!(rendered[0].starts_with("# | Task"), "{rendered:?}");
        assert!(rendered[0].ends_with("| Depends on"), "{rendered:?}");
        // The rule is as wide as the rows it sits between.
        assert_eq!(rendered[1].width(), rendered[0].width());
        let words: Vec<&str> = rendered[2..]
            .iter()
            .flat_map(|row| row.split(" | ").nth(1).unwrap_or("").split_whitespace())
            .collect();
        assert_eq!(words, task.split_whitespace().collect::<Vec<_>>());
    }

    #[test]
    fn a_word_wider_than_its_cell_is_cut_not_let_out() {
        assert_eq!(wrap_words("abcdefgh ij", 3), ["abc", "def", "gh", "ij"]);
        assert_eq!(wrap_words("", 3), [""]);
    }

    #[test]
    fn a_narrow_table_draws_header_value_pairs() {
        let lines = render(
            "| first | second | third |\n| --- | --- | --- |\n| one | two | three |",
            20,
        );
        assert_eq!(text(&lines), ["first: one", "second: two", "third: three"]);
    }

    #[test]
    fn a_long_code_line_wraps_with_continuation_marks_without_loss() {
        let source = "x".repeat(200);
        let rendered = text(&render(&format!("```rust\n{source}\n```"), 80));
        let body: String = rendered[1..]
            .iter()
            .map(|line| {
                line.trim_start_matches("  ")
                    .trim_start_matches(CODE_CONTINUATION)
            })
            .collect();
        assert_eq!(rendered.len(), 4);
        assert_eq!(rendered[1..].len(), 3);
        assert!(rendered[2].starts_with(CODE_CONTINUATION));
        assert!(rendered[3].starts_with(CODE_CONTINUATION));
        assert_eq!(body, source);
    }

    #[test]
    fn a_bare_url_with_an_entity_keeps_its_whole_target() {
        let lines = render("see https://example.com/?a=1&amp;b=2 now", 80);
        let mut buffer = ratatui::buffer::Buffer::empty(ratatui::layout::Rect::new(0, 0, 80, 3));
        ratatui::widgets::Widget::render(
            ratatui::widgets::Paragraph::new(lines),
            buffer.area,
            &mut buffer,
        );
        let targets: Vec<String> = buffer
            .content()
            .iter()
            .filter_map(|cell| crate::link::target(cell.underline_color))
            .collect();
        assert!(!targets.is_empty());
        assert!(
            targets
                .iter()
                .all(|url| url == "https://example.com/?a=1&b=2"),
            "{targets:?}"
        );
    }

    #[test]
    fn links_keep_their_destination_once() {
        assert_eq!(
            text(&render(
                "[docs](https://example.com) <https://example.com>",
                80
            )),
            ["docs (https://example.com) https://example.com"]
        );
    }

    /// A link and the stop after it are one word: where the stop does not
    /// fit the row, the link goes to the next row with it, whole.
    #[test]
    fn a_url_that_ends_a_sentence_wraps_with_its_stop() {
        for source in [
            "aaaa https://x.test/y.",
            "aaaa [https://x.test/y](https://x.test/y).",
        ] {
            let lines = render(source, 20);
            assert_eq!(text(&lines), ["aaaa", "https://x.test/y."], "{source}");
            let url = lines[1]
                .spans
                .iter()
                .find(|span| span.content.contains("https"))
                .unwrap();
            assert!(
                url.style.add_modifier.contains(Modifier::UNDERLINED),
                "{source}"
            );
        }
    }

    /// A link and a bare URL in a table cell keep their underline and their
    /// target, and an autolink shows its URL once.
    #[test]
    fn a_link_in_a_table_cell_keeps_its_target() {
        let lines = render(
            "| a | b |\n|---|---|\n| [docs](https://a.test/d) | see https://b.test/x |\n| <https://c.test/> | x |",
            80,
        );
        let joined = text(&lines).join("\n");
        assert!(joined.contains("docs (https://a.test/d)"), "{joined}");
        assert_eq!(joined.matches("https://c.test/").count(), 1, "{joined}");
        for (shown, url) in [
            ("docs", "https://a.test/d"),
            ("(https://a.test/d)", "https://a.test/d"),
            ("https://b.test/x", "https://b.test/x"),
            ("https://c.test/", "https://c.test/"),
        ] {
            let span = lines
                .iter()
                .flat_map(|line| &line.spans)
                .find(|span| span.content.contains(shown))
                .unwrap_or_else(|| panic!("{shown}: {lines:#?}"));
            assert_eq!(
                span.style.underline_color,
                crate::link::style(url).underline_color,
                "{shown}"
            );
            assert!(span.style.underline_color.is_some(), "{shown}");
        }
    }

    #[test]
    fn nested_lists_use_a_glyph_and_indent_for_each_depth() {
        assert_eq!(
            text(&render(
                "- one\n  - two\n    - three\n      1. four\n- [x] done",
                80
            )),
            [
                "• one",
                "  ◦ two",
                "    ▪ three",
                "      1. four",
                "• ☑ done"
            ]
        );
    }

    #[test]
    fn every_wrapped_quote_row_keeps_its_bar() {
        assert_eq!(
            text(&render("> alpha beta gamma delta", 12)),
            ["│ alpha beta", "│ gamma", "│ delta"]
        );
    }

    #[test]
    fn nested_quote_rows_keep_one_bar_for_each_level() {
        assert_eq!(
            text(&render("> > alpha beta gamma", 16)),
            ["│ │ alpha beta", "│ │ gamma"]
        );
    }

    #[test]
    fn every_prefix_of_streamed_markdown_renders_without_a_panic() {
        let source = "| a | b |\n| --- | --- |\n| one | two |\n\n```rust\nlet x = 1;\n\n[docs](https://example.com)\n\n- one\n  - two\n\n> quote";
        for width in [1, 20, 80] {
            for end in 0..=source.len() {
                if source.is_char_boundary(end) {
                    let _ = render(&source[..end], width);
                }
            }
        }
    }

    #[test]
    fn markdown_never_returns_a_line_wider_than_its_width() {
        let source = "| one | two | three |\n| --- | ---: | --- |\n| 日本語日本語日本語 | abcdefghijklmnopqrstuvwxyz | xyz |\n\n```rust\nabcdefghijk\n```\n\n> alpha beta gamma\n\n- a longwordwithoutspaces";
        for width in [20, 80, 120] {
            let lines = render(source, width);
            assert!(widest(&lines) <= width, "{width}: {:?}", text(&lines));
        }
    }

    #[test]
    fn a_paragraph_wraps_at_the_width_it_is_drawn_at() {
        assert_eq!(
            text(&render("alpha beta gamma delta epsilon", 12)),
            ["alpha beta", "gamma delta", "epsilon"]
        );
    }
    #[test]
    fn a_paragraph_of_wide_characters_wraps_at_the_display_width() {
        assert_eq!(
            text(&render("日本語 日本語 日本語", 13)),
            ["日本語 日本語", "日本語"]
        );
    }
    #[test]
    fn a_code_line_is_cut_between_whole_emoji_sequences() {
        assert_eq!(
            text(&render("```\nab\u{1f469}\u{200d}\u{1f52c}cd\n```", 4)),
            ["  ab", "↪\u{1f469}\u{200d}\u{1f52c}c", "↪d"]
        );
    }
    #[test]
    fn a_word_longer_than_the_line_wraps_at_grapheme_boundaries() {
        assert_eq!(
            text(&render("short supercalifragilistic end", 6)),
            ["short", "superc", "alifra", "gilist", "ic end"]
        );
    }
    #[test]
    fn an_ordered_list_numbers_its_items_and_indents_what_wraps() {
        assert_eq!(
            text(&render("1. first item here\n2. second", 12)),
            ["1. first", "   item here", "2. second"]
        );
    }
    fn code_styles(lines: &[Line<'static>]) -> Vec<Style> {
        lines
            .iter()
            .flat_map(|line| line.spans.iter().skip(1))
            .filter(|span| !span.content.trim().is_empty())
            .map(|span| span.style)
            .collect()
    }

    #[test]
    fn a_rust_fence_colours_a_comment_a_string_a_keyword_and_a_number_apart() {
        let lines = render(
            "```rust\n// the answer\nlet name = \"forty\";\nlet n = 42;\n```",
            80,
        );

        assert_eq!(styles(&lines, "the answer"), Some(CODE_COMMENT));
        assert_eq!(styles(&lines, "forty"), Some(CODE_STRING));
        assert_eq!(styles(&lines, "let"), Some(CODE_KEYWORD));
        assert_eq!(styles(&lines, "42"), Some(CODE_NUMBER));
        assert_eq!(
            text(&lines),
            [
                "rust",
                "  // the answer",
                "  let name = \"forty\";",
                "  let n = 42;"
            ]
        );
    }

    #[test]
    fn a_json_a_yaml_and_a_sh_fence_are_coloured() {
        let json = render("```json\n{\"count\": 3}\n```", 80);
        assert_eq!(styles(&json, "3"), Some(CODE_NUMBER), "{json:?}");
        assert!(code_styles(&json).contains(&CODE_STRING), "{json:?}");

        let yaml = render("```yaml\nname: \"console\" # the crate\n```", 80);
        assert_eq!(styles(&yaml, "the crate"), Some(CODE_COMMENT), "{yaml:?}");
        assert!(code_styles(&yaml).contains(&CODE_STRING), "{yaml:?}");

        let sh = render("```sh\necho \"hi\" # greet\n```", 80);
        assert_eq!(styles(&sh, "greet"), Some(CODE_COMMENT), "{sh:?}");
        assert!(code_styles(&sh).contains(&CODE_STRING), "{sh:?}");
    }

    #[test]
    fn a_fence_with_no_label_or_an_unknown_one_draws_in_the_one_code_colour() {
        for (source, label) in [
            ("```\nlet n = 42; // x\n\nn\n```", None),
            (
                "```nosuchlanguage\nlet n = 42; // x\n\nn\n```",
                Some("nosuchlanguage"),
            ),
            // syntect bundles no TOML grammar.
            ("```toml\nlet n = 42; // x\n\nn\n```", Some("toml")),
        ] {
            let lines = render(source, 80);
            let mut wanted = Vec::new();
            if let Some(label) = label {
                wanted.push(Line::from(Span::styled(label.to_string(), MARK)));
            }
            for code in ["let n = 42; // x", "", "n"] {
                wanted.push(Line::from(vec![
                    Span::styled("  ", MARK),
                    Span::styled(code, CODE),
                ]));
            }
            assert_eq!(lines, wanted, "{source}");
        }
    }

    #[test]
    fn the_same_fence_drawn_twice_has_the_same_styles() {
        let source = "```rust\n/* a\n   b */ fn main() { let s = \"x\"; }\n```";
        assert_eq!(render(source, 20), render(source, 20));
    }

    #[test]
    fn fenced_code_uses_the_ansi_palette_alone() {
        let source = [
            "```rust\n#[derive(Debug)]\npub struct A<T: Copy>(u8, &'static str);\nfn f() -> i32 { 0x1f }\n```",
            "```json\n{\"a\": [1, true, null]}\n```",
            "```sh\nfor f in *.rs; do echo \"$f\"; done\n```",
            "```python\n@dataclass\nclass A:\n    x: int = 1  # one\n```",
        ]
        .join("\n\n");
        for span in render(&source, 80).iter().flat_map(|line| &line.spans) {
            for colour in [span.style.fg, span.style.bg].into_iter().flatten() {
                assert!(
                    !matches!(colour, Color::Rgb(..) | Color::Indexed(_)),
                    "{span:?}"
                );
            }
        }
    }

    #[test]
    fn coloured_code_wraps_by_display_width_with_its_indent_and_continuation() {
        let source = format!("let s = \"{}日本\"; // done", "x".repeat(20));
        let lines = render(&format!("```rust\n{source}\n```"), 16);
        let rendered = text(&lines);

        assert!(widest(&lines) <= 16, "{rendered:?}");
        assert!(rendered[1].starts_with("  let"), "{rendered:?}");
        assert!(
            rendered[2..]
                .iter()
                .all(|line| line.starts_with(CODE_CONTINUATION)),
            "{rendered:?}"
        );
        let body: String = rendered[1..]
            .iter()
            .map(|line| {
                line.trim_start_matches("  ")
                    .trim_start_matches(CODE_CONTINUATION)
            })
            .collect();
        assert_eq!(body, source);
        // A string cut across two rows keeps its colour on both.
        assert!(
            lines[1..3]
                .iter()
                .all(|line| line.spans.iter().any(|span| span.style == CODE_STRING)),
            "{lines:?}"
        );
        assert_eq!(styles(&lines, "done"), Some(CODE_COMMENT));
    }

    #[test]
    fn every_prefix_of_a_coloured_fence_renders_without_a_panic() {
        let source =
            "```rust\n/* open\nfn main() { let s = \"日本\u{1f469}\u{200d}\u{1f52c}\"; }\n```";
        for width in [1, 4, 80] {
            for end in 0..=source.len() {
                if source.is_char_boundary(end) {
                    let _ = render(&source[..end], width);
                }
            }
        }
    }

    #[test]
    fn untrusted_markers_preserve_headings_lists_and_table_cells() {
        let lines = render(
            "<<<untrusted>>># Heading\n\n- **item**\n<<<end untrusted>>>\n\n| name | value |\n| --- | --- |\n| trusted | <<<untrusted>>>risk<<<end untrusted>>> |",
            60,
        );
        let shown = text(&lines).join("\n");
        assert!(shown.contains("# Heading"), "{shown}");
        assert!(shown.contains("item"));
        assert!(!shown.contains("<<<"));
        let heading = lines
            .iter()
            .flat_map(|line| &line.spans)
            .find(|span| span.content.contains("Heading"))
            .unwrap();
        assert!(heading.style.add_modifier.contains(Modifier::BOLD));
        assert_eq!(heading.style.bg, Some(Color::DarkGray));
        let risk = lines
            .iter()
            .flat_map(|line| &line.spans)
            .find(|span| span.content.contains("risk"))
            .unwrap();
        assert_eq!(risk.style.bg, Some(Color::DarkGray));
        let trusted = lines
            .iter()
            .flat_map(|line| &line.spans)
            .find(|span| span.content.contains("trusted"))
            .unwrap();
        assert_eq!(trusted.style.bg, None);
    }

    #[test]
    fn untrusted_tables_keep_trust_when_narrow_and_preserve_literal_unicode() {
        let source = "| name | value |\n| --- | --- |\n| trusted | <<<untrusted>>>risk data<<<end untrusted>>> |";
        for width in 1..60 {
            let lines = render(source, width);
            assert!(
                lines.iter().all(|line| line.width() <= width),
                "{width}: {lines:?}"
            );
            for span in lines.iter().flat_map(|line| &line.spans) {
                if span.content.contains("risk") {
                    assert_eq!(span.style.bg, Some(Color::DarkGray));
                }
                assert!(!span.content.contains("<<<"));
            }
        }
        let literal = "keep \u{2060} and \u{2063} in `code`";
        assert_eq!(text(&render(literal, 100)), [literal]);
    }

    #[test]
    fn plain_highlight_preserves_tabs_blank_lines_and_wrapped_indentation() {
        let lines = plain(
            "head\n<<<untrusted>>>\ttab\n\n  one two three<<<end untrusted>>>\ntail",
            12,
            Style::new(),
        );
        assert_eq!(
            text(&lines),
            ["head", "        tab", "", "  one two", "three", "tail"]
        );
        assert_eq!(lines[1].spans[0].style.bg, Some(Color::DarkGray));
        // The row a wrap cut goes on after the mark that joins it.
        assert_eq!(lines[4].spans[1].style.bg, Some(Color::DarkGray));
        assert_eq!(lines[5].spans[0].style.bg, None);
    }

    #[test]
    fn untrusted_regions_survive_wrapping_streaming_and_fenced_examples() {
        let source = "<<<untrusted>>>alpha **beta** gamma<<<end untrusted>>> safe";
        for end in source
            .char_indices()
            .map(|(at, _)| at)
            .chain([source.len()])
        {
            let lines = render(&source[..end], 8);
            assert!(
                lines.iter().all(|line| line.width() <= 8),
                "{end}: {lines:?}"
            );
        }
        let lines = render(source, 8);
        assert!(!text(&lines).join(" ").contains("<<<"));
        for span in lines.iter().flat_map(|line| &line.spans) {
            if span.content.contains("alpha")
                || span.content.contains("beta")
                || span.content.contains("gamma")
            {
                assert_eq!(span.style.bg, Some(Color::DarkGray));
            }
            if span.content.contains("safe") {
                assert_eq!(span.style.bg, None);
            }
        }
        let example = render(
            "```text\n<<<untrusted>>>example<<<end untrusted>>>\n```",
            100,
        );
        assert!(
            text(&example)
                .join("\n")
                .contains("<<<untrusted>>>example<<<end untrusted>>>")
        );
    }

    #[test]
    fn untrusted_prose_keeps_formatting_and_code_examples() {
        let lines = render(
            "safe <<<untrusted>>>**risk**<<<end untrusted>>> safe `<<<untrusted>>>`",
            100,
        );
        assert_eq!(text(&lines), ["safe risk safe `<<<untrusted>>>`"]);
        let risk = lines
            .iter()
            .flat_map(|line| &line.spans)
            .find(|span| span.content == "risk")
            .unwrap();
        assert!(risk.style.add_modifier.contains(Modifier::BOLD));
        assert_eq!(risk.style.bg, Some(Color::DarkGray));
        let open = render("<<<untrusted>>>risk", 10);
        assert_eq!(text(&open), ["risk"]);
        assert_eq!(open[0].spans[0].style.bg, Some(Color::DarkGray));
    }

    #[test]
    fn plain_text_with_no_markdown_in_it_survives_unchanged() {
        assert_eq!(text(&render("just a sentence.", 40)), ["just a sentence."]);
    }
}
