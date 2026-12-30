//! `metric_series` and `metric_samples`: one row per time series and one
//! per raw point. A histogram has no table of its own — it is stored the
//! Prometheus way, as three ordinary series sharing a name stem: `_bucket`
//! (one per `le` label), `_sum` and `_count`. Decomposing a histogram point
//! into those three is the exporter's job (it already holds the bucket
//! boundaries OpenTelemetry gives it); this module stores whatever
//! [`MetricPoint`]s it is handed, and of them only each change of value
//! ([`super::exports`]).

use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::future::Future;
use std::hash::{Hash, Hasher};

use ariadne_core::id::new_id;
use chrono::{DateTime, TimeDelta};
use serde_json::Value;
use sqlx::{QueryBuilder, Row, SqliteConnection};

use super::exports::{
    Change, RESOURCE_SERVICE_LABEL, densify, export_times, first_export_from, record_export,
};
use super::labels::{LabelMatcher, matches_all};
use super::{TelemetryStore, normalize_timestamp};
use crate::{Result, StoreError, now};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetricKind {
    Gauge,
    Counter,
    Histogram,
}

impl MetricKind {
    pub fn as_str(self) -> &'static str {
        match self {
            MetricKind::Gauge => "gauge",
            MetricKind::Counter => "counter",
            MetricKind::Histogram => "histogram",
        }
    }

    fn parse(s: &str) -> Result<Self> {
        match s {
            "gauge" => Ok(MetricKind::Gauge),
            "counter" => Ok(MetricKind::Counter),
            "histogram" => Ok(MetricKind::Histogram),
            other => Err(StoreError::Invalid(format!("unknown metric kind: {other}"))),
        }
    }
}

/// One point to write: a series identity (name, kind, unit, labels) and the
/// value at a timestamp. A repeat of the same name and labels finds its
/// existing series rather than creating another.
#[derive(Debug, Clone)]
pub struct MetricPoint {
    pub name: String,
    pub kind: MetricKind,
    pub unit: Option<String>,
    pub description: Option<String>,
    /// A JSON object; a non-object is stored as `{}`.
    pub labels: Value,
    pub timestamp: String,
    pub value: f64,
}

/// A series' identity and metadata, as read back.
#[derive(Debug, Clone)]
pub struct SeriesMeta {
    pub id: String,
    pub name: String,
    pub kind: MetricKind,
    pub unit: Option<String>,
    pub description: Option<String>,
    pub labels: Value,
}

#[derive(Debug, Clone)]
pub struct MetricMetadata {
    pub name: String,
    pub kind: MetricKind,
    pub unit: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Sample {
    pub ts: String,
    pub value: f64,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct RollupPoint {
    pub hour: String,
    pub min: f64,
    pub max: f64,
    pub sum: f64,
    pub count: i64,
    pub first: f64,
    pub last: f64,
    /// What a counter rose within the hour, each value after a reset
    /// included. `None` in a row from before the store kept it.
    pub rise: Option<f64>,
}

/// What a counter did in one quarter of an hour past the raw retention.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct QuarterPoint {
    /// The start of the quarter.
    pub quarter: String,
    pub first: f64,
    pub last: f64,
    /// What the counter rose from `first` to `last`, over its resets.
    pub rise: f64,
}

/// An inclusive time range, both ends RFC 3339.
#[derive(Debug, Clone)]
pub struct TimeRange {
    pub since: String,
    pub until: String,
}

/// The labels a series is stored and looked up under: its JSON text (sorted
/// keys, since `serde_json`'s default `Value::Object` is a `BTreeMap`) and
/// a hash of that text, cheap enough to index for the find-or-create on
/// every write.
fn canonical_labels(labels: &Value) -> (String, String) {
    let text = if labels.is_object() {
        labels.to_string()
    } else {
        "{}".to_string()
    };
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    (text, format!("{:016x}", hasher.finish()))
}

/// The hour of a canonical timestamp: the bucket `metric_rollups_1h` groups
/// raw samples into.
pub(super) fn hour_bucket(ts: &str) -> String {
    format!("{}:00:00.000Z", &ts[..13])
}

/// The writer of a point: the service name its exporter put on it.
fn writer_of(labels: &Value) -> &str {
    labels
        .get(RESOURCE_SERVICE_LABEL)
        .and_then(Value::as_str)
        .unwrap_or("")
}

impl TelemetryStore {
    /// Write a batch of metric points in one transaction, creating any
    /// series a (name, labels) pair has not been seen under yet. The points
    /// of one writer at one time are one export: every series the writer
    /// holds then. Only a value that changed is stored.
    pub async fn write_metrics(&self, points: &[MetricPoint]) -> Result<()> {
        self.write_metrics_from_zero(points, &[]).await
    }

    /// [`Self::write_metrics`], with a zero one millisecond before each of
    /// `starts`: the first points of counters that their process starts.
    /// `increase()` reads the change between two samples, so without the zero
    /// it never counts that first value. The zeros and the points are written
    /// in one transaction.
    pub async fn write_metrics_from_zero(
        &self,
        points: &[MetricPoint],
        starts: &[MetricPoint],
    ) -> Result<()> {
        if points.is_empty() {
            return Ok(());
        }
        let mut exports: BTreeMap<(&str, String), Vec<&MetricPoint>> = BTreeMap::new();
        for point in points {
            let ts = normalize_timestamp(&point.timestamp)?;
            exports
                .entry((writer_of(&point.labels), ts))
                .or_default()
                .push(point);
        }
        let mut tx = self.w().begin().await?;
        for point in starts {
            start_at_zero(&mut tx, point).await?;
        }
        for ((writer, ts), points) in &exports {
            let known: Option<(String, Option<String>)> = sqlx::query_as(
                "SELECT newest_ts, rolled_before FROM metric_writers WHERE writer = ?",
            )
            .bind(writer)
            .fetch_optional(&mut *tx)
            .await?;
            let (newest, rolled_before) = known.unzip();
            let rolled_before = rolled_before.flatten();
            if newest.as_ref().is_some_and(|newest| ts < newest) {
                write_late(&mut tx, writer, ts, rolled_before.as_deref(), points).await?;
                continue;
            }
            let export = match newest.as_ref() == Some(ts) {
                true => Export::Again,
                false if rolled_before.as_ref().is_some_and(|until| ts < until) => Export::Behind,
                false => Export::New,
            };
            write_export(&mut tx, writer, ts, export, points).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Every series whose name and labels satisfy every matcher — an empty
    /// list lists every series, as an empty PromQL selector matches
    /// everything.
    pub async fn list_series(&self, matchers: &[LabelMatcher]) -> Result<Vec<SeriesMeta>> {
        let rows =
            sqlx::query("SELECT id, name, kind, unit, description, labels FROM metric_series")
                .fetch_all(self.r())
                .await?;
        let mut series = Vec::new();
        for row in rows {
            let name: String = row.try_get("name")?;
            let labels_text: String = row.try_get("labels")?;
            let labels: Value = serde_json::from_str(&labels_text).unwrap_or_default();
            if matches_all(matchers, &name, &labels)? {
                let kind: String = row.try_get("kind")?;
                series.push(SeriesMeta {
                    id: row.try_get("id")?,
                    name,
                    kind: MetricKind::parse(&kind)?,
                    unit: row.try_get("unit")?,
                    description: row.try_get("description")?,
                    labels,
                });
            }
        }
        Ok(series)
    }

    /// Every distinct label name across series matching `matchers` —
    /// `__name__` included, since it is as much a label as any other in
    /// PromQL's model.
    pub async fn label_names(&self, matchers: &[LabelMatcher]) -> Result<Vec<String>> {
        let mut names: std::collections::BTreeSet<String> =
            [super::labels::NAME_LABEL.to_string()].into();
        for series in self.list_series(matchers).await? {
            if let Some(object) = series.labels.as_object() {
                names.extend(object.keys().cloned());
            }
        }
        Ok(names.into_iter().collect())
    }

    /// Every distinct value `label` takes across series matching `matchers`.
    pub async fn label_values(
        &self,
        label: &str,
        matchers: &[LabelMatcher],
    ) -> Result<Vec<String>> {
        let mut values: std::collections::BTreeSet<String> = Default::default();
        for series in self.list_series(matchers).await? {
            if label == super::labels::NAME_LABEL {
                values.insert(series.name);
            } else if let Some(value) = series.labels.get(label).and_then(Value::as_str) {
                values.insert(value.to_string());
            }
        }
        Ok(values.into_iter().collect())
    }

    /// The kind, unit and description of `name` — read off whichever of its
    /// series was created first, since every series of one metric name is
    /// expected to agree on them.
    pub async fn metric_metadata(&self, name: &str) -> Result<Option<MetricMetadata>> {
        let row: Option<(String, String, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT name, kind, unit, description FROM metric_series
             WHERE name = ? ORDER BY created_at LIMIT 1",
        )
        .bind(name)
        .fetch_optional(self.r())
        .await?;
        row.map(|(name, kind, unit, description)| {
            Ok(MetricMetadata {
                name,
                kind: MetricKind::parse(&kind)?,
                unit,
                description,
            })
        })
        .transpose()
    }

    /// Hourly rollups of `series_id` in `range`, oldest first.
    pub async fn read_rollups(
        &self,
        series_id: &str,
        range: TimeRange,
    ) -> Result<Vec<RollupPoint>> {
        let since = normalize_timestamp(&range.since)?;
        let until = normalize_timestamp(&range.until)?;
        Ok(sqlx::query_as::<_, RollupPoint>(
            "SELECT hour, min, max, sum, count, first, last, rise FROM metric_rollups_1h
             WHERE series_id = ? AND hour >= ? AND hour <= ? ORDER BY hour",
        )
        .bind(series_id)
        .bind(since)
        .bind(until)
        .fetch_all(self.r())
        .await?)
    }

    /// The quarter-hour rows of the counter `series_id` in `range`, oldest
    /// first. There are rows only for hours whose raw samples expired.
    pub async fn read_quarters(
        &self,
        series_id: &str,
        range: TimeRange,
    ) -> Result<Vec<QuarterPoint>> {
        let since = normalize_timestamp(&range.since)?;
        let until = normalize_timestamp(&range.until)?;
        Ok(sqlx::query_as::<_, QuarterPoint>(
            "SELECT quarter, first, last, rise FROM metric_quarters
             WHERE series_id = ? AND quarter >= ? AND quarter <= ? ORDER BY quarter",
        )
        .bind(series_id)
        .bind(since)
        .bind(until)
        .fetch_all(self.r())
        .await?)
    }

    /// Roll every raw sample older than `cutoff` into its hourly bucket of
    /// [`metric_rollups_1h`]. Raw rows remain until `delete_old_samples`
    /// reaches their configured retention cutoff.
    /// Returns how many raw samples were rolled up.
    ///
    /// Grouping happens in Rust rather than SQL: an export that did not
    /// change a series stored no row, and still counts.
    #[cfg(test)]
    pub(crate) async fn rollup_old_samples(&self, cutoff: &str) -> Result<u64> {
        self.rollup_old_samples_after_select(cutoff, std::future::ready(()))
            .await
    }

    /// The hook is only used by the concurrency test below. It runs while
    /// the immediate transaction owns SQLite's writer lock, after its
    /// snapshot has been read and before the idempotent rollup is written.
    #[cfg(test)]
    async fn rollup_old_samples_after_select<F>(&self, cutoff: &str, after_select: F) -> Result<u64>
    where
        F: Future<Output = ()>,
    {
        let cutoff = normalize_timestamp(cutoff)?;
        let mut connection = self.w().acquire().await?;
        // Reserve the one SQLite writer before reading. A concurrent writer
        // either commits before this snapshot and enters the rollup, or waits
        // for this pass and remains raw for the next one.
        sqlx::query("BEGIN IMMEDIATE")
            .execute(&mut *connection)
            .await?;
        let result =
            rollup_old_samples_in_transaction(&mut connection, &cutoff, after_select).await;
        match result {
            Ok(rolled) => {
                sqlx::query("COMMIT").execute(&mut *connection).await?;
                Ok(rolled)
            }
            Err(error) => {
                let _ = sqlx::query("ROLLBACK").execute(&mut *connection).await;
                Err(error)
            }
        }
    }

    /// Delete samples (already rolled up, or not yet a full hour old and so
    /// never rolled) older than `before`. Part of the hourly retention job
    /// (`telemetry_samples_days`).
    #[cfg(test)]
    pub(crate) async fn delete_old_samples(&self, before: &str) -> Result<u64> {
        let before = normalize_timestamp(before)?;
        let mut tx = self.w().begin().await?;
        let deleted = delete_samples_before(&mut tx, &before).await?;
        tx.commit().await?;
        Ok(deleted)
    }

    /// Delete hourly rollups older than `before`
    /// (`telemetry_rollups_days`).
    #[cfg(test)]
    pub(crate) async fn delete_old_rollups(&self, before: &str) -> Result<u64> {
        let before = normalize_timestamp(before)?;
        Ok(sqlx::query("DELETE FROM metric_rollups_1h WHERE hour < ?")
            .bind(before)
            .execute(self.w())
            .await?
            .rows_affected())
    }
}

/// Write the zero that the counter of `point` held one millisecond before it.
async fn start_at_zero(connection: &mut SqliteConnection, point: &MetricPoint) -> Result<()> {
    let id = series_id(connection, point).await?;
    let first = DateTime::parse_from_rfc3339(&normalize_timestamp(&point.timestamp)?)
        .map_err(|error| StoreError::Invalid(error.to_string()))?;
    let before = normalize_timestamp(&(first - TimeDelta::milliseconds(1)).to_rfc3339())?;
    insert_sample(connection, &id, &before, 0.0, false).await?;
    // The export then stores its value, also where the series held the same
    // one before the restart of its writer.
    sqlx::query("DELETE FROM metric_live WHERE series_id = ?")
        .bind(&id)
        .execute(connection)
        .await?;
    Ok(())
}

/// The series `point` belongs to, made at its first point.
async fn series_id(connection: &mut SqliteConnection, point: &MetricPoint) -> Result<String> {
    let (labels_text, label_hash) = canonical_labels(&point.labels);
    let found: Option<String> =
        sqlx::query_scalar("SELECT id FROM metric_series WHERE name = ? AND label_hash = ?")
            .bind(&point.name)
            .bind(&label_hash)
            .fetch_optional(&mut *connection)
            .await?;
    if let Some(id) = found {
        return Ok(id);
    }
    let id = new_id();
    sqlx::query(
        "INSERT INTO metric_series
            (id, name, kind, unit, description, labels, label_hash, created_at, writer)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(&point.name)
    .bind(point.kind.as_str())
    .bind(&point.unit)
    .bind(&point.description)
    .bind(&labels_text)
    .bind(&label_hash)
    .bind(now())
    .bind(writer_of(&point.labels))
    .execute(&mut *connection)
    .await?;
    Ok(id)
}

async fn insert_sample(
    connection: &mut SqliteConnection,
    series_id: &str,
    ts: &str,
    value: f64,
    rolled_up: bool,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO metric_samples (id, series_id, ts, value, rolled_up) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(new_id())
    .bind(series_id)
    .bind(ts)
    .bind(value)
    .bind(rolled_up)
    .execute(connection)
    .await?;
    Ok(())
}

async fn insert_end(connection: &mut SqliteConnection, series_id: &str, ts: &str) -> Result<()> {
    sqlx::query("INSERT OR IGNORE INTO metric_series_ends (series_id, ts) VALUES (?, ?)")
        .bind(series_id)
        .bind(ts)
        .execute(connection)
        .await?;
    Ok(())
}

/// How the newest time of a writer stands to what the store has of it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Export {
    /// A time after each one before it.
    New,
    /// A new time that the last hourly pass already passed. No later pass
    /// reads this time again, so only a stored sample counts in its hour.
    Behind,
    /// More points of the newest time.
    Again,
}

/// Write the newest export of `writer`: a sample for each series whose value
/// changed, or for each series of an export [`Export::Behind`] the last pass.
/// A new time also ends each series it does not hold.
async fn write_export(
    connection: &mut SqliteConnection,
    writer: &str,
    ts: &str,
    export: Export,
    points: &[&MetricPoint],
) -> Result<()> {
    let rows: Vec<(String, f64)> =
        sqlx::query_as("SELECT series_id, value FROM metric_live WHERE writer = ?")
            .bind(writer)
            .fetch_all(&mut *connection)
            .await?;
    let mut live: HashMap<String, u64> = rows
        .into_iter()
        .map(|(id, value)| (id, value.to_bits()))
        .collect();
    let mut held = HashSet::new();
    for point in points {
        let id = series_id(connection, point).await?;
        held.insert(id.clone());
        // By bits, so a `NaN` that stays a `NaN` is no change.
        if export != Export::Behind && live.get(&id) == Some(&point.value.to_bits()) {
            continue;
        }
        insert_sample(connection, &id, ts, point.value, false).await?;
        sqlx::query(
            "INSERT INTO metric_live (series_id, writer, value) VALUES (?, ?, ?)
             ON CONFLICT (series_id) DO UPDATE SET value = excluded.value",
        )
        .bind(&id)
        .bind(writer)
        .bind(point.value)
        .execute(&mut *connection)
        .await?;
        live.insert(id, point.value.to_bits());
    }
    if export == Export::Again {
        return Ok(());
    }
    for id in live.keys().filter(|id| !held.contains(*id)) {
        insert_end(connection, id, ts).await?;
        sqlx::query("DELETE FROM metric_live WHERE series_id = ?")
            .bind(id)
            .execute(&mut *connection)
            .await?;
    }
    record_export(connection, writer, ts).await
}

/// The value `series_id` holds at `ts`, if it holds one.
async fn value_at(
    connection: &mut SqliteConnection,
    series_id: &str,
    ts: &str,
) -> Result<Option<f64>> {
    Ok(sqlx::query_scalar(
        "SELECT value FROM (
             SELECT ts, value FROM metric_samples
              WHERE series_id = ?1 AND ts <= ?2 ORDER BY ts DESC, rowid DESC LIMIT 1
         ) AS sample
         WHERE NOT EXISTS (
             SELECT 1 FROM metric_series_ends
              WHERE series_id = ?1 AND ts > sample.ts AND ts <= ?2
         )",
    )
    .bind(series_id)
    .bind(ts)
    .fetch_optional(connection)
    .await?)
}

/// What `series_id` holds just before `ts`: its value, and the time of the
/// sample that set it.
async fn held_before(
    connection: &mut SqliteConnection,
    series_id: &str,
    ts: &str,
) -> Result<Option<(String, f64)>> {
    Ok(sqlx::query_as(
        "SELECT ts, value FROM (
             SELECT ts, value FROM metric_samples
              WHERE series_id = ?1 AND ts < ?2 ORDER BY ts DESC, rowid DESC LIMIT 1
         ) AS sample
         WHERE NOT EXISTS (
             SELECT 1 FROM metric_series_ends
              WHERE series_id = ?1 AND ts > sample.ts AND ts < ?2
         )",
    )
    .bind(series_id)
    .bind(ts)
    .fetch_optional(connection)
    .await?)
}

/// Write points older than the newest export of `writer`, as a clock that
/// stepped back makes them. Each is stored, and the next export after them
/// keeps the value it had.
async fn write_late(
    connection: &mut SqliteConnection,
    writer: &str,
    ts: &str,
    rolled_before: Option<&str>,
    points: &[&MetricPoint],
) -> Result<()> {
    // The first time after `ts`: stored times have millisecond precision.
    let after = format!("{}~", ts);
    let next = first_export_from(connection, writer, &after).await?;
    for point in points {
        let id = series_id(connection, point).await?;
        let Some(next) = &next else {
            insert_sample(connection, &id, ts, point.value, false).await?;
            continue;
        };
        let before = value_at(connection, &id, next).await?;
        insert_sample(connection, &id, ts, point.value, false).await?;
        let after = value_at(connection, &id, next).await?;
        if before.map(f64::to_bits) == after.map(f64::to_bits) {
            continue;
        }
        match before {
            Some(value) => {
                let rolled_up = rolled_before.is_some_and(|until| next.as_str() < until);
                insert_sample(connection, &id, next, value, rolled_up).await?;
            }
            None => insert_end(connection, &id, next).await?,
        }
    }
    Ok(())
}

/// The read of the hourly pass: each sample not yet in a rollup. One row for
/// each time, with its samples as `series value` pairs: a row of its own for
/// each sample costs five times as much. `quote` keeps each bit of a value.
const HOURLY_READ: &str = "SELECT ts, group_concat(series_id || ' ' || quote(value))
     FROM metric_samples INDEXED BY idx_metric_samples_unrolled
     WHERE ts < ? AND rolled_up = 0 GROUP BY ts ORDER BY ts";

/// The mark of the samples [`HOURLY_READ`] read, in the order of their times,
/// which is close to the order they were written in.
const HOURLY_MARK: &str = "UPDATE metric_samples INDEXED BY idx_metric_samples_unrolled
     SET rolled_up = 1 WHERE rolled_up = 0 AND ts < ?";

/// The hourly rows one statement writes: ten values each, within SQLite's
/// limit of 32,766.
const ROLLUPS_PER_STATEMENT: usize = 500;

/// What a counter rose from `previous` to `value`: a lower value is a counter
/// that started again from zero.
fn risen(previous: f64, value: f64) -> f64 {
    if value < previous {
        value
    } else {
        value - previous
    }
}

/// One `(series, hour)` of a pass.
struct Group {
    min: f64,
    max: f64,
    sum: f64,
    count: i64,
    first: f64,
    last: f64,
    rise: f64,
    first_ts: String,
    last_ts: String,
}

impl Group {
    fn new(ts: &str, value: f64) -> Self {
        Self {
            min: value,
            max: value,
            sum: 0.0,
            count: 0,
            first: value,
            last: value,
            rise: 0.0,
            first_ts: ts.to_string(),
            last_ts: ts.to_string(),
        }
    }

    fn add(&mut self, ts: &str, value: f64) {
        self.min = self.min.min(value);
        self.max = self.max.max(value);
        self.sum += value;
        self.count += 1;
        if ts < self.first_ts.as_str() {
            self.first = value;
            self.first_ts = ts.to_string();
        }
        if ts >= self.last_ts.as_str() {
            self.rise += risen(self.last, value);
            self.last = value;
            self.last_ts = ts.to_string();
        }
    }
}

/// Fold each export before `cutoff` that is not yet in an hourly row into
/// it, using the caller's already-exclusive writer transaction. An export
/// that stored no sample of a series counts with the value the series held.
/// The persisted marks make repeats idempotent and preserve already-expired
/// history while late samples merge into that hour. Returns how many stored
/// samples were rolled up.
pub(super) async fn rollup_old_samples_in_transaction<F>(
    connection: &mut SqliteConnection,
    cutoff: &str,
    after_select: F,
) -> Result<u64>
where
    F: Future<Output = ()>,
{
    let sampled: Vec<(String, String)> = sqlx::query_as(HOURLY_READ)
        .bind(cutoff)
        .fetch_all(&mut *connection)
        .await?;
    after_select.await;

    let series: Vec<(String, String)> = sqlx::query_as("SELECT id, writer FROM metric_series")
        .fetch_all(&mut *connection)
        .await?;
    let writers: HashMap<String, String> = series.into_iter().collect();
    let carried: Vec<(String, String, f64)> =
        sqlx::query_as("SELECT series_id, ts, value FROM metric_carry")
            .fetch_all(&mut *connection)
            .await?;
    let carried: HashMap<String, (String, f64)> = carried
        .into_iter()
        .map(|(id, ts, value)| (id, (ts, value)))
        .collect();
    let marks: Vec<(String, Option<String>)> =
        sqlx::query_as("SELECT writer, rolled_before FROM metric_writers")
            .fetch_all(&mut *connection)
            .await?;
    // How far the last pass read each writer, and its export times from there.
    let mut read_to: HashMap<String, (String, Vec<String>)> = HashMap::new();
    for (writer, rolled_before) in marks {
        let mark = rolled_before.unwrap_or_default();
        let mut times = export_times(connection, &writer, &mark, cutoff).await?;
        times.retain(|time| time.as_str() < cutoff);
        read_to.insert(writer, (mark, times));
    }
    let ends: Vec<(String, String)> =
        sqlx::query_as("SELECT series_id, ts FROM metric_series_ends WHERE ts < ?")
            .bind(cutoff)
            .fetch_all(&mut *connection)
            .await?;
    let mut ends_of: HashMap<String, Vec<String>> = HashMap::new();
    for (id, ts) in ends {
        ends_of.entry(id).or_default().push(ts);
    }

    // The samples of each series, oldest first.
    let mut rows_of: HashMap<&str, Vec<(&str, f64)>> = HashMap::new();
    let mut rolled = 0;
    for (ts, samples) in &sampled {
        for sample in samples.split(',') {
            let (id, value) = sample
                .split_once(' ')
                .and_then(|(id, value)| Some((id, value.parse().ok()?)))
                .ok_or_else(|| StoreError::Invalid(format!("unreadable sample: {sample:?}")))?;
            rows_of.entry(id).or_default().push((ts, value));
            rolled += 1;
        }
    }
    let ids: BTreeSet<&str> = rows_of
        .keys()
        .copied()
        .chain(carried.keys().map(String::as_str))
        .collect();

    let mut hours: Vec<(&str, String, Group)> = Vec::new();
    // The hours a late sample lands in: their rise is read again in order.
    let mut late_hours: BTreeSet<(&str, String)> = BTreeSet::new();
    for id in ids {
        let carry = carried.get(id).map(|(ts, value)| (ts.as_str(), *value));
        let since = carry.map_or("", |(ts, _)| ts);
        let stored = rows_of.get(id).map(Vec::as_slice).unwrap_or_default();
        let (mark, times) = writers
            .get(id)
            .and_then(|writer| read_to.get(writer))
            .map(|(mark, times)| (mark.as_str(), times.as_slice()))
            .unwrap_or_default();
        // A sample older than the last pass counts in its own hour. It holds
        // only until the sample or end written after it, so the store then
        // says what the series held at that pass.
        let (late, new): (Vec<_>, Vec<_>) = stored.iter().partition(|(ts, _)| *ts < mark);
        let behind = match late.is_empty() {
            true => None,
            false => Some(held_before(connection, id, mark).await?),
        };
        let start = match &behind {
            None => carry,
            Some(held) => held.as_ref().map(|(ts, value)| (ts.as_str(), *value)),
        };
        let mut changes: Vec<Change> = new
            .iter()
            .map(|(ts, value)| (ts.to_string(), Some(*value)))
            .chain(
                ends_of
                    .get(id)
                    .into_iter()
                    .flatten()
                    .filter(|ts| match behind {
                        None => ts.as_str() > since,
                        Some(_) => ts.as_str() >= mark,
                    })
                    .map(|ts| (ts.clone(), None)),
            )
            .collect();
        // Stable, and an end sorts before a sample of the same time.
        changes.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.is_some().cmp(&b.1.is_some())));
        let (points, held) = densify(start, &changes, times);
        late_hours.extend(late.iter().map(|(ts, _)| (id, hour_bucket(ts))));

        let mut groups: BTreeMap<String, Group> = BTreeMap::new();
        for &(ts, value) in late.iter().chain(&points) {
            groups
                .entry(hour_bucket(ts))
                .or_insert_with(|| Group::new(ts, value))
                .add(ts, value);
        }
        hours.extend(groups.into_iter().map(|(hour, group)| (id, hour, group)));

        if held == carry {
            continue;
        }
        match held {
            Some((ts, value)) => {
                sqlx::query(
                    "INSERT INTO metric_carry (series_id, ts, value) VALUES (?, ?, ?)
                     ON CONFLICT (series_id) DO UPDATE SET ts = excluded.ts, value = excluded.value",
                )
                .bind(id)
                .bind(ts)
                .bind(value)
                .execute(&mut *connection)
                .await?;
            }
            None => {
                sqlx::query("DELETE FROM metric_carry WHERE series_id = ?")
                    .bind(id)
                    .execute(&mut *connection)
                    .await?;
            }
        }
    }
    // Asked before the write: it changes the rise of a row.
    let mut late = Vec::new();
    for (id, hour) in late_hours {
        let lost = lost_order(connection, id, &hour).await?;
        late.push((id, hour, lost));
    }
    for chunk in hours.chunks(ROLLUPS_PER_STATEMENT) {
        write_rollups(connection, chunk).await?;
    }
    for (id, hour, lost) in late {
        read_rise_again(connection, id, &hour, lost).await?;
    }
    // The writer lock is held since before the read, so these are its rows.
    sqlx::query(HOURLY_MARK)
        .bind(cutoff)
        .execute(&mut *connection)
        .await?;
    sqlx::query(
        "UPDATE metric_writers SET rolled_before = ?1
         WHERE rolled_before IS NULL OR rolled_before < ?1",
    )
    .bind(cutoff)
    .execute(&mut *connection)
    .await?;
    Ok(rolled)
}

/// The end of the times of `hour`: `~` sorts after each digit and colon.
fn hour_end(hour: &str) -> String {
    format!("{}~", &hour[..13])
}

/// Whether the raw samples that say in which order the row of `hour` moved are
/// gone. A row that lost its rise never gets it back. An hour with no raw
/// sample can also be one where no value changed: its export times, which go
/// with the raw samples, tell the two apart.
async fn lost_order(connection: &mut SqliteConnection, id: &str, hour: &str) -> Result<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (
             SELECT 1 FROM metric_rollups_1h
              WHERE series_id = ?1 AND hour = ?2
                AND (rise IS NULL OR (
                    NOT EXISTS (SELECT 1 FROM metric_samples
                                 WHERE series_id = ?1 AND rolled_up = 1 AND ts >= ?2 AND ts < ?3)
                    AND (rise > 0 OR NOT EXISTS (
                        SELECT 1 FROM metric_exports AS export
                          JOIN metric_series AS series ON series.writer = export.writer
                         WHERE series.id = ?1 AND export.hour = substr(?2, 1, 13))))))",
    )
    .bind(id)
    .bind(hour)
    .bind(hour_end(hour))
    .fetch_one(connection)
    .await?)
}

/// The rise of an hour with a late sample: that of its stored samples in
/// their order, from the hour's first value. The rises of two groups of
/// samples that overlap do not add up. Where the order is `lost`, the row
/// keeps no rise.
async fn read_rise_again(
    connection: &mut SqliteConnection,
    id: &str,
    hour: &str,
    lost: bool,
) -> Result<()> {
    let mut rise = None;
    if !lost {
        let (mut previous, last_ts): (f64, String) = sqlx::query_as(
            "SELECT first, last_ts FROM metric_rollups_1h WHERE series_id = ?1 AND hour = ?2",
        )
        .bind(id)
        .bind(hour)
        .fetch_one(&mut *connection)
        .await?;
        let values: Vec<f64> = sqlx::query_scalar(
            "SELECT value FROM metric_samples
              WHERE series_id = ?1 AND ts >= ?2 AND ts <= ?3 ORDER BY ts, rowid",
        )
        .bind(id)
        .bind(hour)
        .bind(last_ts)
        .fetch_all(&mut *connection)
        .await?;
        let mut total = 0.0;
        for value in values {
            total += risen(previous, value);
            previous = value;
        }
        rise = Some(total);
    }
    sqlx::query("UPDATE metric_rollups_1h SET rise = ?3 WHERE series_id = ?1 AND hour = ?2")
        .bind(id)
        .bind(hour)
        .bind(rise)
        .execute(connection)
        .await?;
    Ok(())
}

/// Add each group to its hourly row, many rows in one statement.
async fn write_rollups(
    connection: &mut SqliteConnection,
    groups: &[(&str, String, Group)],
) -> Result<()> {
    let mut query = QueryBuilder::new(
        "INSERT INTO metric_rollups_1h
                (series_id, hour, min, max, sum, count, first, last, rise, first_ts, last_ts) ",
    );
    query.push_values(groups, |mut row, (series_id, hour, group)| {
        row.push_bind(*series_id)
            .push_bind(hour)
            .push_bind(group.min)
            .push_bind(group.max)
            .push_bind(group.sum)
            .push_bind(group.count)
            .push_bind(group.first)
            .push_bind(group.last)
            .push_bind(group.rise)
            .push_bind(&group.first_ts)
            .push_bind(&group.last_ts);
    });
    query.push(
        " ON CONFLICT (series_id, hour) DO UPDATE SET
            min = MIN(metric_rollups_1h.min, excluded.min),
            max = MAX(metric_rollups_1h.max, excluded.max),
            sum = metric_rollups_1h.sum + excluded.sum,
            count = metric_rollups_1h.count + excluded.count,
            first = CASE WHEN excluded.first_ts < metric_rollups_1h.first_ts
                THEN excluded.first ELSE metric_rollups_1h.first END,
            last = CASE WHEN excluded.last_ts > metric_rollups_1h.last_ts
                THEN excluded.last ELSE metric_rollups_1h.last END,
            first_ts = MIN(metric_rollups_1h.first_ts, excluded.first_ts),
            last_ts = MAX(metric_rollups_1h.last_ts, excluded.last_ts),
            -- The two rises, and the step from the row to the group after it.
            -- A late group is not after it: `read_rise_again` settles that row.
            rise = metric_rollups_1h.rise + excluded.rise + CASE
                WHEN excluded.first < metric_rollups_1h.last THEN excluded.first
                ELSE excluded.first - metric_rollups_1h.last END",
    );
    query.build().execute(connection).await?;
    Ok(())
}

/// The quarter of an hour a canonical timestamp is in: the bucket
/// `metric_quarters` groups the samples of a counter into.
fn quarter_bucket(ts: &str) -> String {
    let minute = ts[14..16].parse::<u32>().unwrap_or(0);
    format!("{}{:02}:00.000Z", &ts[..14], minute / 15 * 15)
}

/// Keep what each counter did in each quarter of an hour of its samples
/// before `before`, which are about to be deleted. A quarter keeps its first
/// row: a late sample of an expired hour takes the rise from the hour's row,
/// and no query reads the quarters of such an hour.
async fn write_quarters(connection: &mut SqliteConnection, before: &str) -> Result<()> {
    let samples: Vec<(String, String, f64)> = sqlx::query_as(
        "SELECT sample.series_id, sample.ts, sample.value
         FROM metric_samples AS sample INDEXED BY idx_metric_samples_ts
         CROSS JOIN metric_series AS series ON series.id = sample.series_id
         WHERE sample.ts < ? AND series.kind = 'counter'
         ORDER BY sample.series_id, sample.ts, sample.rowid",
    )
    .bind(before)
    .fetch_all(&mut *connection)
    .await?;
    let mut quarters: Vec<(&str, QuarterPoint)> = Vec::new();
    for (series_id, ts, value) in &samples {
        let quarter = quarter_bucket(ts);
        match quarters.last_mut() {
            Some((id, row)) if id == series_id && row.quarter == quarter => {
                row.rise += risen(row.last, *value);
                row.last = *value;
            }
            _ => quarters.push((
                series_id,
                QuarterPoint {
                    quarter,
                    first: *value,
                    last: *value,
                    rise: 0.0,
                },
            )),
        }
    }
    for rows in quarters.chunks(1000) {
        let mut query = QueryBuilder::new(
            "INSERT OR IGNORE INTO metric_quarters (series_id, quarter, first, last, rise) ",
        );
        query.push_values(rows, |mut values, (series_id, row)| {
            values
                .push_bind(*series_id)
                .push_bind(&row.quarter)
                .push_bind(row.first)
                .push_bind(row.last)
                .push_bind(row.rise);
        });
        query.build().execute(&mut *connection).await?;
    }
    Ok(())
}

/// Delete the samples before `before`. A series that still holds its value at
/// the first export from `before` on keeps it: its sample moves to that
/// export, so no read within the retention loses it.
pub(super) async fn delete_samples_before(
    connection: &mut SqliteConnection,
    before: &str,
) -> Result<u64> {
    // First, while each sample is still at its own time.
    write_quarters(connection, before).await?;
    let newest: Vec<(String, String, String)> = sqlx::query_as(
        // The expired rows drive the join: without the index, SQLite scans
        // every sample of every series.
        "SELECT sample.series_id, MAX(sample.ts), series.writer
         FROM metric_samples AS sample INDEXED BY idx_metric_samples_ts
         CROSS JOIN metric_series AS series ON series.id = sample.series_id
         WHERE sample.ts < ? GROUP BY sample.series_id",
    )
    .bind(before)
    .fetch_all(&mut *connection)
    .await?;
    let mut kept_from: HashMap<String, Option<String>> = HashMap::new();
    for (series_id, ts, writer) in &newest {
        if !kept_from.contains_key(writer) {
            let export = first_export_from(connection, writer, before).await?;
            kept_from.insert(writer.clone(), export);
        }
        let Some(export) = &kept_from[writer] else {
            continue;
        };
        sqlx::query(
            "UPDATE metric_samples SET ts = ?3
             WHERE rowid = (SELECT rowid FROM metric_samples
                             WHERE series_id = ?1 AND ts = ?2 ORDER BY rowid DESC LIMIT 1)
               AND NOT EXISTS (SELECT 1 FROM metric_samples
                                WHERE series_id = ?1 AND ts > ?2 AND ts <= ?3)
               AND NOT EXISTS (SELECT 1 FROM metric_series_ends
                                WHERE series_id = ?1 AND ts > ?2 AND ts <= ?3)",
        )
        .bind(series_id)
        .bind(ts)
        .bind(export)
        .execute(&mut *connection)
        .await?;
    }
    let deleted = sqlx::query("DELETE FROM metric_samples WHERE ts < ?")
        .bind(before)
        .execute(&mut *connection)
        .await?
        .rows_affected();
    // A series with no sample left holds no value: its next export stores one.
    for sql in [
        "DELETE FROM metric_live WHERE NOT EXISTS
            (SELECT 1 FROM metric_samples WHERE series_id = metric_live.series_id)",
        "DELETE FROM metric_carry WHERE NOT EXISTS
            (SELECT 1 FROM metric_samples WHERE series_id = metric_carry.series_id)",
    ] {
        sqlx::query(sql).execute(&mut *connection).await?;
    }
    sqlx::query("DELETE FROM metric_series_ends WHERE ts < ?")
        .bind(before)
        .execute(&mut *connection)
        .await?;
    sqlx::query("DELETE FROM metric_exports WHERE hour < substr(?, 1, 13)")
        .bind(before)
        .execute(&mut *connection)
        .await?;
    Ok(deleted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::labels::MatchOp;
    use serde_json::json;

    /// A rollup keeps the rise within its hour, over a reset of the counter,
    /// whether one pass or two roll the hour.
    #[tokio::test]
    async fn a_rollup_keeps_the_rise_of_its_hour() {
        let end = "2026-01-01T02:00:00.000Z";
        for passes in [vec![end], vec!["2026-01-01T00:02:30.000Z", end]] {
            let dir = tempfile::tempdir().unwrap();
            let store = TelemetryStore::open(dir.path().join("telemetry.db"))
                .await
                .unwrap();
            for (minute, value) in [(1, 1.0), (2, 5.0), (3, 0.0), (4, 3.0)] {
                let ts = format!("2026-01-01T00:{minute:02}:00.000Z");
                store
                    .write_metrics(&[point("spend", json!({}), &ts, value)])
                    .await
                    .unwrap();
            }
            for cutoff in &passes {
                store.rollup_old_samples(cutoff).await.unwrap();
            }

            let id = store.list_series(&[]).await.unwrap().remove(0).id;
            let range = TimeRange {
                since: "2026-01-01T00:00:00Z".into(),
                until: end.into(),
            };
            let rollups = store.read_rollups(&id, range).await.unwrap();
            assert_eq!(rollups[0].rise, Some(7.0), "{passes:?}");
        }
    }

    /// Late samples between the samples of a rolled hour: the rise is that of
    /// the samples in their order. Where the raw samples of the hour are
    /// gone, the order is not known, and the row keeps no rise.
    #[tokio::test]
    async fn a_late_sample_within_a_rolled_hour_gives_the_rise_in_order() {
        for (raw_cutoff, rise) in [("2025-01-01", Some(5.0)), ("2026-01-01", None)] {
            let dir = tempfile::tempdir().unwrap();
            let store = TelemetryStore::open(dir.path().join("telemetry.db"))
                .await
                .unwrap();
            let write = async |ts: &str, value: f64| {
                let ts = format!("2026-01-01T{ts}:00.000Z");
                let point = point("spend", json!({}), &ts, value);
                store.write_metrics(&[point]).await.unwrap();
            };
            write("00:01", 1.0).await;
            write("00:04", 5.0).await;
            write("03:00", 5.0).await;
            store
                .rollup_old_samples("2026-01-01T02:00:00Z")
                .await
                .unwrap();
            if raw_cutoff == "2026-01-01" {
                store
                    .delete_old_samples("2026-01-01T01:00:00Z")
                    .await
                    .unwrap();
            }
            // A counter that started again, between the two samples.
            write("00:02", 0.0).await;
            write("00:03", 2.0).await;
            store
                .rollup_old_samples("2026-01-01T02:00:00Z")
                .await
                .unwrap();

            let id = store.list_series(&[]).await.unwrap().remove(0).id;
            let range = TimeRange {
                since: "2026-01-01T00:00:00Z".into(),
                until: "2026-01-01T00:59:00Z".into(),
            };
            let rollups = store.read_rollups(&id, range).await.unwrap();
            assert_eq!(rollups[0].rise, rise, "raw samples before {raw_cutoff}");
        }
    }

    /// An hour where the counter did not move can have no raw sample of its
    /// own. A late sample there gives the rise while the raw samples are kept,
    /// and no rise once they are gone, also after a second late sample.
    #[tokio::test]
    async fn a_late_sample_within_a_flat_rolled_hour_gives_no_rise_once_its_order_is_lost() {
        let end = "2026-01-01T02:00:00Z";
        let lost: &[&[_]] = &[&[("02", 1.0)], &[("03", 2.0)]];
        let after_the_last_export: &[&[_]] = &[&[("30", 3.0), ("31", 1.0)]];
        for (samples_before, hour, passes, expected) in [
            (
                "2025-01-01T00:00:00Z",
                "01",
                after_the_last_export,
                (5.0, 1.0, Some(4.0)),
            ),
            (end, "01", lost, (1.0, 5.0, None)),
            (end, "00", lost, (1.0, 5.0, None)),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let store = TelemetryStore::open(dir.path().join("telemetry.db"))
                .await
                .unwrap();
            let write = async |ts: &str, value: f64| {
                let ts = format!("2026-01-01T{ts}:00.000Z");
                let point = point("spend", json!({}), &ts, value);
                store.write_metrics(&[point]).await.unwrap();
            };
            let retain = async || {
                let kept = "2025-01-01T00:00:00Z";
                store
                    .enforce_retention(end, samples_before, kept, kept)
                    .await
                    .unwrap();
            };
            for ts in ["00:04", "01:04", "03:00"] {
                write(ts, 5.0).await;
            }
            retain().await;

            for late in passes {
                for (minute, value) in *late {
                    write(&format!("{hour}:{minute}"), *value).await;
                }
                retain().await;

                let id = store.list_series(&[]).await.unwrap().remove(0).id;
                let range = TimeRange {
                    since: format!("2026-01-01T{hour}:00:00Z"),
                    until: format!("2026-01-01T{hour}:59:00Z"),
                };
                let rollup = store.read_rollups(&id, range).await.unwrap().remove(0);
                assert_eq!(
                    (rollup.first, rollup.last, rollup.rise),
                    expected,
                    "hour {hour}, raw samples kept from {samples_before}, late {late:?}"
                );
            }
        }
    }

    /// The zero and the value are one export: a write that stops between
    /// them leaves the store as it was.
    #[tokio::test]
    async fn a_stopped_write_keeps_neither_the_zero_nor_the_value() {
        let dir = tempfile::tempdir().unwrap();
        let store = TelemetryStore::open(dir.path().join("telemetry.db"))
            .await
            .unwrap();
        let point = |second: u32, value: f64| MetricPoint {
            name: "spend".into(),
            kind: MetricKind::Counter,
            unit: Some("USD".into()),
            description: None,
            labels: json!({}),
            timestamp: format!("2026-01-01T00:00:{second:02}.000Z"),
            value,
        };
        store.write_metrics(&[point(1, 1.0)]).await.unwrap();
        sqlx::query(
            "CREATE TRIGGER stop BEFORE INSERT ON metric_samples WHEN NEW.value = 2
             BEGIN SELECT RAISE(ABORT, 'stopped'); END",
        )
        .execute(store.w())
        .await
        .unwrap();

        let next = point(2, 2.0);
        let stopped = store
            .write_metrics_from_zero(std::slice::from_ref(&next), std::slice::from_ref(&next))
            .await;

        assert!(stopped.is_err());
        let samples: Vec<f64> = sqlx::query_scalar("SELECT value FROM metric_samples")
            .fetch_all(store.r())
            .await
            .unwrap();
        assert_eq!(samples, [1.0]);
        let live: Vec<f64> = sqlx::query_scalar("SELECT value FROM metric_live")
            .fetch_all(store.r())
            .await
            .unwrap();
        assert_eq!(live, [1.0]);
    }
    use std::sync::Arc;
    use tokio::sync::Notify;

    async fn store() -> (tempfile::TempDir, TelemetryStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = TelemetryStore::open(dir.path().join("telemetry.db"))
            .await
            .unwrap();
        (dir, store)
    }

    fn point(name: &str, labels: Value, ts: &str, value: f64) -> MetricPoint {
        MetricPoint {
            name: name.to_string(),
            kind: MetricKind::Counter,
            unit: Some("1".to_string()),
            description: Some("a test metric".to_string()),
            labels,
            timestamp: ts.to_string(),
            value,
        }
    }

    /// One export of `name` for each `(series, value)` at minute `minute` past 10:00.
    async fn export(store: &TelemetryStore, minute: u32, values: &[(&str, f64)]) {
        let ts = format!("2026-01-01T10:{minute:02}:00.000Z");
        let points: Vec<_> = values
            .iter()
            .map(|(series, value)| point("x", json!({"series": series}), &ts, *value))
            .collect();
        store.write_metrics(&points).await.unwrap();
    }

    async fn read_day(store: &TelemetryStore, series: &str) -> Vec<(String, f64)> {
        let matcher = LabelMatcher::new("series", MatchOp::Eq, series);
        let id = store.list_series(&[matcher]).await.unwrap()[0].id.clone();
        let range = TimeRange {
            since: "2026-01-01T00:00:00Z".to_string(),
            until: "2026-01-02T00:00:00Z".to_string(),
        };
        store
            .read_samples(&id, range)
            .await
            .unwrap()
            .into_iter()
            .map(|sample| (sample.ts[11..16].to_string(), sample.value))
            .collect()
    }

    fn at_minutes(points: &[(u32, f64)]) -> Vec<(String, f64)> {
        points
            .iter()
            .map(|(minute, value)| (format!("10:{minute:02}"), *value))
            .collect()
    }

    /// Every row of every metric table.
    async fn metric_rows(store: &TelemetryStore) -> i64 {
        let tables: Vec<String> = sqlx::query_scalar(
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name LIKE 'metric%'",
        )
        .fetch_all(store.r())
        .await
        .unwrap();
        let mut rows = 0;
        for table in tables {
            let count: i64 =
                sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM {table}")))
                    .fetch_one(store.r())
                    .await
                    .unwrap();
            rows += count;
        }
        rows
    }

    #[tokio::test]
    async fn an_export_of_unchanged_series_stores_no_row() {
        let (_dir, store) = store().await;
        let names: Vec<String> = (0..50).map(|n| n.to_string()).collect();
        let values: Vec<(&str, f64)> = names.iter().map(|name| (name.as_str(), 7.0)).collect();
        export(&store, 0, &values).await;
        let before = metric_rows(&store).await;

        export(&store, 1, &values).await;
        export(&store, 2, &values).await;

        assert_eq!(metric_rows(&store).await, before);
    }

    #[tokio::test]
    async fn an_unchanged_series_reads_a_point_at_every_export() {
        let (_dir, store) = store().await;
        export(&store, 0, &[("a", 1.0), ("b", 5.0)]).await;
        export(&store, 1, &[("a", 1.0), ("b", 6.0)]).await;
        export(&store, 2, &[("a", 1.0), ("b", 6.0)]).await;

        assert_eq!(
            read_day(&store, "a").await,
            at_minutes(&[(0, 1.0), (1, 1.0), (2, 1.0)])
        );
        assert_eq!(
            read_day(&store, "b").await,
            at_minutes(&[(0, 5.0), (1, 6.0), (2, 6.0)])
        );
    }

    #[tokio::test]
    async fn a_series_absent_from_an_export_reads_no_point_until_it_returns() {
        let (_dir, store) = store().await;
        export(&store, 0, &[("a", 1.0), ("b", 1.0)]).await;
        export(&store, 1, &[("b", 1.0)]).await;
        export(&store, 2, &[("b", 1.0)]).await;
        export(&store, 3, &[("a", 1.0), ("b", 1.0)]).await;
        export(&store, 4, &[("a", 1.0), ("b", 1.0)]).await;

        assert_eq!(
            read_day(&store, "a").await,
            at_minutes(&[(0, 1.0), (3, 1.0), (4, 1.0)])
        );
    }

    #[tokio::test]
    async fn an_export_of_one_writer_does_not_end_the_series_of_another() {
        let (_dir, store) = store().await;
        let of = |writer: &str, minute: u32| {
            point(
                "x",
                json!({"series": writer, "__resource_service_name__": writer}),
                &format!("2026-01-01T10:{minute:02}:00Z"),
                1.0,
            )
        };
        store.write_metrics(&[of("daemon", 0)]).await.unwrap();
        store.write_metrics(&[of("cli", 1)]).await.unwrap();
        store.write_metrics(&[of("daemon", 2)]).await.unwrap();

        assert_eq!(
            read_day(&store, "daemon").await,
            at_minutes(&[(0, 1.0), (2, 1.0)])
        );
        assert_eq!(read_day(&store, "cli").await, at_minutes(&[(1, 1.0)]));
    }

    #[tokio::test]
    async fn a_late_export_adds_its_own_points_and_changes_no_other_read() {
        let (_dir, store) = store().await;
        export(&store, 0, &[("a", 1.0)]).await;
        export(&store, 4, &[("a", 1.0)]).await;

        export(&store, 2, &[("a", 9.0), ("b", 3.0)]).await;

        assert_eq!(
            read_day(&store, "a").await,
            at_minutes(&[(0, 1.0), (2, 9.0), (4, 1.0)])
        );
        assert_eq!(read_day(&store, "b").await, at_minutes(&[(2, 3.0)]));
    }

    #[tokio::test]
    async fn a_rollup_counts_each_export_of_an_unchanged_series_once() {
        let (_dir, store) = store().await;
        export(&store, 0, &[("a", 2.0)]).await;
        export(&store, 10, &[("a", 2.0)]).await;
        export(&store, 20, &[("a", 5.0)]).await;
        // Two passes: the second starts from the value the first left.
        store
            .rollup_old_samples("2026-01-01T10:25:00Z")
            .await
            .unwrap();
        export(&store, 30, &[("a", 5.0)]).await;
        export(&store, 40, &[("a", 5.0)]).await;
        for _ in 0..2 {
            store
                .rollup_old_samples("2026-01-01T11:00:00Z")
                .await
                .unwrap();
        }

        let id = store.list_series(&[]).await.unwrap()[0].id.clone();
        let range = TimeRange {
            since: "2026-01-01T10:00:00Z".to_string(),
            until: "2026-01-01T10:00:00Z".to_string(),
        };
        let hour = store.read_rollups(&id, range).await.unwrap().remove(0);
        assert_eq!(
            (
                hour.min, hour.max, hour.sum, hour.count, hour.first, hour.last
            ),
            (2.0, 5.0, 19.0, 5, 2.0, 5.0)
        );
    }

    /// The one hourly row of 10:00 of `series`: max, sum, count and last.
    async fn ten_oclock(store: &TelemetryStore, series: &str) -> (f64, f64, i64, f64) {
        let matcher = LabelMatcher::new("series", MatchOp::Eq, series);
        let id = store.list_series(&[matcher]).await.unwrap()[0].id.clone();
        let range = TimeRange {
            since: "2026-01-01T10:00:00Z".to_string(),
            until: "2026-01-01T10:00:00Z".to_string(),
        };
        let hour = store.read_rollups(&id, range).await.unwrap().remove(0);
        (hour.max, hour.sum, hour.count, hour.last)
    }

    async fn roll_up_to(store: &TelemetryStore, minute: u32) {
        let cutoff = format!("2026-01-01T10:{minute:02}:00Z");
        store.rollup_old_samples(&cutoff).await.unwrap();
    }

    #[tokio::test]
    async fn a_late_export_behind_the_last_pass_does_not_change_the_carried_value() {
        let (_dir, store) = store().await;
        export(&store, 0, &[("a", 1.0)]).await;
        export(&store, 4, &[("a", 1.0)]).await;
        roll_up_to(&store, 5).await;

        export(&store, 2, &[("a", 9.0)]).await;
        export(&store, 6, &[("a", 1.0)]).await;
        roll_up_to(&store, 10).await;
        assert_eq!(ten_oclock(&store, "a").await, (9.0, 12.0, 4, 1.0));

        export(&store, 12, &[("a", 1.0)]).await;
        roll_up_to(&store, 15).await;
        assert_eq!(ten_oclock(&store, "a").await, (9.0, 13.0, 5, 1.0));
    }

    #[tokio::test]
    async fn an_export_behind_the_last_pass_counts_in_its_hour() {
        let (_dir, store) = store().await;
        export(&store, 0, &[("a", 1.0), ("b", 1.0)]).await;
        roll_up_to(&store, 30).await;

        export(&store, 2, &[("b", 1.0)]).await;
        export(&store, 40, &[("b", 1.0)]).await;
        roll_up_to(&store, 50).await;

        // `a` ended at 10:02. `b` did not change, and each export counts.
        assert_eq!(ten_oclock(&store, "a").await, (1.0, 1.0, 1, 1.0));
        assert_eq!(ten_oclock(&store, "b").await, (1.0, 3.0, 3, 1.0));
    }

    /// The exporter can write two exports within one millisecond.
    #[tokio::test]
    async fn of_two_values_at_one_time_the_series_holds_the_one_written_last() {
        let (_dir, store) = store().await;
        export(&store, 0, &[("a", 5.0)]).await;
        export(&store, 0, &[("a", 2.0)]).await;
        export(&store, 1, &[("a", 2.0)]).await;

        assert_eq!(
            read_day(&store, "a").await,
            at_minutes(&[(0, 5.0), (0, 2.0), (1, 2.0)])
        );
        roll_up_to(&store, 5).await;
        export(&store, 6, &[("a", 2.0)]).await;
        roll_up_to(&store, 10).await;
        assert_eq!(ten_oclock(&store, "a").await, (5.0, 11.0, 4, 2.0));
    }

    #[tokio::test]
    async fn a_rollup_keeps_each_value_to_the_last_bit() {
        let (_dir, store) = store().await;
        let values = [
            ("sum", 0.1 + 0.2),
            ("third", 1.0 / 3.0),
            ("large", 1.797_693_134_862_315_7e308),
            ("small", 5e-324),
            ("negative", -123_456_789.123_456_78),
            ("infinite", f64::INFINITY),
        ];
        export(&store, 0, &values).await;
        store
            .rollup_old_samples("2026-01-01T11:00:00Z")
            .await
            .unwrap();

        for (name, value) in values {
            let matcher = LabelMatcher::new("series", MatchOp::Eq, name);
            let id = store.list_series(&[matcher]).await.unwrap()[0].id.clone();
            let range = TimeRange {
                since: "2026-01-01T10:00:00Z".to_string(),
                until: "2026-01-01T10:00:00Z".to_string(),
            };
            let hour = store.read_rollups(&id, range).await.unwrap().remove(0);
            assert_eq!(hour.first.to_bits(), value.to_bits(), "{name}");
        }
    }

    #[tokio::test]
    async fn the_hourly_read_uses_the_partial_index() {
        let (_dir, store) = store().await;
        let plan: Vec<(i64, i64, i64, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "EXPLAIN QUERY PLAN {HOURLY_READ}"
        )))
        .bind("2026-01-01T11:00:00.000Z")
        .fetch_all(store.r())
        .await
        .unwrap();

        assert!(
            plan.iter()
                .any(|row| row.3.contains("idx_metric_samples_unrolled")),
            "{plan:?}"
        );
    }

    #[tokio::test]
    async fn repeat_points_of_the_same_name_and_labels_share_one_series() {
        let (_dir, store) = store().await;
        store
            .write_metrics(&[
                point(
                    "ariadne.telemetry.records",
                    json!({"signal": "log"}),
                    "2026-01-01T00:00:00.000Z",
                    1.0,
                ),
                point(
                    "ariadne.telemetry.records",
                    json!({"signal": "log"}),
                    "2026-01-01T00:00:01.000Z",
                    2.0,
                ),
                point(
                    "ariadne.telemetry.records",
                    json!({"signal": "metric"}),
                    "2026-01-01T00:00:00.000Z",
                    5.0,
                ),
            ])
            .await
            .unwrap();

        let series = store.list_series(&[]).await.unwrap();
        assert_eq!(series.len(), 2, "two distinct label sets, two series");
        let log_series = series.iter().find(|s| s.labels["signal"] == "log").unwrap();
        let samples = store
            .read_samples(
                &log_series.id,
                TimeRange {
                    since: "2026-01-01T00:00:00.000Z".to_string(),
                    until: "2026-01-01T00:00:01.000Z".to_string(),
                },
            )
            .await
            .unwrap();
        assert_eq!(samples.len(), 2, "both points landed on the one series");
    }

    #[tokio::test]
    async fn list_series_is_narrowed_by_label_matchers() {
        let (_dir, store) = store().await;
        store
            .write_metrics(&[
                point(
                    "ariadne.telemetry.records",
                    json!({"signal": "log"}),
                    "2026-01-01T00:00:00.000Z",
                    1.0,
                ),
                point(
                    "ariadne.telemetry.records",
                    json!({"signal": "metric"}),
                    "2026-01-01T00:00:00.000Z",
                    1.0,
                ),
                point(
                    "ariadne.other.metric",
                    json!({}),
                    "2026-01-01T00:00:00.000Z",
                    1.0,
                ),
            ])
            .await
            .unwrap();

        let by_name = store
            .list_series(&[LabelMatcher::new(
                super::super::labels::NAME_LABEL,
                MatchOp::Eq,
                "ariadne.telemetry.records",
            )])
            .await
            .unwrap();
        assert_eq!(by_name.len(), 2);

        let by_label = store
            .list_series(&[LabelMatcher::new("signal", MatchOp::Eq, "log")])
            .await
            .unwrap();
        assert_eq!(by_label.len(), 1);
        assert_eq!(by_label[0].name, "ariadne.telemetry.records");
    }

    #[tokio::test]
    async fn label_names_and_values_are_read_across_matching_series() {
        let (_dir, store) = store().await;
        store
            .write_metrics(&[
                point(
                    "ariadne.telemetry.records",
                    json!({"signal": "log"}),
                    "2026-01-01T00:00:00.000Z",
                    1.0,
                ),
                point(
                    "ariadne.telemetry.records",
                    json!({"signal": "metric"}),
                    "2026-01-01T00:00:00.000Z",
                    1.0,
                ),
            ])
            .await
            .unwrap();

        let names = store.label_names(&[]).await.unwrap();
        assert!(names.contains(&"signal".to_string()));
        assert!(names.contains(&super::super::labels::NAME_LABEL.to_string()));

        let mut values = store.label_values("signal", &[]).await.unwrap();
        values.sort();
        assert_eq!(values, vec!["log".to_string(), "metric".to_string()]);
    }

    #[tokio::test]
    async fn metadata_reports_kind_and_unit() {
        let (_dir, store) = store().await;
        store
            .write_metrics(&[point(
                "ariadne.telemetry.records",
                json!({}),
                "2026-01-01T00:00:00.000Z",
                1.0,
            )])
            .await
            .unwrap();
        let metadata = store
            .metric_metadata("ariadne.telemetry.records")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(metadata.kind, MetricKind::Counter);
        assert_eq!(metadata.unit.as_deref(), Some("1"));
        assert!(
            store
                .metric_metadata("nothing.like.this")
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn rollup_keeps_raw_samples_until_their_retention_cutoff() {
        let (_dir, store) = store().await;
        store
            .write_metrics(&[
                point("x", json!({}), "2026-01-01T10:00:00.000Z", 1.0),
                point("x", json!({}), "2026-01-01T10:30:00.000Z", 3.0),
                point("x", json!({}), "2026-01-01T10:59:59.000Z", 2.0),
                // Outside the rollup cutoff: stays unrepresented in the rollup.
                point("x", json!({}), "2026-01-01T11:55:00.000Z", 9.0),
            ])
            .await
            .unwrap();
        let series_id = store.list_series(&[]).await.unwrap()[0].id.clone();

        let rolled = store
            .rollup_old_samples("2026-01-01T11:00:00.000Z")
            .await
            .unwrap();
        assert_eq!(rolled, 3);

        let rollups = store
            .read_rollups(
                &series_id,
                TimeRange {
                    since: "2026-01-01T00:00:00.000Z".to_string(),
                    until: "2026-01-02T00:00:00.000Z".to_string(),
                },
            )
            .await
            .unwrap();
        assert_eq!(rollups.len(), 1);
        let hour = &rollups[0];
        assert_eq!(hour.hour, "2026-01-01T10:00:00.000Z");
        assert_eq!(hour.min, 1.0);
        assert_eq!(hour.max, 3.0);
        assert_eq!(hour.sum, 6.0);
        assert_eq!(hour.count, 3);
        assert_eq!(hour.first, 1.0);
        assert_eq!(hour.last, 2.0);

        let remaining = store
            .read_samples(
                &series_id,
                TimeRange {
                    since: "2026-01-01T00:00:00.000Z".to_string(),
                    until: "2026-01-02T00:00:00.000Z".to_string(),
                },
            )
            .await
            .unwrap();
        assert_eq!(
            remaining.len(),
            4,
            "raw retention is independent of hourly rollup"
        );
        assert_eq!(remaining[3].value, 9.0);

        assert_eq!(
            store
                .rollup_old_samples("2026-01-01T11:00:00.000Z")
                .await
                .unwrap(),
            0,
            "a repeat finds no unrolled raw samples to add twice"
        );
        let repeated = store
            .read_rollups(
                &series_id,
                TimeRange {
                    since: "2026-01-01T10:00:00Z".to_string(),
                    until: "2026-01-01T10:00:00.000Z".to_string(),
                },
            )
            .await
            .unwrap();
        assert_eq!(repeated[0].sum, 6.0);
    }

    #[tokio::test]
    async fn equivalent_timestamp_forms_share_inclusive_range_boundaries() {
        let (_dir, store) = store().await;
        store
            .write_metrics(&[point("x", json!({}), "2026-01-01T12:00:00.001+02:00", 1.0)])
            .await
            .unwrap();
        let series_id = store.list_series(&[]).await.unwrap()[0].id.clone();
        let samples = store
            .read_samples(
                &series_id,
                TimeRange {
                    since: "2026-01-01T10:00:00Z".to_string(),
                    until: "2026-01-01T10:00:00.001Z".to_string(),
                },
            )
            .await
            .unwrap();
        assert_eq!(samples.len(), 1);

        store
            .rollup_old_samples("2026-01-01T11:00:00Z")
            .await
            .unwrap();
        let rollups = store
            .read_rollups(
                &series_id,
                TimeRange {
                    since: "2026-01-01T10:00:00Z".to_string(),
                    until: "2026-01-01T10:00:00.000Z".to_string(),
                },
            )
            .await
            .unwrap();
        assert_eq!(rollups.len(), 1);
    }

    #[tokio::test]
    async fn an_invalid_timestamp_is_refused_before_its_metric_is_written() {
        let (_dir, store) = store().await;
        let error = store
            .write_metrics(&[point("requests", json!({}), "not-a-timestamp", 1.0)])
            .await
            .unwrap_err();
        assert!(error.to_string().contains("invalid RFC 3339 timestamp"));
        assert!(store.list_series(&[]).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_writer_waiting_after_rollup_selection_keeps_its_raw_sample() {
        let dir = tempfile::tempdir().unwrap();
        let store = TelemetryStore::open(dir.path().join("telemetry.db"))
            .await
            .unwrap();
        let writer_store = store.clone();
        store
            .write_metrics(&[point("x", json!({}), "2026-01-01T10:00:00Z", 1.0)])
            .await
            .unwrap();
        let selected = Arc::new(Notify::new());
        let release = Arc::new(Notify::new());
        let rolling_store = store.clone();
        let rolling_selected = selected.clone();
        let rolling_release = release.clone();
        let rolling = tokio::spawn(async move {
            rolling_store
                .rollup_old_samples_after_select("2026-01-01T11:00:00Z", async move {
                    rolling_selected.notify_one();
                    rolling_release.notified().await;
                })
                .await
        });
        selected.notified().await;

        let writer = tokio::spawn(async move {
            writer_store
                .write_metrics(&[point("x", json!({}), "2026-01-01T10:30:00Z", 2.0)])
                .await
        });
        release.notify_one();
        assert_eq!(rolling.await.unwrap().unwrap(), 1);
        writer.await.unwrap().unwrap();

        let series_id = store.list_series(&[]).await.unwrap()[0].id.clone();
        let raw = store
            .read_samples(
                &series_id,
                TimeRange {
                    since: "2026-01-01T10:00:00Z".to_string(),
                    until: "2026-01-01T11:00:00Z".to_string(),
                },
            )
            .await
            .unwrap();
        assert_eq!(raw.len(), 2, "the writer's sample was not deleted unseen");
        store
            .rollup_old_samples("2026-01-01T11:00:00Z")
            .await
            .unwrap();
        let rollups = store
            .read_rollups(
                &series_id,
                TimeRange {
                    since: "2026-01-01T10:00:00Z".to_string(),
                    until: "2026-01-01T10:00:00Z".to_string(),
                },
            )
            .await
            .unwrap();
        assert_eq!(rollups[0].sum, 3.0, "the next rollup includes the writer");
    }

    #[tokio::test]
    async fn delete_old_samples_removes_a_raw_sample_that_was_never_rolled_up() {
        let (_dir, store) = store().await;
        store
            .write_metrics(&[point("x", json!({}), "2026-01-01T00:00:00.000Z", 1.0)])
            .await
            .unwrap();
        assert_eq!(
            store
                .delete_old_samples("2026-01-02T00:00:00.000Z")
                .await
                .unwrap(),
            1
        );
    }

    #[tokio::test]
    async fn delete_old_rollups_keeps_only_the_rollup_within_its_cutoff() {
        let (_dir, store) = store().await;
        store
            .write_metrics(&[point("x", json!({}), "2026-02-01T00:00:00.000Z", 2.0)])
            .await
            .unwrap();
        store
            .rollup_old_samples("2026-02-01T01:00:00.000Z")
            .await
            .unwrap();
        store
            .write_metrics(&[point("x", json!({}), "2026-03-01T00:00:00.000Z", 3.0)])
            .await
            .unwrap();
        store
            .rollup_old_samples("2026-03-01T01:00:00.000Z")
            .await
            .unwrap();

        let series_id = store.list_series(&[]).await.unwrap()[0].id.clone();
        assert_eq!(
            store
                .delete_old_rollups("2026-02-15T00:00:00.000Z")
                .await
                .unwrap(),
            1
        );
        let remaining = store
            .read_rollups(
                &series_id,
                TimeRange {
                    since: "2026-01-01T00:00:00.000Z".to_string(),
                    until: "2026-04-01T00:00:00.000Z".to_string(),
                },
            )
            .await
            .unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].hour, "2026-03-01T00:00:00.000Z");
    }
}
