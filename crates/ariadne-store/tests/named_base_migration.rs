//! Upgrade a database from before the named base of a goal and of a task.

use ariadne_store::Store;

#[tokio::test]
async fn existing_goals_and_tasks_have_no_named_base() {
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
                .filter(|m| m.version <= 72)
                .cloned()
                .collect(),
        ),
        ..sqlx::migrate::Migrator::DEFAULT
    };
    previous.run(&pool).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO repositories (id, path, base_branch, created_at, updated_at)
         VALUES ('repo', '/src/alpha', 'trunk', 'then', 'then');
         INSERT INTO goals (id, title, description, status, model, workflow, created_at, updated_at, repository_id)
         VALUES ('goal', 'Goal', 'd', 'active', 'stub:model', 'develop-review-merge', 'then', 'then', 'repo');
         INSERT INTO tasks (id, goal_id, repo_id, title, description, status, branch, created_at, updated_at)
         VALUES ('of-goal', 'goal', 'repo', 'Of the goal', 'd', 'pending', 'its-branch', 'then', 'then'),
                ('alone', NULL, 'repo', 'Alone', 'd', 'ready', 'own-branch', 'then', 'then');",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;

    let store = Store::open(&path).await.unwrap();
    let of_the_goal = store.get_task("goal").await.unwrap();
    assert_eq!(of_the_goal.base_branch, None);
    for (id, branch) in [("of-goal", "its-branch"), ("alone", "own-branch")] {
        let task = store.get_task(id).await.unwrap();
        assert_eq!(task.branch, branch);
        assert_eq!(task.base_branch, None, "{id}");
        assert_eq!(store.task_base_branch(&task).await.unwrap(), "trunk");
    }
}

#[tokio::test]
async fn existing_references_have_no_named_base() {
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
                .filter(|m| m.version <= 74)
                .cloned()
                .collect(),
        ),
        ..sqlx::migrate::Migrator::DEFAULT
    };
    previous.run(&pool).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO repositories (id, path, base_branch, created_at, updated_at)
         VALUES ('repo', '/src/alpha', 'trunk', 'then', 'then');
         INSERT INTO source_task_references (id, goal_id, repo_id, host, worker_id, cache, created_at, updated_at)
         VALUES ('far', '', 'repo', 'worker', 'daemon', '{\"title\":\"Far\",\"description\":\"\",\"branch\":\"task\",\"status\":\"pending\"}', 'then', 'then');",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;

    let store = Store::open(&path).await.unwrap();
    let task = store.get_task("far").await.unwrap();
    assert_eq!(task.branch, "task");
    assert_eq!(task.base_branch, None);
    assert_eq!(store.task_base_branch(&task).await.unwrap(), "trunk");
    let conn = sqlx::SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    let column: Option<String> =
        sqlx::query_scalar("SELECT base_branch FROM source_task_references WHERE id = 'far'")
            .fetch_one(&conn)
            .await
            .unwrap();
    assert_eq!(column, None);
}
