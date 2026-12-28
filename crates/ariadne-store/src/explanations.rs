//! Explanation repository (044): one row per explainer session, of a task's
//! change or of a pull request's.

use ariadne_core::Seat;

use crate::{
    AgentPin, AgentSession, Change, Explanation, NewSession, Result, Store, StoreError, now,
};

/// What an explanation is of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExplanationSubject {
    Task(String),
    PullRequest(String),
}

impl ExplanationSubject {
    /// The column that names this subject, and its id.
    fn key(&self) -> (&'static str, &str) {
        match self {
            Self::Task(id) => ("task_id", id),
            Self::PullRequest(id) => ("pull_request_id", id),
        }
    }
}

/// An explanation to start, with the session that writes it.
#[derive(Debug, Clone)]
pub struct NewExplanation {
    pub subject: ExplanationSubject,
    pub base_sha: String,
    pub head_sha: String,
    pub pin: AgentPin,
    pub worktree_path: String,
}

impl Store {
    /// Create an explanation and its explainer session, in one write. A
    /// conflict where one already runs for the subject.
    pub async fn start_explanation(
        &self,
        new: NewExplanation,
    ) -> Result<(Explanation, AgentSession)> {
        let (task_id, pull_request_id) = match new.subject {
            ExplanationSubject::Task(id) => (Some(id), None),
            ExplanationSubject::PullRequest(id) => (None, Some(id)),
        };
        let id = ariadne_core::id::new_id();
        let mut tx = self.w().begin().await?;
        let session = Self::insert_session_in_tx(
            &mut tx,
            NewSession {
                goal_id: None,
                task_id: task_id.clone(),
                seat: Some(Seat::Explainer),
                task_agent_id: None,
                model: new.pin.model,
                effort: new.pin.effort,
                worktree_path: Some(new.worktree_path),
                pull_request_id: pull_request_id.clone(),
            },
            None,
        )
        .await?;
        sqlx::query(
            "INSERT INTO explanations (id, task_id, pull_request_id, session_id, base_sha, head_sha, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(&task_id)
        .bind(&pull_request_id)
        .bind(&session.id)
        .bind(&new.base_sha)
        .bind(&new.head_sha)
        .bind(now())
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref db) if db.is_unique_violation() => {
                StoreError::Conflict("an explanation of this change is running already".into())
            }
            other => other.into(),
        })?;
        let explanation: Explanation =
            Self::fetch_by_in_tx(&mut tx, "explanation", "explanations", &id).await?;
        tx.commit().await?;
        self.publish(Change::SessionCreated(session.clone()));
        self.publish(Change::ExplanationUpdated(explanation.clone()));
        Ok((explanation, session))
    }

    pub async fn get_explanation(&self, id: &str) -> Result<Explanation> {
        self.fetch_by("explanation", "explanations", "id", id).await
    }

    /// The newest explanation of a subject.
    pub async fn latest_explanation(
        &self,
        subject: &ExplanationSubject,
    ) -> Result<Option<Explanation>> {
        let (column, id) = subject.key();
        Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT * FROM explanations WHERE {column} = ? ORDER BY id DESC LIMIT 1"
        )))
        .bind(id)
        .fetch_optional(self.r())
        .await?)
    }

    /// The explanation that `session_id` writes.
    pub async fn explanation_of_session(&self, session_id: &str) -> Result<Option<Explanation>> {
        Ok(
            sqlx::query_as("SELECT * FROM explanations WHERE session_id = ?")
                .bind(session_id)
                .fetch_optional(self.r())
                .await?,
        )
    }

    /// Every explainer session with something left to settle: its explanation
    /// still runs, or the session itself is live. A session whose explanation
    /// went with its pull request row is live without one.
    pub async fn unsettled_explainers(&self) -> Result<Vec<AgentSession>> {
        Ok(sqlx::query_as(
            "SELECT s.* FROM agent_sessions s LEFT JOIN explanations e ON e.session_id = s.id
              WHERE s.seat = 'explainer'
                AND (e.status = 'running' OR s.status IN ('starting', 'running', 'idle'))
              ORDER BY s.id",
        )
        .fetch_all(self.r())
        .await?)
    }

    /// Store the submitted `steps`, a JSON array, and end the explanation
    /// `done`. A conflict where it no longer runs.
    pub async fn finish_explanation(
        &self,
        id: &str,
        steps: &serde_json::Value,
    ) -> Result<Explanation> {
        match self.end_explanation(id, "done", Some(steps), None).await? {
            Some(explanation) => Ok(explanation),
            None => {
                let explanation = self.get_explanation(id).await?;
                Err(StoreError::Conflict(format!(
                    "the explanation is {}, and takes no steps",
                    explanation.status
                )))
            }
        }
    }

    /// End a running explanation `failed`, for `reason`. None where it no
    /// longer runs: what it ended with stands.
    pub async fn fail_explanation(&self, id: &str, reason: &str) -> Result<Option<Explanation>> {
        self.end_explanation(id, "failed", None, Some(reason)).await
    }

    async fn end_explanation(
        &self,
        id: &str,
        status: &str,
        steps: Option<&serde_json::Value>,
        error: Option<&str>,
    ) -> Result<Option<Explanation>> {
        let ended: Option<Explanation> = sqlx::query_as(
            "UPDATE explanations SET status = ?, steps = COALESCE(?, steps), error = ?, ended_at = ?
              WHERE id = ? AND status = 'running' RETURNING *",
        )
        .bind(status)
        .bind(steps.map(ToString::to_string))
        .bind(error)
        .bind(now())
        .bind(id)
        .fetch_optional(self.w())
        .await?;
        if let Some(explanation) = &ended {
            self.publish(Change::ExplanationUpdated(explanation.clone()));
        }
        Ok(ended)
    }
}
