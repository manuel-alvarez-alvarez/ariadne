//! Workflow DTOs.

use ariadne_core::models::ModelRank;
use ariadne_core::workflow::StepGate;
use serde::{Deserialize, Deserializer, Serialize};
use utoipa::ToSchema;

/// How a step runs: one agent works an agent step, and a parallel step has one
/// agent for each of its members.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum StepForm {
    #[default]
    Agent,
    Parallel,
}

/// The `form` of an entry that is no step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum IncludeForm {
    Include,
}

/// One entry of a list of steps of a workflow document. `form` tells the two
/// apart.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(untagged)]
pub enum WorkflowEntryDto {
    Step(Box<WorkflowStepDto>),
    Include(WorkflowIncludeDto),
}

/// An entry that the steps of another workflow take the place of.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct WorkflowIncludeDto {
    pub form: IncludeForm,
    /// The name of the workflow.
    #[schema(example = "develop-review-merge")]
    pub workflow: String,
}

/// One step of a workflow, or of the saved steps of a goal or a task.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
pub struct WorkflowStepDto {
    /// A daemon of the release before gives none: it has agent steps alone.
    #[serde(default)]
    #[schema(required)]
    pub form: StepForm,
    /// Kebab-case, unique within its list of steps.
    #[schema(example = "develop")]
    pub id: String,
    /// The display title.
    #[schema(example = "Develop")]
    pub title: String,
    pub description: String,
    /// The skills an agent on this step loads.
    pub skills: Vec<String>,
    /// The capability band the step allows: every `ModelRank` planning may
    /// staff it on, unordered. Empty where the document named none.
    pub ranks: Vec<ModelRank>,
    /// The earlier column whose session this column runs in, where the
    /// document named one.
    pub session: Option<String>,
    /// What the step waits for before the next one starts, in the order of
    /// the document: none, one or two gates.
    #[serde(default, alias = "gate", deserialize_with = "gates")]
    #[schema(required)]
    pub gates: Vec<StepGate>,
    /// The steps of each subtask of a fan-out step. Null for each other step.
    #[serde(default)]
    #[schema(required, no_recursion)]
    pub subflow: Option<Vec<WorkflowEntryDto>>,
    /// The members of a parallel step. Null for an agent step.
    #[serde(default)]
    #[schema(required)]
    pub members: Option<Vec<WorkflowMemberDto>>,
}

/// One member of a parallel step: the work of one agent.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct WorkflowMemberDto {
    /// Kebab-case, unique within the list that holds the parallel step.
    pub id: String,
    pub title: String,
    pub description: String,
    pub skills: Vec<String>,
    pub ranks: Vec<ModelRank>,
}

/// Read `gates`, and the one `gate` or null that a daemon of the release
/// before sends, and that a stored draft request of it has.
fn gates<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<StepGate>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Gates {
        List(Vec<StepGate>),
        One(Option<StepGate>),
    }
    Ok(match Gates::deserialize(deserializer)? {
        Gates::List(gates) => gates,
        Gates::One(gate) => gate.into_iter().collect(),
    })
}

/// Why a stored document does not parse.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct InvalidWorkflowDto {
    /// One-based line of the document.
    pub line: usize,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct WorkflowDto {
    /// Kebab-case; the `name` of the document.
    #[schema(example = "develop-review-merge")]
    pub name: String,
    /// The `description` of the document, where it has one.
    pub description: Option<String>,
    /// The effective document: the override, or the text Ariadne ships.
    pub document: String,
    /// Whether Ariadne ships this workflow. A built-in is reset rather than
    /// deleted; a workflow of the user's own is deleted rather than reset.
    pub builtin: bool,
    /// `document`, parsed into its entries. Empty where it does not parse.
    pub steps: Vec<WorkflowEntryDto>,
    /// The refusal of a stored document that the upgrade to YAML could not
    /// convert. No task runs on such a workflow until a save repairs it.
    pub invalid: Option<InvalidWorkflowDto>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateWorkflowRequest {
    /// Kebab-case, and free: a name Ariadne already ships is refused.
    #[schema(example = "my-workflow")]
    pub name: String,
    /// The whole workflow document, in YAML. Its `name` must equal `name`.
    pub document: String,
}

/// Partial update; absent fields stay unchanged.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateWorkflowRequest {
    /// The new document. Absent = unchanged; putting a built-in back on the
    /// text Ariadne ships is `POST /v1/workflows/{name}/reset`.
    pub document: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ParseWorkflowRequest {
    pub document: String,
}

/// Response of `POST /v1/workflows/parse`: what a document says, read without
/// saving it anywhere.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ParsedWorkflowDto {
    pub name: String,
    pub description: Option<String>,
    pub steps: Vec<WorkflowEntryDto>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_of_the_release_before_keeps_its_gate() {
        let step = |gate: &str| -> WorkflowStepDto {
            serde_json::from_str(&format!(
                r#"{{"id":"a","title":"A","description":"","skills":[],"ranks":[],"session":null{gate}}}"#
            ))
            .unwrap()
        };
        assert_eq!(step(r#","gate":"committed""#).gates, [StepGate::Committed]);
        assert_eq!(step(r#","gate":null"#).gates, []);
        assert_eq!(step("").gates, []);
        assert_eq!(step("").form, StepForm::Agent);
        assert_eq!(
            step(r#","gates":["committed","approved"]"#).gates,
            [StepGate::Committed, StepGate::Approved]
        );
    }

    #[test]
    fn an_entry_reads_back_in_its_form() {
        let include = r#"{"form":"include","workflow":"finish"}"#;
        let entry: WorkflowEntryDto = serde_json::from_str(include).unwrap();
        assert!(matches!(&entry, WorkflowEntryDto::Include(i) if i.workflow == "finish"));
        assert_eq!(serde_json::to_string(&entry).unwrap(), include);

        let step = serde_json::to_string(&WorkflowEntryDto::Step(Box::default())).unwrap();
        let entry: WorkflowEntryDto = serde_json::from_str(&step).unwrap();
        assert!(matches!(entry, WorkflowEntryDto::Step(_)));
    }
}
