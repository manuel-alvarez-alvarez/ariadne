//! What the scheduler still does for a task without a goal once it has ended
//! (scheduler-attention-and-watchdogs): the cleanup it owes, once, and nothing
//! after it.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use ariadne_core::{Actor, Seat, SessionStatus, TaskStatus};
use ariadne_daemon::timeouts::Timeouts;
use ariadne_store::{NewSession, NewTaskAgent, Repository, Task, TaskCleanup};
use tracing::field::{Field, Visit};
use tracing_subscriber::layer::{Context, Layer, SubscriberExt};

use crate::agent_starts::full_pass;
use crate::common::{Harness, TIMEOUT, eventually, harness, sh, shared_script, test_pin};

/// Set in the child process that the counting test runs in.
const COUNTED_CHILD: &str = "ARIADNE_ENDED_TASKS_CHILD";
/// Where that child writes each `git` call.
const GIT_LOG: &str = "ARIADNE_ENDED_TASKS_GIT_LOG";
/// The scheduler of these tests passes only where a test asks for it.
const NO_TICK: Duration = Duration::from_secs(3_600);

/// `git`, noting each call before the real one runs: it takes the directory
/// it is in off `PATH`.
const COUNTED_GIT: &str =
    "#!/bin/sh\necho \"$*\" >> \"$ARIADNE_ENDED_TASKS_GIT_LOG\"\nPATH=${PATH#*:} exec git \"$@\"\n";

/// Counts the statements that read `task_index` whole.
struct FullReads(Arc<AtomicUsize>);

struct Statement(bool);

impl Visit for Statement {
    fn record_debug(&mut self, _: &Field, _: &dyn std::fmt::Debug) {}

    fn record_str(&mut self, field: &Field, value: &str) {
        self.0 |=
            field.name() == "db.statement" && value.contains("FROM task_index WHERE 1=1 ORDER BY");
    }
}

impl<S: tracing::Subscriber> Layer<S> for FullReads {
    fn on_event(&self, event: &tracing::Event<'_>, _: Context<'_, S>) {
        let mut statement = Statement(false);
        event.record(&mut statement);
        if statement.0 {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }
}

fn git_calls() -> usize {
    let log = std::env::var_os(GIT_LOG).expect("the child has a git log");
    std::fs::read_to_string(log).map_or(0, |log| log.lines().count())
}

/// A daemon that passes only on request, with its first pass over.
pub(crate) async fn idle_daemon() -> (Harness, Repository, PathBuf) {
    let h = harness()
        .scheduler()
        .timeouts(Timeouts {
            full_reconcile: NO_TICK,
            ..Timeouts::default()
        })
        .await;
    // The pass of the first tick starts no later than the first flush.
    h.flush_scheduler().await;
    h.flush_scheduler().await;
    let path = h.git_repo("repo");
    let repo = h.repository(&path).await;
    (h, repo, path)
}

/// A task without a goal in `status`, with its branch and its worktree.
pub(crate) async fn ended_task(
    h: &Harness,
    repo: &Repository,
    path: &Path,
    title: &str,
    status: TaskStatus,
) -> (Task, PathBuf) {
    let task = h
        .store
        .create_standalone_task(ariadne_store::NewStandaloneTask {
            repo_id: repo.id.clone(),
            title: title.into(),
            description: "".into(),
            workflow: None,
            agents: vec![NewTaskAgent::new("", Vec::<String>::new(), test_pin())],
            base_branch: None,
            issue_url: None,
        })
        .await
        .unwrap();
    let worktree = h.at(&format!("tree-{title}"));
    sh(
        path,
        &format!(
            "git worktree add -q -b '{}' '{}'",
            task.branch,
            worktree.display()
        ),
    );
    h.store
        .set_task_worktree(&task.id, Some(&worktree.display().to_string()))
        .await
        .unwrap();
    let moves: &[(TaskStatus, Actor)] = match status {
        TaskStatus::Finished => &[
            (TaskStatus::InProgress, Actor::Daemon),
            (TaskStatus::Finished, Actor::Daemon),
        ],
        TaskStatus::Failed => &[(TaskStatus::Failed, Actor::Daemon)],
        _ => &[(TaskStatus::Cancelled, Actor::User)],
    };
    for (to, actor) in moves {
        h.store
            .transition_task(&task.id, *to, *actor, None, None)
            .await
            .unwrap();
    }
    (h.store.get_task(&task.id).await.unwrap(), worktree)
}

pub(crate) fn branch_exists(path: &Path, branch: &str) -> bool {
    Command::new("git")
        .args(["show-ref", "--verify", "--quiet"])
        .arg(format!("refs/heads/{branch}"))
        .current_dir(path)
        .status()
        .unwrap()
        .success()
}

/// Runs itself again in a child, whose `git` is counted: the `PATH` of a
/// process is the whole process's, and so is the subscriber that hears every
/// statement, which `sqlx` logs on threads of its own.
#[tokio::test]
async fn a_pass_after_the_cleanup_of_ended_tasks_starts_no_git_and_reads_no_task_list() {
    if std::env::var_os(COUNTED_CHILD).is_none() {
        let dir = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(shared_script(COUNTED_GIT), dir.path().join("git")).unwrap();
        let path = std::env::join_paths(
            std::iter::once(dir.path().to_path_buf())
                .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
        )
        .unwrap();
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "ended_tasks::a_pass_after_the_cleanup_of_ended_tasks_starts_no_git_and_reads_no_task_list",
                "--nocapture",
            ])
            .env(COUNTED_CHILD, "1")
            .env(GIT_LOG, dir.path().join("git-calls"))
            .env("PATH", path)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "child failed:\n{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }

    let full_reads = Arc::new(AtomicUsize::new(0));
    tracing::subscriber::set_global_default(
        tracing_subscriber::registry().with(FullReads(full_reads.clone())),
    )
    .unwrap();
    let (h, repo, path) = idle_daemon().await;
    let mut tasks = Vec::new();
    for (title, status) in [
        ("finished-one", TaskStatus::Finished),
        ("finished-two", TaskStatus::Finished),
        ("failed", TaskStatus::Failed),
        ("cancelled", TaskStatus::Cancelled),
    ] {
        tasks.push(ended_task(&h, &repo, &path, title, status).await);
    }
    // Both counts see what they count.
    h.store.list_tasks(Default::default()).await.unwrap();
    eventually(TIMEOUT, "the full read is counted", async || {
        full_reads.load(Ordering::SeqCst) == 1
    })
    .await;
    let seeded = git_calls();

    full_pass(&h).await;

    assert!(git_calls() > seeded, "the cleanup runs git");
    assert_eq!(
        full_reads.load(Ordering::SeqCst),
        1,
        "the cleanup reads each dependent off the dependency table"
    );
    for (task, worktree) in &tasks {
        let finished = task.status() == TaskStatus::Finished;
        assert_eq!(worktree.exists(), !finished, "{}", task.title);
        assert_eq!(
            branch_exists(&path, &task.branch),
            !finished,
            "{}",
            task.title
        );
    }
    let cleaned = git_calls();

    full_pass(&h).await;

    assert_eq!(git_calls() - cleaned, 0, "git processes of the next pass");
    assert_eq!(
        full_reads.load(Ordering::SeqCst),
        1,
        "full reads of task_index"
    );
}

/// What a finished task's cleanup takes down on a daemon on its defaults.
const EVERYTHING: TaskCleanup = TaskCleanup {
    worktrees: true,
    branch: true,
};
/// And on a daemon set to keep merged work.
const KEPT: TaskCleanup = TaskCleanup {
    worktrees: false,
    branch: false,
};

async fn queued(h: &Harness, wanted: TaskCleanup, task: &Task) -> bool {
    let tasks = h.store.tasks_without_local_goals(wanted).await.unwrap();
    tasks.iter().any(|queued| queued.id == task.id)
}

/// A locked worktree refuses `git worktree remove`, and its branch stays with
/// it.
#[tokio::test]
async fn a_failed_cleanup_stays_queued_until_it_succeeds() {
    let (h, repo, path) = idle_daemon().await;
    let (locked, locked_tree) = ended_task(&h, &repo, &path, "locked", TaskStatus::Finished).await;
    sh(
        &path,
        &format!("git worktree lock '{}'", locked_tree.display()),
    );

    full_pass(&h).await;

    assert!(locked_tree.exists());
    assert!(branch_exists(&path, &locked.branch));
    assert!(queued(&h, EVERYTHING, &locked).await);

    sh(
        &path,
        &format!("git worktree unlock '{}'", locked_tree.display()),
    );
    full_pass(&h).await;

    assert!(!branch_exists(&path, &locked.branch));
    assert!(!queued(&h, EVERYTHING, &locked).await);
    assert!(!locked_tree.exists());
}

/// A second worktree with the branch of a finished task checked out refuses
/// `git branch -D`. A clean one under the worktree root of the daemon goes,
/// and the branch with it. One with a file to lose, and one outside that
/// root, stay with the branch, and the cleanup is complete all the same.
#[tokio::test]
async fn a_branch_checked_out_in_another_worktree_goes_only_with_a_clean_one_of_the_daemon() {
    let (h, repo, path) = idle_daemon().await;
    let root = h.launcher.cfg.worktree_root.clone();
    std::fs::create_dir_all(&root).unwrap();
    let mut second = Vec::new();
    for (title, tree) in [
        ("clean", root.join("second-clean")),
        ("changed", root.join("second-changed")),
        ("outside", h.at("second-outside")),
    ] {
        let (task, _) = ended_task(&h, &repo, &path, title, TaskStatus::Finished).await;
        sh(
            &path,
            &format!(
                "git worktree add -q --force '{}' '{}'",
                tree.display(),
                task.branch
            ),
        );
        second.push((task, tree));
    }
    std::fs::write(second[1].1.join("untracked"), "kept").unwrap();

    // The second pass shows that the first one left nothing queued to redo.
    for _ in 0..2 {
        full_pass(&h).await;

        for (task, tree) in &second {
            let stays = task.title != "clean";
            assert_eq!(tree.exists(), stays, "{}", task.title);
            assert_eq!(branch_exists(&path, &task.branch), stays, "{}", task.title);
            assert!(!queued(&h, EVERYTHING, task).await, "{}", task.title);
        }
    }
    assert_eq!(
        std::fs::read_to_string(second[1].1.join("untracked")).unwrap(),
        "kept"
    );
}

/// The main checkout on the branch refuses `git branch -D`, and so does a
/// locked worktree whose directory is gone, which `git worktree prune` keeps.
/// The branch stays, and the cleanup is complete all the same.
#[tokio::test]
async fn a_branch_held_by_the_main_checkout_or_a_locked_missing_worktree_stays() {
    let (h, repo, path) = idle_daemon().await;
    let (main, _) = ended_task(&h, &repo, &path, "main", TaskStatus::Finished).await;
    let (missing, _) = ended_task(&h, &repo, &path, "missing", TaskStatus::Finished).await;
    let tree = h.at("second-missing");
    sh(
        &path,
        &format!(
            "git worktree add -q --force '{0}' '{1}' && git worktree lock '{0}'",
            tree.display(),
            missing.branch
        ),
    );
    std::fs::remove_dir_all(&tree).unwrap();
    sh(
        &path,
        &format!("git checkout -q --ignore-other-worktrees '{}'", main.branch),
    );

    full_pass(&h).await;

    for task in [&main, &missing] {
        assert!(branch_exists(&path, &task.branch), "{}", task.title);
        assert!(!queued(&h, EVERYTHING, task).await, "{}", task.title);
    }
}

/// Its branch went with its repository; a worktree outside it that is still
/// there cannot be removed.
#[tokio::test]
async fn a_missing_repository_leaves_no_branch_to_delete() {
    let (h, repo, path) = idle_daemon().await;
    let (bare, bare_tree) = ended_task(&h, &repo, &path, "bare", TaskStatus::Finished).await;
    sh(
        &path,
        &format!("git worktree remove '{}'", bare_tree.display()),
    );
    let (stuck, stuck_tree) = ended_task(&h, &repo, &path, "stuck", TaskStatus::Finished).await;
    std::fs::remove_dir_all(&path).unwrap();

    full_pass(&h).await;

    assert!(!queued(&h, EVERYTHING, &bare).await);
    assert!(stuck_tree.exists());
    assert!(queued(&h, EVERYTHING, &stuck).await);
}

#[tokio::test]
async fn an_ended_task_is_queued_again_only_for_new_cleanup_work() {
    let h = harness().await;
    let path = h.git_repo("repo");
    let repo = h.repository(&path).await;
    let (task, tree) = ended_task(&h, &repo, &path, "failed", TaskStatus::Failed).await;
    let cleaned = async || {
        h.store.record_task_cleanup(&task.id, KEPT).await.unwrap();
        assert!(!queued(&h, EVERYTHING, &task).await, "a recorded cleanup");
    };
    assert!(queued(&h, EVERYTHING, &task).await, "no cleanup yet");
    cleaned().await;

    let agent = h.store.list_task_agents(&task.id).await.unwrap().remove(0);
    let session = |seat| NewSession {
        goal_id: None,
        task_id: Some(task.id.clone()),
        seat: Some(seat),
        task_agent_id: (seat == Seat::Agent).then(|| agent.id.clone()),
        model: test_pin().model,
        effort: None,
        worktree_path: None,
        pull_request_id: None,
    };
    let explainer = h
        .store
        .create_session(session(Seat::Explainer))
        .await
        .unwrap();
    assert!(queued(&h, EVERYTHING, &task).await, "a live session");
    h.store
        .set_session_status(&explainer.id, SessionStatus::Exited)
        .await
        .unwrap();
    assert!(
        !queued(&h, EVERYTHING, &task).await,
        "an explainer leaves nothing to clean"
    );

    let worker = h.store.create_session(session(Seat::Agent)).await.unwrap();
    h.store.record_task_cleanup(&task.id, KEPT).await.unwrap();
    h.store
        .set_session_status(&worker.id, SessionStatus::Exited)
        .await
        .unwrap();
    assert!(
        queued(&h, EVERYTHING, &task).await,
        "no cleanup is recorded past a live agent"
    );
    cleaned().await;
    h.store.restart_session(&worker.id, None).await.unwrap();
    h.store
        .set_session_status(&worker.id, SessionStatus::Exited)
        .await
        .unwrap();
    assert!(queued(&h, EVERYTHING, &task).await, "a revived session");
    cleaned().await;

    h.store
        .set_task_worktree(&task.id, Some(&tree.display().to_string()))
        .await
        .unwrap();
    assert!(queued(&h, EVERYTHING, &task).await, "a new worktree");
    cleaned().await;

    for (to, actor) in [
        (TaskStatus::Ready, Actor::User),
        (TaskStatus::InProgress, Actor::Daemon),
        (TaskStatus::Finished, Actor::Daemon),
    ] {
        h.store
            .transition_task(&task.id, to, actor, None, None)
            .await
            .unwrap();
    }
    assert!(queued(&h, KEPT, &task).await, "a new ending");
    h.store.record_task_cleanup(&task.id, KEPT).await.unwrap();
    assert!(!queued(&h, KEPT, &task).await, "merged work is kept");
    assert!(
        queued(&h, EVERYTHING, &task).await,
        "the settings now remove it"
    );
}
