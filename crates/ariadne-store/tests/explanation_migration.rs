//! The rebuild of `agent_sessions` for the explainer seat keeps the rows,
//! what references them, and the table's indexes and triggers (044).
use ariadne_store::Store;

/// Every index and trigger the schema holds on `agent_sessions`, or that
/// names it, by name.
async fn attached(pool: &sqlx::SqlitePool) -> Vec<(String, String)> {
    sqlx::query_as(
        "SELECT name, sql FROM sqlite_schema
          WHERE type IN ('index', 'trigger') AND sql LIKE '%agent_sessions%' ORDER BY name",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

/// `sql` with its spacing and its comments taken out.
fn squeezed(sql: &str) -> String {
    sql.lines()
        .map(|line| line.split("--").next().unwrap_or_default())
        .flat_map(str::split_whitespace)
        .collect()
}

#[tokio::test]
async fn an_upgrade_keeps_the_sessions_their_events_and_the_triggers() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store.db");
    let options = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(&path)
        .create_if_missing(true);
    let pool = sqlx::SqlitePool::connect_with(options.clone())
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
                .filter(|m| m.version <= 54)
                .cloned()
                .collect(),
        ),
        ..sqlx::migrate::Migrator::DEFAULT
    };
    previous.run(&pool).await.unwrap();
    for statement in [
        "INSERT INTO agent_sessions (id, seat, model, status, created_at, launch_id, place)
         VALUES ('s', 'reviewer', 'stub:model', 'idle', '2026-01-01', 'l', 'none')",
        "INSERT INTO agent_events (id, session_id, kind, payload, payload_codec, created_at)
         VALUES ('e', 's', 'stop', x'7b7d', 'none', '2026-01-01')",
    ] {
        sqlx::query(statement).execute(&pool).await.unwrap();
    }
    let before = attached(&pool).await;
    pool.close().await;

    Store::open(&path).await.unwrap().close().await;

    let pool = sqlx::SqlitePool::connect_with(options).await.unwrap();
    let after = attached(&pool).await;
    for (name, sql) in &before {
        let kept = after.iter().find(|(n, _)| n == name);
        assert_eq!(
            kept.map(|(_, sql)| squeezed(sql)),
            Some(squeezed(sql)),
            "{name}"
        );
    }
    let row: (String, String, String, String) =
        sqlx::query_as("SELECT seat, status, launch_id, place FROM agent_sessions WHERE id = 's'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        row,
        ("reviewer".into(), "idle".into(), "l".into(), "none".into())
    );
    let events: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM agent_events WHERE session_id = 's'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(events, 1);
    let broken = sqlx::query("PRAGMA foreign_key_check")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert!(broken.is_empty());
    pool.close().await;
}
