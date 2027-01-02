//! The includes of a workflow: the steps of another workflow of the catalog,
//! copied in the place of an entry.

use std::collections::{BTreeMap, HashSet};

use super::{
    Workflow, WorkflowEntry, WorkflowInclude, WorkflowParseError, WorkflowStep, fail, parse,
};

/// Each workflow of the catalog, as its document parses.
#[derive(Debug, Default)]
pub struct WorkflowCatalog(BTreeMap<String, Result<Workflow, WorkflowParseError>>);

impl WorkflowCatalog {
    /// Put `document` under `name`, in the place of the one that is there.
    pub fn insert(&mut self, name: &str, document: &str) {
        self.0.insert(name.to_string(), parse(document));
    }

    /// The steps of `workflow` with each include expanded, each rule of a list
    /// of steps checked on the result. A refusal names a line of `workflow`:
    /// that of the include, or that of the key.
    pub fn expand(&self, workflow: &Workflow) -> Result<Vec<WorkflowStep>, WorkflowParseError> {
        let mut path = vec![workflow.name.as_str()];
        expand_list(&workflow.steps, Some(self), &mut path)
    }

    /// The first workflow that includes `name`, directly or through another
    /// one, and that breaks a rule, with the refusal of its own document.
    pub fn broken_by(&self, name: &str) -> Option<(&str, WorkflowParseError)> {
        self.0.iter().find_map(|(other, workflow)| {
            let workflow = workflow.as_ref().ok()?;
            if other == name || !self.reaches(workflow, name, &mut HashSet::new()) {
                return None;
            }
            Some((other.as_str(), self.expand(workflow).err()?))
        })
    }

    /// A workflow with an include of `name`.
    pub fn including(&self, name: &str) -> Option<&str> {
        self.0.iter().find_map(|(other, workflow)| {
            let includes = includes(&workflow.as_ref().ok()?.steps);
            (other != name && includes.contains(&name)).then_some(other.as_str())
        })
    }

    fn reaches<'a>(&'a self, from: &'a Workflow, to: &str, seen: &mut HashSet<&'a str>) -> bool {
        includes(&from.steps).into_iter().any(|name| {
            name == to
                || (seen.insert(name)
                    && matches!(self.0.get(name), Some(Ok(next)) if self.reaches(next, to, seen)))
        })
    }
}

/// The name of each include in `entries`, also in a subflow.
fn includes(entries: &[WorkflowEntry]) -> Vec<&str> {
    entries
        .iter()
        .flat_map(|entry| match entry {
            WorkflowEntry::Include(include) => vec![include.workflow.as_str()],
            WorkflowEntry::Step(step) => includes(step.subflow.as_deref().unwrap_or_default()),
        })
        .collect()
}

/// Check the rules of one list of steps, and expand its includes. With no
/// catalog, an include stays out of the result, and a `session` below it can
/// name a step that it brings. `path` names the workflows on the way here.
pub(super) fn expand_list<'a>(
    entries: &'a [WorkflowEntry],
    catalog: Option<&'a WorkflowCatalog>,
    path: &mut Vec<&'a str>,
) -> Result<Vec<WorkflowStep>, WorkflowParseError> {
    let mut steps: Vec<WorkflowStep> = Vec::new();
    let mut ids: HashSet<String> = HashSet::new();
    let mut unknown_steps = false;
    for entry in entries {
        match entry {
            WorkflowEntry::Include(include) => {
                let Some(catalog) = catalog else {
                    unknown_steps = true;
                    continue;
                };
                for step in included(include, catalog, path)? {
                    for (id, _) in step.ids() {
                        if !ids.insert(id.to_string()) {
                            return Err(fail(
                                include.line,
                                format!(
                                    "the include of {} brings the id {id}, which the list has already",
                                    include.workflow
                                ),
                            ));
                        }
                    }
                    steps.push(step);
                }
            }
            WorkflowEntry::Step(step) => {
                for (id, line) in step.ids() {
                    if !ids.insert(id.to_string()) {
                        return Err(fail(line, format!("duplicate step id: {id}")));
                    }
                }
                check_session(step, &steps, unknown_steps)?;
                let mut expanded = WorkflowStep::clone(step);
                if let Some(subflow) = &step.subflow {
                    let subflow = expand_list(subflow, catalog, path)?;
                    expanded.subflow = Some(
                        subflow
                            .into_iter()
                            .map(|step| WorkflowEntry::Step(Box::new(step)))
                            .collect(),
                    );
                }
                steps.push(expanded);
            }
        }
    }
    Ok(steps)
}

/// The steps that `include` stands for.
fn included<'a>(
    include: &'a WorkflowInclude,
    catalog: &'a WorkflowCatalog,
    path: &mut Vec<&'a str>,
) -> Result<Vec<WorkflowStep>, WorkflowParseError> {
    let name = include.workflow.as_str();
    let refused = |message: String| fail(include.line, message);
    if path.contains(&name) {
        let way = path.join(" → ");
        return Err(refused(format!("the includes lead back: {way} → {name}")));
    }
    let workflow = match catalog.0.get(name) {
        None => return Err(refused(format!("no workflow is called {name}"))),
        Some(Err(e)) => {
            return Err(refused(format!(
                "the included workflow {name} cannot be read: {e}"
            )));
        }
        Some(Ok(workflow)) => workflow,
    };
    path.push(name);
    let steps = expand_list(&workflow.steps, Some(catalog), path).map_err(|e| {
        refused(format!(
            "the include of {name} breaks a rule: {}",
            e.message
        ))
    })?;
    path.pop();
    Ok(steps)
}

/// A `session` names an agent step above it in its own list, and that step has
/// no `session` of its own.
fn check_session(
    step: &WorkflowStep,
    above: &[WorkflowStep],
    unknown_steps: bool,
) -> Result<(), WorkflowParseError> {
    let Some(session) = &step.session else {
        return Ok(());
    };
    let refused = |message: String| Err(fail(step.lines.session, message));
    match above.iter().find(|other| other.id == *session) {
        None if unknown_steps => Ok(()),
        None => refused(format!(
            "step {} names a session that is no agent step above it in its list: {session}",
            step.id
        )),
        Some(target) if !target.members.is_empty() => refused(format!(
            "step {} names step {session}, which is a parallel step and has no session",
            step.id
        )),
        Some(target) if target.session.is_some() => refused(format!(
            "step {} names step {session}, which has its own session key",
            step.id
        )),
        Some(_) => Ok(()),
    }
}
