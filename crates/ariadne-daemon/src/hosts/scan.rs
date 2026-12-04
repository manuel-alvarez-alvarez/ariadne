//! The one scan of this daemon's skill files and `config.toml` (041 rules 30
//! and 31). It runs once for each daemon, not once for each host, and reads
//! the stamp of each file at each `host_check`: the size, the modification
//! time, the inode and the mode. It reads the content of a file only where
//! its stamp changed. What it finds goes to the sync of each host.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use ariadne_store::Store;
use sha2::{Digest, Sha256};
use tokio::sync::broadcast;

use crate::config::Config;

/// A change that the sync of each host acts on.
#[derive(Debug, Clone)]
pub(super) enum Change {
    /// The files of these skills changed.
    Skills(Vec<String>),
    /// `config.toml`, or an agent's flags, changed.
    Config,
    /// A model's rank or enabled flag changed in the store.
    Models,
}

/// What `stat` says of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Stamp {
    size: u64,
    modified: Option<SystemTime>,
    inode: u64,
    mode: u32,
}

impl Stamp {
    fn of(meta: &std::fs::Metadata) -> Self {
        #[cfg(unix)]
        let (inode, mode) = {
            use std::os::unix::fs::MetadataExt;
            (meta.ino(), meta.mode())
        };
        #[cfg(not(unix))]
        let (inode, mode) = (0, 0);
        Self {
            size: meta.len(),
            modified: meta.modified().ok(),
            inode,
            mode,
        }
    }
}

/// A file as the last scan saw it: its stamp, and the digest of what it held.
#[derive(Debug, Clone)]
struct Seen {
    stamp: Stamp,
    content: [u8; 32],
}

type Files = BTreeMap<PathBuf, Seen>;

/// The deepest directory the scan follows.
const DEPTH: usize = 16;

/// The files under `dir`, each read only where its stamp is not the one in
/// `before`.
fn files(dir: &Path, before: Option<&Files>) -> Option<Files> {
    fn walk(at: &Path, depth: usize, before: Option<&Files>, found: &mut Files) -> Option<()> {
        let meta = std::fs::metadata(at).ok()?;
        if meta.is_dir() {
            if depth == 0 {
                return None;
            }
            for entry in std::fs::read_dir(at).ok()? {
                walk(&entry.ok()?.path(), depth - 1, before, found)?;
            }
        } else if meta.is_file() {
            let stamp = Stamp::of(&meta);
            let kept = before
                .and_then(|files| files.get(at))
                .filter(|seen| seen.stamp == stamp);
            let content = match kept {
                Some(seen) => seen.content,
                None => Sha256::digest(std::fs::read(at).ok()?).into(),
            };
            found.insert(at.to_path_buf(), Seen { stamp, content });
        }
        Some(())
    }
    let mut found = Files::new();
    walk(dir, DEPTH, before, &mut found)?;
    Some(found)
}

/// Whether two scans of one set of files saw the same content and mode.
fn same(before: &Files, now: &Files) -> bool {
    before.len() == now.len()
        && before.iter().all(|(path, seen)| {
            now.get(path).is_some_and(|other| {
                other.content == seen.content && other.stamp.mode == seen.stamp.mode
            })
        })
}

/// What one scan keeps between two ticks.
#[derive(Default)]
struct Scan {
    config: Option<Files>,
    skills: HashMap<String, Files>,
}

impl Scan {
    /// One pass: the changes since the last one. The first pass finds none:
    /// it records what is there.
    async fn pass(&mut self, cfg: &Config, store: &Store) -> Vec<Change> {
        let mut changes = Vec::new();
        let config = cfg.root.join("config.toml");
        let now = files(&config, self.config.as_ref()).unwrap_or_default();
        if let Some(before) = &self.config
            && !same(before, &now)
        {
            changes.push(Change::Config);
        }
        self.config = Some(now);
        let _guard = crate::agents::SKILLS_SYNC_LOCK.lock().await;
        let rows = match store.list_skills().await {
            Ok(rows) => rows,
            Err(error) => {
                tracing::warn!(incident="background_loop_failed", %error, "host scan failed");
                crate::watchdog::typed::background(store, "host_scan", Some(error.to_string()))
                    .await;
                return changes;
            }
        };
        let names: Vec<String> = rows.into_iter().map(|skill| skill.name).collect();
        self.skills.retain(|name, _| names.contains(name));
        let mut changed = Vec::new();
        for name in names {
            let dir = cfg.skills_dir.join(&name);
            let before = self.skills.get(&name);
            let Some(now) = files(&dir, before) else {
                continue;
            };
            if before.is_some_and(|before| !same(before, &now)) {
                changed.push(name.clone());
            }
            self.skills.insert(name, now);
        }
        if !changed.is_empty() {
            changes.push(Change::Skills(changed));
        }
        crate::watchdog::typed::background(store, "host_scan", None).await;
        changes
    }
}

/// Scan every `every`, for ever, and send what changed.
pub(super) async fn run(
    cfg: Arc<Config>,
    store: Store,
    changes: broadcast::Sender<Change>,
    passes: Arc<std::sync::atomic::AtomicU64>,
    every: Duration,
) {
    let mut scan = Scan::default();
    let mut tick = tokio::time::interval(every);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tick.tick().await;
        for change in scan.pass(&cfg, &store).await {
            let _ = changes.send(change);
        }
        passes.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn write_in_place(path: &Path, text: &str) {
        use std::io::Write;
        let modified = std::fs::metadata(path).unwrap().modified().unwrap();
        let mut file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
        file.write_all(text.as_bytes()).unwrap();
        file.set_modified(modified).unwrap();
    }

    /// The scan reads a file only where its stamp moved: a rewrite that
    /// leaves the size, the time, the inode and the mode as they were is not
    /// seen, and any change of one of them is.
    #[test]
    fn a_pass_reads_a_file_only_where_its_stamp_moved() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("note.txt");
        std::fs::write(&file, "aaaa").unwrap();
        let first = files(dir.path(), None).unwrap();

        write_in_place(&file, "bbbb");
        let same_stamp = files(dir.path(), Some(&first)).unwrap();
        assert!(same(&first, &same_stamp), "the stamp did not move");

        let bigger = {
            std::fs::write(&file, "bbbbbbbb").unwrap();
            files(dir.path(), Some(&first)).unwrap()
        };
        assert!(!same(&first, &bigger));
        let again = files(dir.path(), Some(&bigger)).unwrap();
        assert!(same(&bigger, &again));
    }

    /// A touch that leaves the content alone is no change: the content is
    /// read where the stamp moved, and found the same.
    #[test]
    fn a_touch_is_no_change_but_a_new_file_and_a_mode_are() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("run.sh");
        std::fs::write(&file, "echo").unwrap();
        let first = files(dir.path(), None).unwrap();

        let handle = std::fs::OpenOptions::new().write(true).open(&file).unwrap();
        handle
            .set_modified(SystemTime::now() + Duration::from_secs(5))
            .unwrap();
        let touched = files(dir.path(), Some(&first)).unwrap();
        assert_ne!(touched[&file].stamp, first[&file].stamp);
        assert!(same(&first, &touched));

        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        let executable = files(dir.path(), Some(&touched)).unwrap();
        assert!(!same(&touched, &executable));

        std::fs::write(dir.path().join("more.txt"), "x").unwrap();
        let more = files(dir.path(), Some(&executable)).unwrap();
        assert!(!same(&executable, &more));
    }
}
