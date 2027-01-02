//! What a start of `Store::open` checks, counted through its foreign key check.

use std::cell::Cell;
use std::path::Path;

use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{ConnectOptions, Connection};

use super::{FOREIGN_KEY_CHECKS, MIGRATIONS, Store, StoreError};

/// The version of the newest migration this release ships.
fn latest_version() -> i64 {
    MIGRATIONS.iter().map(|m| m.version).max().unwrap()
}

/// Creates a database with every migration but the newest applied. With
/// `dangling`, it also holds a saved step whose task does not exist, so
/// the newest migration starts against a reference with no row.
async fn database_one_migration_behind(path: &Path, dangling: bool) {
    let behind = MIGRATIONS
        .iter()
        .map(|m| m.version)
        .filter(|version| *version < latest_version())
        .max()
        .unwrap();
    let mut connection = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .connect()
        .await
        .unwrap();
    sqlx::query("PRAGMA foreign_keys = OFF")
        .execute(&mut connection)
        .await
        .unwrap();
    MIGRATIONS
        .run_direct(Some(behind), &mut connection, false)
        .await
        .unwrap();
    if dangling {
        sqlx::query(
            "INSERT INTO remote_task_steps
                 (task_id, ordinal, id, title, description, skills, ranks)
             VALUES ('no-such-task', 0, 'work', 'Work', '', '[]', '[]')",
        )
        .execute(&mut connection)
        .await
        .unwrap();
    }
    connection.close().await.unwrap();
}

/// The checks that the current task's starts have run so far.
fn checks() -> usize {
    FOREIGN_KEY_CHECKS.with(Cell::get)
}

#[tokio::test]
async fn a_start_that_applies_no_migration_runs_no_foreign_key_check() {
    FOREIGN_KEY_CHECKS
        .scope(Cell::new(0), async {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("ariadne.db");
            Store::open(&path).await.unwrap().close().await;
            assert_eq!(checks(), 1);

            Store::open(&path).await.unwrap().close().await;

            assert_eq!(checks(), 1);
        })
        .await;
}

#[tokio::test]
async fn a_start_that_applies_a_migration_runs_one_foreign_key_check() {
    FOREIGN_KEY_CHECKS
        .scope(Cell::new(0), async {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("ariadne.db");
            database_one_migration_behind(&path, false).await;

            Store::open(&path).await.unwrap().close().await;

            assert_eq!(checks(), 1);
        })
        .await;
}

#[tokio::test]
async fn a_start_that_applies_a_migration_fails_on_a_dangling_reference() {
    FOREIGN_KEY_CHECKS
        .scope(Cell::new(0), async {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("ariadne.db");
            database_one_migration_behind(&path, true).await;

            let err = Store::open(&path)
                .await
                .err()
                .expect("a start must fail on a dangling reference");

            assert_eq!(checks(), 1);
            assert!(
                matches!(&err, StoreError::Invalid(message) if message == "migration left invalid references"),
                "{err}"
            );
        })
        .await;
}

#[tokio::test]
async fn a_restart_after_a_failed_check_fails_again() {
    FOREIGN_KEY_CHECKS
        .scope(Cell::new(0), async {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("ariadne.db");
            database_one_migration_behind(&path, true).await;
            Store::open(&path)
                .await
                .err()
                .expect("the first start must fail on a dangling reference");

            let err = Store::open(&path)
                .await
                .err()
                .expect("a restart must fail on the same dangling reference");

            assert_eq!(checks(), 2);
            assert!(
                matches!(&err, StoreError::Invalid(message) if message == "migration left invalid references"),
                "{err}"
            );
        })
        .await;
}
