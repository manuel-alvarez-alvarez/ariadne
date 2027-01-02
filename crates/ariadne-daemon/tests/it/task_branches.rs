//! What clients hear when a task branch moves.
//!
//! Nothing in the store changes when an agent commits, so the daemon
//! watches the branch ref itself and publishes `task_branch_updated` off that
//! watch. `git` is real here: the commits are made in the task's worktree by
//! the test, exactly where the agent of its first column would have made
//! them. That agent is the harness's stub agent, which answers its briefing
//! and then says nothing.

use crate::common;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use axum::http::StatusCode;

use ariadne_api::goals::GoalDto;
use ariadne_api::stream::DomainEvent;
use ariadne_core::{Actor, SessionStatus, TaskStatus};
use ariadne_daemon::bus::BusEvent;
use ariadne_store::Task;
use tokio::sync::broadcast::Receiver;

use common::{
    Harness, QUIET, Sse, TIMEOUT, as_session, eventually, get, harness, next_sse, parse_sse,
    post_json, sh, test_pin,
};

/// Bring any task of an already active goal up to its develop column for
/// real: a worktree checked out on its branch, its agent started by the
/// scheduler, and its first turn answered.
///
/// Read off the store rather than through [`Harness::step_session`]: that
/// helper reads the harness's own default stub's log, which is not the agent
/// a test on a home of its own ([`HarnessBuilder::home`]) registers.
async fn develop_column(h: &Harness, task: &Task) -> Task {
    h.advance(task, TaskStatus::InProgress).await;
    h.notify(&task.id);
    let agent_id = h
        .store
        .list_task_agents(&task.id)
        .await
        .unwrap()
        .into_iter()
        .find(|a| a.step == "develop")
        .expect("the task has a develop agent")
        .id;
    // The stub answers its briefing at once; what the tests hear from here on
    // is the branch, not the agent's turn.
    eventually(TIMEOUT, "the develop agent's first turn to end", || async {
        h.sessions_of(&task.id).await.iter().any(|s| {
            s.task_agent_id.as_deref() == Some(agent_id.as_str())
                && s.status() == SessionStatus::Idle
        })
    })
    .await;
    h.store.get_task(&task.id).await.unwrap()
}

/// A task whose first column's agent the scheduler has started: a real
/// repository, a worktree checked out on the task branch, and the daemon
/// following it.
///
/// The harness is the caller's, and it runs a scheduler: a column's agent is
/// started by nothing else.
async fn at_work(h: &Harness) -> (Task, PathBuf, PathBuf) {
    let repo = h.git_repo("repo");
    let cast = h.active_cast().await;
    let task = develop_column(h, &cast.task).await;
    let worktree = task.worktree_path.clone().expect("the task has a worktree");
    (task, repo, PathBuf::from(worktree))
}

/// A commit in the task's worktree, and the sha it landed as.
fn commit(worktree: &Path, what: &str) -> String {
    sh(
        worktree,
        &format!(
            "echo {what} > {what}.txt && git add . && \
             git -c user.email=t@t -c user.name=t commit -qm {what} && git rev-parse HEAD"
        ),
    )
}

/// The next event on the stream that says something about the daemon's state.
///
/// The heartbeats are skipped: one opens every connection and another follows
/// every 15 idle seconds, and neither is about the branch being watched here.
async fn next_event(
    body: &mut axum::body::Body,
    within: Duration,
) -> Option<(String, serde_json::Value)> {
    let deadline = Instant::now() + within;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let Sse::Message(message) = next_sse(body, left).await else {
            return None;
        };
        let (kind, payload) = parse_sse(&message);
        if kind != "heartbeat" {
            return Some((kind, payload));
        }
    }
}

/// The head of the next `task_branch_updated` on the stream, or a failed test.
async fn next_head(body: &mut axum::body::Body, task: &Task) -> String {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let within = deadline.saturating_duration_since(Instant::now());
        let Some((kind, payload)) = next_event(body, within).await else {
            panic!("no task_branch_updated within the timeout");
        };
        if kind != "task_branch_updated" {
            continue;
        }
        assert_eq!(payload["task_id"], task.id);
        assert_eq!(payload["goal_id"], serde_json::json!(task.goal_id));
        assert_eq!(payload["branch"], task.branch);
        return payload["head"].as_str().unwrap().to_string();
    }
}

/// Assert the stream has nothing to say for a while.
async fn stays_quiet(body: &mut axum::body::Body, why: &str) {
    if let Some((kind, _)) = next_event(body, QUIET).await {
        panic!("{why}: the stream sent a {kind}");
    }
}

/// The whole of what a client following one task hears: a commit says the
/// diff moved, and says it once — however many times git wrote in `.git` to
/// make it.
///
/// The `git pack-refs` in the middle is the case a watch on the ref *file*
/// would not survive: the loose ref is gone afterwards, folded into
/// `packed-refs`, and the next commit writes it back.
#[tokio::test]
async fn a_commit_on_the_task_branch_reaches_the_stream() {
    let h = harness().scheduler().await;
    let (task, repo, worktree) = at_work(&h).await;
    let mut body = h
        .stream(get(&format!("/v1/events/stream?task={}", task.id)))
        .await;

    let first = commit(&worktree, "one");
    assert_eq!(next_head(&mut body, &task).await, first);

    let second = commit(&worktree, "two");
    assert_eq!(next_head(&mut body, &task).await, second);
    stays_quiet(&mut body, "one commit must be one event").await;

    // The ref is packed away and the sha has not moved: nothing to say.
    sh(&repo, "git pack-refs --all");
    stays_quiet(&mut body, "packing the refs is not a change to the branch").await;

    let third = commit(&worktree, "three");
    assert_eq!(next_head(&mut body, &task).await, third);
}

/// Commit until the watch answers.
///
/// A watch arms on the runtime rather than on the caller's thread, so a commit
/// made the instant after it was asked for can be the one its baseline picks
/// up rather than the one it reports. Committing again is what tells "not
/// armed yet" from "armed and quiet".
async fn commit_until_seen(worktree: &Path, rx: &mut Receiver<BusEvent>) {
    for n in 0..40 {
        let head = commit(worktree, &format!("armed{n}"));
        let seen = tokio::time::timeout(Duration::from_millis(500), async {
            loop {
                if let DomainEvent::TaskBranchUpdated(dto) =
                    rx.recv().await.expect("event bus closed").event
                {
                    return dto.head;
                }
            }
        })
        .await;
        if let Ok(seen) = seen {
            assert_eq!(seen, head, "the watch reported a head nobody committed");
            return;
        }
    }
    panic!("the branch watch never reported a commit");
}

/// The watches are the process's own, so a daemon that starts over tasks
/// already in flight has to take them up again. Dropping every watch and
/// running the startup sweep is what a restart amounts to from in here.
#[tokio::test]
async fn the_startup_sweep_follows_the_worktrees_it_finds() {
    let h = harness().scheduler().await;
    let (task, _repo, worktree) = at_work(&h).await;
    h.launcher.branches.unwatch(&task.id);
    assert!(!h.launcher.branches.is_watching(&task.id));

    h.launcher.watch_task_branches().await.unwrap();
    assert!(h.launcher.branches.is_watching(&task.id));

    let mut rx = h.bus.subscribe();
    commit_until_seen(&worktree, &mut rx).await;
}

/// A task that failed is not followed either, though the cleanup never runs on
/// one and its worktree stays where it is: nobody is committing on its branch
/// until a user retries it, and the spawn that revives it takes the watch back
/// up.
#[tokio::test]
async fn a_failed_task_stops_being_followed() {
    let h = harness().scheduler().await;
    let (task, _repo, worktree) = at_work(&h).await;
    let mut rx = h.bus.subscribe();
    // Armed for certain, so the silence at the end means something.
    commit_until_seen(&worktree, &mut rx).await;

    h.store
        .transition_task(
            &task.id,
            TaskStatus::Failed,
            Actor::Daemon,
            Some("the agent could not be started"),
            None,
        )
        .await
        .unwrap();
    h.notify(&task.id);
    eventually(
        TIMEOUT,
        "the failed task's branch watch to be dropped",
        async || !h.launcher.branches.is_watching(&task.id),
    )
    .await;
    // The worktree is still there: a retry puts the agent back in it.
    assert!(worktree.is_dir());
    h.launcher.watch_task_branches().await.unwrap();
    assert!(
        !h.launcher.branches.is_watching(&task.id),
        "a failed task must not be picked up by the sweep"
    );

    commit(&worktree, "after-the-failure");
    // A dropped watch publishes nothing to wait for instead: the absence is
    // the proof.
    tokio::time::sleep(QUIET).await;
    while let Ok(event) = rx.try_recv() {
        assert!(
            !matches!(event.event, DomainEvent::TaskBranchUpdated(_)),
            "a failed task's branch was still reported"
        );
    }
}

/// A task that is over is not followed: the cleanup that takes its worktree
/// away takes the watch with it, and the startup sweep does not put it back.
#[tokio::test]
async fn the_watch_goes_with_the_worktree() {
    let h = harness().scheduler().await;
    let (task, _repo, _worktree) = at_work(&h).await;
    assert!(h.launcher.branches.is_watching(&task.id));

    h.store
        .transition_task(
            &task.id,
            TaskStatus::Cancelled,
            Actor::User,
            Some("no longer wanted"),
            None,
        )
        .await
        .unwrap();
    h.launcher
        .cleanup_task(&task.id, true, false, false)
        .await
        .unwrap();

    assert!(!h.launcher.branches.is_watching(&task.id));
    h.launcher.watch_task_branches().await.unwrap();
    assert!(
        !h.launcher.branches.is_watching(&task.id),
        "a finished task must not be picked up by the sweep"
    );
}

/// A goal cancelled while its tasks stand in every shape cleanup can find
/// them: one still running, one already failed on its own, one already
/// cancelled on its own. `repositories-branches-and-worktrees`, "Removal at the
/// end of a goal", takes the worktree of every one of them once the goal itself
/// is over, whatever each task's own status is — and cancelling a goal never
/// deletes a branch, which may hold commits nobody has looked at yet.
#[tokio::test]
async fn a_cancelled_goal_removes_every_tasks_worktree_but_keeps_its_branches() {
    let h = harness().scheduler().await;
    let repo = h.git_repo("repo");
    let cast = h.active_cast().await;
    let failing = h
        .task_on(&cast.goal, &cast.repo, "failing task", test_pin())
        .await;
    let shelved = h
        .task_on(&cast.goal, &cast.repo, "shelved task", test_pin())
        .await;

    let running = develop_column(&h, &cast.task).await;
    let failing = develop_column(&h, &failing).await;
    let shelved = develop_column(&h, &shelved).await;

    h.store
        .transition_task(
            &failing.id,
            TaskStatus::Failed,
            Actor::Daemon,
            Some("broke"),
            None,
        )
        .await
        .unwrap();
    h.store
        .transition_task(
            &shelved.id,
            TaskStatus::Cancelled,
            Actor::User,
            Some("not needed"),
            None,
        )
        .await
        .unwrap();
    h.notify(&failing.id);
    h.notify(&shelved.id);
    h.flush_scheduler().await;

    let tasks = [&running, &failing, &shelved];
    let worktrees: Vec<PathBuf> = tasks
        .iter()
        .map(|t| PathBuf::from(t.worktree_path.as_deref().expect("the task has a worktree")))
        .collect();
    for worktree in &worktrees {
        assert!(
            worktree.is_dir(),
            "a task whose goal is still active keeps its worktree"
        );
    }

    let _goal: GoalDto = h
        .json(
            post_json(
                &format!("/v1/goals/{}/cancel", cast.goal.id),
                serde_json::json!({}),
            ),
            StatusCode::OK,
        )
        .await;
    h.flush_scheduler().await;

    for (task, worktree) in tasks.into_iter().zip(&worktrees) {
        assert!(
            !worktree.exists(),
            "{}'s worktree should be gone once its goal is cancelled",
            task.title
        );
        assert!(
            h.launcher
                .git
                .branch_exists(&repo, &task.branch)
                .await
                .unwrap(),
            "cancelling a goal must not delete {}'s branch",
            task.branch
        );
    }
}

/// A goal completed while one of its tasks was already cancelled on its own
/// keeps that task's worktree only as long as the goal itself runs:
/// completing the goal takes it down, the same way cancelling the goal does.
#[tokio::test]
async fn completing_a_goal_removes_a_cancelled_tasks_worktree() {
    let h = harness().scheduler().await;
    h.git_repo("repo");
    let cast = h.active_cast().await;
    let orchestrator = h.orchestrator_session(&cast.goal).await;
    let shelved = h
        .task_on(&cast.goal, &cast.repo, "shelved task", test_pin())
        .await;
    let shelved = develop_column(&h, &shelved).await;
    let worktree = PathBuf::from(
        shelved
            .worktree_path
            .as_deref()
            .expect("the task has a worktree"),
    );

    h.store
        .transition_task(
            &shelved.id,
            TaskStatus::Cancelled,
            Actor::User,
            Some("not needed after all"),
            None,
        )
        .await
        .unwrap();
    assert!(
        worktree.is_dir(),
        "a cancelled task keeps its worktree while its goal is still active"
    );

    h.advance_to(&cast.task, "land").await;
    h.store
        .transition_task(
            &cast.task.id,
            TaskStatus::Finished,
            Actor::Daemon,
            None,
            Some("cafe1234"),
        )
        .await
        .unwrap();

    let _goal: GoalDto = h
        .json(
            as_session(
                &format!("/v1/goals/{}/complete", cast.goal.id),
                &orchestrator.id,
                serde_json::json!({}),
            ),
            StatusCode::OK,
        )
        .await;
    h.flush_scheduler().await;

    assert!(
        !worktree.exists(),
        "a completed goal must take down a cancelled task's worktree too"
    );
}

/// A home whose `config.toml` registers the stub and turns
/// `delete_merged_worktrees` off, the way [`common::acp::registry_home`]
/// registers the stub alone.
fn home_keeping_worktrees(stub: &common::acp::StubAcpAgent) -> PathBuf {
    let home = Path::new(&stub.bin).parent().unwrap().join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(
        home.join("config.toml"),
        format!(
            "delete_merged_worktrees = false\n[[acp_agents]]\nid = \"stub\"\ncommand = [{:?}]\n",
            stub.bin
        ),
    )
    .unwrap();
    home
}

/// `delete_merged_worktrees = false` keeps a cancelled goal's worktrees
/// exactly as it already keeps a finished task's: the flag is one setting
/// for both ends of a task's life.
#[tokio::test]
async fn delete_merged_worktrees_false_keeps_a_cancelled_goals_worktrees() {
    let agent_dir = tempfile::tempdir().unwrap();
    let stub = common::acp::stub_acp_agent(agent_dir.path(), common::acp::script());
    let h = harness()
        .scheduler()
        .home(home_keeping_worktrees(&stub))
        .await;
    h.git_repo("repo");
    let cast = h.active_cast().await;
    let task = develop_column(&h, &cast.task).await;
    let worktree = PathBuf::from(
        task.worktree_path
            .as_deref()
            .expect("the task has a worktree"),
    );

    let _goal: GoalDto = h
        .json(
            post_json(
                &format!("/v1/goals/{}/cancel", cast.goal.id),
                serde_json::json!({}),
            ),
            StatusCode::OK,
        )
        .await;
    h.flush_scheduler().await;

    assert!(
        worktree.is_dir(),
        "delete_merged_worktrees = false must keep a cancelled goal's worktrees"
    );
}

/// The end of a parent removes the worktree of each subtask, whatever the
/// status of that subtask, and it deletes no branch of a subtask
/// (repositories-branches-and-worktrees, "Removal at the end of a parent", "No
/// branch deleted at the end of a parent").
#[tokio::test]
async fn the_end_of_a_parent_removes_the_worktrees_of_its_tree() {
    use crate::subtasks::{fanned, subtask};
    use crate::workflow_steps::session_at;

    let h = harness().scheduler().await;
    let (task, plan) = fanned(&h).await;
    let first = subtask(&h, &task, &plan, "Write the store").await;
    let second = subtask(&h, &task, &plan, "Write the route").await;
    h.complete_step(&task, &plan, "Two subtasks are planned.")
        .await;
    // One subtask failed and one runs when the parent ends.
    let build = session_at(&h, &first, "build").await;
    h.fail_step(&first, &build, "The store cannot be written.")
        .await;
    session_at(&h, &second, "build").await;
    let mut kept = Vec::new();
    for id in [&first.id, &second.id] {
        let subtask = h.store.get_task(id).await.unwrap();
        let worktree = PathBuf::from(subtask.worktree_path.expect("the subtask has a worktree"));
        assert!(worktree.is_dir(), "{}", worktree.display());
        kept.push((worktree, subtask.branch));
    }
    let repo = h.store.get_repository(&task.repo_id).await.unwrap();

    let _: serde_json::Value = h
        .json(
            common::post(&format!("/v1/tasks/{}/cancel", task.id)),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the worktrees of the subtasks to go", || async {
        kept.iter().all(|(worktree, _)| !worktree.exists())
    })
    .await;
    for (_, branch) in &kept {
        sh(
            Path::new(&repo.path),
            &format!("git show-ref --verify --quiet refs/heads/{branch}"),
        );
    }
}
