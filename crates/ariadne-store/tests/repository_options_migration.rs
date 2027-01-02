//! Upgrade repositories that have no landing and no specification tool.

use ariadne_core::{Landing, SpecificationTool};
use ariadne_store::Store;

/// A database of the release before, with one repository for each kind of
/// default workflow. Answers its path.
async fn before_the_options(dir: &std::path::Path) -> std::path::PathBuf {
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
                .filter(|m| m.version <= 75)
                .cloned()
                .collect(),
        ),
        ..sqlx::migrate::Migrator::DEFAULT
    };
    previous.run(&pool).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO workflows (name, document, builtin, created_at, updated_at)
         VALUES ('mine', 'workflow mine\n  build[Build]\n    skills: coding\n', 0, 'then', 'then');
         INSERT INTO repositories (id, path, base_branch, default_workflow, created_at, updated_at)
         VALUES ('request', '/src/request', 'main', 'develop-review-pr', 'then', 'then'),
                ('merge', '/src/merge', 'main', 'develop-review-merge', 'then', 'then'),
                ('own', '/src/own', 'main', 'mine', 'then', 'then');",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;
    path
}

#[tokio::test]
async fn a_request_workflow_gives_the_request_landing() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(before_the_options(dir.path()).await)
        .await
        .unwrap();

    for (id, landing) in [
        ("request", Landing::Pr),
        ("merge", Landing::Merge),
        ("own", Landing::Merge),
    ] {
        let repository = store.get_repository(id).await.unwrap();
        assert_eq!(repository.landing(), landing, "{id}");
    }
    store.close().await;
}

#[tokio::test]
async fn each_repository_gets_openspec() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(before_the_options(dir.path()).await)
        .await
        .unwrap();

    let repositories = store.list_repositories().await.unwrap();
    assert_eq!(repositories.len(), 3);
    for repository in repositories {
        assert_eq!(
            repository.specification(),
            SpecificationTool::Openspec,
            "{}",
            repository.id
        );
    }
    store.close().await;
}
