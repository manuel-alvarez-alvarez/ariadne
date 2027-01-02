//! Upgrade goals that share a checkout or span several repositories.

use ariadne_store::Store;

async fn before_one_repository(dir: &std::path::Path) -> std::path::PathBuf {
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
    let previous = sqlx::migrate::Migrator {
        migrations: std::borrow::Cow::Owned(
            all.migrations
                .iter()
                .filter(|m| m.version <= 71)
                .cloned()
                .collect(),
        ),
        ..sqlx::migrate::Migrator::DEFAULT
    };
    previous.run(&pool).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO repositories (id, path, base_branch, created_at, updated_at)
         VALUES ('a', '/src/beta', 'dev', 'then', 'then'),
                ('b', '/src/alpha', 'main', 'then', 'then'),
                ('c', '/src/alpha', 'dev', 'then', 'then');
         INSERT INTO goals (id, title, description, status, model, workflow, created_at, updated_at)
         VALUES ('paths', 'Paths', 'd', 'active', 'stub:model', 'develop-review-merge', 'then', 'then'),
                ('branches', 'Branches', 'd', 'active', 'stub:model', 'develop-review-merge', 'then', 'then'),
                ('single', 'Single', 'd', 'active', 'stub:model', 'develop-review-merge', 'then', 'then');
         INSERT INTO goal_repositories (goal_id, repository_id)
         VALUES ('paths', 'a'), ('paths', 'b'), ('branches', 'b'), ('branches', 'c'), ('single', 'a');
         INSERT INTO tasks (id, goal_id, repo_id, title, description, status, branch, created_at, updated_at)
         VALUES ('other', 'paths', 'a', 'Old task', 'd', 'ready', 'its-branch', 'then', 'then'),
                ('home', 'paths', 'b', 'Home task', 'd', 'pending', 'home-branch', 'then', 'then');",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;
    path
}

#[tokio::test]
async fn each_goal_keeps_its_first_repository_by_path_and_base_branch() {
    let dir = tempfile::tempdir().unwrap();
    let path = before_one_repository(dir.path()).await;
    Store::open(&path).await.unwrap().close().await;

    let pool =
        sqlx::SqlitePool::connect_with(sqlx::sqlite::SqliteConnectOptions::new().filename(path))
            .await
            .unwrap();
    let goals: Vec<(String, String)> =
        sqlx::query_as("SELECT id, repo_id FROM tasks WHERE parent_id IS NULL ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
    let expected = [("branches", "c"), ("paths", "b"), ("single", "a")];
    assert_eq!(
        goals,
        expected.map(|(goal, repo)| (goal.into(), repo.into()))
    );
    assert!(
        !sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name = 'goal_repositories')",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    );
}

#[tokio::test]
async fn a_task_in_another_repository_keeps_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = before_one_repository(dir.path()).await;
    let store = Store::open(&path).await.unwrap();
    let task = store.get_task("other").await.unwrap();
    assert_eq!(task.parent_id.as_deref(), Some("paths"));
    assert_eq!(task.repo_id, "a");
    assert_eq!(task.branch, "its-branch");
    assert_eq!(task.status, "ready");
    assert_eq!(store.get_task("home").await.unwrap().repo_id, "b");
    let repos: Vec<_> = store
        .list_repositories()
        .await
        .unwrap()
        .into_iter()
        .map(|repo| repo.id)
        .collect();
    assert_eq!(repos, ["c", "b", "a"]);
}
