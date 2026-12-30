//! Initial titles for goals and tasks created without one.

use crate::{Result, StoreError};

const MAX_TITLE_CHARS: usize = 120;

/// Keep a supplied title verbatim. Otherwise derive one from the description.
pub fn creation_title<'a>(
    title: &'a str,
    description: &'a str,
) -> Result<(&'a str, Option<&'static str>)> {
    if !title.trim().is_empty() {
        return Ok((title, None));
    }
    let line = description
        .lines()
        .map(without_markdown_prefix)
        .find(|line| !line.is_empty())
        .ok_or_else(|| {
            StoreError::Invalid("provide a description when the title is absent".into())
        })?;
    let Some((limit, next)) = line.char_indices().nth(MAX_TITLE_CHARS) else {
        return Ok((line, Some("daemon")));
    };
    let prefix = &line[..limit];
    let title = if next.is_whitespace() {
        prefix.trim_end()
    } else {
        prefix
            .rsplit_once(char::is_whitespace)
            .map_or(prefix, |(head, _)| head.trim_end())
    };
    Ok((title, Some("daemon")))
}

fn without_markdown_prefix(line: &str) -> &str {
    let mut line = line.trim();
    loop {
        if line.starts_with("---") && line.bytes().all(|b| b == b'-' || b.is_ascii_whitespace()) {
            return "";
        }
        // Headings, quotes, list markers and leading emphasis may be nested.
        let rest = if let Some(rest) = line.strip_prefix(['#', '>', '*', '_', '`', '~']) {
            rest
        } else if let Some(rest) = line
            .strip_prefix(['-', '+'])
            .filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
        {
            rest
        } else if let Some(rest) = ["[ ]", "[x]", "[X]"]
            .iter()
            .find_map(|marker| line.strip_prefix(marker))
            .filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
        {
            rest
        } else {
            let suffix = line.trim_start_matches(|c: char| c.is_ascii_digit());
            let Some(rest) = suffix
                .strip_prefix(['.', ')'])
                .filter(|rest| suffix.len() < line.len() && rest.starts_with(char::is_whitespace))
            else {
                return line;
            };
            rest
        };
        line = rest.trim_start();
    }
}

pub(crate) fn title_refusal(source: Option<&str>) -> StoreError {
    StoreError::Conflict(if source == Some("agent") {
        "an agent already set the title".into()
    } else {
        "the user or an issue supplied the title".into()
    })
}
