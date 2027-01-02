//! Plan document repository (plan-documents): every saved revision of the one
//! plan document of a goal, and the approval of one that creates its tasks.

use ariadne_core::GoalStatus;
use ariadne_core::plan_document::{ApprovedPlanTask, PlanDocumentAuthor, PlanProblem};

use crate::{
    Change, Goal, NewTask, PlanDocument, Repository, Result, SourceTaskReference, Store,
    StoreError, not_found, now,
};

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

/// The approval of a revision, with the tasks that it creates.
#[derive(Debug, Clone)]
pub struct PlanApproval {
    pub goal_id: String,
    pub revision: i64,
    /// In the order of the document.
    pub tasks: Vec<NewPlanTask>,
}

/// A task that an approval creates. Its id is there already, so the tasks can
/// depend on each other and a worker can hold its draft.
#[derive(Debug, Clone)]
pub struct NewPlanTask {
    pub key: String,
    pub id: String,
    pub work: PlanTaskWork,
    /// The ids of the tasks of the approval that this one depends on.
    pub depends_on: Vec<String>,
}

/// Who holds the task that an approval creates.
#[derive(Debug, Clone)]
pub enum PlanTaskWork {
    /// This daemon. Where `unplaced`, it chooses the host at the start (hosts).
    Here { task: NewTask, unplaced: bool },
    /// The worker that has the draft of the task (hosts).
    Worker(Box<SourceTaskReference>),
}

/// The news of an approval that the orchestrator of the goal has still to get.
#[derive(Debug, Clone)]
pub struct PlanNotice {
    pub revision: i64,
    pub tasks: Vec<ApprovedPlanTask>,
}

/// Each revision with the approved one of its goal and the last revision
/// before it saved by the other author.
const SELECT: &str = "SELECT r.*, a.revision AS approved_revision,
     (SELECT MAX(o.revision) FROM plan_document_revisions o
      WHERE o.goal_id = r.goal_id AND o.revision < r.revision AND o.author != r.author)
      AS other_author_revision
     FROM plan_document_revisions r
     LEFT JOIN plan_approvals a ON a.goal_id = r.goal_id";

#[derive(sqlx::FromRow)]
struct Row {
    goal_id: String,
    revision: i64,
    author: String,
    text: String,
    problems: String,
    approved_revision: Option<i64>,
    other_author_revision: Option<i64>,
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
            approved_revision: self.approved_revision,
            other_author_revision: self.other_author_revision,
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
        let last = Self::last_plan_revision_in_tx(&mut tx, &new.goal_id).await?;
        if new.base_revision != last {
            return Err(StoreError::Conflict(format!(
                "the plan document is at revision {last}, not {}; read it again and save on that",
                new.base_revision
            )));
        }
        let other_author_revision: Option<i64> = sqlx::query_scalar(
            "SELECT MAX(revision) FROM plan_document_revisions WHERE goal_id = ? AND author != ?",
        )
        .bind(&new.goal_id)
        .bind(new.author.as_str())
        .fetch_one(&mut *tx)
        .await?;
        let document = PlanDocument {
            goal_id: new.goal_id,
            revision: last + 1,
            author: new.author,
            text: new.text,
            problems: new.problems,
            approved_revision: None,
            other_author_revision,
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
        sqlx::query_as::<_, Row>(sqlx::AssertSqlSafe(format!(
            "{SELECT} WHERE r.goal_id = ? ORDER BY r.revision DESC LIMIT 1"
        )))
        .bind(goal_id)
        .fetch_optional(self.r())
        .await?
        .map(Row::document)
        .transpose()
    }

    /// The last revision of a goal's plan document that `author` saved, or
    /// None where that author saved none.
    pub async fn plan_document_by(
        &self,
        goal_id: &str,
        author: PlanDocumentAuthor,
    ) -> Result<Option<PlanDocument>> {
        sqlx::query_as::<_, Row>(sqlx::AssertSqlSafe(format!(
            "{SELECT} WHERE r.goal_id = ? AND r.author = ? ORDER BY r.revision DESC LIMIT 1"
        )))
        .bind(goal_id)
        .bind(author.as_str())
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
        sqlx::query_as::<_, Row>(sqlx::AssertSqlSafe(format!(
            "{SELECT} WHERE r.goal_id = ? AND r.revision = ?"
        )))
        .bind(goal_id)
        .bind(revision)
        .fetch_optional(self.r())
        .await?
        .ok_or_else(|| not_found("plan document revision", &revision.to_string()))?
        .document()
    }

    async fn last_plan_revision_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        goal_id: &str,
    ) -> Result<i64> {
        Ok(sqlx::query_scalar(
            "SELECT COALESCE(MAX(revision), 0) FROM plan_document_revisions WHERE goal_id = ?",
        )
        .bind(goal_id)
        .fetch_one(&mut **tx)
        .await?)
    }

    /// Approve the last revision of the plan document of a goal in planning:
    /// create each of its tasks, record the approval and make the goal
    /// `active`, in one write. A refusal leaves the goal as it was. The
    /// drafts that workers hold of these tasks are the goal's own after it.
    pub async fn approve_plan_document(&self, approval: PlanApproval) -> Result<Goal> {
        let PlanApproval {
            goal_id,
            revision,
            mut tasks,
        } = approval;
        let steps = self.goal_steps(&goal_id).await?;
        let mut tx = self.w().begin().await?;
        let goal: Goal = Self::fetch_by_in_tx(&mut tx, "goal", "goals", &goal_id).await?;
        let repository: Repository =
            Self::fetch_by_in_tx(&mut tx, "repository", "repositories", &goal.repository_id)
                .await?;
        let landing = repository.landing();
        for task in &mut tasks {
            if let PlanTaskWork::Here { task, .. } = &mut task.work {
                Self::check_step_staffing(
                    &steps,
                    landing,
                    &mut task.agents,
                    Some(GoalStatus::Active.as_str()),
                )?;
                Self::check_goal_repository(&goal, &task.repo_id)?;
            }
        }
        if goal.status() != GoalStatus::Planning {
            return Err(StoreError::Conflict(format!(
                "goal is {}, expected planning",
                goal.status
            )));
        }
        let last = Self::last_plan_revision_in_tx(&mut tx, &goal_id).await?;
        if revision != last {
            return Err(StoreError::Conflict(format!(
                "the plan document is at revision {last}, not {revision}; read it again and \
                 approve that"
            )));
        }
        for task in &tasks {
            match &task.work {
                PlanTaskWork::Here {
                    task: new,
                    unplaced,
                } => {
                    Self::insert_task_in_tx(&mut tx, &task.id, new, landing, None, None, *unplaced)
                        .await?;
                }
                PlanTaskWork::Worker(reference) => {
                    Self::insert_source_reference_in_tx(&mut tx, reference).await?;
                    Self::forget_copy_in_tx(
                        &mut tx,
                        &reference.id,
                        &reference.host,
                        &reference.worker_id,
                        &reference.move_id,
                    )
                    .await?;
                }
            }
        }
        // After every task: one can depend on a later one of the document.
        for task in &tasks {
            Self::insert_dependencies(
                &mut tx,
                crate::tasks::DependencyScope::Goal(&goal_id),
                &task.id,
                &task.depends_on,
            )
            .await?;
        }
        let created: Vec<ApprovedPlanTask> = tasks
            .iter()
            .map(|task| ApprovedPlanTask {
                key: task.key.clone(),
                id: task.id.clone(),
            })
            .collect();
        let ts = now();
        sqlx::query(
            "INSERT INTO plan_approvals (goal_id, revision, tasks, approved_at)
             VALUES (?, ?, ?, ?)",
        )
        .bind(&goal_id)
        .bind(revision)
        .bind(serde_json::to_string(&created).expect("tasks serialize"))
        .bind(&ts)
        .execute(&mut *tx)
        .await?;
        sqlx::query("UPDATE goals SET status = 'active', updated_at = ? WHERE id = ?")
            .bind(&ts)
            .bind(&goal_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        for task in &tasks {
            // A worker's task is news once its worker's answer is cached.
            if let PlanTaskWork::Here { .. } = task.work {
                self.publish(Change::TaskCreated(self.get_task(&task.id).await?));
            }
        }
        let goal = self.get_goal(&goal_id).await?;
        self.publish(Change::GoalUpdated(goal.clone()));
        self.publish(Change::PlanDocumentUpdated(
            self.plan_document_revision(&goal_id, revision).await?,
        ));
        Ok(goal)
    }

    /// The news of the approval of goal `goal_id`, where its orchestrator has
    /// still to get it.
    pub async fn due_plan_notice(&self, goal_id: &str) -> Result<Option<PlanNotice>> {
        let row: Option<(i64, String)> = sqlx::query_as(
            "SELECT revision, tasks FROM plan_approvals WHERE goal_id = ? AND notice = 'due'",
        )
        .bind(goal_id)
        .fetch_optional(self.r())
        .await?;
        row.map(|(revision, tasks)| {
            Ok(PlanNotice {
                revision,
                tasks: serde_json::from_str(&tasks)
                    .map_err(|error| StoreError::Invalid(error.to_string()))?,
            })
        })
        .transpose()
    }

    /// Claim the news of an approval as its prompt goes out. Answers false
    /// where it went out already.
    pub async fn claim_plan_notice(&self, goal_id: &str) -> Result<bool> {
        self.move_plan_notice(goal_id, "due", "claimed").await
    }

    /// A prompt that never went out gives its claim back.
    pub async fn release_plan_notice(&self, goal_id: &str) -> Result<()> {
        self.move_plan_notice(goal_id, "claimed", "due").await?;
        Ok(())
    }

    /// The orchestrator's turn on the news ended.
    pub async fn plan_notice_told(&self, goal_id: &str) -> Result<()> {
        self.move_plan_notice(goal_id, "claimed", "told").await?;
        Ok(())
    }

    async fn move_plan_notice(&self, goal_id: &str, from: &str, to: &str) -> Result<bool> {
        let moved =
            sqlx::query("UPDATE plan_approvals SET notice = ? WHERE goal_id = ? AND notice = ?")
                .bind(to)
                .bind(goal_id)
                .bind(from)
                .execute(self.w())
                .await?
                .rows_affected();
        Ok(moved == 1)
    }
}
