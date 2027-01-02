//! The database of the release before the specification workflow, and its
//! upgrade: what a daemon finds at its first run on this release.

use std::path::{Path, PathBuf};

use sqlx::SqlitePool;

use super::{copy_tree, git_remote_template, git_repo_copy, sh};

/// The last migration of the release before.
const PRESENT: i64 = 75;

/// A database of the release before, its repositories beside it. A test
/// writes its rows, and [`super::HarnessBuilder::database`] starts a daemon
/// on the upgrade of it.
pub(crate) struct Release {
    dir: tempfile::TempDir,
    pool: SqlitePool,
}

impl Release {
    pub(crate) async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(
                sqlx::sqlite::SqliteConnectOptions::new()
                    .filename(dir.path().join("release.db"))
                    .create_if_missing(true),
            )
            .await
            .unwrap();
        let all = sqlx::migrate::Migrator::new(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../ariadne-store/migrations"),
        )
        .await
        .unwrap();
        let migrations = all.migrations.iter().filter(|m| m.version <= PRESENT);
        sqlx::migrate::Migrator {
            migrations: std::borrow::Cow::Owned(migrations.cloned().collect()),
            ..sqlx::migrate::Migrator::DEFAULT
        }
        .run(&pool)
        .await
        .unwrap();
        Self { dir, pool }
    }

    pub(crate) async fn run(&self, sql: &str) {
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_string()))
            .execute(&self.pool)
            .await
            .unwrap();
    }

    /// A checkout registered under the id `name`, on `base`.
    pub(crate) async fn repository(&self, name: &str, base: &str) -> PathBuf {
        let path = git_repo_copy(self.dir.path(), name).await;
        self.run(&format!(
            "INSERT OR IGNORE INTO workflows (name, document, builtin, created_at, updated_at)
             VALUES ('develop-review-merge', NULL, 1, 'then', 'then');
             INSERT INTO repositories (id, path, base_branch, default_workflow, created_at, updated_at)
             VALUES ('{name}', '{}', '{base}', 'develop-review-merge', 'then', 'then');",
            path.display()
        ))
        .await;
        path
    }

    /// [`Self::repository`] with the forge repository `acme/name` as its
    /// `origin`, which reads as a bare repository beside it.
    pub(crate) async fn forge_repository(&self, name: &str, base: &str) -> PathBuf {
        let path = self.repository(name, base).await;
        let origin = self.at(&format!("{name}.git"));
        copy_tree(&git_remote_template(), &origin);
        let url = format!("https://github.com/acme/{name}.git");
        sh(
            &path,
            &format!(
                "git remote add origin '{url}' && git config 'url.{}.insteadOf' '{url}'",
                origin.display()
            ),
        );
        self.run(&format!(
            "INSERT INTO forge_integrations
                 (repository_id, kind, host, owner, name, remote, enabled, detected_at, updated_at)
             VALUES ('{name}', 'github', 'github.com', 'acme', '{name}', 'origin', 0, 'then', 'then');"
        ))
        .await;
        path
    }

    pub(crate) fn at(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// Upgrade a copy of the database to this release, and say where it is.
    pub(crate) async fn upgrade(&self) -> PathBuf {
        let path = self.at("upgraded.db");
        sqlx::query("VACUUM INTO ?")
            .bind(path.display().to_string())
            .execute(&self.pool)
            .await
            .unwrap();
        let store = ariadne_store::Store::open(&path).await.unwrap();
        store.checkpoint().await.unwrap();
        store.close().await;
        path
    }
}
