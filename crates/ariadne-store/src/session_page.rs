//! One page of the session listing, and everything its rows are read with.
//!
//! The daemon keeps every session it ever ran, so the listing never loads
//! them all: the store filters, sorts, counts and cuts, on the keys that
//! migration 0071 gives each row.

use std::collections::HashMap;
use std::path::PathBuf;

use ariadne_core::{Seat, TokenUsage};
use chrono::{DateTime, Datelike, Utc};

use crate::query::Filtered;
use crate::task_parts::{IDS, ids_json};
use crate::usage::{SUMS, UsageRow};
use crate::{AgentSession, Result, SessionFilter, Store};

/// The order of the listing. A page and the index of it name the same one.
const NEWEST_FIRST: &str = " ORDER BY activity_key DESC, agent_key, id LIMIT ?";

/// The rows after a [`SessionKey`]. The first bound is what an index seeks.
const AFTER: &str = " AND activity_key <= ? AND (activity_key < ? OR agent_key > ? \
                     OR (agent_key = ? AND id > ?))";

/// The directory, or one below it. Both sides end with a slash, so a name
/// that only starts alike does not match. Each pair of replacements takes out
/// a `.` part and an empty part, as [`std::path::Path::components`] does.
const IN_DIR: &str = " AND instr(replace(replace(replace(replace(worktree_path || '/', \
                      '/./', '/'), '/./', '/'), '//', '/'), '//', '/'), ?) = 1";

/// The filters of the session listing.
#[derive(Debug, Clone, Default)]
pub struct SessionPageFilter {
    pub rows: SessionFilter,
    /// The registry agent of the session's model.
    pub agent: Option<String>,
    pub seat: Option<Seat>,
    /// An absolute path: the directory of the session, or one above it.
    pub dir: Option<PathBuf>,
    /// Inclusive bounds of the last activity.
    pub since: Option<DateTime<Utc>>,
    pub until: Option<DateTime<Utc>>,
    pub title: Option<SessionTitleFilter>,
}

/// A text that the title of the work behind a session has to hold.
#[derive(Debug, Clone)]
pub struct SessionTitleFilter {
    /// In lower case.
    pub text: String,
    /// The pull requests whose title holds it. The store has no title of a
    /// request (pull-requests), so the caller names them.
    pub pull_request_ids: Vec<String>,
}

/// Where a session stands in the order of the listing.
#[derive(Debug, Clone)]
pub struct SessionKey {
    /// None where the activity cannot be read.
    pub activity: Option<DateTime<Utc>>,
    pub agent_id: String,
    pub id: String,
}

/// The sessions of one page, and how many the filters keep on every page.
#[derive(Debug)]
pub struct SessionPage {
    pub sessions: Vec<AgentSession>,
    pub total: usize,
}

/// What the sessions of a page are shown with beside their own rows.
#[derive(Debug, Default)]
pub struct SessionPageParts {
    /// The titles of the tasks and of the goals, by id.
    pub task_titles: HashMap<String, String>,
    pub goal_titles: HashMap<String, String>,
    /// As [`Store::session_usage`] answers it, by session id. A session that
    /// has reported nothing is absent.
    pub usage: HashMap<String, TokenUsage>,
    /// The column that each staffed agent works, by agent id.
    pub steps: HashMap<String, String>,
}

/// A moment in the form of `agent_sessions.activity_key`.
fn activity_key(at: DateTime<Utc>) -> String {
    // chrono writes a sign before a year of five digits, which would sort
    // below every other year. A letter sorts above them.
    if at.year() > 9999 {
        return "later".into();
    }
    let key = at.format("%Y-%m-%dT%H:%M:%S%.9f").to_string();
    key.trim_end_matches('0').trim_end_matches('.').to_string()
}

impl SessionPageFilter {
    /// The rows that every filter but the title keeps.
    fn filtered(&self) -> Filtered {
        let dir = self.dir.as_ref().map(|dir| {
            // An empty last part ends the path with its one slash.
            let dir: PathBuf = dir.components().collect();
            dir.join("").display().to_string()
        });
        self.rows
            .clone()
            .rows()
            .maybe(" AND agent_key = ?", self.agent.clone())
            .maybe(" AND seat = ?", self.seat.map(|seat| seat.as_str()))
            .maybe(IN_DIR, dir)
            .maybe(" AND activity_key >= ?", self.since.map(activity_key))
            .maybe(
                " AND activity_key <> '' AND activity_key <= ?",
                self.until.map(activity_key),
            )
    }
}

/// The rows after `key` in the order of the listing.
fn after(rows: Filtered, key: &SessionKey) -> Filtered {
    let activity = key.activity.map(activity_key).unwrap_or_default();
    rows.with(
        AFTER,
        [
            activity.clone(),
            activity,
            key.agent_id.clone(),
            key.agent_id.clone(),
            key.id.clone(),
        ],
    )
}

impl Store {
    /// At most `limit` sessions of the listing, newest activity first, from
    /// just after `from`, and the count of all that `filter` keeps. Both come
    /// from one snapshot of the database.
    pub async fn session_page(
        &self,
        filter: &SessionPageFilter,
        from: Option<&SessionKey>,
        limit: usize,
    ) -> Result<SessionPage> {
        let mut tx = self.r().begin().await?;
        let mut rows = filter.filtered();
        if let Some(title) = &filter.title {
            rows = titled(&mut tx, rows, title).await?;
        }
        let total: Vec<(i64,)> = rows.read(&mut *tx, "SELECT COUNT(*)", "", &[]).await?;
        let page = match from {
            Some(key) => after(rows, key),
            None => rows,
        };
        let sessions = page
            .read(&mut *tx, "SELECT *", NEWEST_FIRST, &[limit as i64])
            .await?;
        Ok(SessionPage {
            sessions,
            total: total.first().map_or(0, |(total,)| *total as usize),
        })
    }

    /// Read [`SessionPageParts`] for every session in `sessions`, in a number
    /// of queries that does not change with the number of sessions.
    pub async fn session_page_parts(&self, sessions: &[AgentSession]) -> Result<SessionPageParts> {
        let ids = |of: fn(&AgentSession) -> Option<&str>| ids_json(sessions.iter().filter_map(of));
        let pairs = async |sql: &str, ids: String| -> Result<HashMap<String, String>> {
            let rows: Vec<(String, String)> =
                sqlx::query_as(sqlx::AssertSqlSafe(format!("{sql} IN ({IDS})")))
                    .bind(ids)
                    .fetch_all(self.r())
                    .await?;
            Ok(rows.into_iter().collect())
        };
        let usage: Vec<SessionUsageRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT session_id, {SUMS} FROM session_usage
              WHERE session_id IN ({IDS}) GROUP BY session_id"
        )))
        .bind(ids(|session| Some(&session.id)))
        .fetch_all(self.r())
        .await?;
        Ok(SessionPageParts {
            task_titles: pairs(
                "SELECT id, title FROM task_index WHERE id",
                ids(|session| session.task_id.as_deref()),
            )
            .await?,
            goal_titles: pairs(
                "SELECT id, title FROM goals WHERE id",
                ids(|session| session.goal_id.as_deref()),
            )
            .await?,
            usage: usage
                .into_iter()
                .map(|row| (row.session_id, row.usage.into()))
                .collect(),
            steps: pairs(
                "SELECT id, step FROM task_agents WHERE id",
                ids(|session| session.task_agent_id.as_deref()),
            )
            .await?,
        })
    }
}

/// The summed usage of one session.
#[derive(sqlx::FromRow)]
struct SessionUsageRow {
    session_id: String,
    #[sqlx(flatten)]
    usage: UsageRow,
}

/// The rows whose title holds the text of `title`.
///
/// SQLite folds the case of ASCII letters alone, so the titles are matched
/// here. Only those of the work behind `rows` are read. The title of a
/// session is its task's, else its goal's, else its request's.
async fn titled(
    tx: &mut sqlx::SqliteConnection,
    rows: Filtered,
    title: &SessionTitleFilter,
) -> Result<Filtered> {
    let matching = |works: Vec<(String, String)>| {
        let kept = works
            .iter()
            .filter(|(_, work)| work.to_lowercase().contains(&title.text));
        ids_json(kept.map(|(id, _)| id.as_str()))
    };
    let tasks = rows
        .read(
            &mut *tx,
            "SELECT id, title FROM task_index WHERE id IN (SELECT task_id",
            ")",
            &[],
        )
        .await?;
    let goals = rows
        .read(
            &mut *tx,
            "SELECT id, title FROM goals WHERE id IN (SELECT goal_id",
            " AND task_id IS NULL)",
            &[],
        )
        .await?;
    let clause = format!(
        " AND (task_id IN ({IDS}) OR (task_id IS NULL AND (goal_id IN ({IDS}) \
         OR (pull_request_id IN ({IDS}) \
             AND NOT EXISTS (SELECT 1 FROM goals g WHERE g.id = agent_sessions.goal_id)))))"
    );
    let pulls = ids_json(title.pull_request_ids.iter().map(String::as_str));
    Ok(rows.with(&clause, [matching(tasks), matching(goals), pulls]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How SQLite reads the page of `filter` after `from`.
    async fn plan(filter: SessionPageFilter, from: Option<SessionKey>) -> String {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("test.db")).await.unwrap();
        let rows = filter.filtered();
        let page = match &from {
            Some(key) => after(rows, key),
            None => rows,
        };
        let steps: Vec<(i64, i64, i64, String)> = page
            .read(
                store.r(),
                "EXPLAIN QUERY PLAN SELECT *",
                NEWEST_FIRST,
                &[50],
            )
            .await
            .unwrap();
        let steps: Vec<String> = steps.into_iter().map(|step| step.3).collect();
        steps.join("; ")
    }

    fn key() -> SessionKey {
        SessionKey {
            activity: Some(Utc::now()),
            agent_id: "stub".into(),
            id: "s".into(),
        }
    }

    #[tokio::test]
    async fn an_index_gives_the_order_of_the_listing() {
        let all = plan(SessionPageFilter::default(), None).await;
        assert_eq!(all, "SCAN agent_sessions USING INDEX idx_sessions_listing");
        let next = plan(SessionPageFilter::default(), Some(key())).await;
        assert_eq!(
            next,
            "SEARCH agent_sessions USING INDEX idx_sessions_listing (activity_key<?)"
        );
    }

    #[tokio::test]
    async fn an_index_gives_the_sessions_of_a_goal_in_the_order_of_the_listing() {
        let filter = SessionPageFilter {
            rows: SessionFilter {
                goal_id: Some("g".into()),
                ..Default::default()
            },
            ..Default::default()
        };
        assert_eq!(
            plan(filter.clone(), None).await,
            "SEARCH agent_sessions USING INDEX idx_sessions_goal_listing (goal_id=?)"
        );
        assert_eq!(
            plan(filter, Some(key())).await,
            "SEARCH agent_sessions USING INDEX idx_sessions_goal_listing \
             (goal_id=? AND activity_key<?)"
        );
    }
}
