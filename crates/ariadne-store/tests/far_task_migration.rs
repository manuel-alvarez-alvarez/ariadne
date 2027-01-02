//! Upgrade a database from before far tasks (hosts) with what its routes let
//! it hold: each goal is a task after the upgrade.

/// A database at migration 0018 that holds two active linked goals of one
/// origin goal: the linked goal route of 0018 made a new goal on each create.
async fn before_far_tasks(dir: &std::path::Path) -> std::path::PathBuf {
    let path = dir.join("store.db");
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
    let through_0018 = sqlx::migrate::Migrator {
        migrations: std::borrow::Cow::Owned(
            all.migrations
                .iter()
                .filter(|migration| migration.version <= 18)
                .cloned()
                .collect(),
        ),
        ..sqlx::migrate::Migrator::DEFAULT
    };
    through_0018.run(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO repositories (id, path, base_branch, created_at, updated_at)
         VALUES ('original', '/original', 'main', 'then', 'then')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO goals (id, title, description, status, orchestrated, created_at,
                            updated_at, model, workflow, origin_goal_id)
         VALUES ('01first', 'Fed', '', 'active', 0, '2026-01-01', '2026-01-01',
                 'stub:model', 'default', 'origin'),
                ('01second', 'Fed again', '', 'active', 0, '2026-01-02', '2026-01-02',
                 'stub:model', 'default', 'origin')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO goal_repositories (goal_id, repository_id)
         VALUES ('01first', 'original'), ('01second', 'original')",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;
    path
}

#[tokio::test]
async fn an_upgrade_keeps_two_active_linked_goals_of_one_origin() {
    let dir = tempfile::tempdir().unwrap();
    let path = before_far_tasks(dir.path()).await;

    let store = ariadne_store::Store::open(&path).await.unwrap();
    for (id, title) in [("01first", "Fed"), ("01second", "Fed again")] {
        let task = store.get_task(id).await.unwrap();
        assert_eq!(task.title, title);
        assert_eq!(task.repo_id, "original");
        assert_eq!(task.parent_id, None);
        assert_eq!(task.status, "in_progress");
    }
}
