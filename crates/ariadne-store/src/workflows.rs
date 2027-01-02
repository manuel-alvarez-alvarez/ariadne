//! Workflow repository.
//!
//! A workflow is an ordered list of steps that a task walks from its first
//! commit to its landing. Every goal runs on one. Ariadne ships its own
//! (`defaults::BUILTIN_WORKFLOWS`) and the user adds and edits their own, the
//! same way a skill is: a built-in is stored with a `NULL` document while it
//! runs on the text Ariadne ships, and a reset is a `NULL` rather than a copy
//! of the default.
//!
//! Goals and tasks save their workflow columns, so a workflow that they alone
//! name is free to delete. A repository default and an include of another
//! workflow each keep a reference to the catalog name that blocks a deletion.

use ariadne_core::workflow::{
    self, WorkflowCatalog, WorkflowEntry, WorkflowParseError, WorkflowStep,
};

use crate::defaults::{
    BUILTIN_WORKFLOWS, DEFAULT_WORKFLOW, GOAL_TASK_WORKFLOW, default_workflow_document,
    is_pr_operation_workflow,
};
use crate::query::Filtered;
use crate::{Change, GoalStep, Result, SkillSeat, Store, StoreError, Workflow, not_found, now};

#[derive(Debug, Clone)]
pub struct NewWorkflow {
    /// Kebab-case; must equal the `name` of the document.
    pub name: String,
    /// The whole workflow document.
    pub document: String,
}

impl Store {
    /// Convert each stored document in the text form of the releases before
    /// YAML. One that the text form refuses stays as it is. A document that
    /// still has the reserved name takes the name that its workflow got at the
    /// upgrade (workflows, "Workflow of the user under the reserved name at the
    /// upgrade"). Run before the skills are seeded, which renames a skill in
    /// the YAML alone.
    pub(crate) async fn convert_workflows(&self) -> Result<()> {
        let mut tx = self.w().begin().await?;
        let stored: Vec<(String, String)> =
            sqlx::query_as("SELECT name, document FROM workflows WHERE document IS NOT NULL")
                .fetch_all(&mut *tx)
                .await?;
        for (name, document) in stored {
            let yaml = workflow::convert(&document);
            let renamed = renamed_document(yaml.as_deref().unwrap_or(&document), &name);
            if let Some(yaml) = renamed.or(yaml) {
                sqlx::query("UPDATE workflows SET document = ? WHERE name = ?")
                    .bind(yaml)
                    .bind(name)
                    .execute(&mut *tx)
                    .await?;
            }
        }
        tx.commit().await?;
        Ok(())
    }

    /// Seed the shipped workflows, by name, the way [`Store::seed_builtin_skills`]
    /// seeds a skill: a workflow the database lacks is inserted with a NULL
    /// document, no document the database holds is ever touched, and a
    /// built-in the catalog no longer holds is taken back out — adopted as a
    /// workflow of the user's own where somebody wrote a document over it, or
    /// dropped outright where nothing did. A repository whose default is
    /// dropped gets [`DEFAULT_WORKFLOW`] (repositories-branches-and-worktrees,
    /// "Default workflow at the upgrade"). Each goal and each task keeps the
    /// name and the columns that it saved.
    pub(crate) async fn seed_builtin_workflows(&self) -> Result<()> {
        let mut tx = self.w().begin().await?;
        let ts = now();
        for builtin in &BUILTIN_WORKFLOWS {
            sqlx::query(
                "INSERT INTO workflows (name, document, builtin, created_at, updated_at)
                 VALUES (?, NULL, 1, ?, ?)
                 ON CONFLICT (name) DO UPDATE
                 SET builtin = 1, updated_at = excluded.updated_at
                 WHERE workflows.builtin = 0",
            )
            .bind(builtin.name)
            .bind(&ts)
            .bind(&ts)
            .execute(&mut *tx)
            .await?;
        }

        let names: Vec<&str> = BUILTIN_WORKFLOWS.iter().map(|w| w.name).collect();
        let shipped = serde_json::to_string(&names).expect("names serialize");
        sqlx::query(
            "UPDATE workflows SET builtin = 0, updated_at = ?
             WHERE builtin = 1 AND document IS NOT NULL
               AND name NOT IN (SELECT value FROM json_each(?))",
        )
        .bind(&ts)
        .bind(&shipped)
        .execute(&mut *tx)
        .await?;
        let removed: Vec<String> = sqlx::query_scalar(
            "SELECT name FROM workflows WHERE builtin = 1 AND document IS NULL
             AND name NOT IN (SELECT value FROM json_each(?))",
        )
        .bind(&shipped)
        .fetch_all(&mut *tx)
        .await?;
        for name in removed {
            // A repository default is a foreign key into the catalog.
            sqlx::query("UPDATE repositories SET default_workflow = ? WHERE default_workflow = ?")
                .bind(DEFAULT_WORKFLOW)
                .bind(&name)
                .execute(&mut *tx)
                .await?;
            sqlx::query("DELETE FROM workflows WHERE name = ?")
                .bind(&name)
                .execute(&mut *tx)
                .await?;
        }

        tx.commit().await?;
        Ok(())
    }

    /// Create a workflow of the user's own. It carries its own document:
    /// nothing ships under its name for it to fall back to.
    pub async fn create_workflow(&self, new: NewWorkflow) -> Result<Workflow> {
        let mut tx = self.w().begin().await?;
        Self::check_workflow_document_in_tx(&mut tx, &new.name, &new.document).await?;
        let ts = now();
        sqlx::query(
            "INSERT INTO workflows (name, document, builtin, created_at, updated_at)
             VALUES (?, ?, 0, ?, ?)",
        )
        .bind(&new.name)
        .bind(&new.document)
        .bind(&ts)
        .bind(&ts)
        .execute(&mut *tx)
        .await
        .map_err(|e| taken(e, &new.name))?;
        tx.commit().await?;
        let workflow = self.get_workflow(&new.name).await?;
        self.publish(Change::WorkflowCreated(workflow.clone()));
        Ok(workflow)
    }

    pub async fn get_workflow(&self, name: &str) -> Result<Workflow> {
        self.fetch_by("workflow", "workflows", "name", name).await
    }

    /// Whether workflow `name` has a fan-out step: a task on it has subtasks,
    /// which run on its daemon. False for a workflow that cannot run.
    pub async fn workflow_fans_out(&self, name: &str) -> Result<bool> {
        // A name that no workflow of the catalog has fans out nothing: the
        // create gives its own reason for that name.
        let workflow = match self.get_workflow(name).await {
            Ok(workflow) => workflow,
            Err(StoreError::NotFound { .. }) => return Ok(false),
            Err(error) => return Err(error),
        };
        let catalog = catalog_of(&self.list_workflows().await?);
        Ok(workflow
            .task_steps(&catalog)
            .is_ok_and(|steps| steps.iter().any(GoalStep::fans_out)))
    }

    pub async fn list_workflows(&self) -> Result<Vec<Workflow>> {
        Filtered::new("workflows")
            .fetch(self, " ORDER BY name", &[])
            .await
    }

    /// Write a new document over a workflow's. A built-in keeps its default
    /// behind it, which [`Store::reset_workflow`] goes back to.
    pub async fn set_workflow_document(&self, name: &str, document: &str) -> Result<Workflow> {
        self.get_workflow(name).await?;
        let mut tx = self.w().begin().await?;
        Self::check_workflow_document_in_tx(&mut tx, name, document).await?;
        sqlx::query("UPDATE workflows SET document = ?, updated_at = ? WHERE name = ?")
            .bind(document)
            .bind(now())
            .bind(name)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        let workflow = self.get_workflow(name).await?;
        self.publish(Change::WorkflowUpdated(workflow.clone()));
        Ok(workflow)
    }

    /// Put a built-in back on the text Ariadne ships, by dropping the
    /// document written over it.
    ///
    /// A workflow of the user's own has nothing behind it, so there is
    /// nothing to reset it to and the call is refused rather than emptying
    /// it. A reset passes the include checks that a save of the shipped text
    /// passes (workflows, "Include checks of a reset").
    pub async fn reset_workflow(&self, name: &str) -> Result<Workflow> {
        let workflow = self.get_workflow(name).await?;
        if !workflow.is_builtin() {
            return Err(StoreError::Conflict(format!(
                "workflow {name} is not one Ariadne ships, so it has no default to go back to"
            )));
        }
        let mut tx = self.w().begin().await?;
        let shipped = default_workflow_document(name).unwrap_or_default();
        let parsed = workflow::parse(shipped).map_err(invalid)?;
        let mut catalog = Self::workflow_catalog_in_tx(&mut tx).await?;
        catalog.insert(name, shipped);
        catalog.expand(&parsed).map_err(|e| {
            StoreError::Conflict(format!("the shipped document of {name} is refused: {e}"))
        })?;
        refuse_broken_include(&catalog, name)?;
        sqlx::query("UPDATE workflows SET document = NULL, updated_at = ? WHERE name = ?")
            .bind(now())
            .bind(name)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        let workflow = self.get_workflow(name).await?;
        self.publish(Change::WorkflowUpdated(workflow.clone()));
        Ok(workflow)
    }

    /// Delete a workflow of the user's own; refused for a built-in, which is
    /// reset rather than removed.
    ///
    /// A repository naming it as its default blocks the delete, and so does
    /// an include of another workflow. A goal or a task naming it does not:
    /// each of them saved its columns.
    ///
    /// The check and the delete run in the one transaction that commits them,
    /// so no repository takes the workflow as its default in between.
    pub async fn delete_workflow(&self, name: &str) -> Result<()> {
        let mut tx = self.w().begin().await?;
        let workflow: Workflow = sqlx::query_as("SELECT * FROM workflows WHERE name = ?")
            .bind(name)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| not_found("workflow", name))?;
        let used: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM repositories WHERE default_workflow = ?)",
        )
        .bind(name)
        .fetch_one(&mut *tx)
        .await?;
        let catalog = Self::workflow_catalog_in_tx(&mut tx).await?;
        if used || catalog.including(name).is_some() {
            return Err(StoreError::WorkflowInUse(name.into()));
        }
        if workflow.is_builtin() {
            return Err(StoreError::Conflict(format!(
                "workflow {name} is one Ariadne ships; reset it instead of deleting it"
            )));
        }
        sqlx::query("DELETE FROM workflows WHERE name = ?")
            .bind(name)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        self.publish(Change::WorkflowDeleted(name.to_string()));
        Ok(())
    }

    /// What `document` parses into, with its includes checked against the
    /// catalog, or the refusal of it. Nothing is saved, so its skills and the
    /// workflows that include its name are not checked (workflows, "Includes
    /// in the parse of a draft").
    pub async fn parse_workflow_draft(
        &self,
        document: &str,
    ) -> Result<std::result::Result<workflow::Workflow, WorkflowParseError>> {
        let parsed = match workflow::parse(document) {
            Ok(parsed) => parsed,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let catalog = catalog_of(&self.list_workflows().await?);
        Ok(catalog.expand(&parsed).map(|_| parsed))
    }

    pub(crate) async fn workflow_catalog_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    ) -> Result<WorkflowCatalog> {
        let workflows: Vec<Workflow> = sqlx::query_as("SELECT * FROM workflows")
            .fetch_all(&mut **tx)
            .await?;
        Ok(catalog_of(&workflows))
    }

    /// Parse `document` and check what the catalog decides: its includes, the
    /// workflows that include it, and every skill its steps name. A skill must
    /// answer to a row, and it must not be the one that a reviewer pull request
    /// session or an explainer loads: neither staffs a step agent. Only a
    /// fan-out step can name the orchestrator's skill (workflows, "Step that can
    /// name orchestration"). `pr-babysit` is allowed: a workflow of the
    /// user can stage it.
    ///
    /// Read on `tx`'s own connection, inside the same transaction the save
    /// it clears the way for commits in: the store's one writer serializes
    /// every save and every skill deletion through that single connection,
    /// so nothing deletes a skill this save just found between the check
    /// and the write that acts on it.
    async fn check_workflow_document_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        name: &str,
        document: &str,
    ) -> Result<()> {
        let parsed = workflow::parse(document).map_err(invalid)?;
        let at = |line: usize, message: String| format!("line {line}: {message}");
        if parsed.name != name {
            return Err(StoreError::Invalid(at(
                parsed.name_line,
                format!(
                    "the document names the workflow {}, not {name}",
                    parsed.name
                ),
            )));
        }
        // The goals of a pull request operation record these names, and no
        // workflow of the catalog runs them (reviewing-a-request,
        // babysitting-a-request-by-hand).
        if is_pr_operation_workflow(name) {
            return Err(StoreError::Conflict(at(
                parsed.name_line,
                format!("workflow name {name} is reserved for pull request operations"),
            )));
        }
        if name == GOAL_TASK_WORKFLOW {
            return Err(StoreError::Conflict(at(
                parsed.name_line,
                format!("workflow name {name} is reserved for the tasks that came from goals"),
            )));
        }
        let mut catalog = Self::workflow_catalog_in_tx(tx).await?;
        catalog.insert(name, document);
        catalog.expand(&parsed).map_err(invalid)?;
        refuse_broken_include(&catalog, name)?;
        for named in parsed.skills() {
            let skill = named.skill;
            let refusal = match SkillSeat::of(skill) {
                SkillSeat::Task => None,
                SkillSeat::Orchestrator if named.fans_out => None,
                SkillSeat::Orchestrator => Some(format!(
                    "{} names {skill}, and {skill} needs a step with a subflow",
                    named.step
                )),
                SkillSeat::PullRequest | SkillSeat::Explainer => {
                    Some(format!("skill {skill} cannot staff a workflow column"))
                }
            };
            if let Some(refusal) = refusal {
                return Err(StoreError::Conflict(at(named.line, refusal)));
            }
            let exists: Option<String> =
                sqlx::query_scalar("SELECT name FROM skills WHERE name = ?")
                    .bind(skill)
                    .fetch_optional(&mut **tx)
                    .await?;
            if exists.is_none() {
                return Err(StoreError::Conflict(at(
                    named.line,
                    format!("no skill is called {skill}"),
                )));
            }
        }
        Ok(())
    }
}

/// `document` under `name`, where it still has the reserved name that the
/// upgrade took from it. None for each other document.
fn renamed_document(document: &str, name: &str) -> Option<String> {
    let parsed = workflow::parse(document).ok()?;
    if parsed.name != GOAL_TASK_WORKFLOW || name == GOAL_TASK_WORKFLOW {
        return None;
    }
    let lines = document.split_inclusive('\n').enumerate();
    let renamed: String = lines
        .map(|(at, line)| match at + 1 == parsed.name_line {
            true => line.replacen(GOAL_TASK_WORKFLOW, name, 1),
            false => line.to_string(),
        })
        .collect();
    workflow::parse(&renamed)
        .is_ok_and(|parsed| parsed.name == name)
        .then_some(renamed)
}

fn catalog_of(workflows: &[Workflow]) -> WorkflowCatalog {
    let mut catalog = WorkflowCatalog::default();
    for workflow in workflows {
        catalog.insert(&workflow.name, workflow.document_text());
    }
    catalog
}

/// Refuse a change of `name` that `catalog` holds already, where a workflow
/// that includes it breaks a rule by it.
fn refuse_broken_include(catalog: &WorkflowCatalog, name: &str) -> Result<()> {
    match catalog.broken_by(name) {
        Some((other, e)) => Err(StoreError::Conflict(format!(
            "workflow {other} includes {name}, and this change breaks it: {e}"
        ))),
        None => Ok(()),
    }
}

impl Workflow {
    /// The steps that a task on this workflow saves, each include expanded
    /// with the workflow that `catalog` holds now, each fan-out step with its
    /// subflow and each parallel step with its members (workflows, "Expansion
    /// of an include"). Refused where the document does not parse, and where
    /// its expansion breaks a rule.
    pub(crate) fn task_steps(&self, catalog: &WorkflowCatalog) -> Result<Vec<GoalStep>> {
        let steps = catalog
            .expand(&self.readable()?)
            .map_err(|e| StoreError::Invalid(format!("workflow {} cannot run: {e}", self.name)))?;
        Ok(saved_list(&steps.iter().collect::<Vec<_>>()))
    }

    /// The columns that a goal on this workflow saves. A goal runs agent steps
    /// alone: its orchestrator creates each of its tasks.
    pub(crate) fn goal_columns(&self) -> Result<Vec<GoalStep>> {
        let refused = |part: String| {
            StoreError::Invalid(format!(
                "a goal on the workflow {} cannot run {part}; create a task on it",
                self.name
            ))
        };
        let parsed = self.readable()?;
        let steps = parsed.steps.iter().map(|entry| match entry {
            WorkflowEntry::Include(include) => {
                Err(refused(format!("the include of {}", include.workflow)))
            }
            WorkflowEntry::Step(step) if !step.members.is_empty() => Err(refused(format!(
                "the parallel list of the step {}",
                step.id
            ))),
            WorkflowEntry::Step(step) if step.subflow.is_some() => {
                Err(refused(format!("the subflow of the step {}", step.id)))
            }
            WorkflowEntry::Step(step) => Ok(step.as_ref()),
        });
        Ok(saved_list(&steps.collect::<Result<Vec<_>>>()?))
    }

    fn readable(&self) -> Result<workflow::Workflow> {
        self.parsed().map_err(|e| {
            StoreError::Invalid(format!(
                "workflow {} cannot be read, so nothing runs on it: {e}",
                self.name
            ))
        })
    }
}

/// The saved form of a list of expanded `steps`.
fn saved_list(steps: &[&WorkflowStep]) -> Vec<GoalStep> {
    steps
        .iter()
        .enumerate()
        .map(|(ordinal, step)| {
            let mut saved = GoalStep::of(ordinal, step);
            saved.subflow = step.subflow.as_ref().map(|subflow| {
                // An expanded list holds no include.
                let steps: Vec<&WorkflowStep> = subflow
                    .iter()
                    .filter_map(|entry| match entry {
                        WorkflowEntry::Step(step) => Some(step.as_ref()),
                        WorkflowEntry::Include(_) => None,
                    })
                    .collect();
                saved_list(&steps)
            });
            saved
        })
        .collect()
}

/// A [`WorkflowParseError`], said as invalid input naming the line it failed
/// on.
fn invalid(e: WorkflowParseError) -> StoreError {
    StoreError::Invalid(e.to_string())
}

/// The `PRIMARY KEY (name)` violation, said in the terms the caller used.
fn taken(e: sqlx::Error, name: &str) -> StoreError {
    match e {
        sqlx::Error::Database(ref db) if db.is_unique_violation() => {
            StoreError::Conflict(format!("workflow name already exists: {name}"))
        }
        other => StoreError::Db(other),
    }
}
