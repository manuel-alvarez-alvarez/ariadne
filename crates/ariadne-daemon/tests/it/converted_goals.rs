//! The first run on a database that had goals: each goal is a task, and its
//! work goes on (goal-and-task-lifecycle, "Goal at the upgrade").
//!
//! `git` is real, and the test does the work of each agent.

use std::path::{Path, PathBuf};

use axum::http::StatusCode;
use serde_json::{Value, json};

use ariadne_api::attention::AttentionListDto;
use ariadne_api::tasks::TaskDto;
use ariadne_core::{TaskStatus, TaskWait};
use ariadne_store::{AgentSession, Task, TaskFilter};

use crate::common::release::Release;
use crate::common::{
    Harness, TIMEOUT, as_session, eventually, eventually_some, harness, post, put_json, sh,
    test_pin,
};

const COMMIT: &str = "git add . && git -c user.name=Test -c user.email=test@test commit -qm";

/// A goal of the release before on `develop` and `merge`, with the session of
/// its orchestrator. The stub agent can resume the conversations `uuid-1234`
/// and `stub-session`.
async fn goal(release: &Release, id: &str, status: &str, base: Option<&str>) {
    let model = test_pin().model;
    let base = base.map_or("NULL".into(), |base| format!("'{base}'"));
    release
        .run(&format!(
            "INSERT INTO goals (id, title, description, status, model, workflow, title_source,
                                repository_id, base_branch, created_at, updated_at)
             VALUES ('{id}', 'Search the notes', 'Find a note by its words.', '{status}', '{model}',
                     'develop-review-merge', 'daemon', 'alpha', {base},
                     '2026-12-01T09:00:00.000Z', '2026-12-01T09:00:00.000Z');
             INSERT INTO goal_steps (goal_id, ordinal, id, title, description, skills, ranks, gate, session)
             VALUES ('{id}', 0, 'develop', 'Develop', '', '[\"coding\"]', '[]', 'committed', NULL),
                    ('{id}', 1, 'merge', 'Merge', '', '[\"merge\"]', '[]', 'merged', 'develop');
             INSERT INTO agent_sessions
                 (id, goal_id, seat, internal_session_id, status, created_at, model)
             VALUES ('{id}-talk', '{id}', 'orchestrator', 'uuid-1234', 'exited',
                     '2026-12-01T09:00:01.000Z', '{model}');"
        ))
        .await;
    prompted_before(release, &format!("{id}-talk")).await;
}

/// Record a prompt of `session`, without which it has no conversation to
/// resume.
async fn prompted_before(release: &Release, session: &str) {
    release
        .run(&format!(
            "INSERT INTO agent_events (id, session_id, task_id, kind, payload, payload_codec, created_at)
             SELECT id || '-prompt', id, task_id, 'user_prompt_submit', '{{\"prompt\":\"Go.\"}}', 'none',
                    created_at
               FROM agent_sessions WHERE id = '{session}';"
        ))
        .await;
}

/// A task of `goal` in `repo`, at `status` and `step`.
async fn task(release: &Release, goal: &str, id: &str, repo: &str, status: &str, step: &str) {
    let model = test_pin().model;
    release
        .run(&format!(
            "INSERT INTO tasks (id, goal_id, repo_id, title, description, status, step, branch,
                                created_at, updated_at)
             VALUES ('{id}', '{goal}', '{repo}', 'Write {id}', '', '{status}', NULLIF('{step}', ''),
                     'work-{id}', '2026-12-01T10:00:00.000Z', '2026-12-01T10:00:00.000Z');
             INSERT INTO task_agents (id, task_id, step, ordinal, model)
             VALUES ('{id}-agent', '{id}', 'develop', 0, '{model}');
             INSERT INTO task_transitions
                 (id, task_id, from_status, to_status, actor, reason, created_at, to_step)
             VALUES ('01a-{id}', '{id}', 'ready', '{status}', 'daemon', 'It stopped.',
                     '2026-12-01T10:00:00.000Z', NULLIF('{step}', ''));"
        ))
        .await;
}

/// Put `id` in a worktree of `checkout` with one commit, and give it the
/// session of its agent.
async fn under_way(release: &Release, checkout: &Path, base: &str, id: &str) -> PathBuf {
    let tree = release.at(&format!("tree-{id}"));
    sh(
        checkout,
        &format!(
            "git worktree add -q -b work-{id} '{}' {base}",
            tree.display()
        ),
    );
    sh(
        &tree,
        &format!("echo {id} > {id}.rs && {COMMIT} 'feat: add {id}'"),
    );
    release
        .run(&format!(
            "UPDATE tasks SET worktree_path = '{tree}' WHERE id = '{id}';
             INSERT INTO agent_sessions
                 (id, goal_id, task_id, seat, task_agent_id, internal_session_id, worktree_path,
                  status, created_at, model)
             VALUES ('{id}-work', (SELECT goal_id FROM tasks WHERE id = '{id}'), '{id}', 'agent',
                     '{id}-agent', 'stub-session', '{tree}', 'exited', '2026-12-01T10:00:01.000Z', '{}');",
            test_pin().model,
            tree = tree.display(),
        ))
        .await;
    prompted_before(release, &format!("{id}-work")).await;
    tree
}

async fn read(h: &Harness, id: &str) -> Task {
    h.store.get_task(id).await.unwrap()
}

/// Wait for a session of `task` that got a prompt in this run.
async fn prompted(h: &Harness, task: &str) -> AgentSession {
    eventually_some(TIMEOUT, "the agent to get a prompt", async || {
        let sessions = h.sessions_of(task).await;
        sessions.into_iter().find(|s| !h.prompts_to(s).is_empty())
    })
    .await
}

async fn land(h: &Harness, id: &str, session: &AgentSession, sha: &str) -> TaskDto {
    h.json(
        as_session(
            &format!("/v1/tasks/{id}/step/complete"),
            &session.id,
            json!({"reason": "Landed.", "merge_commit": sha}),
        ),
        StatusCode::OK,
    )
    .await
}

async fn until(h: &Harness, id: &str, status: TaskStatus) {
    eventually(TIMEOUT, "the task to reach its status", || async {
        read(h, id).await.status() == status
    })
    .await;
}

/// An active goal goes on as a task: its orchestrator is told of a failure in
/// its old session, its subtasks run on and land on their present base, each
/// in its own repository, and the last one ends it.
#[tokio::test]
async fn a_converted_goal_ends_with_its_last_subtask() {
    let release = Release::new().await;
    let alpha = release.repository("alpha", "main").await;
    let beta = release.repository("beta", "next").await;
    goal(&release, "ship", "active", None).await;
    task(&release, "ship", "index", "alpha", "in_progress", "merge").await;
    task(&release, "ship", "view", "beta", "pending", "").await;
    task(&release, "ship", "spike", "alpha", "failed", "develop").await;
    let tree = under_way(&release, &alpha, "main", "index").await;
    release
        .run("INSERT INTO task_dependencies (task_id, depends_on_task_id) VALUES ('view', 'index')")
        .await;

    let h = harness()
        .database(release.upgrade().await)
        .scheduler()
        .await;
    let ship = read(&h, "ship").await;
    assert_eq!(
        (ship.status(), ship.wait()),
        (TaskStatus::InProgress, Some(TaskWait::Subtasks))
    );

    // The orchestrator goes on in its session, in the primary checkout.
    let talk = prompted(&h, "ship").await;
    assert_eq!(talk.id, "ship-talk");
    assert!(h.prompted(&talk).contains("Write spike"));
    assert_eq!(talk.worktree_path, None);
    let launch = h.launch_file(&talk.id).unwrap();
    assert_eq!(launch.resume_session_id.as_deref(), Some("uuid-1234"));
    let opened: Vec<Value> = ["session/load", "session/resume"]
        .iter()
        .flat_map(|method| h.agent.calls_of(method))
        .collect();
    assert!(
        opened
            .iter()
            .any(|call| call["cwd"] == json!(alpha.display().to_string())),
        "{opened:?}"
    );
    let mut rename = put_json(
        "/v1/tasks/ship/title",
        json!({"title": "Search the notes by word"}),
    );
    rename
        .headers_mut()
        .insert(ariadne_api::SESSION_HEADER, talk.id.parse().unwrap());
    let _: TaskDto = h.json(rename, StatusCode::OK).await;
    assert_eq!(read(&h, "ship").await.title, "Search the notes by word");
    let _: TaskDto = h.json(post("/v1/tasks/spike/cancel"), StatusCode::OK).await;

    // The subtask under way stays in its worktree and lands on `main`.
    let work = prompted(&h, "index").await;
    assert_eq!(work.id, "index-work");
    assert_eq!(work.worktree_path, Some(tree.display().to_string()));
    assert_eq!(read(&h, "view").await.status(), TaskStatus::Pending);
    let sha = sh(&tree, "git rev-parse HEAD");
    sh(&alpha, "git merge -q --ff-only work-index");
    assert_eq!(
        land(&h, "index", &work, &sha).await.status,
        TaskStatus::Finished
    );

    // The one that waited for it starts from the base of its own repository.
    let work = prompted(&h, "view").await;
    let tree = PathBuf::from(work.worktree_path.as_deref().unwrap());
    assert_eq!(
        sh(&tree, "git rev-parse HEAD"),
        sh(&beta, "git rev-parse next")
    );
    sh(
        &tree,
        &format!("echo view > view.rs && {COMMIT} 'feat: add view'"),
    );
    h.complete_step(&read(&h, "view").await, &work, "The view is built.")
        .await;
    assert_eq!(read(&h, "ship").await.status(), TaskStatus::InProgress);
    let sha = sh(&tree, "git rev-parse HEAD");
    sh(&beta, "git branch -f next work-view");
    assert_eq!(
        land(&h, "view", &work, &sha).await.status,
        TaskStatus::Finished
    );

    until(&h, "ship", TaskStatus::Finished).await;
    h.flush_scheduler().await;
    // The cleanup of the task leaves the checkout of the user.
    assert!(alpha.join("index.rs").exists());
    assert_eq!(sh(&alpha, "git branch --show-current"), "main");
}

/// The base in effect of a subtask is the named base of the goal.
#[tokio::test]
async fn a_subtask_lands_on_the_named_base_of_its_goal() {
    let release = Release::new().await;
    let alpha = release.repository("alpha", "main").await;
    goal(&release, "ship", "active", Some("next")).await;
    task(&release, "ship", "index", "alpha", "in_progress", "merge").await;
    let tree = under_way(&release, &alpha, "next", "index").await;
    let h = harness()
        .database(release.upgrade().await)
        .scheduler()
        .await;
    let work = prompted(&h, "index").await;
    assert_eq!(
        h.get::<TaskDto>("/v1/tasks/index").await.base_branch,
        "next"
    );
    let main = sh(&alpha, "git rev-parse main");
    let sha = sh(&tree, "git rev-parse HEAD");
    sh(&alpha, "git branch -f next work-index");
    land(&h, "index", &work, &sha).await;
    until(&h, "ship", TaskStatus::Finished).await;
    assert_eq!(sh(&alpha, "git rev-parse main"), main);
}

/// A goal whose tasks all ended before the upgrade ends at the first run.
#[tokio::test]
async fn a_goal_with_no_open_task_ends_at_the_first_run() {
    let release = Release::new().await;
    release.repository("alpha", "main").await;
    goal(&release, "ship", "active", None).await;
    task(&release, "ship", "index", "alpha", "finished", "merge").await;
    task(&release, "ship", "spike", "alpha", "cancelled", "develop").await;
    let h = harness()
        .database(release.upgrade().await)
        .scheduler()
        .await;
    until(&h, "ship", TaskStatus::Finished).await;
}

/// A goal with no orchestrator gives a step with no agent, so the user hears
/// of a failed subtask at once.
#[tokio::test]
async fn a_failed_subtask_with_no_orchestrator_needs_the_user() {
    let release = Release::new().await;
    release.repository("alpha", "main").await;
    goal(&release, "ship", "active", None).await;
    release.run("UPDATE goals SET orchestrated = 0").await;
    task(&release, "ship", "spike", "alpha", "failed", "develop").await;
    let h = harness().database(release.upgrade().await).await;
    let list: AttentionListDto = h.get("/v1/attention").await;
    let ids: Vec<&str> = list.items.iter().map(|item| item.id.as_str()).collect();
    assert_eq!(ids, ["recovery:unknown:task:spike"]);
}

/// The new task for a goal in planning starts with no approval, and no agent
/// of the old one does (goal-and-task-lifecycle, "Start of the new task for a
/// goal in planning").
#[tokio::test]
async fn the_new_task_starts_at_the_first_run() {
    let release = Release::new().await;
    let alpha = release.repository("alpha", "main").await;
    goal(&release, "ship", "planning", None).await;
    let h = harness()
        .database(release.upgrade().await)
        .scheduler()
        .await;
    let tasks = h.store.list_tasks(TaskFilter::default()).await.unwrap();
    let new = tasks.iter().find(|task| task.id != "ship").unwrap();
    assert_eq!(tasks.len(), 2);
    assert_eq!(
        h.store.task_workflow(&new.id).await.unwrap().as_deref(),
        Some("specification")
    );

    let specify = h.step_session(new, "specify").await;
    assert_eq!(read(&h, &new.id).await.step.as_deref(), Some("specify"));
    let tree = specify.worktree_path.as_deref().unwrap();
    assert_ne!(Path::new(tree), alpha);
    assert_eq!(sh(Path::new(tree), "git branch --show-current"), new.branch);

    assert_eq!(read(&h, "ship").await.status(), TaskStatus::Cancelled);
    for session in h.sessions_of("ship").await {
        assert!(h.prompts_to(&session).is_empty());
    }
}
