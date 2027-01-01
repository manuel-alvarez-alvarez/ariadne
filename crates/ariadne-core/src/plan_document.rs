//! The plan document of a goal (plan-documents): one Markdown text with fixed
//! headings that holds the decisions of a plan and one section for each task.
//!
//! [`parse`] reads a whole document and reports every problem it finds with
//! its line, in place of ending at the first one: a document that has
//! problems is stored too, and the user repairs it in place. What a goal, a
//! host or a catalog must answer is the daemon's to check; everything the
//! text alone says is checked here.

use std::collections::{HashMap, HashSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::workflow::is_kebab_case;

/// The longest key a task takes.
const KEY_MAX: usize = 32;

/// Who saved a revision of a plan document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum PlanDocumentAuthor {
    User,
    Orchestrator,
}

crate::wire_enum! { PlanDocumentAuthor, "plan document author", [
    User = "user",
    Orchestrator = "orchestrator",
]}

/// A task that the approval of a plan document created.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ApprovedPlanTask {
    /// The key of the task in the document.
    pub key: String,
    /// The id of the task.
    pub id: String,
}

/// One thing that is wrong in a plan document, and where.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct PlanProblem {
    /// One-based line number.
    pub line: usize,
    pub message: String,
}

impl PlanProblem {
    pub fn new(line: usize, message: impl Into<String>) -> Self {
        Self {
            line,
            message: message.into(),
        }
    }
}

/// A value of the document with the one-based line that holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Located<T> {
    pub line: usize,
    pub value: T,
}

/// A parsed plan document. Where [`parse`] reported no problem, each required
/// part is present; else a part that the text lacks is empty here.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlanDocument {
    pub title: String,
    pub summary: String,
    pub decisions: String,
    pub tasks: Vec<PlanTask>,
}

/// One task of a plan document.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlanTask {
    /// The line of the task heading.
    pub line: usize,
    /// Kebab-case, unique in the document.
    pub key: String,
    pub title: String,
    pub objective: String,
    pub criteria: String,
    pub interfaces: String,
    pub out_of_scope: String,
    /// The host, where the task names one: `local` or the name of a host.
    pub host: Option<Located<String>>,
    /// The keys of the tasks that must finish before this one starts.
    pub depends_on: Vec<String>,
    pub agents: Vec<PlanAgent>,
}

impl PlanTask {
    /// The ticket: the text of the four ticket sections, each under its
    /// heading. A section with no text says `None`.
    pub fn ticket(&self) -> String {
        let texts = [
            &self.objective,
            &self.criteria,
            &self.interfaces,
            &self.out_of_scope,
        ];
        let sections: Vec<String> = TASK_SECTIONS
            .iter()
            .zip(texts)
            .map(|(name, text)| {
                let text = if text.is_empty() { "None" } else { text };
                format!("## {name}\n\n{text}")
            })
            .collect();
        sections.join("\n\n")
    }
}

/// The agent of one column of a task.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlanAgent {
    /// The line of the agent heading.
    pub line: usize,
    /// The id of the workflow column that the agent works.
    pub column: String,
    /// `<agent>:<model>`. None only where a problem says so.
    pub model: Option<Located<String>>,
    pub effort: Option<Located<String>>,
    /// The skills, in the order the agent loads them. None where the entry
    /// names none: the agent then takes the ones of its column.
    pub skills: Option<Located<Vec<String>>>,
    pub brief: Option<String>,
}

/// The level 2 sections before the tasks, in order.
const SECTIONS: [&str; 2] = ["Summary", "Decisions"];
/// The level 3 sections of a task, in order.
const TASK_SECTIONS: [&str; 5] = [
    "Objective",
    "Criteria",
    "Interfaces",
    "Out of scope",
    "Agents",
];
const AGENTS: usize = 4;

/// Where a line that is no heading belongs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// Under no section: before the title, or between it and the first one.
    Outside,
    /// Under a heading that a problem reported: its text says nothing more.
    Ignored,
    Section(usize),
    TaskFields,
    TaskSection(usize),
    Agent,
}

/// A code block that is open: its character, its length and its line.
struct Fence {
    mark: char,
    length: usize,
    line: usize,
}

/// The run of backticks or tildes that `line` starts with, where it is long
/// enough to open or close a code block, and what follows it.
fn fence_run(line: &str) -> Option<(char, usize, &str)> {
    let line = line.trim_start();
    let mark = line.chars().next().filter(|c| ['`', '~'].contains(c))?;
    let rest = line.trim_start_matches(mark);
    let length = line.len() - rest.len();
    (length >= 3).then_some((mark, length, rest))
}

/// The level and the text of a Markdown heading, or none.
fn heading(line: &str) -> Option<(usize, &str)> {
    let start = line.trim_start_matches(' ');
    if line.len() - start.len() > 3 {
        return None;
    }
    let text = start.trim_start_matches('#');
    let level = start.len() - text.len();
    ((1..=6).contains(&level) && (text.is_empty() || text.starts_with([' ', '\t'])))
        .then(|| (level, text.trim()))
}

/// The lines as one text, without the blank ones around it.
fn text_of(lines: &[&str]) -> String {
    let from = lines
        .iter()
        .position(|line| !line.trim().is_empty())
        .unwrap_or(lines.len());
    lines[from..].join("\n").trim_end().to_string()
}

/// A task while its section is read.
#[derive(Default)]
struct TaskBuilder<'a> {
    task: PlanTask,
    depends_on: Option<Located<Vec<String>>>,
    seen: Vec<usize>,
    texts: [Vec<&'a str>; AGENTS],
    /// The heading lines of the agents with a `Model:` that has no value.
    empty_models: Vec<usize>,
    /// The brief lines of the agent that is read now.
    brief: Option<Vec<&'a str>>,
}

#[derive(Default)]
struct Parser<'a> {
    problems: Vec<PlanProblem>,
    title: Option<Located<String>>,
    seen: Vec<usize>,
    texts: [Vec<&'a str>; SECTIONS.len()],
    tasks: Vec<TaskBuilder<'a>>,
}

impl<'a> Parser<'a> {
    fn problem(&mut self, line: usize, message: impl Into<String>) {
        self.problems.push(PlanProblem::new(line, message));
    }

    /// Note that section `at` of `names` starts, and report one that repeats
    /// or that stands after a later one. False for a repeated one.
    fn section(&mut self, line: usize, names: &[&str], at: usize, in_task: bool) -> bool {
        let seen = match self.tasks.last_mut() {
            Some(task) if in_task => &mut task.seen,
            _ => &mut self.seen,
        };
        let repeats = seen.contains(&at);
        let later = seen.iter().copied().find(|other| *other > at);
        seen.push(at);
        if repeats {
            self.problem(line, format!("the {} section is here twice", names[at]));
        } else if let Some(later) = later {
            self.problem(
                line,
                format!(
                    "the {} section comes before the {} section",
                    names[at], names[later]
                ),
            );
        }
        !repeats
    }

    fn heading(&mut self, line: usize, level: usize, text: &'a str) -> Place {
        self.end_brief(line);
        match level {
            1 => self.title_heading(line, text),
            2 => match text
                .strip_prefix("Task")
                .filter(|rest| rest.is_empty() || rest.starts_with([' ', '\t', ':']))
            {
                Some(rest) => self.task_heading(line, rest.trim()),
                None => self.section_heading(line, text),
            },
            3 => self.task_section_heading(line, text),
            _ => self.agent_heading(line, text),
        }
    }

    fn title_heading(&mut self, line: usize, text: &str) -> Place {
        if self.title.is_some() {
            self.problem(line, "the document has one title, on its first line");
            return Place::Ignored;
        }
        let title = text.strip_prefix("Plan:").map(str::trim).unwrap_or("");
        if title.is_empty() {
            self.problem(line, "write the title as `# Plan: <goal title>`");
        }
        if !self.seen.is_empty() || !self.tasks.is_empty() {
            self.problem(line, "the title comes before each section");
        }
        self.title = Some(Located {
            line,
            value: title.to_string(),
        });
        Place::Outside
    }

    fn section_heading(&mut self, line: usize, text: &str) -> Place {
        let Some(at) = SECTIONS.iter().position(|name| *name == text) else {
            self.problem(
                line,
                format!(
                    "unknown section `{text}`; the sections are Summary, Decisions and \
                     `Task <key>: <title>`"
                ),
            );
            return Place::Ignored;
        };
        if !self.tasks.is_empty() {
            self.problem(line, format!("the {text} section comes before the tasks"));
        }
        match self.section(line, &SECTIONS, at, false) {
            true => Place::Section(at),
            false => Place::Ignored,
        }
    }

    fn task_heading(&mut self, line: usize, text: &str) -> Place {
        let (key, title) = text.split_once(':').unwrap_or((text, ""));
        let (key, title) = (key.trim(), title.trim());
        if key.is_empty() || title.is_empty() {
            self.problem(line, "write a task as `## Task <key>: <title>`");
        }
        if !key.is_empty() {
            if !is_kebab_case(key) || key.len() > KEY_MAX {
                self.problem(
                    line,
                    format!(
                        "task key `{key}` must be lowercase letters, digits and single hyphens, \
                         {KEY_MAX} characters at most"
                    ),
                );
            }
            if let Some(first) = self.tasks.iter().find(|other| other.task.key == key) {
                let first = first.task.line;
                self.problem(
                    line,
                    format!("task key `{key}` is used on line {first} already"),
                );
            }
        }
        self.tasks.push(TaskBuilder {
            task: PlanTask {
                line,
                key: key.to_string(),
                title: title.to_string(),
                ..PlanTask::default()
            },
            ..TaskBuilder::default()
        });
        Place::TaskFields
    }

    fn task_section_heading(&mut self, line: usize, text: &str) -> Place {
        let Some(at) = TASK_SECTIONS.iter().position(|name| *name == text) else {
            self.problem(
                line,
                format!(
                    "unknown task section `{text}`; the sections are {}",
                    TASK_SECTIONS.join(", ")
                ),
            );
            return Place::Ignored;
        };
        match self.section(line, &TASK_SECTIONS, at, true) {
            true => Place::TaskSection(at),
            false => Place::Ignored,
        }
    }

    fn agent_heading(&mut self, line: usize, column: &str) -> Place {
        if column.is_empty() {
            self.problem(line, "write an agent as `#### <column>`");
        } else if self.agents().iter().any(|agent| agent.column == column) {
            self.problem(line, format!("column {column} is staffed twice"));
        }
        self.agents().push(PlanAgent {
            line,
            column: column.to_string(),
            ..PlanAgent::default()
        });
        Place::Agent
    }

    /// The agents of the task that is read now.
    fn agents(&mut self) -> &mut Vec<PlanAgent> {
        &mut self.tasks.last_mut().expect("inside a task").task.agents
    }

    fn text(&mut self, line: usize, text: &'a str, place: Place) {
        match place {
            Place::Section(at) => self.texts[at].push(text),
            Place::TaskSection(at) if at < AGENTS => {
                self.tasks.last_mut().expect("inside a task").texts[at].push(text);
            }
            Place::Agent
                if let Some(brief) = &mut self.tasks.last_mut().expect("inside a task").brief =>
            {
                brief.push(text);
            }
            Place::Ignored => {}
            _ if text.trim().is_empty() => {}
            Place::Outside => self.problem(line, "this text is in no section"),
            Place::TaskFields => self.task_field(line, text),
            Place::TaskSection(_) => {
                self.problem(line, "write each agent under a `#### <column>` heading");
            }
            Place::Agent => self.agent_field(line, text),
        }
    }

    /// The value of the field `name`, where it has one and has it once.
    fn value(&mut self, line: usize, name: &str, value: &str, repeats: bool) -> Option<String> {
        if repeats {
            self.problem(line, format!("`{name}` is here twice"));
            return None;
        }
        if value.is_empty() {
            self.problem(line, format!("`{name}` has no value"));
            return None;
        }
        Some(value.to_string())
    }

    /// The names of a comma-separated list, each one once.
    fn names(&mut self, line: usize, name: &str, value: &str) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for part in value.split(',').map(str::trim) {
            if part.is_empty() {
                self.problem(line, format!("`{name}` has an empty name in its list"));
            } else if names.iter().any(|known| known == part) {
                self.problem(line, format!("`{name}` names {part} twice"));
            } else {
                names.push(part.to_string());
            }
        }
        names
    }

    fn task_field(&mut self, line: usize, text: &str) {
        let (name, value) = text.split_once(':').unwrap_or((text, ""));
        let (name, value) = (name.trim(), value.trim());
        if name == "Repository" {
            self.problem(
                line,
                "a goal has one repository; remove this `Repository:` line",
            );
            return;
        }
        let builder = self.tasks.last().expect("inside a task");
        let repeats = match name {
            "Host" => builder.task.host.is_some(),
            "Depends on" => builder.depends_on.is_some(),
            _ => {
                self.problem(
                    line,
                    "only `Host:` and `Depends on:` stand between a task heading and its \
                     Objective section",
                );
                return;
            }
        };
        let Some(value) = self.value(line, name, value, repeats) else {
            return;
        };
        if name == "Depends on" {
            let value = self.names(line, name, &value);
            let builder = self.tasks.last_mut().expect("inside a task");
            builder.depends_on = Some(Located { line, value });
            return;
        }
        let task = &mut self.tasks.last_mut().expect("inside a task").task;
        task.host = Some(Located { line, value });
    }

    fn agent_field(&mut self, line: usize, text: &'a str) {
        let (name, value) = text.split_once(':').unwrap_or((text, ""));
        let (name, value) = (name.trim(), value.trim());
        let agent = self.agents().last().expect("inside an agent");
        let repeats = match name {
            "Model" => agent.model.is_some(),
            "Effort" => agent.effort.is_some(),
            "Skills" => agent.skills.is_some(),
            // Each line from here to the next heading is the brief.
            "Brief" => {
                self.tasks.last_mut().expect("inside a task").brief = Some(vec![value]);
                return;
            }
            _ => {
                self.problem(
                    line,
                    "an agent has the fields `Model:`, `Effort:`, `Skills:` and, as the last one, \
                     `Brief:`",
                );
                return;
            }
        };
        // Reported on its own line, so not as an agent that names no model too.
        if name == "Model" && value.is_empty() {
            let heading = agent.line;
            let builder = self.tasks.last_mut().expect("inside a task");
            builder.empty_models.push(heading);
        }
        let Some(value) = self.value(line, name, value, repeats) else {
            return;
        };
        if name == "Skills" {
            let value = self.names(line, name, &value);
            self.agents().last_mut().expect("inside an agent").skills =
                Some(Located { line, value });
            return;
        }
        let agent = self.agents().last_mut().expect("inside an agent");
        let field = match name {
            "Effort" => &mut agent.effort,
            _ => &mut agent.model,
        };
        *field = Some(Located { line, value });
    }

    /// Give the brief that was read to its agent. `line` is the one after it.
    fn end_brief(&mut self, line: usize) {
        let Some(brief) = self.tasks.last_mut().and_then(|task| task.brief.take()) else {
            return;
        };
        let text = text_of(&brief);
        if text.is_empty() {
            self.problem(line - brief.len(), "`Brief` has no value");
            return;
        }
        self.agents().last_mut().expect("inside an agent").brief = Some(text);
    }

    fn finish(mut self, end: usize) -> (PlanDocument, Vec<PlanProblem>) {
        self.end_brief(end);
        let top = self.title.as_ref().map_or(1, |title| title.line);
        if self.title.is_none() {
            self.problem(1, "the document has no title: write `# Plan: <goal title>`");
        }
        for (at, name) in SECTIONS.iter().enumerate() {
            if !self.seen.contains(&at) {
                self.problem(top, format!("the document has no {name} section"));
            }
        }
        if self.tasks.is_empty() {
            self.problem(top, "the document has no task");
        }
        let builders = std::mem::take(&mut self.tasks);
        self.check_dependencies(&builders);
        let tasks = builders
            .into_iter()
            .map(|builder| self.finish_task(builder))
            .collect();
        self.problems.sort_by_key(|problem| problem.line);
        let plan = PlanDocument {
            title: self.title.map(|title| title.value).unwrap_or_default(),
            summary: text_of(&self.texts[0]),
            decisions: text_of(&self.texts[1]),
            tasks,
        };
        (plan, self.problems)
    }

    fn finish_task(&mut self, builder: TaskBuilder<'a>) -> PlanTask {
        let mut task = builder.task;
        let [objective, criteria, interfaces, out_of_scope] =
            builder.texts.map(|lines| text_of(&lines));
        for (at, name) in TASK_SECTIONS.iter().enumerate() {
            if !builder.seen.contains(&at) {
                self.problem(task.line, format!("the task has no {name} section"));
            }
        }
        for (at, text) in [&objective, &criteria].into_iter().enumerate() {
            if builder.seen.contains(&at) && text.is_empty() {
                self.problem(
                    task.line,
                    format!("the {} section of the task is empty", TASK_SECTIONS[at]),
                );
            }
        }
        for agent in &task.agents {
            if agent.model.is_none() && !builder.empty_models.contains(&agent.line) {
                self.problem(
                    agent.line,
                    format!(
                        "the agent of column {} has no `Model: <agent>:<model>`",
                        agent.column
                    ),
                );
            }
        }
        task.objective = objective;
        task.criteria = criteria;
        task.interfaces = interfaces;
        task.out_of_scope = out_of_scope;
        task.depends_on = builder
            .depends_on
            .map(|keys| keys.value)
            .unwrap_or_default();
        task
    }

    /// Each dependency names another task of the document, and no task waits
    /// for itself through the others.
    fn check_dependencies(&mut self, tasks: &[TaskBuilder<'a>]) {
        let mut edges: HashMap<&str, &[String]> = HashMap::new();
        for builder in tasks {
            if let Some(keys) = &builder.depends_on {
                edges.entry(&builder.task.key).or_insert(&keys.value);
            }
        }
        for builder in tasks {
            let Some(keys) = &builder.depends_on else {
                continue;
            };
            for key in &keys.value {
                if *key == builder.task.key {
                    self.problem(keys.line, format!("task {key} cannot depend on itself"));
                } else if !tasks.iter().any(|other| other.task.key == *key) {
                    self.problem(keys.line, format!("no task has the key {key}"));
                }
            }
        }
        let mut reported: HashSet<&str> = HashSet::new();
        for builder in tasks {
            let key = builder.task.key.as_str();
            let Some(keys) = &builder.depends_on else {
                continue;
            };
            if reported.contains(key) {
                continue;
            }
            if let Some(cycle) = cycle_of(key, &edges) {
                self.problem(
                    keys.line,
                    format!("dependency cycle: {} -> {key}", cycle.join(" -> ")),
                );
                reported.extend(cycle);
            }
        }
    }
}

/// The shortest way from `key` back to itself through two tasks or more, as
/// the keys on it from `key` on.
fn cycle_of<'k>(key: &'k str, edges: &HashMap<&'k str, &'k [String]>) -> Option<Vec<&'k str>> {
    let mut paths = VecDeque::from([vec![key]]);
    let mut seen = HashSet::new();
    while let Some(path) = paths.pop_front() {
        let last = *path.last().expect("a path has a key");
        for next in edges.get(last).copied().unwrap_or_default() {
            if next == key && path.len() > 1 {
                return Some(path);
            }
            if next != key && seen.insert(next.as_str()) {
                let mut longer = path.clone();
                longer.push(next);
                paths.push_back(longer);
            }
        }
    }
    None
}

/// Read a plan document, as `plan-documents` states its format:
/// what the text holds, and each problem in the order of its lines.
pub fn parse(text: &str) -> (PlanDocument, Vec<PlanProblem>) {
    let mut parser = Parser::default();
    let mut place = Place::Outside;
    let mut fence: Option<Fence> = None;
    let mut end = 1;
    for (line, text) in text.lines().enumerate().map(|(at, text)| (at + 1, text)) {
        end = line + 1;
        if let Some(open) = &fence {
            if fence_run(text).is_some_and(|(mark, length, rest)| {
                mark == open.mark && length >= open.length && rest.trim().is_empty()
            }) {
                fence = None;
            }
        } else if let Some((mark, length, rest)) = fence_run(text)
            && !(mark == '`' && rest.contains('`'))
        {
            fence = Some(Fence { mark, length, line });
        } else if let Some((level, title)) = heading(text)
            && match level {
                1 | 2 => true,
                3 => !parser.tasks.is_empty(),
                4 => place == Place::Agent || place == Place::TaskSection(AGENTS),
                _ => false,
            }
        {
            place = parser.heading(line, level, title);
            continue;
        }
        parser.text(line, text, place);
    }
    if let Some(open) = fence {
        parser.problem(open.line, "the code block that starts here has no end");
    }
    parser.finish(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHOLE: &str = r#"# Plan: Ship the widget

## Summary
Two tasks ship the widget.

### Why now
The old one breaks.

## Decisions
- Keep the old route.

## Task store: Store the widget

Host: build-1

### Objective
A widget is stored.

### Criteria
1. The store keeps a widget.

```sh
# not a heading
## Task fake: not a task
```

### Interfaces
None.

### Out of scope
The page.

### Agents
#### develop
Model: claude-acp:claude-opus-5
Effort: high
Skills: coding, documentation
Brief: Read the store first.

Then:
- write the test
- write the code

#### review
Model: codex-acp:gpt:latest

## Task page: Show the widget: a page
Depends on: store

### Objective
A page shows it.
### Criteria
1. It shows.
### Interfaces
### Out of scope
### Agents
#### develop
Model: codex-acp:o3
"#;

    fn located<T>(line: usize, value: T) -> Option<Located<T>> {
        Some(Located { line, value })
    }

    /// The problems of `WHOLE` with `from` replaced by `to`.
    fn problems(from: &str, to: &str) -> Vec<(usize, String)> {
        assert!(WHOLE.contains(from), "{from}");
        problems_of(&WHOLE.replacen(from, to, 1))
    }

    fn problems_of(text: &str) -> Vec<(usize, String)> {
        parse(text)
            .1
            .into_iter()
            .map(|problem| (problem.line, problem.message))
            .collect()
    }

    /// The one problem that `to` makes in the place of `from`.
    fn problem(from: &str, to: &str) -> (usize, String) {
        let found = problems(from, to);
        assert_eq!(found.len(), 1, "{found:?}");
        found.into_iter().next().unwrap()
    }

    /// The ticket of a task is its four ticket sections, in their order.
    #[test]
    fn a_ticket_is_the_text_of_the_four_ticket_sections() {
        let task = PlanTask {
            objective: "One.".into(),
            criteria: "1. Two.\n\n#### Note\nThree.".into(),
            out_of_scope: "Four.".into(),
            ..PlanTask::default()
        };
        assert_eq!(
            task.ticket(),
            "## Objective\n\nOne.\n\n## Criteria\n\n1. Two.\n\n#### Note\nThree.\n\n\
             ## Interfaces\n\nNone\n\n## Out of scope\n\nFour."
        );
    }

    #[test]
    fn a_whole_document_parses_into_its_tasks_and_agents() {
        let (plan, problems) = parse(WHOLE);
        assert_eq!(problems, []);
        assert_eq!(plan.title, "Ship the widget");
        assert_eq!(
            plan.summary,
            "Two tasks ship the widget.\n\n### Why now\nThe old one breaks."
        );
        assert_eq!(plan.decisions, "- Keep the old route.");
        assert_eq!(plan.tasks.len(), 2);

        let store = &plan.tasks[0];
        assert_eq!((store.line, store.key.as_str()), (12, "store"));
        assert_eq!(store.title, "Store the widget");
        assert_eq!(store.host, located(14, "build-1".to_string()));
        assert_eq!(store.depends_on, Vec::<String>::new());
        assert_eq!(store.objective, "A widget is stored.");
        assert_eq!(
            store.criteria,
            "1. The store keeps a widget.\n\n```sh\n# not a heading\n## Task fake: not a task\n```"
        );
        assert_eq!(store.interfaces, "None.");
        assert_eq!(store.out_of_scope, "The page.");
        assert_eq!(
            store.agents[0],
            PlanAgent {
                line: 34,
                column: "develop".into(),
                model: located(35, "claude-acp:claude-opus-5".into()),
                effort: located(36, "high".into()),
                skills: located(37, vec!["coding".into(), "documentation".into()]),
                brief: Some(
                    "Read the store first.\n\nThen:\n- write the test\n- write the code".into()
                ),
            }
        );
        assert_eq!(
            store.agents[1],
            PlanAgent {
                line: 44,
                column: "review".into(),
                model: located(45, "codex-acp:gpt:latest".into()),
                ..PlanAgent::default()
            }
        );

        let page = &plan.tasks[1];
        assert_eq!(page.title, "Show the widget: a page");
        assert_eq!(page.host, None);
        assert_eq!(page.depends_on, ["store"]);
        assert_eq!(page.interfaces, "");
    }

    #[test]
    fn an_empty_document_names_each_part_it_lacks() {
        let found = problems_of("");
        assert!(found.iter().all(|(line, _)| *line == 1), "{found:?}");
        for part in ["title", "Summary", "Decisions", "task"] {
            assert!(
                found.iter().any(|(_, message)| message.contains(part)),
                "{part}: {found:?}"
            );
        }
        assert_eq!(found.len(), 4);
    }

    #[test]
    fn a_missing_a_repeated_and_a_misplaced_section_are_problems() {
        assert_eq!(
            problem("### Interfaces\nNone.\n", ""),
            (12, "the task has no Interfaces section".into())
        );
        assert_eq!(
            problem("## Decisions\n", "## Decisions\n## Summary\n"),
            (10, "the Summary section is here twice".into())
        );
        let swapped = "### Out of scope\nThe page.\n\n### Interfaces\nNone.\n";
        assert_eq!(
            problem(
                "### Interfaces\nNone.\n\n### Out of scope\nThe page.\n",
                swapped
            ),
            (
                30,
                "the Interfaces section comes before the Out of scope section".into()
            )
        );
        let late = format!("{WHOLE}\n## Decisions\n- Another.\n");
        assert_eq!(problems_of(&late).len(), 2, "it repeats and it is late");
        assert_eq!(
            problem("## Decisions\n", "## Choices\n## Decisions\n").0,
            9,
            "an unknown section"
        );
        assert_eq!(
            problem(
                "### Interfaces\nNone.\n",
                "### Interfaces\n### Notes\nHi.\n"
            )
            .0,
            28,
            "an unknown task section"
        );
    }

    #[test]
    fn a_heading_below_the_ones_of_the_format_is_text() {
        for (from, to) in [
            ("### Why now", "#### Why now"),
            ("- Keep the old route.", "### Routes\n#### Old\n- Keep it."),
            ("A widget is stored.", "#### Where\nIn the store."),
            ("1. It shows.", "##### First\n1. It shows."),
        ] {
            assert_eq!(problems(from, to), [], "{to}");
        }
    }

    #[test]
    fn text_outside_a_section_is_a_problem() {
        assert_eq!(problem("## Summary\n", "Hello.\n## Summary\n").0, 3);
        assert_eq!(problem("Host: build-1", "Hosts: build-1").0, 14);
        assert_eq!(problem("### Agents\n", "### Agents\nHello.\n").0, 34);
        assert_eq!(problem("Effort: high", "Efforts: high").0, 36);
    }

    #[test]
    fn a_repository_line_is_a_problem() {
        let message = "a goal has one repository; remove this `Repository:` line";
        for to in ["Repository: widgets", "Repository: gears", "Repository:"] {
            assert_eq!(
                problem("Host: build-1", &format!("{to}\nHost: build-1")),
                (14, message.into()),
                "{to}"
            );
        }
    }

    #[test]
    fn a_title_and_a_task_heading_have_their_form() {
        for (from, to, line) in [
            ("# Plan: Ship the widget", "# Ship the widget", 1),
            ("# Plan: Ship the widget", "# Plan:", 1),
            ("## Decisions", "# Decisions\n## Decisions", 9),
            ("## Task store: Store the widget", "## Task store", 12),
            ("### Objective\nA widget is stored.", "### Objective\n", 12),
            ("### Criteria\n1. It shows.", "### Criteria", 47),
        ] {
            assert_eq!(problem(from, to).0, line, "{to}");
        }
    }

    #[test]
    fn a_task_key_is_short_kebab_case_and_unique() {
        let long = format!("## Task {}: Long", "a".repeat(33));
        for heading in ["## Task Page: Show", "## Task page one: Show", &long] {
            let (line, message) = problem("## Task page: Show the widget: a page", heading);
            assert_eq!(line, 47, "{heading}");
            assert!(message.contains("must be lowercase"), "{message}");
        }
        let twice = WHOLE
            .replace("## Task page:", "## Task store:")
            .replace("Depends on: store\n", "\n");
        assert_eq!(
            problems_of(&twice),
            [(47, "task key `store` is used on line 12 already".into())]
        );
    }

    #[test]
    fn a_field_has_one_value_and_a_list_has_each_name_once() {
        for (from, to, line) in [
            ("Host: build-1", "Host:", 14),
            ("Host: build-1", "Host: build-1\nHost: local", 15),
            ("Effort: high", "Effort:", 36),
            ("Effort: high", "Effort: high\nEffort: low", 37),
            ("Effort: high", "Effort: high\nModel: codex-acp:o3", 37),
            ("coding, documentation", "coding, coding", 37),
            ("coding, documentation", "coding,", 37),
            ("Depends on: store", "Depends on: store, store", 48),
            ("Model: codex-acp:gpt:latest", "Brief:\n", 45),
        ] {
            let found = problems(from, to);
            assert!(found.iter().any(|(at, _)| *at == line), "{to}: {found:?}");
        }
    }

    #[test]
    fn an_agent_needs_a_model_and_a_column_has_one_agent() {
        let needs = "the agent of column develop has no `Model: <agent>:<model>`";
        assert_eq!(
            problem("Model: claude-acp:claude-opus-5\n", ""),
            (34, needs.into())
        );
        // An empty `Model:` is its own problem, also before one with a value.
        for to in ["Model:", "Model:\nModel: claude-acp:claude-opus-5"] {
            assert_eq!(
                problem("Model: claude-acp:claude-opus-5", to),
                (35, "`Model` has no value".into())
            );
        }
        assert_eq!(
            problem("#### review", "#### develop"),
            (44, "column develop is staffed twice".into())
        );
    }

    #[test]
    fn a_dependency_names_another_task_and_makes_no_cycle() {
        assert_eq!(
            problem("Depends on: store", "Depends on: nope"),
            (48, "no task has the key nope".into())
        );
        assert_eq!(
            problem("Depends on: store", "Depends on: page"),
            (48, "task page cannot depend on itself".into())
        );
        assert_eq!(
            problem("Host: build-1", "Host: build-1\nDepends on: page"),
            (15, "dependency cycle: store -> page -> store".into())
        );
    }

    #[test]
    fn a_code_block_with_no_end_is_a_problem_on_its_first_line() {
        let found = problems(
            "## Task fake: not a task\n```",
            "## Task fake: not a task\n``",
        );
        assert!(
            found.contains(&(22, "the code block that starts here has no end".to_string())),
            "{found:?}"
        );
    }

    #[test]
    fn every_problem_is_reported_in_the_order_of_its_line() {
        let text = WHOLE
            .replace("Host: build-1", "Hosts: build-1")
            .replace("Depends on: store", "Depends on: nope")
            .replace("## Decisions", "## Choices");
        let lines: Vec<usize> = parse(&text).1.iter().map(|problem| problem.line).collect();
        assert_eq!(lines, [1, 9, 14, 48]);
    }
}
