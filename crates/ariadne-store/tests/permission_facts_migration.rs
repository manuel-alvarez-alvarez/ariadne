//! The upgrade fills whether the daemon answers a permission request itself,
//! for the requests stored before it (trajectory, "Fill again for a later
//! fact"), and leaves the facts of every other event as they were.
use ariadne_store::Store;

#[tokio::test]
async fn the_upgrade_marks_the_older_requests_the_daemon_answers() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store.db");
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(&path)
                .create_if_missing(true),
        )
        .await
        .unwrap();
    let all = sqlx::migrate::Migrator::new(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations"),
    )
    .await
    .unwrap();
    let previous = sqlx::migrate::Migrator {
        migrations: std::borrow::Cow::Owned(
            all.migrations
                .iter()
                .filter(|m| m.version <= 58)
                .cloned()
                .collect(),
        ),
        ..sqlx::migrate::Migrator::DEFAULT
    };
    previous.run(&pool).await.unwrap();
    // A store that filled its facts before a request said who answers it: no
    // request holds the fact, and the fill is done.
    sqlx::raw_sql(
        r#"INSERT INTO agent_events (id, kind, payload, payload_codec, created_at, facts) VALUES
             ('e1', 'permission_request', '{"acp":{"toolCallId":"c-1"},"waiting":false}', 'none', 'then', '{"call":"c-1"}'),
             ('e2', 'permission_request', '{"acp":{"toolCallId":"c-2"},"waiting":true}', 'none', 'then', '{"call":"c-2"}'),
             ('e3', 'stop', '{"stop_reason":"end_turn"}', 'none', 'then', '{"kept":true}');
           INSERT INTO store_fills (name, done_at) VALUES ('agent_event_facts', 'then');"#,
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;

    let store = Store::open(&path).await.unwrap();
    drop(store);
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .connect_with(sqlx::sqlite::SqliteConnectOptions::new().filename(&path))
        .await
        .unwrap();
    let facts: Vec<(String, String)> =
        sqlx::query_as("SELECT id, facts FROM agent_events ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        facts,
        [
            (
                "e1".to_string(),
                r#"{"call":"c-1","automatic":true}"#.to_string()
            ),
            ("e2".to_string(), r#"{"call":"c-2"}"#.to_string()),
            ("e3".to_string(), r#"{"kept":true}"#.to_string()),
        ]
    );
    let fills: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM store_fills")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(fills, 1, "the fill is done again");
}
