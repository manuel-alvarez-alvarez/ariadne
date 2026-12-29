//! Token-usage repository: what each session spent, and the rollups a task
//! and a goal are read with.
//!
//! One row per `(session_id, source)`, holding that transcript's cumulative
//! totals — see `migrations/0001_init.sql` for what a source is and why a
//! report replaces rather than adds. Everything above a session is a `SUM`
//! over those rows, grouped by whatever the reader groups by, and a session
//! nothing has reported for sums to zero rather than to nothing.
//!
//! A row's cost does not follow its counters: it grows by the price of what
//! each write added, so a price that changes later leaves it as it is (012).

use std::collections::HashMap;

use ariadne_core::{Price, Seat, TokenUsage};
use serde::{Deserialize, Serialize};

use crate::task_parts::IDS;
use crate::{Change, Result, Store, now};

/// The usage of one staffed agent — the agent of one column of a task, with
/// every run it made summed together.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentUsage {
    pub agent_id: String,
    pub usage: TokenUsage,
}

/// The usage of every session of one seat, whichever agent ran them.
#[derive(Debug, Clone, PartialEq)]
pub struct SeatUsage {
    pub seat: Seat,
    pub usage: TokenUsage,
}

/// What one model spent of a transcript so far, and the price of the model
/// now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelUsage {
    /// The model as the transcript names it. Empty for the session's own.
    pub model: String,
    pub tokens: TokenUsage,
    /// None for a model with no price: its tokens get no cost.
    pub price: Option<Price>,
}

/// What a launch has spent so far, as one write of its usage.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UsageReport {
    /// The cumulative totals of each model. Empty where the write has only a
    /// cost: the counters stay as they are.
    pub models: Vec<ModelUsage>,
    pub reported: Option<ReportedCost>,
}

/// The cost an agent reports: the total of its conversation, which can hold
/// what earlier launches spent.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ReportedCost {
    pub usd: f64,
    /// The tokens the agent counts under that cost, input and output, where
    /// it says so.
    pub tokens: Option<u64>,
}

impl From<TokenUsage> for UsageReport {
    /// Counters whose model has no price.
    fn from(tokens: TokenUsage) -> Self {
        Self {
            models: vec![ModelUsage {
                model: String::new(),
                tokens,
                price: None,
            }],
            reported: None,
        }
    }
}

/// The counters and the cost as SQLite holds them: a sum of counters that no
/// row contributed to is `NULL`, and a reader wants a zero. A sum of costs
/// passes over a row with none, and is `NULL` where every row has none.
pub(crate) const SUMS: &str = "COALESCE(SUM(input_tokens), 0) AS input_tokens, \
                    COALESCE(SUM(cached_input_tokens), 0) AS cached_input_tokens, \
                    COALESCE(SUM(cache_write_input_tokens), 0) AS cache_write_input_tokens, \
                    COALESCE(SUM(output_tokens), 0) AS output_tokens, \
                    SUM(cost_usd) AS cost_usd, \
                    COALESCE(MAX(cost_estimated), 0) AS cost_estimated";

/// Counters and a cost as a row has them: a row of `session_usage`, or a
/// summed one that selects [`SUMS`].
#[derive(sqlx::FromRow, Clone, Copy, Default)]
pub(crate) struct UsageRow {
    input_tokens: i64,
    cached_input_tokens: i64,
    cache_write_input_tokens: i64,
    output_tokens: i64,
    #[sqlx(default)]
    cost_usd: Option<f64>,
    #[sqlx(default)]
    cost_estimated: bool,
}

/// What `session_usage` holds of one transcript before a write.
#[derive(sqlx::FromRow, Default)]
struct Held {
    #[sqlx(flatten)]
    usage: UsageRow,
    cost_base_usd: Option<f64>,
}

/// A grouped row: who spent it, and the sums.
#[derive(sqlx::FromRow)]
struct AgentRow {
    task_id: String,
    task_agent_id: String,
    #[sqlx(flatten)]
    usage: UsageRow,
}

impl From<AgentRow> for AgentUsage {
    fn from(row: AgentRow) -> Self {
        Self {
            agent_id: row.task_agent_id,
            usage: row.usage.into(),
        }
    }
}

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
    /// moved by zero. Its cost is what the write added to the stored one, or
    /// none where it added nothing: below zero where the agent reports less
    /// than was computed, so the steps of a transcript add up to its cost.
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
        report: impl Into<UsageReport>,
    ) -> Result<Option<TokenUsage>> {
        self.write_session_usage(session_id, source, report.into(), None)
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
        report: impl Into<UsageReport>,
        event_id: &str,
    ) -> Result<Option<TokenUsage>> {
        self.write_session_usage(session_id, source, report.into(), Some(event_id))
            .await
    }

    async fn write_session_usage(
        &self,
        session_id: &str,
        source: &str,
        report: UsageReport,
        event_id: Option<&str>,
    ) -> Result<Option<TokenUsage>> {
        if report == UsageReport::default() {
            return Ok(None);
        }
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
        let held: Option<Held> =
            sqlx::query_as("SELECT * FROM session_usage WHERE session_id = ? AND source = ?")
                .bind(session_id)
                .bind(source)
                .fetch_optional(&mut *tx)
                .await?;
        let (first, held) = (held.is_none(), held.unwrap_or_default());
        let was = TokenUsage::from(held.usage);
        let priced: Vec<PricedRow> = sqlx::query_as(
            "SELECT * FROM session_usage_models WHERE session_id = ? AND source = ?",
        )
        .bind(session_id)
        .bind(source)
        .fetch_all(&mut *tx)
        .await?;

        let mut usage = was;
        if !report.models.is_empty() {
            usage = report.models.iter().map(|part| part.tokens).sum();
            // Counters that no write priced yet are priced whole, so their
            // cost starts here: an estimate of them goes.
            usage.cost_usd = was.cost_usd.filter(|_| !priced.is_empty());
        }
        for part in &report.models {
            let before = priced
                .iter()
                .find(|row| row.model == part.model)
                .map(|row| TokenUsage::from(row.usage))
                .unwrap_or_default();
            if let Some(price) = &part.price
                && part.tokens != before
            {
                let added = price.cost(&part.tokens) - price.cost(&before);
                usage.cost_usd = Some((usage.cost_usd.unwrap_or(0.0) + added).max(0.0));
            }
        }
        let mut base = held.cost_base_usd;
        if let Some(reported) = report.reported {
            let earlier = match base {
                Some(base) => base,
                None => {
                    let read = (!report.models.is_empty()).then_some(usage);
                    earlier_cost(&mut tx, session_id, source, reported, read).await?
                }
            };
            base = Some(earlier);
            usage.cost_usd = Some((reported.usd - earlier).max(0.0));
            usage.cost_estimated = false;
        }

        let counters = StoredCounters::from(usage);
        let written = sqlx::query(
            "INSERT INTO session_usage (session_id, source, input_tokens, cached_input_tokens,
                                        cache_write_input_tokens, output_tokens, cost_usd,
                                        cost_estimated, reported_usd, reported_tokens,
                                        cost_base_usd, updated_at, report_seq)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (session_id, source) DO UPDATE
                SET input_tokens        = excluded.input_tokens,
                    cached_input_tokens = excluded.cached_input_tokens,
                    cache_write_input_tokens = excluded.cache_write_input_tokens,
                    output_tokens       = excluded.output_tokens,
                    cost_usd            = excluded.cost_usd,
                    cost_estimated      = excluded.cost_estimated,
                    reported_usd        = COALESCE(excluded.reported_usd, reported_usd),
                    reported_tokens     = COALESCE(excluded.reported_tokens, reported_tokens),
                    cost_base_usd       = excluded.cost_base_usd,
                    updated_at          = CASE WHEN input_tokens        <> excluded.input_tokens
                                                 OR cached_input_tokens <> excluded.cached_input_tokens
                                                 OR cache_write_input_tokens
                                                    <> excluded.cache_write_input_tokens
                                                 OR output_tokens       <> excluded.output_tokens
                                                 OR cost_usd IS NOT excluded.cost_usd
                                               THEN excluded.updated_at ELSE updated_at END,
                    report_seq          = excluded.report_seq
              WHERE report_seq IS NULL OR report_seq < excluded.report_seq
                 OR (? AND report_seq = excluded.report_seq)",
        )
        .bind(session_id)
        .bind(source)
        .bind(counters.input)
        .bind(counters.cached)
        .bind(counters.cache_write)
        .bind(counters.output)
        .bind(usage.cost_usd)
        .bind(usage.cost_estimated)
        .bind(report.reported.map(|reported| reported.usd))
        .bind(report.reported.and_then(|reported| reported.tokens).map(stored))
        .bind(base)
        .bind(now())
        .bind(report_seq)
        .bind(event_id.is_none())
        .execute(&mut *tx)
        .await?
        .rows_affected()
            > 0;
        if !written {
            return Ok(None);
        }
        for part in &report.models {
            let counters = StoredCounters::from(part.tokens);
            sqlx::query(
                "INSERT OR REPLACE INTO session_usage_models
                     (session_id, source, model, input_tokens, cached_input_tokens,
                      cache_write_input_tokens, output_tokens)
                 VALUES (?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(session_id)
            .bind(source)
            .bind(&part.model)
            .bind(counters.input)
            .bind(counters.cached)
            .bind(counters.cache_write)
            .bind(counters.output)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        if !first && usage == was {
            return Ok(None);
        }
        let added = usage.cost_usd.unwrap_or(0.0) - was.cost_usd.unwrap_or(0.0);
        let moved = TokenUsage {
            input_tokens: usage.input_tokens.saturating_sub(was.input_tokens),
            cached_input_tokens: usage
                .cached_input_tokens
                .saturating_sub(was.cached_input_tokens),
            cache_write_input_tokens: usage
                .cache_write_input_tokens
                .saturating_sub(was.cache_write_input_tokens),
            output_tokens: usage.output_tokens.saturating_sub(was.output_tokens),
            cost_usd: (added != 0.0).then_some(added),
            cost_estimated: false,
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
        let sums: UsageRow = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {SUMS} FROM session_usage WHERE session_id = ?"
        )))
        .bind(session_id)
        .fetch_one(self.r())
        .await?;
        Ok(sums.into())
    }

    /// What a task has spent, one entry per agent that has a session on it,
    /// with every run of it summed. Ordered by agent id, so a reader sees the
    /// same order twice running.
    ///
    /// The join is outer because having spent nothing is not the same as not
    /// being here: an agent whose session has yet to report reads as zeros,
    /// and an agent with no session at all is absent.
    pub async fn task_usage(&self, task_id: &str) -> Result<Vec<AgentUsage>> {
        let rows: Vec<AgentRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT s.task_id, s.task_agent_id, {SUMS}
               FROM agent_sessions s
          LEFT JOIN session_usage u ON u.session_id = s.id
              WHERE s.task_id = ? AND s.task_agent_id IS NOT NULL
           GROUP BY s.task_agent_id
           ORDER BY s.task_agent_id"
        )))
        .bind(task_id)
        .fetch_all(self.r())
        .await?;
        Ok(rows.into_iter().map(AgentUsage::from).collect())
    }
}

impl Store {
    /// The models of the sessions whose usage was written before there were
    /// costs, and has had none since.
    pub async fn models_without_cost(&self) -> Result<Vec<String>> {
        Ok(sqlx::query_scalar(
            "SELECT DISTINCT s.model FROM usage_cost_backfill b
               JOIN agent_sessions s ON s.id = b.session_id",
        )
        .fetch_all(self.r())
        .await?)
    }

    /// Give each usage of `models` that was written before there were costs
    /// one cost, marked as estimated: its counters at the price of its
    /// session's model, or no cost where that model has no price. A usage
    /// that has a cost by now keeps it. Each one is settled here for good.
    pub async fn backfill_costs(&self, models: &[(String, Option<Price>)]) -> Result<()> {
        let mut tx = self.w().begin().await?;
        for (model, price) in models {
            const OF_MODEL: &str = "session_id IN (SELECT id FROM agent_sessions WHERE model = ?)";
            if let Some(price) = price {
                let rows: Vec<BackfillRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
                    "SELECT u.* FROM session_usage u JOIN usage_cost_backfill b
                         ON b.session_id = u.session_id AND b.source = u.source
                      WHERE u.cost_usd IS NULL AND u.{OF_MODEL}"
                )))
                .bind(model)
                .fetch_all(&mut *tx)
                .await?;
                for row in rows {
                    sqlx::query(
                        "UPDATE session_usage SET cost_usd = ?, cost_estimated = 1
                          WHERE session_id = ? AND source = ?",
                    )
                    .bind(price.cost(&row.usage.into()))
                    .bind(row.session_id)
                    .bind(row.source)
                    .execute(&mut *tx)
                    .await?;
                }
            }
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "DELETE FROM usage_cost_backfill WHERE {OF_MODEL}"
            )))
            .bind(model)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }
}

impl Store {
    /// [`Store::task_usage`] of each task in `task_ids`, a JSON array, by task
    /// id, in one query.
    pub(crate) async fn usage_of_tasks(
        &self,
        task_ids: &str,
    ) -> Result<HashMap<String, Vec<AgentUsage>>> {
        let rows: Vec<AgentRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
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
        for row in rows {
            spent
                .entry(row.task_id.clone())
                .or_default()
                .push(row.into());
        }
        Ok(spent)
    }
}

/// How much of the `reported` cost of a launch its earlier launches spent.
///
/// An agent that resumes a conversation carries its total on or starts it
/// again at zero: Claude Code does either, by how its last process ended. The
/// total carries on where it holds more than `read`, what this launch spent by
/// its transcript, and the excess is nearer to what the earlier launches spent
/// than to nothing. The tokens tell that best; a computed cost can be well
/// below the reported one.
async fn earlier_cost(
    tx: &mut sqlx::SqliteConnection,
    session_id: &str,
    source: &str,
    reported: ReportedCost,
    read: Option<TokenUsage>,
) -> Result<f64> {
    let last: Option<(f64, Option<i64>)> = sqlx::query_as(
        "SELECT reported_usd, reported_tokens FROM session_usage
          WHERE session_id = ? AND source <> ? AND reported_usd IS NOT NULL
          ORDER BY report_seq DESC LIMIT 1",
    )
    .bind(session_id)
    .bind(source)
    .fetch_optional(&mut *tx)
    .await?;
    let before: UsageRow = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {SUMS} FROM session_usage WHERE session_id = ? AND source <> ?"
    )))
    .bind(session_id)
    .bind(source)
    .fetch_one(&mut *tx)
    .await?;
    let before = TokenUsage::from(before);
    let total = |usage: &TokenUsage| (usage.input_tokens + usage.output_tokens) as f64;
    let (last, last_tokens) = last.unzip();
    let earlier = last.or(before.cost_usd).unwrap_or(0.0);
    let earlier_tokens = match last_tokens.flatten() {
        Some(tokens) => tokens as f64,
        None => total(&before),
    };
    let holds_earlier = match (read, reported.tokens) {
        (Some(read), Some(tokens)) => tokens as f64 - total(&read) > earlier_tokens / 2.0,
        (Some(read), None) if read.cost_usd.is_some() => {
            reported.usd - read.cost_usd.unwrap_or(0.0) > earlier / 2.0
        }
        _ => true,
    };
    // A total below the last one is a new count.
    let fell = last.is_some_and(|last| reported.usd < last);
    Ok(match holds_earlier && !fell {
        true => earlier.min(reported.usd),
        false => 0.0,
    })
}

/// The tokens of one model that have their price already.
#[derive(sqlx::FromRow)]
struct PricedRow {
    model: String,
    #[sqlx(flatten)]
    usage: UsageRow,
}

#[derive(sqlx::FromRow)]
struct BackfillRow {
    session_id: String,
    source: String,
    #[sqlx(flatten)]
    usage: UsageRow,
}

/// A counter on its way into SQLite, whose integers are signed. Nothing an
/// agent reports comes near the clamp; it is here so that a number that does
/// is stored as the largest one rather than refused.
fn stored(tokens: u64) -> i64 {
    i64::try_from(tokens).unwrap_or(i64::MAX)
}

/// The counters of a usage as SQLite takes them.
struct StoredCounters {
    input: i64,
    cached: i64,
    cache_write: i64,
    output: i64,
}

impl From<TokenUsage> for StoredCounters {
    fn from(usage: TokenUsage) -> Self {
        Self {
            input: stored(usage.input_tokens),
            cached: stored(usage.cached_input_tokens),
            cache_write: stored(usage.cache_write_input_tokens),
            output: stored(usage.output_tokens),
        }
    }
}

/// A row read back. A negative total is a column somebody wrote by hand — the
/// ingestion never stores one — and reads as zero rather than wrapping.
impl From<UsageRow> for TokenUsage {
    fn from(row: UsageRow) -> Self {
        Self {
            input_tokens: row.input_tokens.max(0) as u64,
            cached_input_tokens: row.cached_input_tokens.max(0) as u64,
            cache_write_input_tokens: row.cache_write_input_tokens.max(0) as u64,
            output_tokens: row.output_tokens.max(0) as u64,
            cost_usd: row.cost_usd,
            cost_estimated: row.cost_estimated,
        }
    }
}
