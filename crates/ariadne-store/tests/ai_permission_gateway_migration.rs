//! Upgrading keeps the switch and the stored thresholds of the `ai` permission
//! mode, and drops what described the installed model (the-ai-permission-mode).
use ariadne_store::Store;

/// The settings row after an upgrade of a database whose row `change` moved.
async fn upgraded(change: &'static str) -> (Store, tempfile::TempDir) {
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
                .filter(|m| m.version <= 53)
                .cloned()
                .collect(),
        ),
        ..sqlx::migrate::Migrator::DEFAULT
    };
    previous.run(&pool).await.unwrap();
    sqlx::raw_sql(change).execute(&pool).await.unwrap();
    pool.close().await;
    (Store::open(&path).await.unwrap(), dir)
}

#[tokio::test]
async fn an_upgrade_keeps_the_switch_and_the_pair_set_by_hand() {
    let (store, dir) = upgraded(
        "UPDATE ai_permission_settings SET enabled = 1, allow_threshold = 0.1,
             deny_threshold = 0.7, thresholds_hand_set = 1, flavour = '9b', device = 'cuda',
             state = 'ready', updated_at = 'then'",
    )
    .await;
    let row = store.ai_permission_settings().await.unwrap();
    assert!(row.enabled);
    assert_eq!((row.allow_threshold, row.deny_threshold), (0.1, 0.7));
    assert_eq!((row.gateway, row.model), (None, None));
    assert_eq!(row.updated_at, "then");
    store.close().await;

    let pool = sqlx::SqlitePool::connect(&format!(
        "sqlite://{}",
        dir.path().join("store.db").display()
    ))
    .await
    .unwrap();
    let columns: Vec<String> =
        sqlx::query_scalar("SELECT name FROM pragma_table_info('ai_permission_settings')")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        columns,
        [
            "id",
            "enabled",
            "allow_threshold",
            "deny_threshold",
            "gateway",
            "model",
            "updated_at"
        ]
    );
}

/// The stored thresholds stay, also where nobody set them by hand.
#[tokio::test]
async fn an_upgrade_keeps_the_stored_pair_that_was_not_set_by_hand() {
    let (store, _dir) = upgraded(
        "UPDATE ai_permission_settings SET allow_threshold = 0.1, deny_threshold = 0.7,
             thresholds_hand_set = 0",
    )
    .await;
    let row = store.ai_permission_settings().await.unwrap();
    assert!(!row.enabled);
    assert_eq!((row.allow_threshold, row.deny_threshold), (0.1, 0.7));
}
