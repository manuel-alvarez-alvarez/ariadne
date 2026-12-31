//! Plan document DTOs (046).

use ariadne_core::GoalStatus;
use ariadne_core::plan_document::{ApprovedPlanTask, PlanDocumentAuthor, PlanProblem};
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
    /// The revision that the user approved, or null before the approval. The
    /// document takes no save after it.
    pub approved_revision: Option<i64>,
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

/// Body of `POST /v1/goals/{id}/plan/approve`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ApprovePlanDocumentRequest {
    /// The revision to approve. It is the last one, and it has no problem.
    pub revision: i64,
}

/// What an approval of a plan document did.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PlanApprovalDto {
    /// The status of the goal now.
    pub status: GoalStatus,
    /// The tasks that the approval created, in the order of the document.
    pub tasks: Vec<ApprovedPlanTask>,
}

/// Query of `GET /v1/goals/{id}/plan`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, IntoParams)]
pub struct PlanDocumentQuery {
    /// Read this revision. Omitted = the last one.
    pub revision: Option<i64>,
}
