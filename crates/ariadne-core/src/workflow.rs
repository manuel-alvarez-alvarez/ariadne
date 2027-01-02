//! The workflow document: an ordered list of steps in YAML, which a task walks
//! from its first commit to its landing.
//!
//! [`parse`] reads the whole of what a workflow document says, and nothing
//! reads a document but through it: a store that saved a bad one would carry
//! an agent nobody can load. [`WorkflowCatalog`] checks what needs the other
//! workflows, the includes, and [`convert`] turns a document of the releases
//! before YAML into one that [`parse`] reads.

mod includes;
mod skill_names;
mod text_form;
mod yaml;

pub use includes::WorkflowCatalog;
pub use skill_names::rename_skills;
pub use text_form::convert;

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::models::ModelRank;
use yaml::{Entry, Node, Value};

/// What a step waits for before the next one may start: the author's commit,
/// a push, a merge onto the base, a request merged by a human, the landing
/// that the repository asks for, or the approval of the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum StepGate {
    Committed,
    Pushed,
    Merged,
    RequestMerged,
    Landed,
    Approved,
}

crate::wire_enum! { StepGate, "step gate", [
    Committed = "committed",
    Pushed = "pushed",
    Merged = "merged",
    RequestMerged = "request_merged",
    Landed = "landed",
    Approved = "approved",
]}

impl StepGate {
    /// The word the document itself spells a gate with. It differs from the
    /// wire spelling for one variant: the document says `request-merged`,
    /// hyphenated like every other kebab-case word in it, while the wire
    /// spells it `request_merged` like every other wire enum.
    fn from_document_word(word: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|gate| gate.document_word() == word)
    }

    pub fn document_word(&self) -> &'static str {
        match self {
            Self::RequestMerged => "request-merged",
            other => other.as_str(),
        }
    }

    /// The gate that a step of a task with `landing` checks: the `landed` gate
    /// is the one of the way that the task lands (workflows, "The landed
    /// gate"). Each other gate is itself.
    pub fn for_landing(self, landing: crate::Landing) -> Self {
        match (self, landing) {
            (Self::Landed, crate::Landing::Merge) => Self::Merged,
            (Self::Landed, crate::Landing::Pr) => Self::RequestMerged,
            (gate, _) => gate,
        }
    }

    /// Whether the gate passes on the landing of the task.
    fn lands(&self) -> bool {
        matches!(self, Self::Merged | Self::RequestMerged | Self::Landed)
    }
}

/// The work Ariadne does on one pull request as a goal of its own: one active
/// goal per request and operation, staffed by one task whose single column
/// Ariadne fixes for that operation, on no workflow of the catalog
/// (reviewing-a-request, workflows).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum PrOperation {
    /// A live review of the request (reviewing-a-request).
    Review,
    /// Keeping the request until it merges or closes
    /// (babysitting-a-request-by-hand).
    Babysit,
}

crate::wire_enum! { PrOperation, "pull request operation", [
    Review = "review",
    Babysit = "babysit",
]}

/// A parsed workflow document.
#[derive(Debug, Clone)]
pub struct Workflow {
    /// Kebab-case.
    pub name: String,
    pub description: Option<String>,
    /// The entries of the document, in order. An include stands as it is.
    pub steps: Vec<WorkflowEntry>,
    /// The line of the `name` key.
    pub name_line: usize,
}

/// A skill that a step or a member names, for the checks of the catalog.
#[derive(Debug, Clone, Copy)]
pub struct NamedSkill<'a> {
    pub skill: &'a str,
    /// The id of the step or the member that names it.
    pub step: &'a str,
    /// Whether that is a fan-out step.
    pub fans_out: bool,
    /// The line of the `skills` key that names it.
    pub line: usize,
}

impl Workflow {
    /// Each skill that the document names, also in a subflow and in a member.
    /// Those of an include are of its own document.
    pub fn skills(&self) -> Vec<NamedSkill<'_>> {
        fn of_list<'a>(entries: &'a [WorkflowEntry], named: &mut Vec<NamedSkill<'a>>) {
            for entry in entries {
                let WorkflowEntry::Step(step) = entry else {
                    continue;
                };
                let own = (&step.id, &step.skills, step.subflow.is_some(), step.lines);
                let members = step
                    .members
                    .iter()
                    .map(|m| (&m.id, &m.skills, false, m.lines));
                for (id, skills, fans_out, lines) in std::iter::once(own).chain(members) {
                    named.extend(skills.iter().map(|skill| NamedSkill {
                        skill,
                        step: id,
                        fans_out,
                        line: lines.skills,
                    }));
                }
                of_list(step.subflow.as_deref().unwrap_or_default(), named);
            }
        }
        let mut named = Vec::new();
        of_list(&self.steps, &mut named);
        named
    }
}

/// One entry of a list of steps.
#[derive(Debug, Clone)]
pub enum WorkflowEntry {
    Step(Box<WorkflowStep>),
    Include(WorkflowInclude),
}

/// An entry that the steps of another workflow take the place of.
#[derive(Debug, Clone)]
pub struct WorkflowInclude {
    pub workflow: String,
    line: usize,
}

/// One step of a workflow. It is an agent step, which one agent works, or a
/// parallel step, which has `members`. An agent step with a `subflow` is a
/// fan-out step.
#[derive(Debug, Clone, Default)]
pub struct WorkflowStep {
    /// Kebab-case, unique within its list of steps.
    pub id: String,
    /// The display title: the id where the document named none.
    pub title: String,
    /// Empty where the document named none.
    pub description: String,
    /// The skills an agent on this step loads.
    pub skills: Vec<String>,
    /// The capability band the step allows: every `ModelRank` planning may
    /// staff it on, unordered. Empty where the document named none.
    pub ranks: Vec<ModelRank>,
    /// The step above whose session this step runs in, where the document
    /// named one.
    pub session: Option<String>,
    /// What the step waits for before the next one starts, in the order of
    /// the document: none, one, or `approved` with another one.
    pub gates: Vec<StepGate>,
    /// The steps of each subtask of a fan-out step.
    pub subflow: Option<Vec<WorkflowEntry>>,
    /// The members of a parallel step, two or more. Empty for an agent step.
    pub members: Vec<WorkflowMember>,
    pub lines: StepLines,
}

/// The lines of the document that a check after the parse can refuse. Each is
/// 0 where the step has no such key.
#[derive(Debug, Clone, Copy, Default)]
pub struct StepLines {
    id: usize,
    session: usize,
    skills: usize,
}

/// One member of a parallel step: the work of one agent.
#[derive(Debug, Clone)]
pub struct WorkflowMember {
    /// Kebab-case, unique within the list that holds the parallel step.
    pub id: String,
    pub title: String,
    pub description: String,
    pub skills: Vec<String>,
    pub ranks: Vec<ModelRank>,
    lines: StepLines,
}

impl WorkflowStep {
    /// Each id that the step puts in its list, with its line: its own, and
    /// that of each member.
    fn ids(&self) -> impl Iterator<Item = (&str, usize)> {
        let members = self.members.iter().map(|m| (m.id.as_str(), m.lines.id));
        std::iter::once((self.id.as_str(), self.lines.id)).chain(members)
    }
}

/// A document that breaks a rule of the syntax, named by the line it broke
/// the rule on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkflowParseError {
    /// One-based line number.
    pub line: usize,
    pub message: String,
}

impl fmt::Display for WorkflowParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for WorkflowParseError {}

fn fail(line: usize, message: impl Into<String>) -> WorkflowParseError {
    WorkflowParseError {
        line,
        message: message.into(),
    }
}

/// Kebab-case: one or more lowercase letters and digits, separated by single
/// hyphens. No leading, trailing or doubled hyphen.
pub(crate) fn is_kebab_case(s: &str) -> bool {
    !s.is_empty()
        && s.split('-').all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}

/// `text` with each run of white space as one space, and none at an end.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What each save and each parse says to a document in the text form. A
/// daemon of the release before pushes its workflows in that form, and its
/// user reads this as the reason of the failed push (hosts).
const TEXT_FORM: &str = "a workflow document is YAML, and this is the text form of an earlier \
                         release; if another Ariadne daemon sent it, update that daemon";

const TOP_KEYS: &[&str] = &["name", "description", "steps"];
const STEP_KEYS: &[&str] = &[
    "id",
    "title",
    "description",
    "skills",
    "ranks",
    "session",
    "gate",
    "subflow",
    "parallel",
];
const PARALLEL_KEYS: &[&str] = &["id", "title", "description", "parallel"];
const MEMBER_KEYS: &[&str] = &["id", "title", "description", "skills", "ranks"];

/// Parse a workflow document, as `workflows` states its form.
///
/// A document that breaks a rule is refused with the line it broke the rule
/// on and one sentence, rather than partially parsed. What needs the other
/// workflows is not checked here: [`WorkflowCatalog::expand`] does it.
pub fn parse(text: &str) -> Result<Workflow, WorkflowParseError> {
    if let Some(line) = text_form::header(text) {
        return Err(fail(line, TEXT_FORM));
    }
    let root = yaml::read(text)?;
    let Value::Map(entries) = &root.value else {
        return Err(fail(
            root.line,
            "a workflow document is a YAML mapping with the keys name and steps",
        ));
    };
    let keys = Keys {
        entries,
        line: root.line,
        owner: "a workflow document",
    };
    keys.only(TOP_KEYS)?;
    let workflow = Workflow {
        name: keys.kebab_case("name")?,
        description: keys.text("description")?,
        steps: step_list(keys.required("steps")?)?,
        name_line: keys.line_of("name"),
    };
    includes::expand_list(&workflow.steps, None, &mut Vec::new())?;
    Ok(workflow)
}

/// The keys of one mapping.
struct Keys<'a> {
    entries: &'a [Entry],
    line: usize,
    /// What the mapping is, for a refusal.
    owner: &'static str,
}

impl<'a> Keys<'a> {
    fn get(&self, key: &str) -> Option<&'a Entry> {
        self.entries.iter().find(|entry| entry.key == key)
    }

    fn required(&self, key: &str) -> Result<&'a Entry, WorkflowParseError> {
        self.get(key)
            .ok_or_else(|| fail(self.line, format!("{} needs the key {key}", self.owner)))
    }

    /// Refuse each key that is not in `keys`.
    fn only(&self, keys: &[&str]) -> Result<(), WorkflowParseError> {
        match self
            .entries
            .iter()
            .find(|entry| !keys.contains(&entry.key.as_str()))
        {
            Some(entry) => Err(fail(
                entry.line,
                format!("{} takes no key {}", self.owner, entry.key),
            )),
            None => Ok(()),
        }
    }

    fn text(&self, key: &str) -> Result<Option<String>, WorkflowParseError> {
        self.get(key).map(text).transpose()
    }

    fn kebab_case(&self, key: &str) -> Result<String, WorkflowParseError> {
        let entry = self.required(key)?;
        let value = text(entry)?;
        if !is_kebab_case(&value) {
            return Err(fail(
                entry.line,
                format!("the {key} {value} must be kebab-case"),
            ));
        }
        Ok(value)
    }

    fn skills(&self) -> Result<Vec<String>, WorkflowParseError> {
        let skills = self.get("skills").map(texts).transpose()?;
        Ok(skills.unwrap_or_default())
    }

    fn ranks(&self) -> Result<Vec<ModelRank>, WorkflowParseError> {
        let Some(entry) = self.get("ranks") else {
            return Ok(Vec::new());
        };
        let mut ranks = Vec::new();
        for word in texts(entry)? {
            let rank: ModelRank = word.parse().map_err(|e: String| fail(entry.line, e))?;
            if ranks.contains(&rank) {
                return Err(fail(
                    entry.line,
                    format!("the ranks list repeats rank {word}"),
                ));
            }
            ranks.push(rank);
        }
        if ranks.is_empty() {
            return Err(fail(entry.line, "the ranks list needs one rank or more"));
        }
        Ok(ranks)
    }

    fn gates(&self) -> Result<Vec<StepGate>, WorkflowParseError> {
        let Some(entry) = self.get("gate") else {
            return Ok(Vec::new());
        };
        let words = match &entry.value.value {
            Value::List(_) => texts(entry)?,
            _ => vec![text(entry)?],
        };
        let gates = words
            .iter()
            .map(|word| {
                StepGate::from_document_word(word)
                    .ok_or_else(|| fail(entry.line, format!("unknown gate: {word}")))
            })
            .collect::<Result<Vec<_>, _>>()?;
        match gates[..] {
            [_]
            | [StepGate::Approved, StepGate::Committed | StepGate::Pushed]
            | [StepGate::Committed | StepGate::Pushed, StepGate::Approved] => Ok(gates),
            _ => Err(fail(
                entry.line,
                "a gate list takes one gate, or approved with committed or pushed",
            )),
        }
    }

    fn line_of(&self, key: &str) -> usize {
        self.get(key).map_or(0, |entry| entry.line)
    }

    fn lines(&self) -> StepLines {
        StepLines {
            id: self.line_of("id"),
            session: self.line_of("session"),
            skills: self.line_of("skills"),
        }
    }
}

/// The value of a key that takes one text.
fn text(entry: &Entry) -> Result<String, WorkflowParseError> {
    match &entry.value.value {
        Value::Text(text) if !text.is_empty() => Ok(text.clone()),
        Value::Text(_) => Err(fail(
            entry.line,
            format!("the key {} has no value", entry.key),
        )),
        _ => Err(fail(
            entry.line,
            format!("the key {} takes one text", entry.key),
        )),
    }
}

/// The value of a key that takes a list of texts.
fn texts(entry: &Entry) -> Result<Vec<String>, WorkflowParseError> {
    let refused = || {
        fail(
            entry.line,
            format!("the key {} takes a list of words, as [a, b]", entry.key),
        )
    };
    list(entry)?
        .iter()
        .map(|item| match &item.value {
            Value::Text(text) if !text.is_empty() => Ok(text.clone()),
            _ => Err(refused()),
        })
        .collect()
}

fn list(entry: &Entry) -> Result<&[Node], WorkflowParseError> {
    match &entry.value.value {
        Value::List(items) => Ok(items),
        Value::Text(text) if text.is_empty() => Err(fail(
            entry.line,
            format!("the key {} has no value", entry.key),
        )),
        _ => Err(fail(
            entry.line,
            format!("the key {} takes a list", entry.key),
        )),
    }
}

/// The entries of `steps` or of a `subflow`.
fn step_list(entry: &Entry) -> Result<Vec<WorkflowEntry>, WorkflowParseError> {
    let items = list(entry)?;
    if items.is_empty() {
        return Err(fail(
            entry.line,
            format!("the key {} needs at least one step", entry.key),
        ));
    }
    let entries = items
        .iter()
        .map(step_entry)
        .collect::<Result<Vec<_>, _>>()?;
    if let Some(WorkflowEntry::Step(first)) = entries.first()
        && !first.members.is_empty()
    {
        return Err(fail(
            items[0].line,
            format!("the first step of a list is no parallel step: {}", first.id),
        ));
    }
    Ok(entries)
}

fn step_entry(node: &Node) -> Result<WorkflowEntry, WorkflowParseError> {
    let Value::Map(entries) = &node.value else {
        return Err(fail(
            node.line,
            "an entry of a list of steps is a mapping with an id or an include",
        ));
    };
    let mut keys = Keys {
        entries,
        line: node.line,
        owner: "a step",
    };
    if let Some(include) = keys.get("include") {
        if let Some(second) = entries.get(1) {
            return Err(fail(
                second.line,
                "an include takes no other key than include",
            ));
        }
        return Ok(WorkflowEntry::Include(WorkflowInclude {
            workflow: text(include)?,
            line: include.line,
        }));
    }
    keys.only(STEP_KEYS)?;
    let parallel = keys.get("parallel");
    if parallel.is_some() {
        keys.owner = "a parallel step";
        keys.only(PARALLEL_KEYS)?;
    }
    let id = keys.kebab_case("id")?;
    if let (Some(ranks), Some(session)) = (keys.get("ranks"), keys.get("session")) {
        return Err(fail(
            ranks.line.max(session.line),
            format!("step {id} names both ranks and session"),
        ));
    }
    let gates = keys.gates()?;
    let subflow = keys.get("subflow").map(step_list).transpose()?;
    if subflow.is_some() && gates.iter().any(StepGate::lands) {
        return Err(fail(
            keys.line_of("gate"),
            format!("step {id} has a subflow, and such a step takes no landing gate"),
        ));
    }
    Ok(WorkflowEntry::Step(Box::new(WorkflowStep {
        title: keys.text("title")?.unwrap_or_else(|| id.clone()),
        description: keys.text("description")?.unwrap_or_default(),
        skills: keys.skills()?,
        ranks: keys.ranks()?,
        session: keys.text("session")?,
        gates,
        subflow,
        members: match parallel {
            Some(parallel) => members(parallel, node.line)?,
            None => Vec::new(),
        },
        lines: keys.lines(),
        id,
    })))
}

/// The members of a parallel step that starts on line `step`.
fn members(parallel: &Entry, step: usize) -> Result<Vec<WorkflowMember>, WorkflowParseError> {
    let members = list(parallel)?
        .iter()
        .map(|node| {
            let Value::Map(entries) = &node.value else {
                return Err(fail(
                    node.line,
                    "a member of a parallel step is a mapping with an id",
                ));
            };
            let keys = Keys {
                entries,
                line: node.line,
                owner: "a member of a parallel step",
            };
            keys.only(MEMBER_KEYS)?;
            let id = keys.kebab_case("id")?;
            Ok(WorkflowMember {
                title: keys.text("title")?.unwrap_or_else(|| id.clone()),
                description: keys.text("description")?.unwrap_or_default(),
                skills: keys.skills()?,
                ranks: keys.ranks()?,
                lines: keys.lines(),
                id,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    if members.len() < 2 {
        return Err(fail(step, "a parallel step needs two members or more"));
    }
    Ok(members)
}

#[cfg(test)]
mod tests;
