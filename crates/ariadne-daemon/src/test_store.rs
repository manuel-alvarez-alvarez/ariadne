//! Process-safe migrated SQLite template database for `ariadne-daemon` unit tests.
//!
//! Copies a once-per-binary checkpointed template database into a fresh
//! `TempDir` and opens it with [`Store::open_prepared`], avoiding repeated
//! schema migrations, built-in seeding, and synchronous WAL fsyncs across
//! isolated unit test processes.

use std::path::{Path, PathBuf};
use std::time::Duration;

use ariadne_store::Store;

use crate::timeouts::Timeouts;

/// Open an isolated, freshly copied template store for a unit test.
pub(crate) async fn open() -> (Store, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("test.db");
    if let Some(template) = try_template_db(dir.path()).await {
        if std::fs::copy(&template, &db_path).is_ok() {
            return (Store::open_prepared(&db_path).await.unwrap(), dir);
        }
        let _ = std::fs::remove_file(&db_path);
    }
    let store = Store::open(&db_path).await.unwrap();
    (store, dir)
}

fn template_cache_dir(owner_probe: &Path) -> Option<PathBuf> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, MetadataExt};

        let uid = std::fs::metadata(owner_probe).ok()?.uid();
        let dir = std::env::temp_dir().join(format!("ariadne-daemon-unit-template-{uid}"));
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)
            .ok()?;
        let meta = std::fs::symlink_metadata(&dir).ok()?;
        if !meta.is_dir() || meta.uid() != uid {
            return None;
        }
        Some(dir)
    }
    #[cfg(not(unix))]
    {
        let _ = owner_probe;
        let dir = std::env::temp_dir().join("ariadne-daemon-unit-template");
        std::fs::create_dir_all(&dir).ok()?;
        Some(dir)
    }
}

async fn try_template_db(owner_probe: &Path) -> Option<PathBuf> {
    use std::hash::{Hash, Hasher};

    let dir = template_cache_dir(owner_probe)?;
    let exe = std::env::current_exe().ok()?;
    let exe_meta = std::fs::metadata(&exe).ok()?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    exe.hash(&mut hasher);
    exe_meta.len().hash(&mut hasher);
    exe_meta.modified().ok()?.hash(&mut hasher);
    let key = format!("{:016x}", hasher.finish());
    let path = dir.join(format!("{key}.db"));
    if path.exists() {
        return Some(path);
    }
    let lock_path = dir.join(format!("{key}.lock"));
    let lock_file = match wait_for_template_lock(&path, &lock_path).await {
        TemplateLock::Acquired(file) => file,
        TemplateLock::TemplateReady => return Some(path),
        TemplateLock::Unavailable => return None,
    };
    if !path.exists() {
        let partial = dir.join(format!("{key}.{}.db", std::process::id()));
        let built = async {
            let store = Store::open(&partial).await.ok()?;
            store.checkpoint().await.ok()?;
            Some(())
        }
        .await;
        if built.is_none() || std::fs::rename(&partial, &path).is_err() {
            let _ = std::fs::remove_file(&partial);
            let _ = std::fs::remove_file(partial.with_extension("db-wal"));
            let _ = std::fs::remove_file(partial.with_extension("db-shm"));
            return None;
        }
        let _ = std::fs::remove_file(partial.with_extension("db-wal"));
        let _ = std::fs::remove_file(partial.with_extension("db-shm"));
    }
    drop(lock_file);
    Some(path)
}

fn template_lock_attempt(lock_path: &Path, path: &Path) -> Option<TemplateLock> {
    let Ok(lock_file) = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(lock_path)
    else {
        return Some(TemplateLock::Unavailable);
    };
    match lock_file.try_lock() {
        Ok(()) => Some(TemplateLock::Acquired(lock_file)),
        Err(std::fs::TryLockError::WouldBlock) => {
            path.exists().then_some(TemplateLock::TemplateReady)
        }
        Err(_) => Some(TemplateLock::Unavailable),
    }
}

/// Poll for the process-wide template lock without parking a runtime thread.
///
/// A wait that runs out is [`TemplateLock::Unavailable`], so the caller
/// falls back to a freshly migrated store.
async fn wait_for_template_lock(path: &Path, lock_path: &Path) -> TemplateLock {
    eventually_some(Timeouts::default().template_store_patience, || {
        template_lock_attempt(lock_path, path)
    })
    .await
    .unwrap_or(TemplateLock::Unavailable)
}

/// The `eventually_some` poll of the daemon integration harness, for a
/// unit test: the check, not the clock, ends the wait. A wait that runs out
/// gives `None`, so the caller chooses its fallback rather than failing.
async fn eventually_some<T>(patience: Duration, mut check: impl FnMut() -> Option<T>) -> Option<T> {
    tokio::time::timeout(patience, async {
        loop {
            if let Some(value) = check() {
                return value;
            }
            // The poll interval: the check, not the clock, ends the wait.
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .ok()
}

enum TemplateLock {
    Acquired(std::fs::File),
    TemplateReady,
    Unavailable,
}
