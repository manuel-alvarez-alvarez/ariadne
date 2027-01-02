//! Skill repository.
//!
//! A skill is one document that tells a generic agent how to do one kind of
//! work. Ariadne ships a catalog of them (`defaults::BUILTIN_SKILLS`) and the
//! user adds and edits their own; between them they are the whole of what an
//! agent below the orchestrator can be.
//!
//! A built-in is stored with a `NULL` document while it runs on the text
//! Ariadne ships, so a reworded skill reaches every database without a
//! migration, and a reset is a `NULL` rather than a copy of the default. A
//! skill the catalog gains is seeded into existing databases on their next
//! open, and a skill the catalog loses is taken out of them on the same
//! open, the same way.

use std::ffi::OsStr;
use std::path::Path;

use ariadne_core::SkillScope;

use crate::defaults::{BUILTIN_SKILLS, EXPLAINER_SKILL, MERGED_SKILLS};
use crate::query::Filtered;
use crate::{Change, Result, Skill, Store, StoreError, now};

#[derive(Debug, Clone)]
pub struct NewSkill {
    /// 1 to 64 characters of ASCII letters, digits, hyphens and underscores,
    /// not leading with a hyphen or a dot: how an agent loads the skill and
    /// how a task names it.
    pub name: String,
    /// The whole `SKILL.md`, frontmatter included.
    pub document: String,
    /// What the skill is for, where the user says it.
    pub scope: Option<SkillScope>,
}

/// Whether `name` is shaped as a skill name: 1 to 64 characters of ASCII
/// letters in either case, digits, hyphens and underscores, not leading
/// with a hyphen or a dot.
fn is_skill_name_shape(name: &str) -> bool {
    if name.is_empty() || name.len() > 64 {
        return false;
    }
    if name.starts_with('-') || name.starts_with('.') {
        return false;
    }
    name.bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Whether `name`, joined onto `root`, stays a direct child of it: the
/// join's parent is `root` itself, and its file name is `name` unchanged.
///
/// A name holding a separator, or naming `.` or `..`, walks the join
/// somewhere else instead — `..` has no file name of its own at all, and
/// the rest leave a parent or a file name the join's own does not match.
/// `sync_skills` calls this with the skills directory canonicalized, so a
/// symlink in it is resolved before the comparison; a caller with no real
/// directory on hand — the store — calls it with the empty path instead,
/// since the property it tests is `name`'s alone and holds the same way
/// under any root.
fn stays_in(root: &Path, name: &str) -> bool {
    let candidate = root.join(name);
    candidate.parent() == Some(root) && candidate.file_name() == Some(OsStr::new(name))
}

/// Why `name` is not an acceptable skill name, or `None` where it is.
pub fn skill_name_rejection(name: &str, root: &Path) -> Option<&'static str> {
    if !is_skill_name_shape(name) {
        return Some(
            "skill name must be 1 to 64 characters of ASCII letters, digits, hyphens or \
             underscores, and must not start with a hyphen or a dot",
        );
    }
    if !stays_in(root, name) {
        return Some("skill name must name one entry directly under the skills directory");
    }
    None
}

impl Store {
    /// Seed the shipped skills, by name: a skill the database lacks is
    /// inserted with a NULL document, and no document the database holds is
    /// ever touched — an edit stays an edit, a reset stays a reset. A
    /// built-in the catalog no longer holds is taken back out, so that
    /// shrinking the catalog reaches an old database the way growing it
    /// does.
    ///
    /// Run on every open rather than only into an empty database, which is
    /// what carries an old database across a release that ships a new skill:
    /// the launcher reads the orchestrator's skill by name, so a database
    /// missing it would refuse every orchestrator launch. A skill of the
    /// user's own under a name the catalog gained is adopted rather than
    /// skipped: the row becomes a built-in and its text stays on it as the
    /// override, so a reset of it goes to the shipped document instead of
    /// being refused for having no default behind it. `explainer` is the
    /// exception: no task agent may load it, so the user's own skill keeps
    /// its text and its work under another name
    /// ([`Store::set_aside_own_explainer`]). There is no deliberate
    /// absence for this to overwrite — a built-in refuses deletion
    /// ([`Store::delete_skill`]) — and a deleted skill of the user's own is
    /// not in the catalog, so it stays deleted.
    pub(crate) async fn seed_builtin_skills(&self) -> Result<()> {
        let mut tx = self.w().begin().await?;
        let ts = now();
        self.set_aside_own_explainer(&mut tx, &ts).await?;
        for builtin in &BUILTIN_SKILLS {
            sqlx::query(
                "INSERT INTO skills (name, document, builtin, created_at, updated_at)
                 VALUES (?, NULL, 1, ?, ?)
                 ON CONFLICT (name) DO UPDATE
                 SET builtin = 1, updated_at = excluded.updated_at
                 WHERE skills.builtin = 0",
            )
            .bind(builtin.name)
            .bind(&ts)
            .bind(&ts)
            .execute(&mut *tx)
            .await?;
        }
        self.apply_skill_merges(&mut tx).await?;
        self.prune_dropped_builtins(&mut tx, &ts).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Move a skill of the user's own off the name `explainer`, in any case:
    /// a shipped skill has that name now, and only an explainer session loads
    /// it (explanations). The text moves whole but for its own `name` line, and
    /// each staffing, workflow, column and request that named the skill names
    /// it by the new name, so a task runs on the text it was staffed on.
    async fn set_aside_own_explainer(
        &self,
        tx: &mut sqlx::SqliteConnection,
        ts: &str,
    ) -> Result<()> {
        let own: Option<(String, Option<String>)> = sqlx::query_as(
            "SELECT name, document FROM skills WHERE name = ? COLLATE NOCASE AND builtin = 0",
        )
        .bind(EXPLAINER_SKILL)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((old, document)) = own else {
            return Ok(());
        };
        let taken: Vec<String> = sqlx::query_scalar("SELECT name FROM skills")
            .fetch_all(&mut *tx)
            .await?;
        let new = (1..)
            .map(|n| match n {
                1 => format!("{EXPLAINER_SKILL}-custom"),
                n => format!("{EXPLAINER_SKILL}-custom-{n}"),
            })
            .find(|name| !taken.iter().any(|held| held.eq_ignore_ascii_case(name)))
            .expect("a free name");

        sqlx::query("UPDATE skills SET name = ?, document = ?, updated_at = ? WHERE name = ?")
            .bind(&new)
            .bind(document.map(|document| renamed_document(&document, &old, &new)))
            .bind(ts)
            .bind(&old)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE task_agent_skills SET skill_name = ? WHERE skill_name = ?")
            .bind(&new)
            .bind(&old)
            .execute(&mut *tx)
            .await?;
        for (table, column) in [
            ("goal_steps", "skills"),
            ("remote_task_steps", "skills"),
            ("pull_requests", "review_skills"),
            ("pull_requests", "babysit_skills"),
        ] {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "UPDATE {table} SET {column} =
                   (SELECT json_group_array(iif(value = ?1, ?2, value)) FROM json_each({column}))
                 WHERE ?1 IN (SELECT value FROM json_each({column}))"
            )))
            .bind(&old)
            .bind(&new)
            .execute(&mut *tx)
            .await?;
        }
        self.rename_skills_in_workflows(tx, |name| {
            if name == old {
                new.clone()
            } else {
                name.to_string()
            }
        })
        .await
    }

    /// Rewrite the staffings of a merged skill to the skill that absorbed it
    /// ([`MERGED_SKILLS`]), so that the work an old task did still has a name.
    ///
    /// An agent staffed on both keeps the one row: the pair is the commonest
    /// staffing of a skill that merges, and a primary key holds an agent to
    /// one row per skill. What is left behind is a skill nothing loads, which
    /// [`Store::prune_dropped_builtins`] takes out on the same open.
    async fn apply_skill_merges(&self, tx: &mut sqlx::SqliteConnection) -> Result<()> {
        for (merged, into) in MERGED_SKILLS {
            sqlx::query(
                "DELETE FROM task_agent_skills
                  WHERE skill_name = ?
                    AND agent_id IN (SELECT agent_id FROM task_agent_skills
                                      WHERE skill_name = ?)",
            )
            .bind(merged)
            .bind(into)
            .execute(&mut *tx)
            .await?;
            sqlx::query("UPDATE task_agent_skills SET skill_name = ? WHERE skill_name = ?")
                .bind(into)
                .bind(merged)
                .execute(&mut *tx)
                .await?;
        }
        self.apply_skill_merges_to_documents(tx).await
    }

    /// Rewrite the skill names that workflow documents and goal columns hold
    /// to the names that do their work now. Both are read before the prune,
    /// so a workflow or an active goal never names a skill the prune deletes.
    async fn apply_skill_merges_to_documents(&self, tx: &mut sqlx::SqliteConnection) -> Result<()> {
        self.rename_skills_in_workflows(tx, absorbing_name).await?;

        let steps: Vec<(String, i64, String)> =
            sqlx::query_as("SELECT goal_id, ordinal, skills FROM goal_steps")
                .fetch_all(&mut *tx)
                .await?;
        for (goal_id, ordinal, skills) in steps {
            let Ok(names) = serde_json::from_str::<Vec<String>>(&skills) else {
                continue;
            };
            if names.iter().all(|n| absorbing_name(n) == *n) {
                continue;
            }
            let absorbed = renamed_skills(names.iter().map(String::as_str), absorbing_name);
            sqlx::query("UPDATE goal_steps SET skills = ? WHERE goal_id = ? AND ordinal = ?")
                .bind(serde_json::to_string(&absorbed).expect("skills serialize"))
                .bind(goal_id)
                .bind(ordinal)
                .execute(&mut *tx)
                .await?;
        }
        Ok(())
    }

    /// Bring the skill names of each workflow document to the names `rename`
    /// gives them.
    async fn rename_skills_in_workflows(
        &self,
        tx: &mut sqlx::SqliteConnection,
        rename: impl Fn(&str) -> String,
    ) -> Result<()> {
        let workflows: Vec<(String, String)> =
            sqlx::query_as("SELECT name, document FROM workflows WHERE document IS NOT NULL")
                .fetch_all(&mut *tx)
                .await?;
        for (name, document) in workflows {
            if let Some(renamed) = ariadne_core::workflow::rename_skills(&document, &rename) {
                sqlx::query("UPDATE workflows SET document = ? WHERE name = ?")
                    .bind(renamed)
                    .bind(name)
                    .execute(&mut *tx)
                    .await?;
            }
        }
        Ok(())
    }

    /// Take out the built-ins the catalog no longer holds, in the two ways a
    /// row can be one.
    ///
    /// A row still on the shipped text holds nothing of anybody's, so it
    /// goes. A row somebody wrote a document over holds their text, so it
    /// stays and becomes a skill of their own: theirs to edit and theirs to
    /// delete, with nothing shipped behind it to reset to.
    ///
    /// The one row that stays a built-in is the one an agent of an unfinished
    /// task loads, which the foreign key holds so that the task still reads
    /// as the skills it runs on. It has no text left behind it and
    /// [`crate::Skill::document_text`] reads it as empty; the first open
    /// after the last such task ends takes it out. An ended task's staffing
    /// on it is dropped first, since nothing staffs from that task again.
    async fn prune_dropped_builtins(
        &self,
        tx: &mut sqlx::SqliteConnection,
        ts: &str,
    ) -> Result<()> {
        let shipped = vec!["?"; BUILTIN_SKILLS.len()].join(", ");

        let mut adopted = sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE skills SET builtin = 0, updated_at = ?
             WHERE builtin = 1 AND document IS NOT NULL AND name NOT IN ({shipped})"
        )))
        .bind(ts);
        for builtin in &BUILTIN_SKILLS {
            adopted = adopted.bind(builtin.name);
        }
        adopted.execute(&mut *tx).await?;

        // A task that ended never staffs again (skills-and-staffed-agents,
        // "Staffing of an ended task on a dropped skill"), so its staffing on a
        // dropped skill holds the row for a record alone, and lets it go here
        // rather than keep it, and its shared folder, for good. An unfinished
        // task keeps its staffing until it ends.
        let mut ended = sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM task_agent_skills
             WHERE skill_name IN (
                     SELECT name FROM skills
                      WHERE builtin = 1 AND document IS NULL AND name NOT IN ({shipped}))
               AND agent_id IN (
                     SELECT ta.id FROM task_agents ta
                       JOIN tasks t ON t.id = ta.task_id
                      WHERE t.status IN ('finished', 'cancelled'))"
        )));
        for builtin in &BUILTIN_SKILLS {
            ended = ended.bind(builtin.name);
        }
        ended.execute(&mut *tx).await?;

        let mut dropped = sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM skills
             WHERE builtin = 1 AND document IS NULL AND name NOT IN ({shipped})
               AND name NOT IN (SELECT skill_name FROM task_agent_skills)"
        )));
        for builtin in &BUILTIN_SKILLS {
            dropped = dropped.bind(builtin.name);
        }
        dropped.execute(&mut *tx).await?;
        Ok(())
    }

    /// Create a skill of the user's own. It carries its own document: nothing
    /// ships under its name for it to fall back to.
    pub async fn create_skill(&self, new: NewSkill) -> Result<Skill> {
        if let Some(reason) = skill_name_rejection(&new.name, Path::new("")) {
            return Err(StoreError::Invalid(format!(
                "{reason} (got `{}`)",
                new.name
            )));
        }
        let ts = now();
        // A case-insensitive volume — the macOS default, and Windows's own —
        // maps `Demo` and `demo` to one directory: two rows the exact
        // `UNIQUE` constraint below sees as distinct would still collide the
        // moment `sync_skills` wrote both, one document overwriting the
        // other with no error either side could see.
        //
        // The check and the insert run on the one write connection, in the
        // one transaction, rather than the check reading through the
        // separate read pool first: the write pool holds a single
        // connection, so two concurrent calls each do not interleave their
        // own check and insert here the way they would across two pools —
        // the second call's check waits for the first's whole transaction,
        // commit or rollback, before it ever runs. Checked against every
        // name already here, shipped skills included, not only the user's
        // own.
        let mut tx = self.w().begin().await?;
        let existing: Vec<String> = sqlx::query_scalar("SELECT name FROM skills")
            .fetch_all(&mut *tx)
            .await?;
        if let Some(existing) = existing
            .into_iter()
            .find(|name| name != &new.name && name.eq_ignore_ascii_case(&new.name))
        {
            return Err(StoreError::Conflict(format!(
                "skill name `{}` differs only in case from `{existing}`, which a \
                 case-insensitive filesystem would write to the same directory",
                new.name
            )));
        }
        sqlx::query(
            "INSERT INTO skills (name, document, scope, builtin, created_at, updated_at)
             VALUES (?, ?, ?, 0, ?, ?)",
        )
        .bind(&new.name)
        .bind(&new.document)
        .bind(new.scope.map(|scope| scope.as_str()))
        .bind(&ts)
        .bind(&ts)
        .execute(&mut *tx)
        .await
        .map_err(|e| taken(e, &new.name))?;
        tx.commit().await?;
        let skill = self.get_skill(&new.name).await?;
        self.publish(Change::SkillCreated(skill.clone()));
        Ok(skill)
    }

    pub async fn get_skill(&self, name: &str) -> Result<Skill> {
        self.fetch_by("skill", "skills", "name", name).await
    }

    pub async fn list_skills(&self) -> Result<Vec<Skill>> {
        Filtered::new("skills")
            .fetch(self, " ORDER BY name", &[])
            .await
    }

    /// Write a new document over a skill's. A built-in keeps its default
    /// behind it, which [`Store::reset_skill`] goes back to.
    pub async fn set_skill_document(&self, name: &str, document: &str) -> Result<Skill> {
        self.get_skill(name).await?;
        sqlx::query("UPDATE skills SET document = ?, updated_at = ? WHERE name = ?")
            .bind(document)
            .bind(now())
            .bind(name)
            .execute(self.w())
            .await?;
        let skill = self.get_skill(name).await?;
        self.publish(Change::SkillUpdated(skill.clone()));
        Ok(skill)
    }

    /// Put a built-in back on the text Ariadne ships, by dropping the document
    /// written over it: what is left is the shipped one itself.
    ///
    /// A skill of the user's own has nothing behind it, so there is nothing to
    /// reset it to and the call is refused rather than emptying it.
    pub async fn reset_skill(&self, name: &str) -> Result<Skill> {
        let skill = self.get_skill(name).await?;
        if !skill.is_builtin() {
            return Err(StoreError::Conflict(format!(
                "skill {name} is not one Ariadne ships, so it has no default to go back to"
            )));
        }
        sqlx::query("UPDATE skills SET document = NULL, updated_at = ? WHERE name = ?")
            .bind(now())
            .bind(name)
            .execute(self.w())
            .await?;
        let skill = self.get_skill(name).await?;
        self.publish(Change::SkillUpdated(skill.clone()));
        Ok(skill)
    }

    /// Delete a skill; refused while any staffed agent of a nonterminal goal
    /// still loads it, any goal's snapshot of its columns still names it
    /// while that goal has not yet ended, any workflow's columns still name
    /// it, and refused for a built-in, which is reset rather than removed.
    ///
    /// A workflow document is checked for a skill at save time, but that
    /// proves nothing of a skill deleted afterward: a goal staffs a task
    /// from its own snapshot of the columns it started with, not the
    /// catalog's document, so even editing every workflow clean would not
    /// reach a goal already running on the deleted skill. That snapshot, and
    /// the agents staffed from it, stop mattering once the goal they belong
    /// to is `completed` or `cancelled`: nothing more will staff from it, so
    /// a skill named only by terminal goals is free to delete. A workflow
    /// column names a skill unconditionally, with no goal to go terminal.
    pub async fn delete_skill(&self, name: &str) -> Result<()> {
        let skill = self.get_skill(name).await?;
        if skill.is_builtin() {
            return Err(StoreError::Conflict(format!(
                "skill {name} is one Ariadne ships; reset it instead of deleting it"
            )));
        }
        // Checked and deleted on the store's one writer, in one transaction:
        // a workflow save checks a skill it names the same way, on the same
        // connection, and the single writer serializes the two rather than
        // letting a save between this check and this delete go unseen.
        let mut tx = self.w().begin().await?;
        let agents: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM task_agent_skills tas
             JOIN task_agents ta ON ta.id = tas.agent_id
             JOIN tasks t ON t.id = ta.task_id
             JOIN goals g ON g.id = t.goal_id
             WHERE tas.skill_name = ? AND g.status NOT IN ('completed', 'cancelled')",
        )
        .bind(name)
        .fetch_one(&mut *tx)
        .await?;
        // The agents of a task with no goal count while the task has not
        // ended (skills-and-staffed-agents, "Delete of a skill that a task
        // names").
        let own: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM task_agent_skills tas
             JOIN task_agents ta ON ta.id = tas.agent_id
             JOIN tasks t ON t.id = ta.task_id
             WHERE tas.skill_name = ? AND t.goal_id IS NULL
               AND t.status NOT IN ('finished', 'cancelled')",
        )
        .bind(name)
        .fetch_one(&mut *tx)
        .await?;
        let agents = agents + own;
        if agents > 0 {
            let plural = if agents == 1 { "agent" } else { "agents" };
            return Err(StoreError::Conflict(format!(
                "skill {name} is still loaded by {agents} {plural}"
            )));
        }
        // The saved steps of a task name the skills of its subtasks to come.
        let tasks: i64 = sqlx::query_scalar(
            "SELECT COUNT(DISTINCT s.task_id) FROM remote_task_steps s
             JOIN tasks t ON t.id = s.task_id
             WHERE EXISTS (SELECT 1 FROM json_each(s.skills) WHERE value = ?)
               AND t.status NOT IN ('finished', 'cancelled')",
        )
        .bind(name)
        .fetch_one(&mut *tx)
        .await?;
        if tasks > 0 {
            let plural = if tasks == 1 { "task" } else { "tasks" };
            return Err(StoreError::Conflict(format!(
                "skill {name} is still named by the saved steps of {tasks} {plural}"
            )));
        }
        let goals: i64 = sqlx::query_scalar(
            "SELECT COUNT(DISTINCT gs.goal_id) FROM goal_steps gs
             JOIN goals g ON g.id = gs.goal_id
             WHERE EXISTS (SELECT 1 FROM json_each(gs.skills) WHERE value = ?)
             AND g.status NOT IN ('completed', 'cancelled')",
        )
        .bind(name)
        .fetch_one(&mut *tx)
        .await?;
        if goals > 0 {
            let plural = if goals == 1 { "goal" } else { "goals" };
            return Err(StoreError::Conflict(format!(
                "skill {name} is still named by the columns of {goals} {plural}"
            )));
        }
        let workflows: Vec<crate::Workflow> = sqlx::query_as("SELECT * FROM workflows")
            .fetch_all(&mut *tx)
            .await?;
        if let Some(workflow) = workflows.iter().find(|workflow| {
            workflow
                .parsed()
                .is_ok_and(|parsed| parsed.skills().iter().any(|named| named.skill == name))
        }) {
            return Err(StoreError::Conflict(format!(
                "skill {name} is still named by a column of workflow {}",
                workflow.name
            )));
        }
        sqlx::query("DELETE FROM skills WHERE name = ?")
            .bind(name)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        self.publish(Change::SkillDeleted(name.to_string()));
        Ok(())
    }
}

/// The `PRIMARY KEY (name)` violation, said in the terms the caller used.
fn taken(e: sqlx::Error, name: &str) -> StoreError {
    match e {
        sqlx::Error::Database(ref db) if db.is_unique_violation() => {
            StoreError::Conflict(format!("skill name already exists: {name}"))
        }
        other => StoreError::Db(other),
    }
}

/// The name that does a skill's work now: the absorbing skill of a merged
/// one, or the name itself where nothing merged into another.
fn absorbing_name(name: &str) -> String {
    MERGED_SKILLS
        .iter()
        .find(|(merged, _)| *merged == name)
        .map_or(name, |(_, into)| into)
        .to_string()
}

/// The document of a skill that moves from the name `old` to `new`: its own
/// `name` line follows, and every other line stays as it was.
fn renamed_document(document: &str, old: &str, new: &str) -> String {
    let mut fences = 0;
    document
        .split('\n')
        .map(|line| {
            fences += usize::from(line.trim_end() == "---");
            let own = fences == 1
                && line
                    .strip_prefix("name:")
                    .is_some_and(|name| name.trim().trim_matches(['"', '\'']) == old);
            if own {
                format!("name: {new}")
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The skill names of a list, each brought to the name `rename` gives it. A
/// name the list already holds is dropped, so a column that named both a
/// merged skill and its absorbing one names the absorbing one once.
fn renamed_skills<'a>(
    names: impl IntoIterator<Item = &'a str>,
    rename: impl Fn(&str) -> String,
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in names {
        let name = rename(name);
        if !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

/// "2 goals, 1 agent session": the non-zero holders, counted and named. What
/// a repository's delete refusal is built from.
pub(crate) fn plural_list(holders: &[(i64, &str, &str)]) -> String {
    holders
        .iter()
        .filter(|(n, _, _)| *n > 0)
        .map(|(n, one, many)| format!("{n} {}", if *n == 1 { one } else { many }))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::plural_list;

    #[test]
    fn only_the_holders_that_exist_are_named() {
        assert_eq!(
            plural_list(&[(2, "goal", "goals"), (0, "task", "tasks"), (1, "x", "xs")]),
            "2 goals, 1 x"
        );
        assert_eq!(plural_list(&[(0, "goal", "goals")]), "");
    }
}
