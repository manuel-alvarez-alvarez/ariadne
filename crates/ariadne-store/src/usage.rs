//! Token-usage repository: what each session spent, and the rollups a task
//! and a goal are read with.
//!
//! One row per `(session_id, source)`, holding that transcript's cumulative
//! totals — see `migrations/0001_init.sql` for what a source is and why a
//! report replaces rather than adds. Everything above a session is a `SUM`
//! over those rows, grouped by whatever the reader groups by, and a session
//! nothing has reported for sums to zero rather than to nothing.

use std::collections::HashMap;

use ariadne_core::{Seat, TokenUsage};

use crate::task_parts::IDS;
use crate::{Change, Result, Store, now};

/// The usage of one staffed agent — the agent of one column of a task, with
/// every run it made summed together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentUsage {
    pub agent_id: String,
    pub usage: TokenUsage,
}

/// The usage of every session of one seat, whichever agent ran them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeatUsage {
    pub seat: Seat,
    pub usage: TokenUsage,
}

/// The three counters as SQLite holds them: a sum that no row contributed to
/// is `NULL`, and a reader wants a zero.
pub(crate) const SUMS: &str = "COALESCE(SUM(input_tokens), 0), \
                    COALESCE(SUM(cached_input_tokens), 0), \
                    COALESCE(SUM(output_tokens), 0)";

/// One summed row, in the order [`SUMS`] selects them.
type Sums = (i64, i64, i64);

impl Store {
    /// Record what one transcript of a session has spent so far, replacing
    /// whatever it last reported.
    ///
    /// Answers what that moved, or None where it moved nothing: a report
    /// identical to the stored one is written nowhere and announced to
    /// nobody, which matters because agents re-report their totals on every
    /// event they send. What it moved is how far each counter rose over the
    /// one this transcript held, read in the same transaction as the write,
    /// so two reports racing each answer their own step; a counter that fell
    /// moved by zero.
    ///
    /// A report that does move it is announced three times over — the
    /// session, the task that owns it where there is one, and the goal —
    /// since each of those carries the rollup in its own fat event, and a
    /// watcher holding a stale task would otherwise never hear that its
    /// figures moved.
    pub async fn upsert_session_usage(
        &self,
        session_id: &str,
        source: &str,
        usage: TokenUsage,
    ) -> Result<Option<TokenUsage>> {
        self.write_session_usage(session_id, source, usage, None)
            .await
    }

    /// The same write for the report an event carries. Every write is
    /// stamped with a durable sequence: the event's position here, and a
    /// new position for a write made outside an event. The
    /// position is stored, so it holds across restarts and never depends on
    /// the wall clock. A report whose position is behind the stamp already
    /// held is dropped: one seen again after a newer write never replaces it,
    /// whatever its counters say.
    pub async fn upsert_session_usage_of_event(
        &self,
        session_id: &str,
        source: &str,
        usage: TokenUsage,
        event_id: &str,
    ) -> Result<Option<TokenUsage>> {
        self.write_session_usage(session_id, source, usage, Some(event_id))
            .await
    }

    async fn write_session_usage(
        &self,
        session_id: &str,
        source: &str,
        usage: TokenUsage,
        event_id: Option<&str>,
    ) -> Result<Option<TokenUsage>> {
        let mut tx = self.w().begin().await?;
        let report_seq: i64 = match event_id {
            Some(id) => {
                sqlx::query_scalar("SELECT report_seq FROM agent_events WHERE id = ?")
                    .bind(id)
                    .fetch_one(&mut *tx)
                    .await?
            }
            None => {
                sqlx::query_scalar(
                    "UPDATE usage_report_order SET position = position + 1 RETURNING position",
                )
                .fetch_one(&mut *tx)
                .await?
            }
        };
        let held: Option<(i64, i64, i64)> = sqlx::query_as(
            "SELECT input_tokens, cached_input_tokens, output_tokens
               FROM session_usage WHERE session_id = ? AND source = ?",
        )
        .bind(session_id)
        .bind(source)
        .fetch_optional(&mut *tx)
        .await?;
        let written = sqlx::query(
            "INSERT INTO session_usage (session_id, source, input_tokens,
                                        cached_input_tokens, output_tokens, updated_at, report_seq)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (session_id, source) DO UPDATE
                SET input_tokens        = excluded.input_tokens,
                    cached_input_tokens = excluded.cached_input_tokens,
                    output_tokens       = excluded.output_tokens,
                    updated_at          = CASE WHEN input_tokens        <> excluded.input_tokens
                                                 OR cached_input_tokens <> excluded.cached_input_tokens
                                                 OR output_tokens       <> excluded.output_tokens
                                               THEN excluded.updated_at ELSE updated_at END,
                    report_seq          = excluded.report_seq
              WHERE report_seq IS NULL OR report_seq < excluded.report_seq
                 OR (? AND report_seq = excluded.report_seq)",
        )
        .bind(session_id)
        .bind(source)
        .bind(stored(usage.input_tokens))
        .bind(stored(usage.cached_input_tokens))
        .bind(stored(usage.output_tokens))
        .bind(now())
        .bind(report_seq)
        .bind(event_id.is_none())
        .execute(&mut *tx)
        .await?
        .rows_affected()
            > 0;
        tx.commit().await?;
        let changed = written
            && held.is_none_or(|(input, cached, output)| {
                (input, cached, output)
                    != (
                        stored(usage.input_tokens),
                        stored(usage.cached_input_tokens),
                        stored(usage.output_tokens),
                    )
            });
        if !changed {
            return Ok(None);
        }
        let (input, cached, output) = held.unwrap_or_default();
        let rose = |now: u64, then: i64| now.saturating_sub(u64::try_from(then).unwrap_or(0));
        let moved = TokenUsage {
            input_tokens: rose(usage.input_tokens, input),
            cached_input_tokens: rose(usage.cached_input_tokens, cached),
            output_tokens: rose(usage.output_tokens, output),
        };
        let session = self.get_session(session_id).await?;
        self.publish(Change::SessionUpdated(session.clone()));
        if let Some(task_id) = &session.task_id {
            self.publish_task_update(task_id, 1).await?;
        }
        if let Some(goal_id) = &session.goal_id
            && match &session.task_id {
                Some(id) => self.remote_task_context(id).await?.is_none(),
                None => true,
            }
        {
            self.publish_goal_update(goal_id).await?;
        }
        Ok(Some(moved))
    }

    /// What one session has spent, summed over every transcript it reported
    /// under.
    pub async fn session_usage(&self, session_id: &str) -> Result<TokenUsage> {
        let sums: Sums = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {SUMS} FROM session_usage WHERE session_id = ?"
        )))
        .bind(session_id)
        .fetch_one(self.r())
        .await?;
        Ok(usage_of(sums))
    }

    /// What a task has spent, one entry per agent that has a session on it,
    /// with every run of it summed. Ordered by agent id, so a reader sees the
    /// same order twice running.
    ///
    /// The join is outer because having spent nothing is not the same as not
    /// being here: an agent whose session has yet to report reads as zeros,
    /// and an agent with no session at all is absent.
    pub async fn task_usage(&self, task_id: &str) -> Result<Vec<AgentUsage>> {
        let rows: Vec<(String, i64, i64, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT s.task_agent_id, {SUMS}
               FROM agent_sessions s
          LEFT JOIN session_usage u ON u.session_id = s.id
              WHERE s.task_id = ? AND s.task_agent_id IS NOT NULL
           GROUP BY s.task_agent_id
           ORDER BY s.task_agent_id"
        )))
        .bind(task_id)
        .fetch_all(self.r())
        .await?;
        Ok(rows
            .into_iter()
            .map(|(agent_id, input, cached, output)| AgentUsage {
                agent_id,
                usage: usage_of((input, cached, output)),
            })
            .collect())
    }
}

impl Store {
    /// [`Store::task_usage`] of each task in `task_ids`, a JSON array, by task
    /// id, in one query.
    pub(crate) async fn usage_of_tasks(
        &self,
        task_ids: &str,
    ) -> Result<HashMap<String, Vec<AgentUsage>>> {
        let rows: Vec<(String, String, i64, i64, i64)> =
            sqlx::query_as(sqlx::AssertSqlSafe(format!(
                "SELECT s.task_id, s.task_agent_id, {SUMS}
                   FROM agent_sessions s
              LEFT JOIN session_usage u ON u.session_id = s.id
                  WHERE s.task_id IN ({IDS}) AND s.task_agent_id IS NOT NULL
               GROUP BY s.task_id, s.task_agent_id
               ORDER BY s.task_id, s.task_agent_id"
            )))
            .bind(task_ids)
            .fetch_all(self.r())
            .await?;
        let mut spent: HashMap<String, Vec<AgentUsage>> = HashMap::new();
        for (task_id, agent_id, input, cached, output) in rows {
            spent.entry(task_id).or_default().push(AgentUsage {
                agent_id,
                usage: usage_of((input, cached, output)),
            });
        }
        Ok(spent)
    }
}

/// A counter on its way into SQLite, whose integers are signed. Nothing an
/// agent reports comes near the clamp; it is here so that a number that does
/// is stored as the largest one rather than refused.
fn stored(tokens: u64) -> i64 {
    i64::try_from(tokens).unwrap_or(i64::MAX)
}

/// One summed row read back. A negative total is a column somebody wrote by
/// hand — the ingestion never stores one — and reads as zero rather than
/// wrapping.
pub(crate) fn usage_of((input, cached, output): Sums) -> TokenUsage {
    TokenUsage {
        input_tokens: input.max(0) as u64,
        cached_input_tokens: cached.max(0) as u64,
        output_tokens: output.max(0) as u64,
    }
}
