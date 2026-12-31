//! One page of the session listing, and everything its rows are read with.
//!
//! The daemon keeps every session it ever ran, so the listing never loads
//! them all: the store filters, sorts, counts and cuts, on the keys that
//! migration 0071 gives each row.

use std::collections::HashMap;
use std::path::PathBuf;

use ariadne_core::{Seat, TokenUsage};
use chrono::{DateTime, Utc};

use crate::query::Filtered;
use crate::task_parts::{IDS, ids_json};
use crate::usage::{SUMS, UsageRow};
use crate::{AgentSession, Result, SessionFilter, Store};

/// The order of the listing. A page and the index of it name the same one.
const NEWEST_FIRST: &str = " ORDER BY activity_key DESC, agent_key, id LIMIT ?";

/// The table of the default page, whose live sessions one index holds in the
/// order of the listing. Named, because SQLite has no statistics of the table
/// and takes the index of the status alone, which it then has to sort.
const LIVE_SESSIONS: &str = "agent_sessions INDEXED BY idx_sessions_live_listing";

/// The directory, or one below it, as [`std::path::Path::starts_with`] says it:
/// both sides end with a slash, so a name that only starts alike does not
/// match, and the `.` parts and the empty parts of the stored path go first.
///
/// `replace` does not see a match that its own output makes, so a run of parts
/// needs its separators apart. Doubled slashes let each `/./` go on its own.
/// Then `/./`, which no path holds any more, stands for each slash, and `.//`
/// is the seam between two of them.
const IN_DIR: &str = " AND substr(worktree_path, 1, 1) = '/' AND instr(\
    replace(replace(replace(\
        replace(replace(replace(worktree_path || '/', '/', '//'), '/./', ''), '//', '/'), \
    '/', '/./'), './/', ''), '/./', '/'), ?) = 1";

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
    /// The pull requests whose title holds it, by id, each with that title.
    /// The store has no title of a request (pull-requests).
    pub pull_requests: HashMap<String, String>,
}

/// Where a session stands in the order of the listing.
#[derive(Debug, Clone)]
pub struct SessionKey {
    /// None where the activity cannot be read.
    pub activity: Option<DateTime<Utc>>,
    pub agent_id: String,
    pub id: String,
}

/// The sessions of one page, what they are shown with, and how many the
/// filters keep on every page: all of one moment of the database.
#[derive(Debug)]
pub struct SessionPage {
    pub sessions: Vec<AgentSession>,
    pub parts: SessionPageParts,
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

/// A moment in the form of `agent_sessions.activity_key` (migration 0071).
fn activity_key(at: DateTime<Utc>) -> String {
    let minutes = 2_000_000_000 + at.timestamp().div_euclid(60);
    let key = format!("{minutes:010}:{}", at.format("%S%.9f"));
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
        // A goal, a task or a request narrows the rows more than the status.
        let narrow = &self.rows;
        let narrow = narrow.goal_id.is_some()
            || narrow.task_id.is_some()
            || narrow.pull_request_id.is_some();
        let table = if self.rows.live_only && !narrow {
            LIVE_SESSIONS
        } else {
            "agent_sessions"
        };
        self.rows
            .clone()
            .rows_of(table)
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

/// The rows after `key`, in parts that follow each other in the order of the
/// listing. An index seeks the start of each one, so a long run of rows with
/// one activity costs no scan of those before the key.
fn after(rows: Filtered, key: &SessionKey) -> [Filtered; 3] {
    let activity = key.activity.map(activity_key).unwrap_or_default();
    let (agent, id) = (key.agent_id.clone(), key.id.clone());
    [
        rows.clone().with(
            " AND activity_key = ? AND agent_key = ? AND id > ?",
            [activity.clone(), agent.clone(), id],
        ),
        rows.clone().with(
            " AND activity_key = ? AND agent_key > ?",
            [activity.clone(), agent],
        ),
        rows.with(" AND activity_key < ?", [activity]),
    ]
}

impl Store {
    /// At most `limit` sessions of the listing, newest activity first, from
    /// just after `from`, with their parts, and the count of all that `filter`
    /// keeps. One snapshot of the database gives all of it, so the title that
    /// kept a row is the title it is shown with.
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
        let ranges = match from {
            Some(key) => after(rows, key).to_vec(),
            None => vec![rows],
        };
        let mut sessions: Vec<AgentSession> = Vec::new();
        for range in ranges {
            let left = limit - sessions.len();
            if left > 0 {
                let next: Vec<AgentSession> = range
                    .read(&mut *tx, "SELECT *", NEWEST_FIRST, &[left as i64])
                    .await?;
                sessions.extend(next);
            }
        }
        let parts = parts_of(&mut tx, &sessions).await?;
        Ok(SessionPage {
            sessions,
            parts,
            total: total.first().map_or(0, |(total,)| *total as usize),
        })
    }
}

/// Read [`SessionPageParts`] for every session in `sessions`, in a number of
/// queries that does not change with the number of sessions.
async fn parts_of(
    tx: &mut sqlx::SqliteConnection,
    sessions: &[AgentSession],
) -> Result<SessionPageParts> {
    let ids = |of: fn(&AgentSession) -> Option<&str>| ids_json(sessions.iter().filter_map(of));
    let usage: Vec<SessionUsageRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT session_id, {SUMS} FROM session_usage
          WHERE session_id IN ({IDS}) GROUP BY session_id"
    )))
    .bind(ids(|session| Some(&session.id)))
    .fetch_all(&mut *tx)
    .await?;
    let mut by_id = async |columns: &str, ids: String| -> Result<HashMap<String, String>> {
        let sql = format!("SELECT {columns} WHERE id IN ({IDS})");
        let rows: Vec<(String, String)> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(ids)
            .fetch_all(&mut *tx)
            .await?;
        Ok(rows.into_iter().collect())
    };
    Ok(SessionPageParts {
        task_titles: by_id(
            "id, title FROM task_index",
            ids(|session| session.task_id.as_deref()),
        )
        .await?,
        goal_titles: by_id(
            "id, title FROM goals",
            ids(|session| session.goal_id.as_deref()),
        )
        .await?,
        steps: by_id(
            "id, step FROM task_agents",
            ids(|session| session.task_agent_id.as_deref()),
        )
        .await?,
        usage: usage
            .into_iter()
            .map(|row| (row.session_id, row.usage.into()))
            .collect(),
    })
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
    let pulls = ids_json(title.pull_requests.keys().map(String::as_str));
    Ok(rows.with(&clause, [matching(tasks), matching(goals), pulls]))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use ariadne_core::SessionStatus;

    use super::*;

    async fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("test.db")).await.unwrap();
        (dir, store)
    }

    /// Every mix of the parts that a time can be written with, right and wrong,
    /// gets from SQLite the key that the daemon writes for the moment chrono
    /// reads in it, and those keys sort as the moments do.
    #[tokio::test]
    async fn a_stored_time_has_the_key_of_the_moment_that_the_daemon_reads() {
        let mut texts: Vec<String> = ["", "now", "2026-01-01", "2026-01-01T00:00:00"]
            .map(String::from)
            .to_vec();
        for date in [
            "0000-01-01",
            "2024-02-29",
            "2025-02-29",
            "2026-02-31",
            "2026-04-31",
            "2026-13-01",
            "2026-00-10",
            "2026-01-00",
            "9999-12-31",
            "26-01-01",
        ] {
            for time in [
                "T00:00:00",
                "t23:59:59",
                " 12:30:60",
                "T24:00:00",
                "T10:60:00",
                "T10:00:61",
                "_10:00:00",
                "T1:00:00",
            ] {
                for fraction in [
                    "",
                    ".",
                    ".0",
                    ".5",
                    ".50",
                    ".123456789",
                    ".1234567891",
                    ".000000001",
                    ".5.5",
                ] {
                    for zone in [
                        "",
                        "Z",
                        "z",
                        "+00:00",
                        "-23:59",
                        "+23:59",
                        "\u{2212}05:30",
                        "+24:00",
                        "+01:60",
                        "+0100",
                        "+01",
                        "Z ",
                        " Z",
                        "UTC",
                        "Z\0",
                        "Z\0 and more",
                        "\0Z",
                    ] {
                        texts.push(format!("{date}{time}{fraction}{zone}"));
                    }
                }
            }
        }
        let (_dir, store) = store().await;
        let mut tx = store.w().begin().await.unwrap();
        for (id, text) in texts.iter().enumerate() {
            sqlx::query(
                "INSERT INTO agent_sessions (id, seat, model, created_at)
                 VALUES (printf('%06d', ?), 'reviewer', 'stub:model', ?)",
            )
            .bind(id as i64)
            .bind(text)
            .execute(&mut *tx)
            .await
            .unwrap();
        }
        tx.commit().await.unwrap();

        let keys: Vec<String> =
            sqlx::query_scalar("SELECT activity_key FROM agent_sessions ORDER BY id")
                .fetch_all(store.r())
                .await
                .unwrap();

        assert_eq!(keys.len(), texts.len());
        let mut moments = Vec::new();
        for (text, key) in texts.iter().zip(&keys) {
            let read = DateTime::parse_from_rfc3339(text).ok();
            let read = read.map(|at| at.with_timezone(&Utc));
            assert_eq!(*key, read.map(activity_key).unwrap_or_default(), "{text:?}");
            moments.push((read, key));
        }
        // The dates, times, fractions and zones above that are right.
        let read = moments.iter().filter(|(read, _)| read.is_some()).count();
        assert_eq!(read, 3 * 3 * 7 * 6);
        moments.sort();
        for pair in moments.windows(2) {
            assert_eq!(
                pair[0].0.cmp(&pair[1].0),
                pair[0].1.cmp(pair[1].1),
                "{pair:?}"
            );
        }
    }

    /// Every path of up to five of these parts is in the directories that
    /// [`Path::starts_with`] puts it in, and in no other.
    #[tokio::test]
    async fn a_directory_holds_the_paths_that_start_with_its_parts() {
        let parts = ["/", ".", "a", "a.", "..", "/a", "\0"];
        let mut paths = vec![String::new()];
        let mut last = paths.clone();
        for _ in 0..5 {
            last = last
                .iter()
                .flat_map(|path| parts.map(|part| format!("{path}{part}")))
                .collect();
            paths.extend(last.iter().cloned());
        }
        paths.sort();
        paths.dedup();
        let (_dir, store) = store().await;
        let mut tx = store.w().begin().await.unwrap();
        for (id, path) in paths.iter().enumerate() {
            sqlx::query(
                "INSERT INTO agent_sessions (id, seat, model, created_at, worktree_path)
                 VALUES (printf('%06d', ?), 'reviewer', 'stub:model', '2026-01-01T00:00:00Z', ?)",
            )
            .bind(id as i64)
            .bind(path)
            .execute(&mut *tx)
            .await
            .unwrap();
        }
        tx.commit().await.unwrap();

        for dir in ["/", "/a", "/a/", "//a/./a", "/a./a", "/../a", "/a/.."] {
            let filter = SessionPageFilter {
                dir: Some(dir.into()),
                ..Default::default()
            };
            let page = store
                .session_page(&filter, None, paths.len())
                .await
                .unwrap();
            let kept: Vec<String> = page
                .sessions
                .into_iter()
                .map(|session| session.worktree_path.unwrap())
                .collect();
            let expected: Vec<String> = paths
                .iter()
                .filter(|path| Path::new(path).starts_with(dir))
                .cloned()
                .collect();
            assert!(!expected.is_empty(), "{dir}");
            assert_eq!(kept, expected, "{dir}");
        }
    }

    /// How SQLite reads `rows`: the table, the index and what it seeks in it.
    async fn plan(store: &Store, rows: &Filtered, head: &str, tail: &str) -> String {
        let limit: &[i64] = if tail.is_empty() { &[] } else { &[50] };
        let head = format!("EXPLAIN QUERY PLAN {head}");
        let steps: Vec<(i64, i64, i64, String)> =
            rows.read(store.r(), &head, tail, limit).await.unwrap();
        let steps: Vec<String> = steps.into_iter().map(|step| step.3).collect();
        steps.join("; ").replace(" agent_sessions USING", "")
    }

    /// Each page of `rows` comes from `index` in its order, with no sort, and
    /// the page after a key starts at that key: `equal` is what the index
    /// seeks before it.
    async fn assert_seeks(rows: SessionFilter, index: &str, equal: &str) {
        let (_dir, store) = store().await;
        let filter = SessionPageFilter {
            rows,
            ..Default::default()
        };
        let first = plan(&store, &filter.filtered(), "SELECT *", NEWEST_FIRST).await;
        assert!(
            first.contains(&format!("INDEX {index}")) && !first.contains("TEMP B-TREE"),
            "{first}"
        );
        let key = SessionKey {
            activity: Some(Utc::now()),
            agent_id: "stub".into(),
            id: "s".into(),
        };
        let seeks = [
            "activity_key=? AND agent_key=? AND id>?",
            "activity_key=? AND agent_key>?",
            "activity_key<?",
        ];
        for (rows, seek) in after(filter.filtered(), &key).iter().zip(seeks) {
            assert_eq!(
                plan(&store, rows, "SELECT *", NEWEST_FIRST).await,
                format!("SEARCH INDEX {index} ({equal}{seek})")
            );
        }
    }

    #[tokio::test]
    async fn an_index_gives_the_order_of_every_session() {
        assert_seeks(SessionFilter::default(), "idx_sessions_listing", "").await;
    }

    #[tokio::test]
    async fn an_index_gives_the_order_of_the_live_sessions_and_their_count() {
        let live = SessionFilter {
            live_only: true,
            ..Default::default()
        };
        assert_seeks(live.clone(), "idx_sessions_live_listing", "").await;

        let (_dir, store) = store().await;
        let default_page = SessionPageFilter {
            rows: live,
            since: Some(Utc::now()),
            ..Default::default()
        };
        let rows = default_page.filtered();
        for (head, tail) in [("SELECT *", NEWEST_FIRST), ("SELECT COUNT(*)", "")] {
            assert_eq!(
                plan(&store, &rows, head, tail).await,
                "SEARCH INDEX idx_sessions_live_listing (activity_key>?)"
            );
        }
    }

    #[tokio::test]
    async fn an_index_gives_the_order_of_the_sessions_of_one_status() {
        let ended = SessionFilter {
            status: Some(SessionStatus::Exited),
            ..Default::default()
        };
        assert_seeks(ended, "idx_sessions_status_listing", "status=? AND ").await;
    }

    #[tokio::test]
    async fn an_index_gives_the_order_of_the_sessions_of_a_goal() {
        for live_only in [false, true] {
            let of_goal = SessionFilter {
                goal_id: Some("g".into()),
                live_only,
                ..Default::default()
            };
            assert_seeks(of_goal, "idx_sessions_goal_listing", "goal_id=? AND ").await;
        }
    }
}
