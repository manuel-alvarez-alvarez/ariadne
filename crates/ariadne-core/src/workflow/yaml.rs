//! The YAML of a workflow document as a tree of texts, lists and mappings,
//! each with its line.
//!
//! The reader knows nothing of a workflow. It refuses what no workflow
//! document may hold: a syntax error, a second document, an anchor, an alias,
//! a tag and a key that stands two times in one mapping.

use saphyr_parser::{Event, Parser, Span, StrInput};

use super::{WorkflowParseError, fail, one_line};

/// One node of the document, the line it starts on, and where it ends, in
/// characters of the document.
pub(super) struct Node {
    pub(super) line: usize,
    pub(super) end: usize,
    pub(super) value: Value,
}

pub(super) enum Value {
    /// A scalar, read as its source text whatever type YAML gives it, with
    /// each run of white space as one space. Empty where a key has no value.
    Text(String),
    List(Vec<Node>),
    Map(Vec<Entry>),
}

/// One key of a mapping, with its own line, and where it starts, in characters
/// of the document.
pub(super) struct Entry {
    pub(super) line: usize,
    pub(super) start: usize,
    pub(super) key: String,
    pub(super) value: Node,
}

/// The one document that `text` holds.
pub(super) fn read(text: &str) -> Result<Node, WorkflowParseError> {
    let mut reader = Reader(Parser::new_from_str(text));
    reader.next()?; // the start of the stream
    if let (Event::StreamEnd, _) = reader.next()? {
        return Err(fail(1, "the document is empty"));
    }
    let (event, span) = reader.next()?;
    let root = reader.node(event, span)?;
    reader.next()?; // the end of the document
    match reader.next()? {
        (Event::StreamEnd, _) => Ok(root),
        (_, span) => Err(fail(
            span.start.line(),
            "a second YAML document starts here",
        )),
    }
}

struct Reader<'a>(Parser<'a, StrInput<'a>>);

impl<'a> Reader<'a> {
    fn next(&mut self) -> Result<(Event<'a>, Span), WorkflowParseError> {
        let (event, span) = match self.0.next_event() {
            Some(Ok(next)) => next,
            Some(Err(e)) => {
                return Err(fail(
                    e.marker().line(),
                    format!("the YAML is not correct: {}", e.info()),
                ));
            }
            None => return Err(fail(1, "the YAML ends too early")),
        };
        // The span of a node starts at its anchor or its tag.
        let line = span.start.line();
        let refused = match &event {
            Event::Alias(_) => Some("alias"),
            Event::Scalar(_, _, anchor, tag)
            | Event::SequenceStart(anchor, tag)
            | Event::MappingStart(anchor, tag) => {
                if *anchor != 0 {
                    Some("anchor")
                } else {
                    tag.as_ref().map(|_| "tag")
                }
            }
            _ => None,
        };
        match refused {
            Some(what) => Err(fail(
                line,
                format!("a workflow document takes no YAML {what}"),
            )),
            None => Ok((event, span)),
        }
    }

    fn node(&mut self, event: Event<'a>, span: Span) -> Result<Node, WorkflowParseError> {
        let line = span.start.line();
        let mut end = span.end.index();
        let value = match event {
            Event::Scalar(text, ..) => Value::Text(one_line(&text)),
            Event::SequenceStart(..) => {
                let mut items: Vec<Node> = Vec::new();
                loop {
                    let (event, span) = self.next()?;
                    if let Event::SequenceEnd = event {
                        end = closed(span)
                            .or(items.last().map(|item| item.end))
                            .unwrap_or(end);
                        break Value::List(items);
                    }
                    items.push(self.node(event, span)?);
                }
            }
            Event::MappingStart(..) => {
                let mut entries: Vec<Entry> = Vec::new();
                loop {
                    let (event, span) = self.next()?;
                    if let Event::MappingEnd = event {
                        end = closed(span)
                            .or(entries.last().map(|entry| entry.value.end))
                            .unwrap_or(end);
                        break Value::Map(entries);
                    }
                    let (line, start) = (span.start.line(), span.start.index());
                    let Value::Text(key) = self.node(event, span)?.value else {
                        return Err(fail(line, "a key is one text"));
                    };
                    if entries.iter().any(|entry| entry.key == key) {
                        return Err(fail(line, format!("the key {key} stands two times")));
                    }
                    let (event, span) = self.next()?;
                    let value = self.node(event, span)?;
                    entries.push(Entry {
                        line,
                        start,
                        key,
                        value,
                    });
                }
            }
            _ => return Err(fail(line, "the YAML ends too early")),
        };
        Ok(Node { line, end, value })
    }
}

/// Where the `]` or the `}` of a list or a mapping ends. One that stands on
/// indentation alone has no such character: it ends with its last entry. The
/// span goes past the comment that follows, so its start tells the place.
fn closed(span: Span) -> Option<usize> {
    (!span.is_empty()).then(|| span.start.index() + 1)
}
