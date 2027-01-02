//! Where a task's branch points, followed rather than asked for.
//!
//! A commit an agent makes in the task's worktree is not a store write: nothing in
//! the database moves, so none of the domain events the bus pump fattens says
//! that the task's diff against its base is no longer the one a client
//! fetched. Asking `git rev-parse` for every live task on the scheduler tick
//! would put the whole interval between the commit and the client learning of
//! it, for a question almost always answered "no".
//!
//! So the ref itself is watched, which fires on the commit whichever agent CLI
//! made it, and a `git rev-parse` says what actually changed. A ref lives in
//! one of two places, and both are watched.
//!
//! The loose ref is watched through its *directory*, `refs/heads`, because git
//! never writes a ref in place: it creates `<ref>.lock` and renames it over,
//! so a watch on the file itself would be left on the inode that was replaced.
//!
//! `packed-refs` is watched as the file it is, and taken again after every
//! wake-up — a `git gc` replaces it by the same rename, which takes the watch
//! with it. That is belt and braces rather than a path git takes: the files
//! ref backend only rewrites `packed-refs` to pack or to prune, never to
//! record a new sha, so every value a branch takes is written loose into
//! `refs/heads` first. Which is also what makes re-arming on a wake-up enough
//! — packing prunes the loose refs it folds in, so the directory watch is what
//! reports the gc that the file watch then has to be taken back over.
//!
//! What is *not* watched is the git dir itself, though `packed-refs` sits in
//! it. On macOS `notify` re-watches whatever it finds in a watched directory,
//! recursively — and one `.git/objects` discovered that way is every loose
//! object in the repository held open, per task, for as long as the daemon
//! runs.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use notify::event::ModifyKind;
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::{broadcast, mpsc, watch};
use tokio::task::JoinHandle;
use tracing::{debug, warn};

use ariadne_api::stream::{DomainEvent, TaskBranchDto};
use ariadne_store::Task;

use crate::bus::{BusEvent, EventBus};
use crate::gitwt::GitManager;
use crate::timeouts::Timeouts;

/// The task branches the daemon is following, with one filesystem watch per
/// repository.
///
/// Watches live only as long as the process holding them: a daemon that
/// restarts re-establishes them from the store (see
/// [`Launcher::watch_task_branches`](crate::launcher::Launcher::watch_task_branches)).
pub struct BranchWatchers {
    events: EventBus,
    git: GitManager,
    /// How long a burst of filesystem events is held; [`Timeouts::branch_debounce`].
    debounce: Duration,
    state: Mutex<State>,
}

struct State {
    /// One follower per task, by task id.
    branches: HashMap<String, Watch>,
    /// One filesystem watch per registered repository.
    repositories: HashMap<PathBuf, RepositoryWatch>,
}

/// One live watch. What it is on is kept beside it so that asking for the same
/// branch again is a no-op rather than a second watch on the same ref.
struct Watch {
    branch: String,
    repo: PathBuf,
    handle: JoinHandle<()>,
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

struct RepositoryWatch {
    changes: broadcast::Sender<()>,
    ready: watch::Receiver<bool>,
    handle: JoinHandle<()>,
}

impl Drop for RepositoryWatch {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

impl BranchWatchers {
    pub fn new(events: EventBus) -> Self {
        Self::with_timeouts(events, &Timeouts::default())
    }

    /// As [`Self::new`], holding a burst of filesystem events for
    /// `timeouts.branch_debounce` before the branch is resolved.
    pub fn with_timeouts(events: EventBus, timeouts: &Timeouts) -> Self {
        Self {
            events,
            git: GitManager,
            debounce: timeouts.branch_debounce,
            state: Mutex::new(State {
                branches: HashMap::new(),
                repositories: HashMap::new(),
            }),
        }
    }

    /// Follow `task`'s branch in `repo`, from wherever it points now.
    ///
    /// Idempotent: a task already followed on the same branch keeps the watch
    /// it has, so an agent respawned into the worktree it left does not
    /// stack a second one. Nothing is published for where the branch stands at
    /// this moment — only for where it moves next.
    pub(crate) fn watch(&self, task: &Task, repo: &Path) {
        self.watch_keyed(task.id.clone(), task, &task.branch, repo);
    }

    fn watch_keyed(&self, key: String, task: &Task, branch: &str, repo: &Path) {
        let mut state = self.lock();
        let stopped: HashSet<_> = state
            .repositories
            .iter()
            .filter(|(_, watch)| watch.handle.is_finished())
            .map(|(repo, _)| repo.clone())
            .collect();
        state.repositories.retain(|repo, _| !stopped.contains(repo));
        state
            .branches
            .retain(|_, watch| !stopped.contains(&watch.repo));
        if state
            .branches
            .get(&key)
            .is_some_and(|w| w.branch == branch && w.repo == repo)
        {
            return;
        }
        state.branches.remove(&key);
        Self::drop_unused_repositories(&mut state);

        let repository = state
            .repositories
            .entry(repo.to_path_buf())
            .or_insert_with(|| {
                let (changes, _) = broadcast::channel(1);
                let (ready_tx, ready) = watch::channel(false);
                let handle = tokio::spawn(watch_repository(
                    self.git.clone(),
                    repo.to_path_buf(),
                    changes.clone(),
                    ready_tx,
                    self.debounce,
                ));
                RepositoryWatch {
                    changes,
                    ready,
                    handle,
                }
            });
        let ready = repository.ready.clone();
        let changes = repository.changes.subscribe();
        debug!(task = %task.id, branch = %branch, "following the task branch");
        let handle = tokio::spawn(follow(
            self.events.clone(),
            self.git.clone(),
            Followed {
                task_id: task.id.clone(),
                goal_id: task.goal_id.clone(),
                branch: branch.to_string(),
                repo: repo.to_path_buf(),
            },
            ready,
            changes,
        ));
        state.branches.insert(
            key,
            Watch {
                branch: branch.to_string(),
                repo: repo.to_path_buf(),
                handle,
            },
        );
    }

    /// Stop following a task's branch: its worktree is gone, or the task is.
    pub fn unwatch(&self, task_id: &str) {
        let mut state = self.lock();
        if state.branches.remove(task_id).is_some() {
            Self::drop_unused_repositories(&mut state);
            debug!(task = %task_id, "no longer following the task branch");
        }
    }

    /// Whether the branch of a task is being followed right now.
    pub fn is_watching(&self, task_id: &str) -> bool {
        self.lock().branches.contains_key(task_id)
    }

    fn drop_unused_repositories(state: &mut State) {
        let live: HashSet<_> = state
            .branches
            .values()
            .map(|watch| watch.repo.clone())
            .collect();
        state.repositories.retain(|repo, _| live.contains(repo));
    }

    /// A watch registry is only ever read and written under this lock, and
    /// nothing held across it can panic — so a poisoned lock cannot happen,
    /// and treating it as fatal would take the daemon down over a map.
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// What one watch is about.
struct Followed {
    task_id: String,
    goal_id: Option<String>,
    branch: String,
    /// The repository the branch lives in — the checkout registered with the
    /// daemon, not the task's worktree.
    repo: PathBuf,
}

/// Publish a `task_branch_updated` every time the branch head moves, until the
/// watch is dropped.
///
/// Published straight onto the bus rather than through a store change: nothing
/// was written, and there is nothing to write — where a branch points is git's
/// to know, and the event exists so a client can go and ask for the diff
/// again.
async fn follow(
    events: EventBus,
    git: GitManager,
    what: Followed,
    mut ready: watch::Receiver<bool>,
    mut changes: broadcast::Receiver<()>,
) {
    let Followed {
        task_id,
        goal_id,
        branch,
        repo,
    } = what;
    if ready.wait_for(|ready| *ready).await.is_err() {
        return;
    }

    // Where the branch stands as the watch begins. A client that has just
    // fetched the diff holds this one already, so it is the baseline and not
    // an event.
    let mut head = git.branch_tip(&repo, &branch).await.ok();
    loop {
        match changes.recv().await {
            Ok(()) | Err(broadcast::error::RecvError::Lagged(_)) => {}
            Err(broadcast::error::RecvError::Closed) => return,
        }
        let Ok(tip) = git.branch_tip(&repo, &branch).await else {
            // Deleted, or git could not be asked. Either way there is nothing
            // to report, and the next event asks again.
            continue;
        };
        if head.as_deref() == Some(tip.as_str()) {
            // A ref rewritten with the sha it already had, a `git gc` packing
            // it, some other branch in the same directory: the file changed
            // and the answer did not.
            continue;
        }
        debug!(task = %task_id, branch = %branch, head = %tip, "the task branch moved");
        head = Some(tip.clone());
        events.publish(BusEvent {
            goal_id: goal_id.clone(),
            task_id: Some(task_id.clone()),
            recorded: None,
            event: DomainEvent::TaskBranchUpdated(TaskBranchDto {
                task_id: task_id.clone(),
                goal_id: goal_id.clone(),
                branch: branch.clone(),
                head: tip,
            }),
        });
    }
}

/// Turn one repository's ref notifications into wake-ups for every followed
/// branch in it.
async fn watch_repository(
    git: GitManager,
    repo: PathBuf,
    changes: broadcast::Sender<()>,
    ready: watch::Sender<bool>,
    debounce: Duration,
) {
    let git_dir = match git.common_dir(&repo).await {
        Ok(dir) => dir,
        Err(e) => {
            warn!(path = %repo.display(), error = %e, "cannot find the repository refs");
            return;
        }
    };
    // One slot is all a wake-up needs. Every subscriber resolves its own
    // branch once for the whole burst.
    let (tx, mut rx) = mpsc::channel(1);
    let Some(mut refs) = Refs::arm(&git_dir, tx.clone()) else {
        return;
    };
    let _ = ready.send(true);

    while rx.recv().await.is_some() {
        tokio::time::sleep(debounce).await;
        while rx.try_recv().is_ok() {}

        // Recreate the backend after every burst. Git may have packed and
        // deleted loose refs, and kqueue keeps deleted watched files open
        // until its watcher is dropped.
        let Some(next) = Refs::arm(&git_dir, tx.clone()) else {
            return;
        };
        refs = next;
        let _ = changes.send(());
    }
    drop(refs);
}

/// Whether a filesystem event can be a ref update.
///
/// A metadata change or a plain access cannot be one. Every `git` that
/// resolves a ref reads `packed-refs`, and a read that updates the access time
/// arrives as a metadata change. Waking on it would make the watch's own
/// `git rev-parse` wake it again, in a loop that never settles. Content writes
/// produce `Modify(Data)` events; closing a writable file alone proves no write.
fn changes_a_ref(kind: &EventKind) -> bool {
    !matches!(
        kind,
        EventKind::Modify(ModifyKind::Metadata(_)) | EventKind::Access(_)
    )
}

/// The `notify` watch behind one repository: the two places its refs can be
/// read from.
struct Refs {
    watcher: RecommendedWatcher,
    /// `packed-refs`, kept so the watch on it can be taken again once git has
    /// replaced the file it was on.
    packed: PathBuf,
}

impl Refs {
    /// Watch `refs/heads`, the directory every loose ref is written into, and
    /// `packed-refs` beside it.
    ///
    /// Only the directory has to be there: a repository that has never been
    /// packed has no `packed-refs`, and the first one it gets is taken up by
    /// [`Self::rearm_packed`]. A `refs/heads` that cannot be watched is a
    /// warning and no watch at all — the branch goes unfollowed, which is
    /// where it was before there was a watch.
    fn arm(git_dir: &Path, tx: mpsc::Sender<()>) -> Option<Self> {
        let handler = move |event: notify::Result<notify::Event>| {
            match event {
                Ok(event) if !changes_a_ref(&event.kind) => {}
                // Unfiltered by path: every other branch of the repository is
                // written into the same directory, and matching paths would mean
                // second-guessing what a backend resolved through a symlink on the
                // way back. A wake-up that was not about this branch costs one
                // `git rev-parse`.
                Ok(_) => {
                    let _ = tx.try_send(());
                }
                // A watch that breaks is not retried: what it costs is the commits
                // between here and the next daemon, and the diff tab still has its
                // Refresh button.
                Err(e) => warn!(error = %e, "watching a task branch failed"),
            }
        };
        let watcher = notify::recommended_watcher(handler)
            .inspect_err(|e| warn!(error = %e, "cannot watch task branches"))
            .ok()?;
        let mut refs = Self {
            watcher,
            packed: git_dir.join("packed-refs"),
        };
        let heads = git_dir.join("refs").join("heads");
        if let Err(e) = refs.watcher.watch(&heads, RecursiveMode::NonRecursive) {
            warn!(path = %heads.display(), error = %e, "cannot watch for branch updates");
            return None;
        }
        refs.rearm_packed();
        Some(refs)
    }

    /// Take the `packed-refs` watch again, for when git has replaced the file
    /// it was on — or has just written the first one.
    ///
    /// Silent on failure: there is nothing to watch until a `git gc` writes
    /// one, and until then every ref the repository has is loose.
    fn rearm_packed(&mut self) {
        let _ = self
            .watcher
            .watch(&self.packed, RecursiveMode::NonRecursive);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::process::Command;

    use notify::event::{AccessKind, AccessMode};

    use tokio::sync::broadcast::Receiver;

    /// How long a commit is given to come back as an event. Generous: what is
    /// waited on is a filesystem notification, a debounce and two `git`
    /// processes.
    const PATIENCE: Duration = Duration::from_secs(10);

    /// The timeouts a test passes: a burst of events is still held, only for
    /// a few milliseconds instead of the production wait.
    fn timeouts() -> Timeouts {
        Timeouts {
            branch_debounce: Duration::from_millis(5),
            ..Timeouts::default()
        }
    }

    fn quick(events: EventBus) -> BranchWatchers {
        BranchWatchers::with_timeouts(events, &timeouts())
    }

    fn sh(dir: &Path, cmd: &str) -> String {
        let out = Command::new("sh")
            .arg("-c")
            .arg(cmd)
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "command failed in {}: {cmd}\n{}",
            dir.display(),
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// A repo with one commit on `work`, which is the branch every test here
    /// follows.
    fn repo(dir: &Path) -> PathBuf {
        let repo = dir.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        sh(
            &repo,
            "git init -q -b work && echo v1 > file.txt && git add . && \
             git -c user.email=t@t -c user.name=t commit -qm init",
        );
        repo
    }

    fn commit(repo: &Path, what: &str) -> String {
        sh(
            repo,
            &format!(
                "echo {what} > file.txt && git add . && \
                 git -c user.email=t@t -c user.name=t commit -qm {what} && git rev-parse HEAD"
            ),
        )
    }

    fn task(repo: &Path) -> Task {
        Task {
            base_branch: None,
            landing: "merge".into(),
            wait: None,
            parent_id: None,
            parent_step: None,
            subtask_ordinal: None,
            issue_url: None,
            title_source: None,
            title_session_id: None,
            step: None,
            id: "task-1".into(),
            goal_id: Some("goal-1".into()),
            repo_id: "repo-1".into(),
            title: "work".into(),
            description: String::new(),
            status: "in_progress".into(),
            branch: "work".into(),
            worktree_path: Some(repo.display().to_string()),
            stalled: 0,
            merge_commit: None,
            pr_url: None,
            created_at: String::new(),
            updated_at: String::new(),
            host: None,
            far_goal_id: None,
            far_task_id: None,
            host_unreachable: 0,
            origin_task_id: None,
        }
    }

    #[cfg(target_os = "macos")]
    fn task_on(repo: &Path, n: usize) -> Task {
        let mut task = task(repo);
        task.id = format!("task-{n}");
        task.branch = format!("work-{n}");
        task
    }

    #[cfg(target_os = "macos")]
    fn open_descriptors(repo: &Path) -> usize {
        let git_dir = repo.join(".git").canonicalize().unwrap();
        let out = Command::new("lsof")
            .args(["-a", "-p", &std::process::id().to_string(), "-Fn"])
            .output()
            .unwrap();
        assert!(out.status.success(), "lsof failed");
        let mut descriptor = false;
        let mut count = 0;
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            if let Some(fd) = line.strip_prefix('f') {
                descriptor = fd
                    .chars()
                    .next()
                    .is_some_and(|first| first.is_ascii_digit());
            } else if descriptor
                && line
                    .strip_prefix('n')
                    .is_some_and(|name| Path::new(name).starts_with(&git_dir))
            {
                count += 1;
            }
        }
        count
    }

    #[cfg(target_os = "macos")]
    async fn settled_descriptors(repo: &Path) -> usize {
        let deadline = tokio::time::Instant::now() + PATIENCE;
        let mut last = usize::MAX;
        let mut same = 0;
        loop {
            let current = open_descriptors(repo);
            if current == last {
                same += 1;
                if same == 2 {
                    return current;
                }
            } else {
                last = current;
                same = 0;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "the branch descriptors did not settle"
            );
            // The 100 ms between `lsof` readings is kept as on main: no macOS
            // run proves a shorter wait.
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    #[cfg(target_os = "macos")]
    fn create_branches(repo: &Path, prefix: &str, count: usize) {
        sh(
            repo,
            &format!(
                "n=0; while [ $n -lt {count} ]; do \\
                 printf 'create refs/heads/{prefix}-%s HEAD\\n' $n; n=$((n + 1)); done | \\
                 git update-ref --stdin"
            ),
        );
    }

    /// The task and the head the next `task_branch_updated` carries.
    async fn update_of(rx: &mut Receiver<BusEvent>) -> (String, String) {
        loop {
            let event = rx.recv().await.expect("bus closed").event;
            if let DomainEvent::TaskBranchUpdated(dto) = event {
                return (dto.task_id, dto.head);
            }
        }
    }

    /// The head the next `task_branch_updated` carries.
    async fn head_of(rx: &mut Receiver<BusEvent>) -> String {
        update_of(rx).await.1
    }

    /// The same, or a failed test.
    async fn next_head(rx: &mut Receiver<BusEvent>) -> String {
        tokio::time::timeout(PATIENCE, head_of(rx))
            .await
            .expect("no task_branch_updated within the patience")
    }

    /// Commit until the watch answers.
    ///
    /// A watch arms on the runtime rather than on the caller's thread, so a
    /// commit made the instant after [`BranchWatchers::watch`] returns can be
    /// the one its baseline picks up rather than the one it reports.
    /// Committing again is what tells "not armed yet" from "armed and quiet".
    async fn commit_until_seen(repo: &Path, rx: &mut Receiver<BusEvent>) {
        let mut committed = Vec::new();
        for n in 0..100 {
            let head = commit(repo, &format!("armed{n}"));
            committed.push(head.clone());
            // A head reported late for an earlier commit is skipped, not a
            // failure: only a head nobody committed is.
            let seen = tokio::time::timeout(Duration::from_millis(100), async {
                loop {
                    let seen = head_of(rx).await;
                    assert!(
                        committed.contains(&seen),
                        "the watch reported a head nobody committed"
                    );
                    if seen == head {
                        return;
                    }
                }
            })
            .await;
            if seen.is_ok() {
                return;
            }
        }
        panic!("the branch watch never reported a commit");
    }

    /// The watch answers what git says, not what the filesystem said: a ref
    /// rewritten with the sha it already had is a write like any other, and
    /// there is nothing to tell a client about it.
    ///
    /// The commit at the end is what keeps the assertion from passing for the
    /// wrong reason — a watch that was never armed publishes nothing either.
    #[tokio::test]
    async fn a_ref_rewritten_with_the_same_sha_publishes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        let events = EventBus::new();
        let mut rx = events.subscribe();
        let watchers = quick(events);
        watchers.watch(&task(&repo), &repo);
        // Armed before the rewrites begin, so that each of them reaches a live
        // watch; the head this commit leaves is the watch's baseline.
        commit_until_seen(&repo, &mut rx).await;

        // Packed as well as loose, so that both watched things are written in
        // over the course of the test.
        let head = sh(&repo, "git rev-parse HEAD");
        sh(&repo, "git pack-refs --all");
        for _ in 0..10 {
            // The ref written by the lock-and-rename git itself uses, and
            // `packed-refs` touched beside it, with nothing new to say.
            sh(
                &repo,
                &format!(
                    "printf '%s\n' {head} > .git/refs/heads/work.lock && \
                     mv .git/refs/heads/work.lock .git/refs/heads/work && \
                     touch .git/packed-refs"
                ),
            );
        }
        // A QUIET listen: absence has no event to wait for, so the window is
        // the debounce plus the `git rev-parse` it would lead to, and it ends
        // on an event if one comes. The commit below also fails on one, for
        // its head is not the one the rewrites carried.
        let quiet = tokio::time::timeout(timeouts().branch_debounce * 20, head_of(&mut rx)).await;
        assert!(
            quiet.is_err(),
            "a ref rewritten with its own sha published an event"
        );

        let committed = commit(&repo, "v2");
        assert_eq!(next_head(&mut rx).await, committed);
    }

    /// Linux reports CLOSE_WRITE even when a writable file was never written.
    /// The Ubuntu metadata-touch failure carried this event without changed content.
    #[test]
    fn closing_a_writable_ref_without_writing_does_not_count_as_an_update() {
        assert!(!changes_a_ref(&EventKind::Access(AccessKind::Close(
            AccessMode::Write,
        ))));
    }

    /// Reading a ref is not a ref update, so it does not wake the watch.
    ///
    /// Every `git` that resolves a ref reads `packed-refs`, the watch's own
    /// `git rev-parse` included. Where a read updates the access time, the
    /// watch hears an attribute change. Waking on that wakes it again for
    /// every rev-parse of every followed branch, forever. `touch -a` and
    /// `chmod` make the same metadata-only change on any filesystem, so the
    /// test does not depend on how the volume keeps access times.
    ///
    /// The commit at the end proves the watch was armed throughout.
    #[tokio::test]
    async fn reading_or_touching_refs_does_not_wake_the_watch() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        sh(&repo, "git branch other && git pack-refs --all");
        let (changes, mut woken) = broadcast::channel(16);
        let (ready_tx, mut ready) = watch::channel(false);
        let handle = tokio::spawn(watch_repository(
            GitManager,
            repo.clone(),
            changes,
            ready_tx,
            timeouts().branch_debounce,
        ));
        ready.wait_for(|ready| *ready).await.unwrap();

        // Linux sends CLOSE_WRITE even when this handle writes nothing.
        drop(
            std::fs::OpenOptions::new()
                .write(true)
                .open(repo.join(".git/packed-refs"))
                .unwrap(),
        );
        sh(
            &repo,
            "git rev-parse --verify --quiet work^{commit} && \
             git rev-parse --verify --quiet other^{commit} && \
             touch -a .git/packed-refs && chmod 600 .git/packed-refs && \
             chmod 644 .git/packed-refs && touch -a .git/refs/heads",
        );
        let quiet = tokio::time::timeout(timeouts().branch_debounce * 10, woken.recv()).await;
        assert!(quiet.is_err(), "a ref read or touch woke the watch");

        commit(&repo, "v2");
        tokio::time::timeout(PATIENCE, woken.recv())
            .await
            .expect("a commit did not wake the watch")
            .unwrap();
        handle.abort();
    }

    /// `packed-refs` is watched too, and the watch on it survives git
    /// replacing the file.
    ///
    /// Git itself never records a new sha there — a value always goes into a
    /// loose ref first — so a head that moves only in `packed-refs` has to be
    /// made by hand. Which is the point: nothing else proves the file is
    /// really being watched, rather than the commit having been reported by
    /// the `refs/heads` watch beside it.
    #[tokio::test]
    async fn a_head_that_moves_only_in_packed_refs_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        let events = EventBus::new();
        let mut rx = events.subscribe();
        let watchers = quick(events);
        watchers.watch(&task(&repo), &repo);
        commit_until_seen(&repo, &mut rx).await;

        // A commit `work` is deliberately not moved to, and a `packed-refs`
        // holding `work` where it still is. The loose ref goes with the
        // packing, so from here the file is the only place the branch is
        // written down.
        let ahead = sh(
            &repo,
            "git checkout -q --detach && echo more > other.txt && git add . && \
             git -c user.email=t@t -c user.name=t commit -qm ahead && git rev-parse HEAD",
        );
        sh(&repo, "git pack-refs --all");
        assert!(!repo.join(".git/refs/heads/work").exists());
        // The packing is a wake-up on `refs/heads`, and taking the new
        // `packed-refs` under the watch is what that wake-up is for. There is
        // no way to ask a watch whether it has done so, so the write is
        // repeated until the watch answers, as `commit_until_seen` does.
        let write = format!(
            "printf '%s refs/heads/work\n' {ahead} > .git/packed-refs.new && \
             mv .git/packed-refs.new .git/packed-refs"
        );
        for _ in 0..40 {
            sh(&repo, &write);
            if let Ok(seen) =
                tokio::time::timeout(Duration::from_millis(500), head_of(&mut rx)).await
            {
                assert_eq!(seen, ahead);
                return;
            }
        }
        panic!("a head that moved only in packed-refs was never reported");
    }

    /// A dropped watch is a stopped watch: the task is over, and what happens
    /// to its branch afterwards is nobody's business.
    #[tokio::test]
    async fn unwatching_stops_the_watch() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        let events = EventBus::new();
        let mut rx = events.subscribe();
        let watchers = quick(events);
        let task = task(&repo);
        watchers.watch(&task, &repo);
        commit_until_seen(&repo, &mut rx).await;

        watchers.unwatch(&task.id);
        assert!(!watchers.is_watching(&task.id));

        // A second follower of the same branch is the witness: its event
        // proves a commit was noticed and resolved, and an event of the
        // dropped task, before it or after it, fails the test. Committed
        // again until the witness answers, as `commit_until_seen` does.
        let mut witness = task.clone();
        witness.id = "witness".into();
        watchers.watch(&witness, &repo);
        let mut seen = false;
        for n in 0..100 {
            let head = commit(&repo, &format!("witnessed{n}"));
            if let Ok((who, got)) =
                tokio::time::timeout(Duration::from_millis(100), update_of(&mut rx)).await
            {
                assert_eq!(who, "witness", "the dropped watch still published an event");
                if got != head {
                    continue;
                }
                seen = true;
                break;
            }
        }
        assert!(seen, "the witness never reported a commit");
        // A QUIET listen for the dropped task, which has nothing to wait on
        // but absence.
        // A late event of the witness does not end the listen: the window
        // runs out, and only an event of the dropped task fails it.
        let window = tokio::time::Instant::now() + Duration::from_millis(100);
        while let Ok((who, _)) = tokio::time::timeout_at(window, update_of(&mut rx)).await {
            assert_eq!(who, "witness", "the dropped watch still published an event");
        }
    }

    /// A repository watch that could not arm is retried when the same task is
    /// followed again.
    #[tokio::test]
    async fn a_failed_repository_watch_can_be_started_again() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir(&repo).unwrap();
        let events = EventBus::new();
        let mut rx = events.subscribe();
        let watchers = quick(events);
        let task = task(&repo);
        watchers.watch(&task, &repo);
        loop {
            if watchers
                .lock()
                .repositories
                .get(&repo)
                .is_some_and(|watch| watch.handle.is_finished())
            {
                break;
            }
            tokio::task::yield_now().await;
        }

        sh(
            &repo,
            "git init -q -b work && echo v1 > file.txt && git add . && \
             git -c user.email=t@t -c user.name=t commit -qm init",
        );
        watchers.watch(&task, &repo);
        commit_until_seen(&repo, &mut rx).await;
    }

    /// One repository watch serves every followed task branch in it. The
    /// descriptor cost therefore stays fixed as the task count grows.
    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn twelve_followed_branches_share_one_repository_watch() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        create_branches(&repo, "work", 100);
        let baseline = settled_descriptors(&repo).await;
        let events = EventBus::new();
        let watchers = quick(events);
        for n in 0..12 {
            watchers.watch(&task_on(&repo, n), &repo);
        }
        let _ = settled_descriptors(&repo).await;
        create_branches(&repo, "late", 20);
        let twelve = settled_descriptors(&repo).await;
        assert!(
            twelve <= baseline + 8,
            "descriptors grew with followed tasks: baseline={baseline}, twelve={twelve}"
        );
    }

    /// Re-arming a repository watch after git packs its loose refs releases
    /// the descriptors for the files git removed.
    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn packing_refs_releases_deleted_ref_descriptors() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        let baseline = settled_descriptors(&repo).await;
        let events = EventBus::new();
        let watchers = quick(events);
        watchers.watch(&task(&repo), &repo);
        let _ = settled_descriptors(&repo).await;
        create_branches(&repo, "packed", 100);
        let loose = settled_descriptors(&repo).await;
        // Every ref creation wakes and recreates the watcher. Therefore the
        // descriptors do not accumulate before packing either. Removing that
        // re-arm makes this assertion fail by about the number of new refs.
        assert!(
            loose <= baseline + 8,
            "loose ref descriptors accumulated: baseline={baseline}, loose={loose}"
        );

        sh(&repo, "git pack-refs --all");
        let packed = settled_descriptors(&repo).await;
        assert!(
            packed <= baseline + 8,
            "deleted loose refs stayed open: baseline={baseline}, loose={loose}, packed={packed}"
        );
    }
}
