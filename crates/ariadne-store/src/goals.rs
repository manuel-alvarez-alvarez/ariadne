//! Goal repository.

use ariadne_core::GoalStatus;
use ariadne_core::id::new_id;

use crate::{AgentPin, Change, Goal, Repository, Result, Store, StoreError, not_found, now};

#[derive(Debug, Clone)]
pub struct NewGoal {
    /// The workflow every task of the goal runs on. None = the default of
    /// its repository. Fixed once the goal is created: its columns are
    /// snapshotted into `goal_steps`.
    pub workflow: Option<String>,
    pub title: String,
    pub description: String,
    pub issue_url: Option<String>,
    /// Id of the registered repository the goal works in.
    pub repository_id: String,
    /// The base branch the create names. None = the one of the repository.
    pub base_branch: Option<String>,
    /// What this goal's orchestrator runs on: its model,
    /// `<agent>:<model>`, and the effort where one was chosen.
    pub pin: AgentPin,
}

impl Store {
    pub async fn create_goal(&self, new: NewGoal) -> Result<Goal> {
        Ok(self.create_goal_as(new, None).await?.0)
    }

    /// The linked goal of `origin_goal_id`, a goal of another daemon (hosts),
    /// made where none exists. Answers whether it was made. The lookup and
    /// the insert are one write transaction on the one writer, so two creates
    /// for one origin goal make one goal.
    ///
    /// The oldest `active` linked goal of the origin goal answers as it
    /// stands. Where every linked goal has ended, the create is a conflict
    /// that names the last one.
    pub async fn create_linked_goal(
        &self,
        new: NewGoal,
        origin_goal_id: &str,
    ) -> Result<(Goal, bool)> {
        self.create_goal_as(new, Some(origin_goal_id)).await
    }

    async fn create_goal_as(
        &self,
        new: NewGoal,
        origin_goal_id: Option<&str>,
    ) -> Result<(Goal, bool)> {
        let id = new_id();
        let ts = now();
        let mut tx = self.w().begin().await?;
        let default_workflow: String =
            sqlx::query_scalar("SELECT default_workflow FROM repositories WHERE id = ?")
                .bind(&new.repository_id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or_else(|| not_found("repository", &new.repository_id))?;
        let workflow_name = new.workflow.unwrap_or(default_workflow);
        // Read on the writer's own connection, inside the same transaction
        // the snapshot commits in: a read on the separate read pool could
        // see a workflow a concurrent save or skill deletion is still in
        // the middle of changing, and the columns are kept with the goal
        // from here on — a later edit of the catalog reaches later goals
        // alone.
        let workflow: crate::Workflow = sqlx::query_as("SELECT * FROM workflows WHERE name = ?")
            .bind(&workflow_name)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| not_found("workflow", &workflow_name))?;
        let steps = ariadne_core::workflow::parse(workflow.document_text())
            .map_err(|e| StoreError::Invalid(e.to_string()))?
            .steps;
        if let Some(origin) = origin_goal_id {
            let linked: Vec<Goal> =
                sqlx::query_as("SELECT * FROM goals WHERE origin_goal_id = ? ORDER BY id")
                    .bind(origin)
                    .fetch_all(&mut *tx)
                    .await?;
            if let Some(open) = linked
                .iter()
                .find(|goal| goal.status() == GoalStatus::Active)
            {
                tx.commit().await?;
                return Ok((open.clone(), false));
            }
            if let Some(ended) = linked.last() {
                return Err(StoreError::Conflict(format!(
                    "the linked goal {} of origin goal {origin} is {}; it takes no more tasks",
                    ended.id, ended.status
                )));
            }
        }
        let (title, title_source) = crate::creation_title(&new.title, &new.description)?;
        let (model, effort) = AgentPin::columns(&new.pin);
        let orchestrated = origin_goal_id.is_none();
        let status = if orchestrated {
            GoalStatus::Planning
        } else {
            GoalStatus::Active
        };
        sqlx::query(
            "INSERT INTO goals (id, title, description, issue_url, status,
                                orchestrated, model, effort, workflow, created_at, updated_at,
                                origin_goal_id, title_source, repository_id,
                                base_branch)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(title)
        .bind(&new.description)
        .bind(&new.issue_url)
        .bind(status.as_str())
        .bind(orchestrated)
        .bind(&model)
        .bind(&effort)
        .bind(&workflow_name)
        .bind(&ts)
        .bind(&ts)
        .bind(origin_goal_id)
        .bind(title_source)
        .bind(&new.repository_id)
        .bind(&new.base_branch)
        .execute(&mut *tx)
        .await?;
        for (ordinal, step) in steps.iter().enumerate() {
            let ranks: Vec<&str> = step.ranks.iter().map(|r| r.as_str()).collect();
            sqlx::query("INSERT INTO goal_steps (goal_id, ordinal, id, title, description, skills, ranks, session, gate) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)")
                .bind(&id).bind(ordinal as i64).bind(&step.id).bind(&step.title)
                .bind(&step.description).bind(serde_json::to_string(&step.skills).expect("skills serialize"))
                .bind(serde_json::to_string(&ranks).expect("ranks serialize")).bind(&step.session).bind(step.gate.map(|g| g.as_str()))
                .execute(&mut *tx).await?;
        }
        tx.commit().await?;
        let goal = self.get_goal(&id).await?;
        self.publish(Change::GoalCreated(goal.clone()));
        Ok((goal, true))
    }

    /// The columns of a goal's workflow as they were when the goal was
    /// created, in column order.
    pub async fn goal_steps(&self, id: &str) -> Result<Vec<crate::GoalStep>> {
        Ok(
            sqlx::query_as("SELECT * FROM goal_steps WHERE goal_id = ? ORDER BY ordinal")
                .bind(id)
                .fetch_all(self.r())
                .await?,
        )
    }

    pub async fn get_goal(&self, id: &str) -> Result<Goal> {
        self.fetch_by("goal", "goals", "id", id).await
    }

    /// List goals, narrowed to `statuses` (a goal matches any one of them).
    /// An empty slice means no status filter at all.
    pub async fn list_goals(&self, statuses: &[GoalStatus]) -> Result<Vec<Goal>> {
        let mut sql = String::from("SELECT * FROM goals");
        if !statuses.is_empty() {
            sql.push_str(" WHERE status IN (");
            for i in 0..statuses.len() {
                if i > 0 {
                    sql.push_str(", ");
                }
                sql.push('?');
            }
            sql.push(')');
        }
        sql.push_str(" ORDER BY id");
        // Safe: only fixed clause fragments are appended; values are bound.
        let mut q = sqlx::query_as::<_, Goal>(sqlx::AssertSqlSafe(sql));
        for status in statuses {
            q = q.bind(status.as_str());
        }
        Ok(q.fetch_all(self.r()).await?)
    }

    pub async fn set_goal_status(&self, id: &str, status: GoalStatus) -> Result<Goal> {
        let mut tx = self.w().begin().await?;
        let _goal: Goal = Self::fetch_by_in_tx(&mut tx, "goal", "goals", id).await?;
        sqlx::query("UPDATE goals SET status = ?, updated_at = ? WHERE id = ?")
            .bind(status.as_str())
            .bind(now())
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        let goal = self.get_goal(id).await?;
        self.publish(Change::GoalUpdated(goal.clone()));
        Ok(goal)
    }

    /// Complete an `active` goal whose every task is `finished` or
    /// `cancelled` (goal-and-task-lifecycle, "Completion in one transaction").
    /// The check of the tasks and the write are one write transaction on the
    /// one writer, so a task that a linked goal admits at the same time (hosts)
    /// either comes first and refuses the completion, or comes after and is
    /// refused itself.
    pub async fn complete_goal(&self, id: &str) -> Result<Goal> {
        let mut tx = self.w().begin().await?;
        let goal: Goal = Self::fetch_by_in_tx(&mut tx, "goal", "goals", id).await?;
        if goal.status() != GoalStatus::Active {
            return Err(StoreError::Conflict(format!(
                "goal is {}, expected active",
                goal.status
            )));
        }
        let unfinished: Vec<(String, String)> = sqlx::query_as(
            "SELECT title, status FROM task_index
             WHERE goal_id = ? AND status NOT IN ('finished', 'cancelled')
             ORDER BY id",
        )
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;
        if !unfinished.is_empty() {
            let named: Vec<String> = unfinished
                .iter()
                .map(|(title, status)| format!("{title} ({status})"))
                .collect();
            return Err(StoreError::Conflict(format!(
                "the goal still has unfinished tasks: {}",
                named.join(", ")
            )));
        }
        sqlx::query("UPDATE goals SET status = ?, updated_at = ? WHERE id = ?")
            .bind(GoalStatus::Completed.as_str())
            .bind(now())
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        let goal = self.get_goal(id).await?;
        self.publish(Change::GoalUpdated(goal.clone()));
        Ok(goal)
    }

    /// End a goal as `status`, `completed` or `cancelled`, only where it has
    /// not ended already: the check and the write are one transaction, so of
    /// two endings racing for one goal exactly one lands, and the other is a
    /// conflict naming the ending that won.
    pub async fn end_goal(&self, id: &str, status: GoalStatus) -> Result<Goal> {
        let mut tx = self.w().begin().await?;
        let goal: Goal = Self::fetch_by_in_tx(&mut tx, "goal", "goals", id).await?;
        if matches!(goal.status(), GoalStatus::Completed | GoalStatus::Cancelled) {
            return Err(StoreError::Conflict(format!(
                "goal is already {}",
                goal.status
            )));
        }
        sqlx::query("UPDATE goals SET status = ?, updated_at = ? WHERE id = ?")
            .bind(status.as_str())
            .bind(now())
            .bind(id)
            .execute(&mut *tx)
            .await?;
        // An ended goal runs no automatic retry
        // (scheduler-attention-and-watchdogs, "Retry of an ended goal").
        sqlx::query(
            "DELETE FROM task_auto_retries WHERE task_id IN (SELECT id FROM tasks WHERE goal_id = ?)",
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        let goal = self.get_goal(id).await?;
        self.publish(Change::GoalUpdated(goal.clone()));
        Ok(goal)
    }

    /// Move a goal's orchestrator onto another model and effort: the pin its
    /// next spawn and resume run on.
    pub async fn set_goal_pin(&self, id: &str, pin: &AgentPin) -> Result<Goal> {
        let (model, effort) = AgentPin::columns(pin);
        let n = sqlx::query("UPDATE goals SET model = ?, effort = ?, updated_at = ? WHERE id = ?")
            .bind(&model)
            .bind(&effort)
            .bind(now())
            .bind(id)
            .execute(self.w())
            .await?
            .rows_affected();
        if n == 0 {
            return Err(not_found("goal", id));
        }
        let goal = self.get_goal(id).await?;
        self.publish(Change::GoalUpdated(goal.clone()));
        Ok(goal)
    }

    /// Confirm the failed task ids this goal's orchestrator has actually
    /// had a turn on: called only from the ACP driver, once the exact
    /// `session/prompt` call carrying them has itself returned
    /// (`acp::serve_with_input`), never from an ambient session status —
    /// an unrelated turn landing on the same session first must not
    /// confirm a failure it never carried. `at` is each task's own
    /// `updated_at` as it stood at the moment the prompt was queued, so a
    /// later retry of the same task — which stamps a new `updated_at` on
    /// its next failure — finds no confirmation already waiting for it.
    /// Overwrites the previous snapshot whole, which is always safe: the
    /// situation a prompt carries is always every currently failed and
    /// stalled task, so a superseding prompt's own confirmation is a
    /// superset by construction.
    pub async fn confirm_goal_orchestrator_answered(
        &self,
        id: &str,
        failed_tasks: &[(String, String)],
    ) -> Result<()> {
        let json = serde_json::to_string(failed_tasks).expect("ids serialize");
        sqlx::query("UPDATE goals SET orchestrator_answered_failed_task_ids = ? WHERE id = ?")
            .bind(&json)
            .bind(id)
            .execute(self.w())
            .await?;
        self.publish_goal_update(id).await?;
        Ok(())
    }

    /// Mark that this goal's orchestrator has been given up on: either
    /// `scheduler::goals::orchestrator_could_not_start`'s spawn-retry
    /// budget running out (`wedged: false`, one that never got off the
    /// ground), or `scheduler::quiet::relaunch_wedged`'s own
    /// exhausted-relaunch decision (`wedged: true`, one that started and
    /// then stopped answering) — neither merely a crash the liveness
    /// sweep is about to retry. A goal already marked keeps its first
    /// `since` *and* its first `wedged` — this fires again on every later
    /// pass that still finds the orchestrator given up, and a mark moving
    /// its own age or cause forward every time would hide how long, and
    /// why, the user has actually been waiting on it.
    pub async fn set_goal_orchestrator_given_up(&self, id: &str, wedged: bool) -> Result<()> {
        let n = sqlx::query(
            "UPDATE goals SET orchestrator_given_up_at = ?, orchestrator_given_up_wedged = ?
             WHERE id = ? AND orchestrator_given_up_at IS NULL",
        )
        .bind(now())
        .bind(wedged)
        .bind(id)
        .execute(self.w())
        .await?
        .rows_affected();
        if n > 0 {
            self.publish_goal_update(id).await?;
        }
        Ok(())
    }

    /// Take the give-up mark down: recovery has taken ownership of this
    /// goal's orchestrator again, a live one found or a resume/spawn
    /// succeeded.
    pub async fn clear_goal_orchestrator_given_up(&self, id: &str) -> Result<()> {
        let n = sqlx::query(
            "UPDATE goals SET orchestrator_given_up_at = NULL
             WHERE id = ? AND orchestrator_given_up_at IS NOT NULL",
        )
        .bind(id)
        .execute(self.w())
        .await?
        .rows_affected();
        if n > 0 {
            self.publish_goal_update(id).await?;
        }
        Ok(())
    }

    /// Claim naming when this goal's initial prompt is ready to go out.
    pub async fn claim_goal_title_briefing(&self, goal: &str, session: &str) -> Result<bool> {
        Ok(sqlx::query("UPDATE goals SET title_session_id=? WHERE id=? AND title_source='daemon' AND title_session_id IS NULL")
            .bind(session).bind(goal).execute(self.w()).await?.rows_affected() != 0)
    }

    /// Make naming available again where its prompt was never written.
    pub async fn release_goal_title_briefing(&self, goal: &str, session: &str) -> Result<()> {
        sqlx::query("UPDATE goals SET title_session_id=NULL WHERE id=? AND title_source='daemon' AND title_session_id=?")
            .bind(goal).bind(session).execute(self.w()).await?;
        Ok(())
    }

    /// Replace the daemon title once and publish the renamed goal.
    pub async fn set_goal_title(&self, id: &str, title: &str) -> Result<Goal> {
        let n = sqlx::query("UPDATE goals SET title=?, title_source='agent', updated_at=? WHERE id=? AND title_source='daemon' AND orchestrated")
            .bind(title).bind(now()).bind(id).execute(self.w()).await?.rows_affected();
        let goal = self.get_goal(id).await?;
        if n == 0 {
            return Err(crate::titles::title_refusal(goal.title_source.as_deref()));
        }
        self.publish(Change::GoalUpdated(goal.clone()));
        Ok(goal)
    }

    /// Announce a goal as it now stands, for a write that changed something
    /// a goal is read with rather than the goal row itself — the usage of a
    /// session under it, which rides in the goal's own fat event.
    pub(crate) async fn publish_goal_update(&self, id: &str) -> Result<()> {
        let goal = self.get_goal(id).await?;
        self.publish(Change::GoalUpdated(goal));
        Ok(())
    }

    /// Hard-delete a goal and, via ON DELETE CASCADE, all its children. The
    /// normal lifecycle uses cancel; deleting drops a finished goal for good,
    /// so nothing is left to refetch and the event carries the id alone.
    pub async fn delete_goal(&self, id: &str) -> Result<()> {
        sqlx::query("UPDATE source_task_references SET cancel_requested = 1 WHERE goal_id = ?")
            .bind(id)
            .execute(self.w())
            .await?;
        let n = sqlx::query("DELETE FROM goals WHERE id = ?")
            .bind(id)
            .execute(self.w())
            .await?
            .rows_affected();
        if n == 0 {
            return Err(not_found("goal", id));
        }
        self.publish(Change::GoalDeleted(id.to_string()));
        Ok(())
    }

    /// The live repository of a goal.
    pub async fn get_goal_repository(&self, goal_id: &str) -> Result<Repository> {
        let goal = self.get_goal(goal_id).await?;
        self.get_repository(&goal.repository_id).await
    }
}
