//! Explanations of a change: the guided walkthrough a fresh explainer
//! session submits for a task or a pull request (explanations).

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// Where an explanation stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExplanationStatus {
    /// The explainer reads the change.
    Running,
    /// The explainer submitted its steps.
    Done,
    /// The explainer ended with no submission; `error` says why.
    Failed,
}

/// What an explanation is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExplanationSubjectKind {
    Task,
    PullRequest,
}

/// The side of the change an anchor's lines are on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AnchorSide {
    /// The file before the change.
    Old,
    /// The file after the change.
    New,
}

/// The lines of one changed file that a step is about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AnchorDto {
    /// The file, from the root of the repository. It is a file of the change.
    pub path: String,
    /// The first line, from 1.
    #[schema(minimum = 1)]
    pub start_line: u32,
    /// The last line, never before the first.
    #[schema(minimum = 1)]
    pub end_line: u32,
    pub side: AnchorSide,
}

/// One step of a walkthrough.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = ExplanationStepDto)]
pub struct StepDto {
    pub title: String,
    /// Markdown.
    pub body: String,
    /// The lines the step is about, or none for a step about the whole.
    pub anchors: Vec<AnchorDto>,
}

/// One explanation of a change.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ExplanationDto {
    pub id: String,
    pub subject_kind: ExplanationSubjectKind,
    /// The task or the pull request it explains.
    pub subject_id: String,
    /// The head of the change at the start, which `new` lines are lines of.
    pub head_sha: String,
    /// The explainer session.
    pub session_id: String,
    /// The model it ran on, `<agent>:<model>`. Empty from a host that keeps
    /// none.
    #[serde(default)]
    #[schema(required = true)]
    pub model: String,
    /// The effort it ran at, or none for the agent's own.
    #[serde(default)]
    pub effort: Option<String>,
    pub status: ExplanationStatus,
    /// The steps in reading order; empty until the status is `done`.
    pub steps: Vec<StepDto>,
    /// Why it failed.
    pub error: Option<String>,
    pub created_at: String,
    pub ended_at: Option<String>,
}

/// Body of `POST /v1/tasks/{id}/explanations` and of
/// `POST /v1/pull-requests/{id}/explanations`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct StartExplanationRequest {
    /// The model to explain with, `<agent>:<model>`.
    #[schema(example = "claude-acp:claude-opus-4-5")]
    pub model: String,
    /// The effort to explain at. Absent, or `default`, is the agent's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
}

/// Body of `PUT /v1/explanations/{id}`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SubmitExplanationRequest {
    /// The steps of the walkthrough, in reading order.
    pub steps: Vec<StepDto>,
}
