//! Plan document repository (046): every saved revision of the one plan
//! document of a goal.

use ariadne_core::GoalStatus;
use ariadne_core::plan_document::{PlanDocumentAuthor, PlanProblem};

use crate::{Change, Goal, PlanDocument, Result, Store, StoreError, not_found, now};

/// A save of a plan document, with what its check found.
#[derive(Debug, Clone)]
pub struct NewPlanRevision {
    pub goal_id: String,
    /// The revision the author read before the edit, 0 for the first save.
    pub base_revision: i64,
    pub author: PlanDocumentAuthor,
    pub text: String,
    pub problems: Vec<PlanProblem>,
}

#[derive(sqlx::FromRow)]
struct Row {
    goal_id: String,
    revision: i64,
    author: String,
    text: String,
    problems: String,
}

impl Row {
    fn document(self) -> Result<PlanDocument> {
        Ok(PlanDocument {
            goal_id: self.goal_id,
            revision: self.revision,
            author: self.author.parse().map_err(StoreError::Invalid)?,
            text: self.text,
            problems: serde_json::from_str(&self.problems)
                .map_err(|error| StoreError::Invalid(error.to_string()))?,
        })
    }
}

impl Store {
    /// Save the next revision of a goal's plan document. Refused where the
    /// goal is not in planning, and where `base_revision` is not the last
    /// one: of two saves on one base, exactly one lands.
    pub async fn save_plan_document(&self, new: NewPlanRevision) -> Result<PlanDocument> {
        let mut tx = self.w().begin().await?;
        let goal: Goal = Self::fetch_by_in_tx(&mut tx, "goal", "goals", &new.goal_id).await?;
        if goal.status() != GoalStatus::Planning {
            return Err(StoreError::Conflict(format!(
                "goal is {}; its plan document changes only in planning",
                goal.status
            )));
        }
        let last: i64 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(revision), 0) FROM plan_document_revisions WHERE goal_id = ?",
        )
        .bind(&new.goal_id)
        .fetch_one(&mut *tx)
        .await?;
        if new.base_revision != last {
            return Err(StoreError::Conflict(format!(
                "the plan document is at revision {last}, not {}; read it again and save on that",
                new.base_revision
            )));
        }
        let document = PlanDocument {
            goal_id: new.goal_id,
            revision: last + 1,
            author: new.author,
            text: new.text,
            problems: new.problems,
        };
        sqlx::query(
            "INSERT INTO plan_document_revisions
                 (goal_id, revision, author, text, problems, created_at)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(&document.goal_id)
        .bind(document.revision)
        .bind(document.author.as_str())
        .bind(&document.text)
        .bind(serde_json::to_string(&document.problems).expect("problems serialize"))
        .bind(now())
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        self.publish(Change::PlanDocumentUpdated(document.clone()));
        Ok(document)
    }

    /// The last revision of a goal's plan document, or None before its first
    /// save.
    pub async fn plan_document(&self, goal_id: &str) -> Result<Option<PlanDocument>> {
        sqlx::query_as::<_, Row>(
            "SELECT * FROM plan_document_revisions WHERE goal_id = ?
              ORDER BY revision DESC LIMIT 1",
        )
        .bind(goal_id)
        .fetch_optional(self.r())
        .await?
        .map(Row::document)
        .transpose()
    }

    /// One revision of a goal's plan document.
    pub async fn plan_document_revision(
        &self,
        goal_id: &str,
        revision: i64,
    ) -> Result<PlanDocument> {
        sqlx::query_as::<_, Row>(
            "SELECT * FROM plan_document_revisions WHERE goal_id = ? AND revision = ?",
        )
        .bind(goal_id)
        .bind(revision)
        .fetch_optional(self.r())
        .await?
        .ok_or_else(|| not_found("plan document revision", &revision.to_string()))?
        .document()
    }
}
