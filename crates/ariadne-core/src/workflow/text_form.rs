//! The text form of a workflow document: the form of the releases before
//! YAML, and its conversion.
//!
//! The first open after the upgrade converts each stored document. No save and
//! no parse takes the form, so this reader says only whether it reads a text,
//! and not why it does not.

use super::{StepGate, is_kebab_case, one_line, yaml};
use crate::models::ModelRank;

/// A document in the text form: a `workflow <name>` line, then one or more
/// columns, each a `<id>[<Title>]` line and the body lines below it.
#[derive(Debug)]
pub(super) struct TextWorkflow {
    pub(super) name: String,
    pub(super) columns: Vec<Column>,
}

#[derive(Debug, Default)]
pub(super) struct Column {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) description: Vec<String>,
    pub(super) skills: Option<Vec<String>>,
    pub(super) ranks: Option<Vec<ModelRank>>,
    pub(super) session: Option<String>,
    pub(super) gate: Option<StepGate>,
}

/// The line of the `workflow <name>` line that opens a document in the text
/// form. `None` for each other text.
pub(super) fn header(text: &str) -> Option<usize> {
    let (at, line) = text
        .lines()
        .enumerate()
        .find(|(_, line)| !line.trim().is_empty())?;
    line.trim()
        .strip_prefix("workflow")
        .is_some_and(|name| name.starts_with(char::is_whitespace))
        .then_some(at + 1)
}

/// The YAML document with the name and the columns of `text`, or `None` where
/// `text` is no document of the text form.
pub fn convert(text: &str) -> Option<String> {
    let workflow = read(text)?;
    let mut yaml = format!("name: {}\nsteps:\n", workflow.name);
    for column in &workflow.columns {
        yaml.push_str(&format!("  - id: {}\n", column.id));
        let mut key = |key: &str, value: String| {
            yaml.push_str(&format!("    {key}: {value}\n"));
        };
        let title = one_line(&column.title);
        if !title.is_empty() {
            key("title", scalar(&title));
        }
        let description = one_line(&column.description.join(" "));
        if !description.is_empty() {
            key("description", scalar(&description));
        }
        if let Some(skills) = column.skills.as_ref().filter(|skills| !skills.is_empty()) {
            key("skills", flow_list(skills));
        }
        if let Some(ranks) = &column.ranks {
            let ranks: Vec<&str> = ranks.iter().map(ModelRank::as_str).collect();
            key("ranks", format!("[{}]", ranks.join(", ")));
        }
        if let Some(session) = &column.session {
            key("session", session.clone());
        }
        if let Some(gate) = column.gate {
            key("gate", gate.document_word().to_string());
        }
    }
    Some(yaml)
}

/// `text` as the value of a key: plain where that reads back as the same
/// text, else in double quotes.
fn scalar(text: &str) -> String {
    let reads_back = yaml::read(&format!("key: {text}\n")).is_ok_and(|node| {
        matches!(&node.value, yaml::Value::Map(entries)
            if matches!(&entries[..], [entry]
                if matches!(&entry.value.value, yaml::Value::Text(read) if read == text)))
    });
    if reads_back {
        text.to_string()
    } else {
        quoted(text)
    }
}

/// `words` as the list `[a, b]`.
pub(super) fn flow_list(words: &[String]) -> String {
    let words: Vec<String> = words
        .iter()
        .map(|word| {
            if is_kebab_case(word) {
                word.clone()
            } else {
                quoted(word)
            }
        })
        .collect();
    format!("[{}]", words.join(", "))
}

fn quoted(text: &str) -> String {
    let mut quoted = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => quoted.extend(['\\', c]),
            c if c.is_control() => quoted.push_str(&format!("\\x{:02x}", u32::from(c))),
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

pub(super) fn read(text: &str) -> Option<TextWorkflow> {
    let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    let name = lines.next()?.strip_prefix("workflow ")?.trim();
    if !is_kebab_case(name) {
        return None;
    }
    let mut columns: Vec<Column> = Vec::new();
    for line in lines {
        if let Some((id, title)) = column_line(line) {
            if !is_kebab_case(id) || columns.iter().any(|column| column.id == id) {
                return None;
            }
            columns.push(Column {
                id: id.to_string(),
                title: title.to_string(),
                ..Column::default()
            });
            continue;
        }
        let (column, earlier) = columns.split_last_mut()?;
        column.add_line(line, earlier)?;
    }
    (!columns.is_empty()).then(|| TextWorkflow {
        name: name.to_string(),
        columns,
    })
}

/// A column line, `<id>[<Title>]`: `id` before the first `[`, and the title
/// between it and the `]` at the end of the line.
fn column_line(line: &str) -> Option<(&str, &str)> {
    let (id, title) = line.strip_suffix(']')?.split_once('[')?;
    (!id.is_empty() && !title.is_empty()).then_some((id, title))
}

/// A `key: value` line of `key` alone.
fn key_value<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    line.strip_prefix(key)?.strip_prefix(':').map(str::trim)
}

impl Column {
    /// Take one body line: one of the four keys, each at most once, or else a
    /// line of the description.
    fn add_line(&mut self, line: &str, earlier: &[Column]) -> Option<()> {
        if let Some(value) = key_value(line, "skills") {
            let skills = value.split(',').map(str::trim).filter(|s| !s.is_empty());
            set(&mut self.skills, skills.map(str::to_string).collect())
        } else if let Some(value) = key_value(line, "session") {
            let target = earlier.iter().find(|column| column.id == value)?;
            if target.session.is_some() || self.ranks.is_some() {
                return None;
            }
            set(&mut self.session, value.to_string())
        } else if let Some(value) = key_value(line, "ranks") {
            let mut ranks = Vec::new();
            for rank in value.split(',') {
                let rank: ModelRank = rank.trim().parse().ok()?;
                if ranks.contains(&rank) || self.session.is_some() {
                    return None;
                }
                ranks.push(rank);
            }
            set(&mut self.ranks, ranks)
        } else if let Some(value) = key_value(line, "gate") {
            // The gates that the text form had.
            let gate = match value {
                "committed" => StepGate::Committed,
                "pushed" => StepGate::Pushed,
                "merged" => StepGate::Merged,
                "request-merged" => StepGate::RequestMerged,
                _ => return None,
            };
            set(&mut self.gate, gate)
        } else {
            self.description.push(line.to_string());
            Some(())
        }
    }
}

/// Set a key that the column does not have yet.
fn set<T>(slot: &mut Option<T>, value: T) -> Option<()> {
    slot.replace(value).is_none().then_some(())
}
