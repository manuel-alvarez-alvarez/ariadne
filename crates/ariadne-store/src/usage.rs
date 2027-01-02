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
//! each write added, so a price that changes later leaves it as it is
//! (http-api-event-stream-and-usage).

use std::collections::{BTreeMap, HashMap};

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
    /// What the total held when the launch began, where the agent's own state
    /// says so.
    #[serde(default)]
    pub carried_usd: Option<f64>,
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

/// What `session_usage` holds of one transcript.
#[derive(sqlx::FromRow, Clone, Default)]
struct Launch {
    source: String,
    #[sqlx(flatten)]
    usage: UsageRow,
    reported_usd: Option<f64>,
    reported_tokens: Option<i64>,
    unreported_usd: f64,
    cost_base_usd: Option<f64>,
    carried_usd: Option<f64>,
    judged_usd: Option<f64>,
    judged_excess_tokens: Option<i64>,
    judged_excess_usd: Option<f64>,
    judged_settled: bool,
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
    /// than was computed, so the steps of a session add up to its cost.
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
        let held: Option<Launch> =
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

        let mut launch = held.clone();
        let mut usage = was;
        if !report.models.is_empty() {
            usage = TokenUsage {
                cost_usd: was.cost_usd,
                cost_estimated: was.cost_estimated,
                ..report.models.iter().map(|part| part.tokens).sum()
            };
        }
        // What the tokens of this write add to the cost, and what all of them
        // cost at the prices of now.
        let (mut added, mut computed) = (None, None);
        // Tokens that no write priced yet have no price to add where they are
        // from before there were costs and nobody could tell them apart
        // ([`Store::split_past_usage`]), and where the agent reported their
        // cost before they could be read.
        let covered = priced.is_empty()
            && (was.input_tokens + was.output_tokens > 0 || held.cost_base_usd.is_some());
        for part in &report.models {
            let before = match priced.iter().find(|row| row.model == part.model) {
                Some(row) => TokenUsage::from(row.usage),
                None if covered => part.tokens,
                None => TokenUsage::default(),
            };
            if let Some(price) = &part.price {
                let cost = price.cost(&part.tokens);
                *computed.get_or_insert(0.0) += cost;
                if part.tokens != before {
                    *added.get_or_insert(0.0) += cost - price.cost(&before);
                }
            }
        }
        if let Some(added) = added {
            usage.cost_usd = Some(usage.cost_usd.unwrap_or(0.0) + added);
            launch.unreported_usd += added;
        }
        if let Some(reported) = report.reported {
            usage.cost_usd = Some(reported.usd - held.cost_base_usd.unwrap_or(0.0));
            usage.cost_estimated = false;
            launch.reported_usd = Some(reported.usd);
            launch.reported_tokens = reported.tokens.map(stored);
            launch.unreported_usd = 0.0;
            launch.cost_base_usd = held.cost_base_usd.or(Some(0.0));
            launch.carried_usd = reported.carried_usd.or(held.carried_usd);
        }
        if let (Some(_), Some(total)) = (launch.cost_base_usd, launch.reported_usd)
            && !launch.judged_settled
        {
            let read = !report.models.is_empty();
            if read || launch.judged_usd.is_none() {
                launch.judged_usd = Some(total);
                launch.judged_excess_tokens = launch
                    .reported_tokens
                    .filter(|_| read)
                    .map(|tokens| tokens - stored(usage.input_tokens + usage.output_tokens));
                launch.judged_excess_usd = computed.map(|computed: f64| total - computed);
                // The end of a turn has its last report and all of its tokens.
                launch.judged_settled = read && event_id.is_some();
            }
        }

        let counters = StoredCounters::from(usage);
        let written = sqlx::query(
            "INSERT INTO session_usage (session_id, source, input_tokens, cached_input_tokens,
                                        cache_write_input_tokens, output_tokens, cost_usd,
                                        cost_estimated, reported_usd, reported_tokens,
                                        unreported_usd, cost_base_usd, carried_usd, judged_usd,
                                        judged_excess_tokens, judged_excess_usd, judged_settled,
                                        updated_at, report_seq)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (session_id, source) DO UPDATE
                SET input_tokens        = excluded.input_tokens,
                    cached_input_tokens = excluded.cached_input_tokens,
                    cache_write_input_tokens = excluded.cache_write_input_tokens,
                    output_tokens       = excluded.output_tokens,
                    cost_usd            = excluded.cost_usd,
                    cost_estimated      = excluded.cost_estimated,
                    reported_usd        = excluded.reported_usd,
                    reported_tokens     = excluded.reported_tokens,
                    unreported_usd      = excluded.unreported_usd,
                    cost_base_usd       = excluded.cost_base_usd,
                    carried_usd         = excluded.carried_usd,
                    judged_usd          = excluded.judged_usd,
                    judged_excess_tokens = excluded.judged_excess_tokens,
                    judged_excess_usd   = excluded.judged_excess_usd,
                    judged_settled      = excluded.judged_settled,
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
        .bind(launch.reported_usd)
        .bind(launch.reported_tokens)
        .bind(launch.unreported_usd)
        .bind(launch.cost_base_usd)
        .bind(launch.carried_usd)
        .bind(launch.judged_usd)
        .bind(launch.judged_excess_tokens)
        .bind(launch.judged_excess_usd)
        .bind(launch.judged_settled)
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
            keep_priced(&mut tx, session_id, source, &part.model, part.tokens).await?;
        }
        // A source that no launch was recorded for takes its place now.
        sqlx::query("INSERT OR IGNORE INTO session_launches (session_id, launch_id) VALUES (?, ?)")
            .bind(session_id)
            .bind(source)
            .execute(&mut *tx)
            .await?;
        let settled = settle_reported_totals(&mut tx, session_id).await?;
        tx.commit().await?;
        if !first && usage == was && settled == 0.0 {
            return Ok(None);
        }
        let added = usage.cost_usd.unwrap_or(0.0) - was.cost_usd.unwrap_or(0.0) + settled;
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
    /// What a launch had spent when the costs came, where no write has told it
    /// apart by model yet. Its cache writes are not known.
    pub async fn past_usage(&self, session_id: &str, source: &str) -> Result<Option<TokenUsage>> {
        let past: Option<UsageRow> = sqlx::query_as(
            "SELECT * FROM session_usage u
              WHERE session_id = ? AND source = ? AND input_tokens + output_tokens > 0
                AND NOT EXISTS (SELECT 1 FROM session_usage_models m
                                 WHERE m.session_id = u.session_id AND m.source = u.source)",
        )
        .bind(session_id)
        .bind(source)
        .fetch_optional(self.r())
        .await?;
        Ok(past.map(TokenUsage::from))
    }

    /// Take `models` as what [`Store::past_usage`] was spent on: the next write
    /// prices only what each of them gained since. Changes no usage itself.
    pub async fn split_past_usage(
        &self,
        session_id: &str,
        source: &str,
        models: &BTreeMap<String, TokenUsage>,
    ) -> Result<()> {
        let mut tx = self.w().begin().await?;
        for (model, tokens) in models {
            keep_priced(&mut tx, session_id, source, model, *tokens).await?;
        }
        tx.commit().await?;
        Ok(())
    }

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
    /// What each task in `task_ids` and the subtasks below it spent, at each
    /// depth, by task id. A task whose tree spent nothing has no entry.
    pub(crate) async fn usage_of_trees(
        &self,
        task_ids: &str,
    ) -> Result<HashMap<String, TokenUsage>> {
        #[derive(sqlx::FromRow)]
        struct TreeRow {
            task_id: String,
            #[sqlx(flatten)]
            usage: UsageRow,
        }
        const TREES: &str = "WITH RECURSIVE tree(top, id) AS (
                 SELECT value, value FROM json_each(?)
                 UNION ALL
                 SELECT tree.top, t.id FROM tasks t JOIN tree ON t.parent_id = tree.id
                 UNION ALL
                 SELECT tree.top, r.id FROM source_task_references r
                   JOIN tree ON r.parent_id = tree.id)";
        let mut rows: Vec<TreeRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{TREES}
             SELECT tree.top AS task_id, {SUMS}
               FROM tree
               JOIN agent_sessions s ON s.task_id = tree.id AND s.task_agent_id IS NOT NULL
          LEFT JOIN session_usage u ON u.session_id = s.id
           GROUP BY tree.top"
        )))
        .bind(task_ids)
        .fetch_all(self.r())
        .await?;
        // A far task has its usage in the last report of its worker. Each far
        // task of the tree is a record of its own, so only what the task
        // itself spent counts (hosts, "Usage of a tree with a far subtask").
        let far: Vec<TreeRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{TREES}
             SELECT top AS task_id, {SUMS}
               FROM (SELECT tree.top,
                            json_extract(r.cache, '$.usage.total.input_tokens') AS input_tokens,
                            json_extract(r.cache, '$.usage.total.cached_input_tokens')
                                AS cached_input_tokens,
                            json_extract(r.cache, '$.usage.total.cache_write_input_tokens')
                                AS cache_write_input_tokens,
                            json_extract(r.cache, '$.usage.total.output_tokens') AS output_tokens,
                            json_extract(r.cache, '$.usage.total.cost_usd') AS cost_usd,
                            json_extract(r.cache, '$.usage.total.cost_estimated')
                                AS cost_estimated
                       FROM tree JOIN source_task_references r ON r.id = tree.id)
           GROUP BY top"
        )))
        .bind(task_ids)
        .fetch_all(self.r())
        .await?;
        rows.extend(far);
        let mut spent: HashMap<String, TokenUsage> = HashMap::new();
        for TreeRow { task_id, usage } in rows {
            let sum = spent.entry(task_id).or_default();
            *sum += usage.into();
        }
        Ok(spent)
    }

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

/// Keep `tokens` as the ones of `model` that have their price.
async fn keep_priced(
    tx: &mut sqlx::SqliteConnection,
    session_id: &str,
    source: &str,
    model: &str,
    tokens: TokenUsage,
) -> Result<()> {
    let counters = StoredCounters::from(tokens);
    sqlx::query(
        "INSERT OR REPLACE INTO session_usage_models
             (session_id, source, model, input_tokens, cached_input_tokens,
              cache_write_input_tokens, output_tokens)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(session_id)
    .bind(source)
    .bind(model)
    .bind(counters.input)
    .bind(counters.cached)
    .bind(counters.cache_write)
    .bind(counters.output)
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// Give each launch of a session that reported a total the part of it that the
/// launch itself spent, and answer how much that moved the session's cost.
///
/// An agent that resumes a conversation carries its total on or starts it
/// again at zero: Claude Code does either, by how its last process ended. What
/// it carries on is what its own state says ([`ReportedCost::carried_usd`]).
/// Where that says nothing, [`Launch::holds`] tells by the figures, and a total
/// that carries on is taken to hold the last one, what its launch spent after
/// it, and what each launch since spent without a report.
///
/// Every launch is looked at again on each write, because the last word of a
/// launch can come after the first one of the launch that replaced it.
async fn settle_reported_totals(tx: &mut sqlx::SqliteConnection, session_id: &str) -> Result<f64> {
    let launches: Vec<Launch> = sqlx::query_as(
        "SELECT u.* FROM session_usage u JOIN session_launches l
                 ON l.session_id = u.session_id AND l.launch_id = u.source
              WHERE u.session_id = ? ORDER BY l.position",
    )
    .bind(session_id)
    .fetch_all(&mut *tx)
    .await?;
    let mut moved = 0.0;
    let (mut last_usd, mut earlier) = (0.0, 0.0);
    let (mut last_tokens, mut tokens) = (None, 0);
    for launch in launches {
        let mut cost = launch.usage.cost_usd.unwrap_or(0.0);
        if let Some(base) = launch.cost_base_usd {
            let carried = launch
                .carried_usd
                .filter(|carried| launch.reported_usd >= Some(*carried));
            let now = match carried {
                Some(carried) => carried,
                None if launch.holds(last_usd, last_tokens.unwrap_or(tokens), earlier) => earlier,
                None => 0.0,
            };
            if now != base {
                cost += base - now;
                moved += base - now;
                sqlx::query(
                    "UPDATE session_usage SET cost_usd = ?, cost_base_usd = ?
                      WHERE session_id = ? AND source = ?",
                )
                .bind(cost)
                .bind(now)
                .bind(session_id)
                .bind(&launch.source)
                .execute(&mut *tx)
                .await?;
            }
        }
        tokens += launch.usage.input_tokens + launch.usage.output_tokens;
        match launch.reported_usd {
            Some(usd) => {
                (last_usd, last_tokens) = (usd, launch.reported_tokens);
                earlier = usd + launch.unreported_usd;
            }
            None => earlier += cost,
        }
    }
    Ok(moved)
}

impl Launch {
    /// Whether the total this launch reported holds what the launches before it
    /// spent: `last_usd` is the last total they reported, over `tokens`, and
    /// `earlier` all of their cost.
    ///
    /// It does where it is above what was read of the launch, and the excess is
    /// nearer to what they spent than to nothing. The tokens tell that best; a
    /// computed cost can be well below the reported one. With nothing read,
    /// nothing says that it does, and the total is the launch's own.
    fn holds(&self, last_usd: f64, tokens: i64, earlier: f64) -> bool {
        let above = match (self.judged_excess_tokens, self.judged_excess_usd) {
            (Some(excess), _) => excess as f64 > tokens as f64 / 2.0,
            (None, Some(excess)) => excess > earlier / 2.0,
            (None, None) => false,
        };
        // A total below the last one is a new count.
        above && self.judged_usd.is_some_and(|total| total >= last_usd)
    }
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
