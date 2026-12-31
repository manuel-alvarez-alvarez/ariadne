//! The move to change-only sample storage (telemetry) keeps the samples a
//! database holds, and no later export repeats their values.
use ariadne_store::telemetry::{MetricKind, MetricPoint, TelemetryStore, TimeRange};

fn point(series: &str, ts: &str) -> MetricPoint {
    MetricPoint {
        name: "x".into(),
        kind: MetricKind::Counter,
        unit: None,
        description: None,
        labels: serde_json::json!({
            "__resource_service_name__": "ariadned",
            "series": series,
        }),
        timestamp: ts.into(),
        value: 1.0,
    }
}

#[tokio::test]
async fn an_upgrade_reads_the_old_samples_as_they_were() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("telemetry.db");
    let options = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(&path)
        .create_if_missing(true);
    let pool = sqlx::SqlitePool::connect_with(options).await.unwrap();
    let all = sqlx::migrate::Migrator::new(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("telemetry-migrations"),
    )
    .await
    .unwrap();
    let previous = sqlx::migrate::Migrator {
        migrations: std::borrow::Cow::Owned(
            all.migrations
                .iter()
                .filter(|m| m.version <= 1)
                .cloned()
                .collect(),
        ),
        ..sqlx::migrate::Migrator::DEFAULT
    };
    previous.run(&pool).await.unwrap();
    for statement in [
        r#"INSERT INTO metric_series (id, name, kind, labels, label_hash, created_at)
           VALUES ('s', 'x', 'counter', '{"__resource_service_name__":"ariadned"}', 'h', '2026-01-01')"#,
        "INSERT INTO metric_samples (id, series_id, ts, value, rolled_up)
         VALUES ('a', 's', '2026-01-01T10:00:00.000Z', 3.0, 1),
                ('b', 's', '2026-01-01T10:01:00.000Z', 3.0, 0)",
    ] {
        sqlx::query(statement).execute(&pool).await.unwrap();
    }
    pool.close().await;

    let store = TelemetryStore::open(&path).await.unwrap();
    // Newer than the migration, which ran just now.
    store
        .write_metrics(&[point("new", "2999-01-01T00:00:00.000Z")])
        .await
        .unwrap();

    let range = TimeRange {
        since: "2026-01-01T00:00:00Z".into(),
        until: "2999-12-31T00:00:00Z".into(),
    };
    let times: Vec<String> = store
        .read_samples("s", range)
        .await
        .unwrap()
        .into_iter()
        .map(|sample| sample.ts)
        .collect();
    assert_eq!(
        times,
        ["2026-01-01T10:00:00.000Z", "2026-01-01T10:01:00.000Z"]
    );
}
