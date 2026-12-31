//! The hourly retention pass: roll raw metric samples into their hourly
//! bucket once they are over an hour old, then drop raw samples, log records,
//! and rollups only when each has reached its own configured cutoff. Run by
//! a daemon job on a clock (`ariadne_daemon::telemetry_retention`), the same
//! way `crate::Store`'s
//! checkpoint runs off a daemon clock rather than off the commit path.

use super::metrics::{delete_samples_before, hour_bucket, rollup_old_samples_in_transaction};
use super::{TelemetryStore, normalize_timestamp};
use crate::Result;

/// What one retention pass did, for the job's own log line.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RetentionReport {
    /// Raw samples folded into `metric_rollups_1h`; the raw rows remain until
    /// `telemetry_samples_days` expires them.
    pub rolled_up_samples: u64,
    pub deleted_samples: u64,
    pub deleted_logs: u64,
    pub deleted_rollups: u64,
}

impl TelemetryStore {
    /// Roll up and delete in one immediate writer transaction: a sample must
    /// be considered for rollup before it can be the kind of row retention
    /// removes, and no old concurrent write can land in the gap.
    ///
    /// `rollup_before` is always "an hour ago" in practice; `samples_before`,
    /// `logs_before` and `rollups_before` are each the daemon's own
    /// `telemetry_*_days` floor, turned into an absolute timestamp by the
    /// caller. Kept as plain cutoffs here, not `Duration`s, so the store
    /// stays free of what "a day" means to the daemon's clock.
    pub async fn enforce_retention(
        &self,
        rollup_before: &str,
        samples_before: &str,
        logs_before: &str,
        rollups_before: &str,
    ) -> Result<RetentionReport> {
        let rollup_before = normalize_timestamp(rollup_before)?;
        // Whole hours: a raw hour is read without its rollup.
        let samples_before = hour_bucket(&normalize_timestamp(samples_before)?);
        let logs_before = normalize_timestamp(logs_before)?;
        let rollups_before = normalize_timestamp(rollups_before)?;
        let mut connection = self.w().acquire().await?;
        sqlx::query("BEGIN IMMEDIATE")
            .execute(&mut *connection)
            .await?;
        let result = async {
            let rolled_up_samples = rollup_old_samples_in_transaction(
                &mut connection,
                &rollup_before,
                std::future::ready(()),
            )
            .await?;
            let deleted_samples = delete_samples_before(&mut connection, &samples_before).await?;
            let deleted_logs = sqlx::query("DELETE FROM log_records WHERE ts < ?")
                .bind(&logs_before)
                .execute(&mut *connection)
                .await?
                .rows_affected();
            let deleted_rollups = sqlx::query("DELETE FROM metric_rollups_1h WHERE hour < ?")
                .bind(&rollups_before)
                .execute(&mut *connection)
                .await?
                .rows_affected();
            // Those of the hours deleted above.
            sqlx::query(
                "DELETE FROM metric_quarters WHERE substr(quarter, 1, 13) || ':00:00.000Z' < ?",
            )
            .bind(&rollups_before)
            .execute(&mut *connection)
            .await?;
            sqlx::query(
                "DELETE FROM metric_series
                 WHERE NOT EXISTS (
                     SELECT 1 FROM metric_samples WHERE metric_samples.series_id = metric_series.id
                 ) AND NOT EXISTS (
                     SELECT 1 FROM metric_rollups_1h
                     WHERE metric_rollups_1h.series_id = metric_series.id
                 )",
            )
            .execute(&mut *connection)
            .await?
            .rows_affected();
            Ok(RetentionReport {
                rolled_up_samples,
                deleted_samples,
                deleted_logs,
                deleted_rollups,
            })
        }
        .await;
        match result {
            Ok(report) => {
                sqlx::query("COMMIT").execute(&mut *connection).await?;
                Ok(report)
            }
            Err(error) => {
                let _ = sqlx::query("ROLLBACK").execute(&mut *connection).await;
                Err(error)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::logs::NewLogRecord;
    use super::super::metrics::{MetricKind, MetricPoint, TimeRange};
    use super::*;
    use serde_json::json;

    async fn store() -> (tempfile::TempDir, TelemetryStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = TelemetryStore::open(dir.path().join("telemetry.db"))
            .await
            .unwrap();
        (dir, store)
    }

    #[tokio::test]
    async fn one_pass_rolls_up_and_then_deletes_raw_samples_past_retention() {
        let (_dir, store) = store().await;
        store
            .write_metrics(&[MetricPoint {
                name: "x".to_string(),
                kind: MetricKind::Counter,
                unit: None,
                description: None,
                labels: json!({}),
                timestamp: "2026-01-01T00:00:00.000Z".to_string(),
                value: 1.0,
            }])
            .await
            .unwrap();
        store
            .write_logs(&[NewLogRecord {
                ts: "2026-01-01T00:00:00.000Z".to_string(),
                observed_ts: "2026-01-01T00:00:00.000Z".to_string(),
                severity_number: Some(9),
                severity_text: Some("INFO".to_string()),
                body: Some("hi".to_string()),
                service: Some("ariadned".to_string()),
                scope: None,
                target: None,
                attributes: json!({}),
                trace_id: None,
                span_id: None,
            }])
            .await
            .unwrap();

        let report = store
            .enforce_retention(
                "2099-01-01T00:00:00.000Z",
                "2099-01-01T00:00:00.000Z",
                "2099-01-01T00:00:00.000Z",
                "2099-01-01T00:00:00.000Z",
            )
            .await
            .unwrap();
        assert_eq!(report.rolled_up_samples, 1);
        assert_eq!(
            report.deleted_samples, 1,
            "raw retention owns sample deletion"
        );
        assert_eq!(report.deleted_logs, 1);
        assert_eq!(
            report.deleted_rollups, 1,
            "and the rollup it just wrote is itself past the cutoff"
        );
    }

    /// Raw samples go by whole hours, so that an hour reads its raw samples
    /// or its rollup, and never a part of one of them.
    #[tokio::test]
    async fn retention_deletes_raw_samples_by_whole_hours() {
        let (_dir, store) = store().await;
        let export = |ts: &str, value: f64| MetricPoint {
            name: "x".to_string(),
            kind: MetricKind::Counter,
            unit: None,
            description: None,
            labels: json!({}),
            timestamp: ts.to_string(),
            value,
        };
        for point in [
            export("2026-01-01T00:10:00.000Z", 1.0),
            export("2026-01-01T00:50:00.000Z", 2.0),
            export("2026-01-01T05:00:00.000Z", 3.0),
        ] {
            store.write_metrics(&[point]).await.unwrap();
        }

        store
            .enforce_retention(
                "2026-01-01T04:00:00.000Z",
                "2026-01-01T00:30:00.000Z",
                "2026-01-01T00:00:00.000Z",
                "2025-01-01T00:00:00.000Z",
            )
            .await
            .unwrap();

        let id = store.list_series(&[]).await.unwrap().remove(0).id;
        let range = TimeRange {
            since: "2026-01-01T00:00:00Z".into(),
            until: "2026-01-01T01:00:00Z".into(),
        };
        let samples = store.read_samples(&id, range).await.unwrap();
        let values: Vec<f64> = samples.iter().map(|sample| sample.value).collect();
        assert_eq!(values, [1.0, 2.0]);
    }

    #[tokio::test]
    async fn a_two_hour_old_sample_survives_a_thirty_day_raw_retention_window() {
        let (_dir, store) = store().await;
        store
            .write_metrics(&[MetricPoint {
                name: "x".to_string(),
                kind: MetricKind::Counter,
                unit: None,
                description: None,
                labels: json!({}),
                timestamp: "2026-02-01T10:00:00Z".to_string(),
                value: 1.0,
            }])
            .await
            .unwrap();
        let series = store.list_series(&[]).await.unwrap().pop().unwrap();

        let report = store
            .enforce_retention(
                "2026-02-01T11:00:00Z",
                "2026-01-02T12:00:00Z",
                "2026-01-02T12:00:00Z",
                "2025-02-02T12:00:00Z",
            )
            .await
            .unwrap();

        assert_eq!(report.rolled_up_samples, 1);
        assert_eq!(report.deleted_samples, 0);
        assert_eq!(
            store
                .read_samples(
                    &series.id,
                    super::super::metrics::TimeRange {
                        since: "2026-02-01T00:00:00Z".to_string(),
                        until: "2026-02-02T00:00:00Z".to_string(),
                    },
                )
                .await
                .unwrap()
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn retention_removes_series_only_after_raw_and_hourly_data_expire() {
        let (_dir, store) = store().await;
        store
            .write_metrics(&[
                MetricPoint {
                    name: "expired".to_string(),
                    kind: MetricKind::Gauge,
                    unit: None,
                    description: None,
                    labels: json!({}),
                    timestamp: "2026-01-01T10:10:00Z".to_string(),
                    value: 1.0,
                },
                MetricPoint {
                    name: "rollup_only".to_string(),
                    kind: MetricKind::Gauge,
                    unit: None,
                    description: None,
                    labels: json!({}),
                    timestamp: "2026-01-02T10:10:00Z".to_string(),
                    value: 2.0,
                },
            ])
            .await
            .unwrap();

        store
            .enforce_retention(
                "2026-02-01T00:00:00Z",
                "2026-01-03T00:00:00Z",
                "2026-01-03T00:00:00Z",
                "2026-01-02T00:00:00Z",
            )
            .await
            .unwrap();

        let remaining: Vec<_> = store
            .list_series(&[])
            .await
            .unwrap()
            .into_iter()
            .map(|series| series.name)
            .collect();
        assert_eq!(remaining, ["rollup_only"]);
    }

    #[tokio::test]
    async fn rollups_keep_expired_history_and_merge_late_samples() {
        let (_dir, store) = store().await;
        store
            .write_metrics(&[
                MetricPoint {
                    name: "x".to_string(),
                    kind: MetricKind::Gauge,
                    unit: None,
                    description: None,
                    labels: json!({}),
                    timestamp: "2026-01-01T10:10:00Z".to_string(),
                    value: 1.0,
                },
                MetricPoint {
                    name: "x".to_string(),
                    kind: MetricKind::Gauge,
                    unit: None,
                    description: None,
                    labels: json!({}),
                    timestamp: "2026-01-01T10:40:00Z".to_string(),
                    value: 2.0,
                },
            ])
            .await
            .unwrap();
        let series = store.list_series(&[]).await.unwrap().pop().unwrap();

        store
            .enforce_retention(
                "2026-01-31T10:30:00Z",
                "2026-01-01T10:30:00Z",
                "2025-01-01T00:00:00Z",
                "2025-01-01T00:00:00Z",
            )
            .await
            .unwrap();
        store
            .enforce_retention(
                "2026-01-31T11:30:00Z",
                "2026-01-01T11:30:00Z",
                "2025-01-01T00:00:00Z",
                "2025-01-01T00:00:00Z",
            )
            .await
            .unwrap();

        store
            .write_metrics(&[
                MetricPoint {
                    name: "x".to_string(),
                    kind: MetricKind::Gauge,
                    unit: None,
                    description: None,
                    labels: json!({}),
                    timestamp: "2026-01-01T10:05:00Z".to_string(),
                    value: 0.0,
                },
                MetricPoint {
                    name: "x".to_string(),
                    kind: MetricKind::Gauge,
                    unit: None,
                    description: None,
                    labels: json!({}),
                    timestamp: "2026-01-01T10:50:00Z".to_string(),
                    value: 4.0,
                },
            ])
            .await
            .unwrap();
        store
            .enforce_retention(
                "2026-02-01T11:30:00Z",
                "2026-01-02T11:30:00Z",
                "2025-01-01T00:00:00Z",
                "2025-01-01T00:00:00Z",
            )
            .await
            .unwrap();

        let rollup = store
            .read_rollups(
                &series.id,
                super::super::metrics::TimeRange {
                    since: "2026-01-01T10:00:00Z".to_string(),
                    until: "2026-01-01T10:00:00Z".to_string(),
                },
            )
            .await
            .unwrap()
            .pop()
            .unwrap();
        assert_eq!(rollup.min, 0.0);
        assert_eq!(rollup.max, 4.0);
        assert_eq!(rollup.sum, 7.0);
        assert_eq!(rollup.count, 4);
        assert_eq!(rollup.first, 0.0);
        assert_eq!(rollup.last, 4.0);
    }

    /// The quarter rows of a counter hold what its expired samples did, and
    /// leave with the hourly rows. A gauge has none.
    #[tokio::test]
    async fn expired_counter_samples_leave_quarter_rows_as_long_as_their_hours() {
        let (_dir, store) = store().await;
        for (name, kind) in [("count", MetricKind::Counter), ("level", MetricKind::Gauge)] {
            // The last one stays raw, and so does its series.
            for (time, value) in [
                ("01T10:01", 5.0),
                ("01T10:14", 7.0),
                ("01T10:15", 2.0),
                ("03T10:00", 9.0),
            ] {
                store
                    .write_metrics(&[MetricPoint {
                        name: name.to_string(),
                        kind,
                        unit: None,
                        description: None,
                        labels: json!({}),
                        timestamp: format!("2026-01-{time}:00.000Z"),
                        value,
                    }])
                    .await
                    .unwrap();
            }
        }
        let quarters = async |name: &str| {
            let mut rows = Vec::new();
            for series in store.list_series(&[]).await.unwrap() {
                if series.name != name {
                    continue;
                }
                let range = TimeRange {
                    since: "2026-01-01T00:00:00Z".to_string(),
                    until: "2026-01-02T00:00:00Z".to_string(),
                };
                for row in store.read_quarters(&series.id, range).await.unwrap() {
                    rows.push((row.quarter, row.first, row.last, row.rise));
                }
            }
            rows
        };
        let now = "2026-01-02T00:00:00Z";
        let kept = "2025-01-01T00:00:00Z";

        store.enforce_retention(now, now, kept, kept).await.unwrap();
        assert_eq!(
            quarters("count").await,
            [
                ("2026-01-01T10:00:00.000Z".to_string(), 5.0, 7.0, 2.0),
                ("2026-01-01T10:15:00.000Z".to_string(), 2.0, 2.0, 0.0),
            ]
        );
        assert_eq!(quarters("level").await, []);

        store.enforce_retention(now, now, kept, now).await.unwrap();
        assert_eq!(quarters("count").await, []);
    }

    #[tokio::test]
    async fn retention_keeps_the_value_written_last_at_one_time() {
        let (_dir, store) = store().await;
        for (day, value) in [("01", 5.0), ("01", 2.0), ("02", 2.0), ("03", 2.0)] {
            store
                .write_metrics(&[MetricPoint {
                    name: "x".to_string(),
                    kind: MetricKind::Gauge,
                    unit: None,
                    description: None,
                    labels: json!({}),
                    timestamp: format!("2026-01-{day}T12:00:00.000Z"),
                    value,
                }])
                .await
                .unwrap();
        }
        store
            .enforce_retention(
                "2026-02-01T00:00:00Z",
                "2026-01-02T00:00:00Z",
                "2025-01-01T00:00:00Z",
                "2025-01-01T00:00:00Z",
            )
            .await
            .unwrap();

        let id = store.list_series(&[]).await.unwrap()[0].id.clone();
        let range = super::super::metrics::TimeRange {
            since: "2026-01-01T00:00:00Z".to_string(),
            until: "2026-02-01T00:00:00Z".to_string(),
        };
        let values: Vec<_> = store
            .read_samples(&id, range)
            .await
            .unwrap()
            .into_iter()
            .map(|sample| sample.value)
            .collect();
        assert_eq!(values, [2.0, 2.0]);
    }

    /// `telemetry`, "Value kept for a series that holds it": the value of a
    /// series that does not change is older than the raw retention, and every
    /// read within it still needs it.
    #[tokio::test]
    async fn retention_keeps_the_value_of_an_unchanged_series() {
        let (_dir, store) = store().await;
        let export = |ts: &str| MetricPoint {
            name: "x".to_string(),
            kind: MetricKind::Gauge,
            unit: None,
            description: None,
            labels: json!({}),
            timestamp: ts.to_string(),
            value: 4.0,
        };
        for day in ["01", "02", "03", "04"] {
            let ts = format!("2026-01-{day}T12:00:00.000Z");
            store.write_metrics(&[export(&ts)]).await.unwrap();
        }
        let retire = async |before: &str| {
            store
                .enforce_retention(
                    "2026-02-01T00:00:00Z",
                    before,
                    "2025-01-01T00:00:00Z",
                    "2025-01-01T00:00:00Z",
                )
                .await
                .unwrap()
        };
        let read = async || {
            let id = store.list_series(&[]).await.unwrap()[0].id.clone();
            let range = super::super::metrics::TimeRange {
                since: "2026-01-01T00:00:00Z".to_string(),
                until: "2026-02-01T00:00:00Z".to_string(),
            };
            store
                .read_samples(&id, range)
                .await
                .unwrap()
                .into_iter()
                .map(|sample| (sample.ts[..10].to_string(), sample.value))
                .collect::<Vec<_>>()
        };
        let days = |days: &[&str]| {
            days.iter()
                .map(|day| (format!("2026-01-{day}"), 4.0))
                .collect::<Vec<_>>()
        };

        retire("2026-01-02T00:00:00Z").await;
        assert_eq!(read().await, days(&["02", "03", "04"]));
        retire("2026-01-04T00:00:00Z").await;
        assert_eq!(read().await, days(&["04"]));

        // With no export within the retention, the series holds nothing:
        // the next export stores its value again.
        retire("2026-01-05T00:00:00Z").await;
        store
            .write_metrics(&[export("2026-01-06T12:00:00.000Z")])
            .await
            .unwrap();
        assert_eq!(read().await, days(&["06"]));
    }
}
