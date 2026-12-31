//! Plan document DTOs (046).

use ariadne_core::plan_document::{PlanDocumentAuthor, PlanProblem};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

/// One revision of the plan document of a goal.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PlanDocumentDto {
    pub goal_id: String,
    /// Counts from 1. It is 0, with an empty text and no author, before the
    /// first save.
    pub revision: i64,
    /// Who saved the revision.
    pub author: Option<PlanDocumentAuthor>,
    /// The whole document, in Markdown.
    pub text: String,
    /// What the check of the save found, in the order of the lines.
    pub problems: Vec<PlanProblem>,
}

/// Body of `PUT /v1/goals/{id}/plan`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SavePlanDocumentRequest {
    /// The whole document. It replaces the text of the last revision.
    pub text: String,
    /// The revision that the edit started from, 0 for the first save. A save
    /// on a revision that is not the last one is refused.
    pub base_revision: i64,
}

/// Query of `GET /v1/goals/{id}/plan`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, IntoParams)]
pub struct PlanDocumentQuery {
    /// Read this revision. Omitted = the last one.
    pub revision: Option<i64>,
}
