//! The rebuild of `agent_sessions` for the explainer seat keeps the rows,
//! what references them, and the table's indexes and triggers (explanations).
//! Each kept explanation then takes the model and the effort of its session.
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

/// A database migrated up to `version` and no further.
async fn store_at(
    version: i64,
) -> (
    tempfile::TempDir,
    sqlx::sqlite::SqliteConnectOptions,
    sqlx::SqlitePool,
) {
    let dir = tempfile::tempdir().unwrap();
    let options = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(dir.path().join("store.db"))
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
                .filter(|m| m.version <= version)
                .cloned()
                .collect(),
        ),
        ..sqlx::migrate::Migrator::DEFAULT
    };
    previous.run(&pool).await.unwrap();
    (dir, options, pool)
}

#[tokio::test]
async fn an_upgrade_keeps_the_sessions_their_events_and_the_triggers() {
    let (dir, options, pool) = store_at(54).await;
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

    Store::open(&dir.path().join("store.db"))
        .await
        .unwrap()
        .close()
        .await;

    let pool = sqlx::SqlitePool::connect_with(options).await.unwrap();
    let after = attached(&pool).await;
    for (name, sql) in &before {
        // They went with the table of the goals, and the column that named it.
        if [
            "delete_goal_execution",
            "session_goal_reference",
            "idx_sessions_goal_listing",
        ]
        .contains(&name.as_str())
        {
            continue;
        }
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

/// Each kept explanation takes the model and the effort of its own session,
/// and the newest stays the one that the read answers.
#[tokio::test]
async fn an_upgrade_fills_the_model_and_the_effort_of_each_explanation() {
    let (dir, _, pool) = store_at(65).await;
    for statement in [
        "INSERT INTO agent_sessions (id, seat, model, effort, status, created_at)
         VALUES ('s1', 'explainer', 'stub:one', 'high', 'exited', '2026-01-01'),
                ('s2', 'explainer', 'stub:two', NULL, 'exited', '2026-01-02')",
        "INSERT INTO repositories (id, path, base_branch, created_at, updated_at)
         VALUES ('r', '/r', 'main', '2026-01-01', '2026-01-01')",
        "INSERT INTO pull_requests (id, repository_id, number, url, role, created_at, updated_at)
         VALUES ('p', 'r', 1, 'https://forge/1', 'author', '2026-01-01', '2026-01-01')",
        "INSERT INTO explanations (id, pull_request_id, session_id, base_sha, head_sha, status, created_at)
         VALUES ('e1', 'p', 's1', 'base', 'head', 'done', '2026-01-01'),
                ('e2', 'p', 's2', 'base', 'head', 'failed', '2026-01-02')",
    ] {
        sqlx::query(statement).execute(&pool).await.unwrap();
    }
    pool.close().await;

    let store = Store::open(&dir.path().join("store.db")).await.unwrap();
    let first = store.get_explanation("e1").await.unwrap();
    assert_eq!(first.model, "stub:one");
    assert_eq!(first.effort.as_deref(), Some("high"));
    let second = store.get_explanation("e2").await.unwrap();
    assert_eq!(second.model, "stub:two");
    assert_eq!(second.effort, None);
    let subject = ariadne_store::ExplanationSubject::PullRequest("p".into());
    let latest = store.latest_explanation(&subject).await.unwrap().unwrap();
    assert_eq!(latest.id, "e2");
    let pin = ariadne_store::AgentPin {
        model: "stub:one".into(),
        effort: Some("high".into()),
    };
    let kept = store
        .ask_kept_explanation(&subject, &pin, "base", "head")
        .await
        .unwrap()
        .expect("the filled row has its key");
    assert_eq!(kept.id, "e1");
    let latest = store.latest_explanation(&subject).await.unwrap().unwrap();
    assert_eq!(latest.id, "e1");
}
