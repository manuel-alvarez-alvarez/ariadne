//! Change-only sample storage (telemetry, "Sample written only on a change" to
//! "Query as from every export"). A sample is stored only when the value of its
//! series changes, so a read needs the export times of the series' writer to
//! give each export its point again.

use std::collections::HashMap;

use sqlx::SqliteConnection;

use super::metrics::{Sample, TimeRange};
use super::{TelemetryStore, normalize_timestamp};
use crate::Result;

/// The label a metric point carries its writer's `service.name` under. The
/// `__` prefix is Prometheus's reserved one, so no conventional attribute
/// takes it. An export is the points of one writer at one time.
pub const RESOURCE_SERVICE_LABEL: &str = "__resource_service_name__";

/// Add the export of `writer` at `ts`, newer than each before it. The times
/// of one hour share one row.
pub(super) async fn record_export(
    connection: &mut SqliteConnection,
    writer: &str,
    ts: &str,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO metric_exports (writer, hour, times) VALUES (?1, substr(?2, 1, 13), ?2)
         ON CONFLICT (writer, hour) DO UPDATE SET times = times || ',' || excluded.times",
    )
    .bind(writer)
    .bind(ts)
    .execute(&mut *connection)
    .await?;
    sqlx::query(
        "INSERT INTO metric_writers (writer, newest_ts) VALUES (?, ?)
         ON CONFLICT (writer) DO UPDATE SET newest_ts = excluded.newest_ts",
    )
    .bind(writer)
    .bind(ts)
    .execute(&mut *connection)
    .await?;
    Ok(())
}

/// The export times of `writer` from `since` to `until`, both included,
/// oldest first.
pub(super) async fn export_times(
    connection: &mut SqliteConnection,
    writer: &str,
    since: &str,
    until: &str,
) -> Result<Vec<String>> {
    let hours: Vec<String> = sqlx::query_scalar(
        "SELECT times FROM metric_exports
         WHERE writer = ?1 AND hour >= substr(?2, 1, 13) AND hour <= substr(?3, 1, 13)
         ORDER BY hour",
    )
    .bind(writer)
    .bind(since)
    .bind(until)
    .fetch_all(connection)
    .await?;
    Ok(hours
        .iter()
        .flat_map(|times| times.split(','))
        .filter(|time| *time >= since && *time <= until)
        .map(str::to_string)
        .collect())
}

/// The first export of `writer` at or after `from`.
pub(super) async fn first_export_from(
    connection: &mut SqliteConnection,
    writer: &str,
    from: &str,
) -> Result<Option<String>> {
    // The hour of `from` may hold only earlier times; the next one does not.
    let hours: Vec<String> = sqlx::query_scalar(
        "SELECT times FROM metric_exports
         WHERE writer = ?1 AND hour >= substr(?2, 1, 13) ORDER BY hour LIMIT 2",
    )
    .bind(writer)
    .bind(from)
    .fetch_all(connection)
    .await?;
    Ok(hours
        .iter()
        .flat_map(|times| times.split(','))
        .find(|time| *time >= from)
        .map(str::to_string))
}

/// A stored change of one series: its new value at a time, or `None` where
/// an export did not hold it.
pub(super) type Change = (String, Option<f64>);

/// A value a series has, and the time of the change that set it.
pub(super) type Held<'a> = Option<(&'a str, f64)>;

/// Give each export its point again: the stored samples, and at each export
/// with no sample of the series, the value it holds then. `changes` is oldest
/// first, an end before a sample of the same time, and `held` is the value
/// before the first of them. Returns the points and the value held after.
pub(super) fn densify<'a>(
    mut held: Held<'a>,
    changes: &'a [Change],
    exports: &'a [String],
) -> (Vec<(&'a str, f64)>, Held<'a>) {
    let mut points = Vec::new();
    let mut changes = changes.iter().peekable();
    for export in exports {
        let mut stored = false;
        while let Some((ts, value)) = changes.next_if(|(ts, _)| ts <= export) {
            held = value.map(|value| (ts.as_str(), value));
            if let Some(value) = value {
                points.push((ts.as_str(), *value));
                stored = ts == export;
            }
        }
        if let Some((_, value)) = held
            && !stored
        {
            points.push((export.as_str(), value));
        }
    }
    for (ts, value) in changes {
        held = value.map(|value| (ts.as_str(), value));
        if let Some(value) = value {
            points.push((ts.as_str(), *value));
        }
    }
    (points, held)
}

/// Reads the samples of many series over one range, and reads the export
/// times of each writer only once.
pub struct SampleReader<'a> {
    store: &'a TelemetryStore,
    since: String,
    until: String,
    exports: HashMap<String, Vec<String>>,
}

impl TelemetryStore {
    /// A reader of the raw samples in `range`.
    pub fn sample_reader(&self, range: TimeRange) -> Result<SampleReader<'_>> {
        Ok(SampleReader {
            store: self,
            since: normalize_timestamp(&range.since)?,
            until: normalize_timestamp(&range.until)?,
            exports: HashMap::new(),
        })
    }

    /// Raw samples of `series_id` in `range`, oldest first: one for each
    /// export that held the series, stored or not.
    pub async fn read_samples(&self, series_id: &str, range: TimeRange) -> Result<Vec<Sample>> {
        self.sample_reader(range)?.read(series_id).await
    }
}

impl SampleReader<'_> {
    /// Raw samples of `series_id`, oldest first.
    pub async fn read(&mut self, series_id: &str) -> Result<Vec<Sample>> {
        let writer: Option<String> =
            sqlx::query_scalar("SELECT writer FROM metric_series WHERE id = ?")
                .bind(series_id)
                .fetch_optional(self.store.r())
                .await?;
        let Some(writer) = writer else {
            return Ok(Vec::new());
        };
        // Before the changes: an export committed between the two reads then
        // adds its samples, and no time that lacks them.
        if !self.exports.contains_key(&writer) {
            let mut connection = self.store.r().acquire().await?;
            let times = export_times(&mut connection, &writer, &self.since, &self.until).await?;
            self.exports.insert(writer.clone(), times);
        }
        // The last sample before the range holds the value it starts with. At
        // one time, an end comes first, then the samples as written.
        let changes: Vec<Change> = sqlx::query_as(
            "SELECT ts, value FROM (
                 SELECT ts, value, written FROM (
                     SELECT ts, value, rowid AS written FROM metric_samples
                      WHERE series_id = ?1 AND ts < ?2 ORDER BY ts DESC, rowid DESC LIMIT 1
                 )
                 UNION ALL
                 SELECT ts, value, rowid FROM metric_samples
                  WHERE series_id = ?1 AND ts >= ?2 AND ts <= ?3
                 UNION ALL
                 SELECT ts, NULL, 0 FROM metric_series_ends WHERE series_id = ?1 AND ts <= ?3
             )
             ORDER BY ts, value IS NOT NULL, written",
        )
        .bind(series_id)
        .bind(&self.since)
        .bind(&self.until)
        .fetch_all(self.store.r())
        .await?;
        let (points, _) = densify(None, &changes, &self.exports[&writer]);
        Ok(points
            .into_iter()
            .filter(|(ts, _)| *ts >= self.since.as_str())
            .map(|(ts, value)| Sample {
                ts: ts.to_string(),
                value,
            })
            .collect())
    }
}
