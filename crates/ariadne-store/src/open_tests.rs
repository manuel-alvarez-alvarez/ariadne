//! What a start of `Store::open` checks, counted through its foreign key check.

use std::path::Path;
use std::sync::atomic::Ordering;

use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{ConnectOptions, Connection};

use super::{FOREIGN_KEY_CHECKS, MIGRATIONS, Store, StoreError};

/// The version of the newest migration this release ships.
fn latest_version() -> i64 {
    MIGRATIONS.iter().map(|m| m.version).max().unwrap()
}

/// Creates a database with every migration but the newest applied. With
/// `dangling`, it also holds a goal repository whose goal does not exist, so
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
            "INSERT INTO goal_repositories (goal_id, repository_id) \
             VALUES ('no-such-goal', 'no-such-repository')",
        )
        .execute(&mut connection)
        .await
        .unwrap();
    }
    connection.close().await.unwrap();
}

fn checks() -> usize {
    FOREIGN_KEY_CHECKS.load(Ordering::SeqCst)
}

#[tokio::test]
async fn a_start_that_applies_no_migration_runs_no_foreign_key_check() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ariadne.db");
    Store::open(&path).await.unwrap().close().await;

    let before = checks();
    Store::open(&path).await.unwrap().close().await;

    assert_eq!(checks() - before, 0);
}

#[tokio::test]
async fn a_start_that_applies_a_migration_runs_one_foreign_key_check() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ariadne.db");
    database_one_migration_behind(&path, false).await;

    let before = checks();
    Store::open(&path).await.unwrap().close().await;

    assert_eq!(checks() - before, 1);
}

#[tokio::test]
async fn a_start_that_applies_a_migration_fails_on_a_dangling_reference() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ariadne.db");
    database_one_migration_behind(&path, true).await;

    let before = checks();
    let err = Store::open(&path)
        .await
        .err()
        .expect("a start must fail on a dangling reference");

    assert_eq!(checks() - before, 1);
    assert!(
        matches!(&err, StoreError::Invalid(message) if message == "migration left invalid references"),
        "{err}"
    );
}
