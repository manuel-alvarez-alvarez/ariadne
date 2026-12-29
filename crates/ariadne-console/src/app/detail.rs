//! The detail of an open tool call step, drawn in place under its row, by
//! the kind of the call: a command with its output, an edit as a coloured
//! diff, a read as the file in its language, a search and a fetch with what
//! they found. Text that parses whole as JSON draws indented and coloured, and
//! other generic and fetch text as Markdown. A command's output and a
//! search's results stay plain. `r` draws the raw input and the raw output
//! instead.
//!
//! An output keeps its last lines,
//! and a diff, a file and raw JSON keep their first ones, each with a count
//! of what was left out. A second Enter on the step draws it whole.

use ratatui::style::Style;
use ratatui::text::{Line, Span};

use ariadne_api::trajectory::{
    CommandDetailDto, ContentBlockDto, ToolCallDetailDto, ToolDetailDto,
};

use crate::diff::{folded, folded_diff, folded_top};
use crate::markdown;
use crate::theme::{DIM, FAIL, FILE, OUTPUT};
use crate::wrap;

/// How many of its last lines a command's output keeps while folded.
const OUTPUT_FOLD: usize = 12;
/// How many of their first lines a diff, a file and raw JSON keep while
/// folded.
const TOP_FOLD: usize = 24;
/// The indent of a detail line, as the fold helpers draw it.
const INDENT: &str = "    ";

/// The lines of a call's detail at `width`, each behind a four-column
/// indent. `raw` draws the raw input and output, and `whole` every line.
/// A command shows only where its row `cut` it. A `raw_error` shows in the
/// raw view where the raw read failed.
pub(super) fn lines(
    memo: &markdown::Memo,
    detail: &ToolCallDetailDto,
    raw: bool,
    whole: bool,
    width: usize,
    cut: bool,
    raw_error: Option<&str>,
) -> Vec<Line<'static>> {
    let top = if whole { usize::MAX } else { TOP_FOLD };
    let room = width.saturating_sub(INDENT.len()).max(1);
    if raw {
        return match &detail.raw {
            Some(raw) => {
                let mut lines = json("raw input", raw.input.as_ref(), room, top);
                lines.extend(json("raw output", raw.output.as_ref(), room, top));
                lines
            }
            None => match raw_error {
                Some(reason) => vec![said(reason, FAIL)],
                None => vec![said("reading the raw input and output…", DIM)],
            },
        };
    }
    let typed = typed(memo, detail, whole, width, cut);
    if !typed.is_empty() {
        return typed;
    }
    // A detail that draws nothing shows the raw payload in its place.
    match &detail.raw {
        Some(raw) if raw.input.is_some() || raw.output.is_some() => {
            let mut lines = Vec::new();
            if raw.input.is_some() {
                lines.extend(json("raw input", raw.input.as_ref(), room, top));
            }
            if raw.output.is_some() {
                lines.extend(json("raw output", raw.output.as_ref(), room, top));
            }
            lines
        }
        Some(_) => vec![said("this call has no detail", DIM)],
        None => match raw_error {
            Some(reason) => vec![said(reason, FAIL)],
            None => vec![said("reading the raw input and output…", DIM)],
        },
    }
}

/// Whether the typed detail of a call may draw no lines, so that its raw
/// payload is drawn in its place. A command counts as drawn without its own
/// text, which a row that holds it leaves out.
pub(super) fn is_empty(memo: &markdown::Memo, detail: &ToolCallDetailDto) -> bool {
    typed(memo, detail, false, 80, false).is_empty()
}

/// The command of the call's detail: the detail itself, or its terminal.
pub(super) fn command_of(detail: &ToolCallDetailDto) -> Option<&CommandDetailDto> {
    match &detail.detail {
        ToolDetailDto::Command(command) => Some(command),
        _ => detail.terminal.as_ref(),
    }
}

/// The lines of a command and of what it gave back.
fn command_lines(
    command: &CommandDetailDto,
    whole: bool,
    width: usize,
    cut: bool,
) -> Vec<Line<'static>> {
    let room = width.saturating_sub(INDENT.len()).max(1);
    let mut input: Vec<Line<'static>> = match cut {
        true => markdown::plain(&format!("$ {}", command.command), room, FILE)
            .into_iter()
            .map(indent)
            .collect(),
        false => Vec::new(),
    };
    if let Some(cwd) = &command.cwd {
        input.push(said(&wrap::clip(&format!("in {cwd}"), room), DIM));
    }
    let mut output = Vec::new();
    if command.truncated {
        output.push(said("… the start of the output was cut", DIM));
    }
    if let Some(text) = command
        .output
        .as_deref()
        .filter(|out| !out.trim().is_empty())
    {
        let fold = (!whole).then_some(OUTPUT_FOLD);
        output.extend(folded(text, width, OUTPUT, fold));
    }
    let mut lines = labelled(input, output);
    match command.exit_code {
        Some(0) => lines.push(said("exit 0", DIM)),
        Some(code) => lines.push(said(&format!("exit {code}"), FAIL)),
        None => {}
    }
    if let Some(signal) = &command.signal {
        lines.push(said(&wrap::clip(&format!("signal {signal}"), room), FAIL));
    }
    lines
}

/// The lines of the typed or generic detail of a call, then of its terminal.
fn typed(
    memo: &markdown::Memo,
    detail: &ToolCallDetailDto,
    whole: bool,
    width: usize,
    cut: bool,
) -> Vec<Line<'static>> {
    let mut lines = by_kind(memo, detail, whole, width, cut);
    if let Some(terminal) = &detail.terminal {
        lines.extend(command_lines(terminal, whole, width, cut));
    }
    lines
}

/// The lines of a detail by its `type`.
fn by_kind(
    memo: &markdown::Memo,
    detail: &ToolCallDetailDto,
    whole: bool,
    width: usize,
    cut: bool,
) -> Vec<Line<'static>> {
    let top = if whole { usize::MAX } else { TOP_FOLD };
    let room = width.saturating_sub(INDENT.len()).max(1);
    match &detail.detail {
        ToolDetailDto::Command(command) => command_lines(command, whole, width, cut),
        ToolDetailDto::Diff(diff) => {
            let mut lines = Vec::new();
            for file in &diff.files {
                match file.unified.trim().is_empty() {
                    true => lines.push(said(&wrap::clip(&file.path, room), FILE)),
                    false => lines.extend(folded_diff(&file.unified, width, top)),
                }
            }
            if lines.is_empty() && detail.terminal.is_none() {
                lines.push(said("no change", DIM));
            }
            lines
        }
        ToolDetailDto::File(file) => {
            let mut lines = Vec::new();
            if let Some(path) = &file.path {
                let place = match file.line {
                    Some(line) => format!("{path}:{line}"),
                    None => path.clone(),
                };
                lines.push(said(&wrap::clip(&place, room), FILE));
            }
            if let Some(text) = &file.text {
                let code = markdown::code(text, file.language.as_deref(), room)
                    .into_iter()
                    .map(indent)
                    .collect();
                lines.extend(folded_top(code, top));
            }
            lines
        }
        ToolDetailDto::Search(search) => found(
            memo,
            search.query.as_deref(),
            search.text.as_deref(),
            room,
            top,
            false,
        ),
        ToolDetailDto::Fetch(fetch) => found(
            memo,
            fetch.url.as_deref(),
            fetch.text.as_deref(),
            room,
            top,
            true,
        ),
        ToolDetailDto::Generic(generic) => {
            let mut input = Vec::new();
            if let Some(raw) = detail.raw.as_ref().and_then(|raw| raw.input.as_ref()) {
                input.extend(folded_top(json_body(raw, room), top));
            }
            let mut output = Vec::new();
            for block in &generic.content {
                match media(block) {
                    Some(line) => output.push(said(&wrap::clip(&line, room), DIM)),
                    None => {
                        let text = match block {
                            ContentBlockDto::Text { text } => text.as_str(),
                            ContentBlockDto::Resource {
                                text: Some(text), ..
                            } => text.as_str(),
                            _ => "",
                        };
                        output.extend(prose(memo, text, room));
                    }
                }
            }
            // An MCP call keeps its output only in the raw output, which
            // keeps its own label where no input stands above it.
            if output.is_empty()
                && detail.terminal.is_none()
                && let Some(raw) = detail.raw.as_ref().and_then(|raw| raw.output.as_ref())
            {
                return match input.is_empty() {
                    true => json("raw output", Some(raw), room, top),
                    false => labelled(input, folded_top(json_body(raw, room), top)),
                };
            }
            labelled(input, folded_top(output, top))
        }
    }
}

/// A content block that is not text, as one line: its type and its name.
/// `None` for a text block, and for a resource that carries its text.
pub(super) fn media(block: &ContentBlockDto) -> Option<String> {
    let (kind, name) = match block {
        ContentBlockDto::Text { .. } | ContentBlockDto::Resource { text: Some(_), .. } => {
            return None;
        }
        ContentBlockDto::Image { mime_type, uri, .. } => (
            "image",
            uri.as_deref().map(last_segment).or(mime_type.as_deref()),
        ),
        ContentBlockDto::Audio { mime_type, .. } => ("audio", mime_type.as_deref()),
        ContentBlockDto::Resource { uri, .. } => ("resource", Some(last_segment(uri))),
        ContentBlockDto::ResourceLink { name, title, .. } => {
            ("resource link", Some(title.as_deref().unwrap_or(name)))
        }
    };
    Some(format!(
        "[{kind}] {}",
        name.filter(|name| !name.is_empty()).unwrap_or("unnamed")
    ))
}

/// The last segment of a path or a URI: the name of what it points at.
fn last_segment(uri: &str) -> &str {
    let trimmed = uri.trim_end_matches('/');
    trimmed.rsplit('/').next().unwrap_or(trimmed)
}

/// Text as coloured JSON where it parses whole as JSON, and as Markdown
/// where it does not, behind the detail indent.
fn prose(memo: &markdown::Memo, text: &str, room: usize) -> Vec<Line<'static>> {
    let text = text.trim_end();
    markdown::json_text(text, room)
        .unwrap_or_else(|| memo.render(text, room))
        .into_iter()
        .map(indent)
        .collect()
}

/// A search or a fetch: what it looked for, then what it found. A search
/// finds plain text, and a fetch finds `prose`.
fn found(
    memo: &markdown::Memo,
    subject: Option<&str>,
    text: Option<&str>,
    room: usize,
    top: usize,
    fetched: bool,
) -> Vec<Line<'static>> {
    let input = subject
        .map(|subject| vec![said(&wrap::clip(subject, room), FILE)])
        .unwrap_or_default();
    let output = match text {
        Some(text) => {
            let body = match fetched {
                true => prose(memo, text, room),
                false => markdown::plain(text.trim_end(), room, OUTPUT)
                    .into_iter()
                    .map(indent)
                    .collect(),
            };
            folded_top(body, top)
        }
        None => Vec::new(),
    };
    labelled(input, output)
}

/// The input of a call, then its output. Where both show, a dim `input`
/// row stands above the input and a dim `output` row above the output.
fn labelled(input: Vec<Line<'static>>, output: Vec<Line<'static>>) -> Vec<Line<'static>> {
    if input.is_empty() || output.is_empty() {
        return input.into_iter().chain(output).collect();
    }
    let mut lines = vec![said("input", DIM)];
    lines.extend(input);
    lines.push(said("output", DIM));
    lines.extend(output);
    lines
}

/// Raw JSON under its label, pretty, or `none` where the agent sent none.
fn json(
    label: &str,
    value: Option<&serde_json::Value>,
    room: usize,
    top: usize,
) -> Vec<Line<'static>> {
    let mut lines = vec![said(label, FILE)];
    match value {
        Some(value) => {
            let body = json_body(value, room);
            lines.extend(folded_top(body, top));
        }
        None => lines.push(said("none", DIM)),
    }
    lines
}

/// A JSON value as coloured, indented lines behind the detail indent.
fn json_body(value: &serde_json::Value, room: usize) -> Vec<Line<'static>> {
    markdown::json(value, room)
        .into_iter()
        .map(indent)
        .collect()
}

/// One line of text behind the detail indent.
fn said(text: &str, style: Style) -> Line<'static> {
    Line::from(vec![
        Span::raw(INDENT),
        Span::styled(text.to_string(), style),
    ])
}

fn indent(line: Line<'static>) -> Line<'static> {
    let mut spans = vec![Span::raw(INDENT)];
    spans.extend(line.spans);
    Line::from(spans).style(line.style)
}
