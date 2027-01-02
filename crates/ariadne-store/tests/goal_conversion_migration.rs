//! Upgrade a database that has goals: each goal is a task, and each task of a
//! goal is a subtask of that task.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use ariadne_core::{Actor, SessionStatus, TaskStatus, TaskWait};
use ariadne_store::{GoalStep, NewWorkflow, SessionFilter, Store, StoreError, Task, TaskFilter};
use sqlx::SqlitePool;

const GOALS: [&str; 4] = ["planning", "active", "completed", "cancelled"];
const TASKS: [&str; 6] = [
    "pending",
    "ready",
    "in_progress",
    "finished",
    "cancelled",
    "failed",
];
const PLAN_BUILD: &str = "workflow plan-build
  build[Build]
    skills: coding
    gate: committed
  land[Land]
    session: build
    gate: merged
";

/// The database of a release whose last migration is `version`.
async fn release(path: &Path, version: i64) -> SqlitePool {
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(path)
                .create_if_missing(true),
        )
        .await
        .unwrap();
    let all =
        sqlx::migrate::Migrator::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations"))
            .await
            .unwrap();
    let release = sqlx::migrate::Migrator {
        migrations: std::borrow::Cow::Owned(
            all.migrations
                .iter()
                .filter(|m| m.version <= version)
                .cloned()
                .collect(),
        ),
        ..sqlx::migrate::Migrator::DEFAULT
    };
    release.run(&pool).await.unwrap();
    pool
}

async fn run(pool: &SqlitePool, sql: &str) {
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_string()))
        .execute(pool)
        .await
        .unwrap();
}

/// A session with an event and usage. The event holds an attachment, as the
/// console input of the user does.
async fn session(pool: &SqlitePool, id: &str, goal: Option<&str>, task: Option<&str>) {
    let quoted = |value: Option<&str>| value.map_or("NULL".into(), |value| format!("'{value}'"));
    let agent = task.map(|task| format!("{task}-agent"));
    let seat = if task.is_some() {
        "agent"
    } else {
        "orchestrator"
    };
    run(
        pool,
        &format!(
            "INSERT INTO agent_sessions
                 (id, goal_id, task_id, seat, task_agent_id, internal_session_id, status, created_at, model)
             VALUES ('{id}', {}, {}, '{seat}', {}, 'acp-{id}', 'running', '2026-12-01T10:00:00.000Z', 'stub:big');
             INSERT INTO agent_events (id, session_id, task_id, kind, payload, payload_codec, created_at)
             VALUES ('{id}-event', '{id}', {}, 'user_prompt_submit',
                     '{{\"prompt\":\"{id}\",\"attachments\":[{{\"type\":\"image\",\"data\":\"aGk=\"}}]}}',
                     'none', '2026-12-01T10:00:01.000Z');
             INSERT INTO session_usage
                 (session_id, source, input_tokens, cached_input_tokens, output_tokens, updated_at)
             VALUES ('{id}', 'live', 100, 10, 7, '2026-12-01T10:00:01.000Z');",
            quoted(goal),
            quoted(task),
            quoted(agent.as_deref()),
            quoted(task),
        ),
    )
    .await;
}

/// The database of the present release, with a goal in each status that has a
/// task in each status, and work that has no goal.
async fn present_release(dir: &Path) -> PathBuf {
    let path = dir.join("store.db");
    let pool = release(&path, 75).await;
    run(
        &pool,
        "INSERT OR IGNORE INTO workflows (name, document, builtin, created_at, updated_at)
         VALUES ('develop-review-merge', NULL, 1, 'then', 'then'),
                ('develop-review-pr', NULL, 1, 'then', 'then');
         INSERT INTO repositories (id, path, base_branch, default_workflow, created_at, updated_at)
         VALUES ('alpha', '/src/alpha', 'main', 'develop-review-merge', 'then', 'then'),
                ('beta', '/src/beta', 'trunk', 'develop-review-merge', 'then', 'then');",
    )
    .await;
    for (at, goal) in GOALS.iter().enumerate() {
        run(
            &pool,
            &format!(
                "INSERT INTO goals (id, title, description, status, model, effort, workflow, issue_url,
                                    title_source, repository_id, base_branch, created_at, updated_at)
                 VALUES ('{goal}', 'Goal {goal}', 'Do {goal}.', '{goal}', 'stub:big', 'high',
                         'develop-review-merge', 'https://forge.test/{at}', 'daemon', 'alpha',
                         'feature/search', '2026-12-01T09:0{at}:00.000Z', '2026-12-01T12:00:00.000Z');
                 INSERT INTO goal_steps (goal_id, ordinal, id, title, description, skills, ranks, gate, session)
                 VALUES ('{goal}', 0, 'develop', 'Develop', 'Build it.', '[\"coding\"]', '[\"fast\"]', 'committed', NULL),
                        ('{goal}', 1, 'review', 'Review', '', '[\"code-review\"]', '[]', NULL, NULL),
                        ('{goal}', 2, 'merge', 'Merge', '', '[\"merge\"]', '[]', 'merged', 'develop');"
            ),
        )
        .await;
        session(&pool, &format!("{goal}-talk"), Some(goal), None).await;
        for (nth, status) in TASKS.iter().enumerate() {
            let id = format!("{goal}-{status}");
            let step = match *status {
                "pending" | "ready" => "NULL",
                "finished" => "'merge'",
                _ => "'review'",
            };
            run(
                &pool,
                &format!(
                    "INSERT INTO tasks (id, goal_id, repo_id, title, description, status, step, branch,
                                        worktree_path, created_at, updated_at)
                     VALUES ('{id}', '{goal}', 'alpha', 'Task {id}', 'd', '{status}', {step}, 'b-{id}',
                             '/trees/{id}', '2026-12-01T10:0{nth}:00.000Z', '2026-12-01T11:00:00.000Z');
                     INSERT INTO task_agents (id, task_id, step, ordinal, model, effort, brief)
                     VALUES ('{id}-agent', '{id}', 'develop', 0, 'stub:small', NULL, 'Brief of {id}');
                     INSERT INTO task_agent_skills (agent_id, skill_name, ordinal)
                     VALUES ('{id}-agent', 'coding', 0);
                     INSERT INTO task_transitions (id, task_id, from_status, to_status, actor, created_at)
                     VALUES ('01a-{id}', '{id}', 'pending', '{status}', 'daemon', '2026-12-01T11:00:00.000Z');"
                ),
            )
            .await;
            session(&pool, &format!("{id}-work"), Some(goal), Some(&id)).await;
        }
        run(
            &pool,
            &format!(
                "INSERT INTO task_dependencies (task_id, depends_on_task_id)
                 VALUES ('{goal}-pending', '{goal}-in_progress')"
            ),
        )
        .await;
    }
    run(
        &pool,
        "INSERT INTO plan_document_revisions (goal_id, revision, author, text, problems, created_at)
         VALUES ('planning', 1, 'orchestrator', 'Plan P1', '[]', 'then'),
                ('planning', 2, 'user', 'Plan P2', '[]', 'then'),
                ('active', 1, 'orchestrator', 'Plan A1', '[]', 'then'),
                ('active', 2, 'orchestrator', 'Plan A2', '[]', 'then'),
                ('active', 3, 'user', 'Plan A3', '[]', 'then'),
                ('cancelled', 1, 'orchestrator', 'Plan C1', '[]', 'then'),
                ('cancelled', 2, 'orchestrator', 'Plan C2', '[]', 'then');
         INSERT INTO plan_approvals (goal_id, revision, tasks, notice, approved_at)
         VALUES ('active', 2, '[]', 'told', 'then');
         UPDATE goals SET orchestrator_answered_failed_task_ids = '[[\"active-failed\",\"01a-active-failed\"]]',
                          orchestrator_given_up_at = '2026-12-01T12:00:00.000Z'
          WHERE id = 'active';
         UPDATE tasks SET repo_id = 'beta' WHERE id = 'active-ready';
         INSERT INTO tasks (id, goal_id, repo_id, title, description, status, step, branch, worktree_path, created_at, updated_at)
         VALUES ('own', NULL, 'alpha', 'Own', 'd', 'in_progress', 'review', 'b-own', '/trees/own', '2026-12-01T10:00:00.000Z', 'then'),
                ('bare', NULL, 'alpha', 'Bare', 'd', 'in_progress', NULL, 'b-bare', NULL, '2026-12-01T10:00:00.000Z', 'then'),
                ('asked', NULL, 'alpha', 'Review 7', 'd', 'in_progress', 'review', 'b-asked', NULL, '2026-12-01T10:00:00.000Z', 'then');
         INSERT INTO task_workflows (task_id, workflow) VALUES ('own', 'mine'), ('asked', 'pr-review');
         INSERT INTO task_pull_requests (task_id, operation, repository_id, number, url)
         VALUES ('asked', 'review', 'alpha', 7, 'https://forge.test/pull/7');
         INSERT INTO remote_task_steps (task_id, ordinal, id, title, description, skills, ranks, gate)
         VALUES ('own', 0, 'build', 'Build', 'd', '[\"coding\"]', '[]', 'committed'),
                ('own', 1, 'review', 'Review', '', '[]', '[]', NULL),
                ('asked', 0, 'review', 'Review', '', '[\"pr-reviewer\"]', '[]', 'merged');
         INSERT INTO task_agents (id, task_id, step, ordinal, model)
         VALUES ('own-agent', 'own', 'build', 0, 'stub:small');",
    )
    .await;
    session(&pool, "own-work", None, Some("own")).await;
    pool.close().await;
    path
}

async fn rows(path: &Path, sql: &str) -> Vec<String> {
    let pool = SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    let rows = sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_string()))
        .fetch_all(&pool)
        .await
        .unwrap();
    pool.close().await;
    rows
}

async fn upgraded(path: &Path) -> Store {
    Store::open(path).await.unwrap()
}

fn ids(steps: &[GoalStep]) -> Vec<&str> {
    steps.iter().map(|step| step.id.as_str()).collect()
}

/// The reason of the last transition of task `id`.
async fn last_reason(store: &Store, id: &str) -> String {
    let transitions = store.list_task_transitions(id).await.unwrap();
    let last = transitions.last().expect("the task has a history");
    assert_eq!(last.to_status, store.get_task(id).await.unwrap().status);
    last.reason.clone().unwrap_or_default()
}

/// The one task that the upgrade made for the goal in planning.
async fn replacement(store: &Store) -> Task {
    let mut made: Vec<Task> = store
        .list_tasks(TaskFilter::default())
        .await
        .unwrap()
        .into_iter()
        .filter(|task| task.title == "Goal planning" && task.id != "planning")
        .collect();
    assert_eq!(made.len(), 1, "one new task for the goal in planning");
    made.remove(0)
}

#[tokio::test]
async fn a_goal_becomes_a_task_with_its_id() {
    let dir = tempfile::tempdir().unwrap();
    let store = upgraded(&present_release(dir.path()).await).await;

    assert!(store.list_goals(&[]).await.unwrap().is_empty());
    for (goal, status, wait, description) in [
        (
            "active",
            TaskStatus::InProgress,
            Some(TaskWait::Subtasks),
            "Do active.\n\nPlan A2",
        ),
        ("completed", TaskStatus::Finished, None, "Do completed."),
        (
            "cancelled",
            TaskStatus::Cancelled,
            None,
            "Do cancelled.\n\nPlan C2",
        ),
    ] {
        let task = store.get_task(goal).await.unwrap();
        assert_eq!(task.title, format!("Goal {goal}"));
        assert_eq!(task.title_source.as_deref(), Some("daemon"));
        assert_eq!(task.description, description);
        assert_eq!((task.status(), task.wait()), (status, wait), "{goal}");
        assert_eq!(
            (task.parent_id.as_ref(), task.goal_id.as_ref()),
            (None, None)
        );
        assert_eq!(task.repo_id, "alpha");
        assert_eq!(task.base_branch.as_deref(), Some("feature/search"));
        assert_eq!(
            (task.branch.as_str(), task.worktree_path.as_ref()),
            ("", None)
        );
        assert!(task.issue_url.is_some());
        assert!(!last_reason(&store, goal).await.is_empty());

        assert_eq!(
            store.task_workflow(goal).await.unwrap().as_deref(),
            Some("plan-build")
        );
        let steps = store.task_steps(&task).await.unwrap();
        assert_eq!(ids(&steps), ["plan"]);
        assert_eq!(steps[0].title, "Plan");
        assert_eq!(task.step.as_deref(), Some("plan"));
        let subflow = steps[0].subflow.as_ref().expect("the step fans out");
        assert_eq!(ids(subflow), ["develop", "review", "merge"]);
        assert_eq!(subflow[2].session.as_deref(), Some("develop"));

        // The orchestrator is the agent of the step, in its own session.
        let agents = store.list_task_agents(goal).await.unwrap();
        let [agent] = &agents[..] else {
            panic!("{goal} has the one agent: {agents:?}")
        };
        assert_eq!(
            (
                agent.step.as_str(),
                agent.model.as_str(),
                agent.effort.as_deref()
            ),
            ("plan", "stub:big", Some("high"))
        );
        let sessions = store
            .list_sessions(SessionFilter {
                task_id: Some(goal.into()),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].id, format!("{goal}-talk"));
        assert_eq!(sessions[0].task_agent_id.as_ref(), Some(&agent.id));
        assert_eq!(sessions[0].goal_id, None);
        assert_eq!(
            sessions[0].status() == SessionStatus::Running,
            status == TaskStatus::InProgress,
            "no agent of an ended task runs"
        );
    }
    // What the orchestrator was told, it is not told again.
    let active = store.get_task("active").await.unwrap();
    assert!(
        store
            .untold_subtask_failures(&active)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        store
            .task_orchestrator_given_up("active")
            .await
            .unwrap()
            .is_some()
    );
}

#[tokio::test]
async fn a_goal_with_no_orchestrator_has_a_step_with_no_agent() {
    let dir = tempfile::tempdir().unwrap();
    let path = present_release(dir.path()).await;
    let pool = SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    run(
        &pool,
        "DELETE FROM agent_sessions WHERE id = 'active-talk';
                UPDATE goals SET orchestrated = 0, origin_goal_id = 'far-goal' WHERE id = 'active'",
    )
    .await;
    pool.close().await;
    let store = upgraded(&path).await;
    let task = store.get_task("active").await.unwrap();
    assert!(task.waits_for_subtasks());
    assert!(store.list_task_agents("active").await.unwrap().is_empty());
    assert_eq!(ids(&store.task_steps(&task).await.unwrap()), ["plan"]);
}

#[tokio::test]
async fn each_task_becomes_a_subtask() {
    let dir = tempfile::tempdir().unwrap();
    let store = upgraded(&present_release(dir.path()).await).await;

    for goal in ["active", "completed", "cancelled"] {
        let subtasks = store.subtasks(goal).await.unwrap();
        let in_order: Vec<String> = TASKS
            .iter()
            .map(|status| format!("{goal}-{status}"))
            .collect();
        assert_eq!(
            subtasks
                .iter()
                .map(|task| task.id.clone())
                .collect::<Vec<_>>(),
            in_order
        );
        for (ordinal, (task, was)) in subtasks.iter().zip(TASKS).enumerate() {
            let id = &task.id;
            // The tasks that a cancelled goal left open end with it.
            let open = matches!(was, "pending" | "ready" | "in_progress");
            let status = if goal == "cancelled" && open {
                "cancelled"
            } else {
                was
            };
            assert_eq!(task.status, status, "{id}");
            assert_eq!(task.parent_step.as_deref(), Some("plan"));
            assert_eq!(task.subtask_ordinal, Some(ordinal as i64));
            assert_eq!(task.goal_id, None);
            assert_eq!(task.branch, format!("b-{id}"));
            assert_eq!(task.worktree_path, Some(format!("/trees/{id}")));
            assert_eq!(
                store.task_workflow(id).await.unwrap().as_deref(),
                Some("develop-review-merge")
            );
            let steps = store.task_steps(task).await.unwrap();
            assert_eq!(ids(&steps), ["develop", "review", "merge"]);
            let agents = store.list_task_agents(id).await.unwrap();
            assert_eq!(agents.len(), 1);
            assert_eq!(agents[0].brief, Some(format!("Brief of {id}")));
            let sessions = store
                .list_sessions(SessionFilter {
                    task_id: Some(id.clone()),
                    ..Default::default()
                })
                .await
                .unwrap();
            assert_eq!(sessions.len(), 1);
            assert_eq!(sessions[0].task_agent_id.as_ref(), Some(&agents[0].id));
            assert_eq!(sessions[0].goal_id, None);
        }
        assert_eq!(
            store
                .list_task_dependencies(&format!("{goal}-pending"))
                .await
                .unwrap(),
            [format!("{goal}-in_progress")]
        );
    }
    let reviewed = store.get_task("active-in_progress").await.unwrap();
    assert_eq!(reviewed.step.as_deref(), Some("review"));
    assert_eq!(
        store.task_base_branch(&reviewed).await.unwrap(),
        "feature/search"
    );
}

#[tokio::test]
async fn a_subtask_keeps_its_own_repository() {
    let dir = tempfile::tempdir().unwrap();
    let path = present_release(dir.path()).await;
    let pool = SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    run(&pool, "UPDATE goals SET base_branch = NULL").await;
    pool.close().await;
    let store = upgraded(&path).await;

    let in_beta = store.get_task("active-ready").await.unwrap();
    assert_eq!(in_beta.repo_id, "beta");
    assert_eq!(store.task_base_branch(&in_beta).await.unwrap(), "trunk");
    let in_alpha = store.get_task("active-pending").await.unwrap();
    assert_eq!(store.task_base_branch(&in_alpha).await.unwrap(), "main");
}

#[tokio::test]
async fn a_goal_in_planning_becomes_a_new_task() {
    let dir = tempfile::tempdir().unwrap();
    let store = upgraded(&present_release(dir.path()).await).await;

    let new = replacement(&store).await;
    let old = store.get_task("planning").await.unwrap();
    assert_eq!(old.status(), TaskStatus::Cancelled);
    let sessions = store
        .list_sessions(SessionFilter {
            task_id: Some("planning".into()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].status(), SessionStatus::Exited);

    for id in [
        "planning",
        "planning-pending",
        "planning-ready",
        "planning-in_progress",
        "planning-failed",
    ] {
        assert_eq!(
            store.get_task(id).await.unwrap().status(),
            TaskStatus::Cancelled,
            "{id}"
        );
        let reason = last_reason(&store, id).await;
        assert!(
            reason.contains("upgrade") && reason.contains(&new.id),
            "{id}: {reason}"
        );
    }

    assert_eq!(new.status(), TaskStatus::Ready);
    assert_eq!((new.parent_id.as_ref(), new.goal_id.as_ref()), (None, None));
    assert_eq!(new.description, "Do planning.\n\nPlan P2");
    assert_eq!(new.repo_id, "alpha");
    assert_eq!(new.base_branch.as_deref(), Some("feature/search"));
    assert_eq!(new.issue_url, old.issue_url);
    assert!(!new.branch.is_empty());
    assert_eq!(
        store.task_workflow(&new.id).await.unwrap().as_deref(),
        Some("specification")
    );
    let steps = store.task_steps(&new).await.unwrap();
    assert_eq!(
        ids(&steps),
        ["specify", "review-spec", "plan", "validate", "land"]
    );

    let mut staffed = Vec::new();
    for agent in store.list_task_agents(&new.id).await.unwrap() {
        assert_eq!(
            (
                agent.model.as_str(),
                agent.effort.as_deref(),
                agent.brief.as_ref()
            ),
            ("stub:big", Some("high"), None)
        );
        let skills: Vec<String> = store
            .agent_skills(&agent.id)
            .await
            .unwrap()
            .into_iter()
            .map(|skill| skill.name)
            .collect();
        staffed.push((agent.step, skills.join(" ")));
    }
    let staffed: Vec<(&str, &str)> = staffed
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    assert_eq!(
        staffed,
        [
            ("specify", "spec-writing merge openspec"),
            ("review-spec", "spec-review openspec"),
            ("plan", "orchestration openspec"),
            ("validate", "validation openspec"),
        ]
    );
    assert!(
        store
            .list_sessions(SessionFilter {
                task_id: Some(new.id.clone()),
                ..Default::default()
            })
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn the_new_task_runs_on_the_document_of_the_user() {
    let dir = tempfile::tempdir().unwrap();
    let path = present_release(dir.path()).await;
    let pool = SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    run(&pool, "INSERT OR IGNORE INTO workflows (name, document, builtin, created_at, updated_at)
                VALUES ('specification', 'workflow specification\n  write[Write]\n    skills: coding\n  check[Check]\n    skills: code-review\n', 0, 'then', 'then')").await;
    pool.close().await;
    let store = upgraded(&path).await;
    let new = replacement(&store).await;
    assert_eq!(
        ids(&store.task_steps(&new).await.unwrap()),
        ["write", "check"]
    );
    let agents = store.list_task_agents(&new.id).await.unwrap();
    assert_eq!(
        agents
            .iter()
            .map(|agent| agent.step.as_str())
            .collect::<Vec<_>>(),
        ["write", "check"]
    );
    assert!(agents.iter().all(|agent| agent.model == "stub:big"));
}

/// A document that no task can run on holds no upgrade up: the open after its
/// repair makes the task, under the id that the cancelled one names.
#[tokio::test]
async fn a_broken_document_of_the_user_delays_the_new_task() {
    let dir = tempfile::tempdir().unwrap();
    let path = present_release(dir.path()).await;
    let pool = SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    run(
        &pool,
        "INSERT OR IGNORE INTO workflows (name, document, builtin, created_at, updated_at)
                VALUES ('specification', 'nothing that parses', 0, 'then', 'then')",
    )
    .await;
    pool.close().await;
    let store = upgraded(&path).await;
    let reason = last_reason(&store, "planning").await;
    store.reset_workflow("specification").await.unwrap();
    store.close().await;
    let store = upgraded(&path).await;
    assert!(reason.contains(&replacement(&store).await.id));
}

#[tokio::test]
async fn a_finished_task_of_it_stays_finished() {
    let dir = tempfile::tempdir().unwrap();
    let store = upgraded(&present_release(dir.path()).await).await;
    for (id, status) in [
        ("planning-finished", TaskStatus::Finished),
        ("planning-cancelled", TaskStatus::Cancelled),
    ] {
        let task = store.get_task(id).await.unwrap();
        assert_eq!(task.status(), status);
        assert_eq!(task.parent_id.as_deref(), Some("planning"));
        assert_eq!(store.list_task_transitions(id).await.unwrap().len(), 1);
    }
}

#[tokio::test]
async fn a_standalone_task_does_not_change() {
    let dir = tempfile::tempdir().unwrap();
    let path = present_release(dir.path()).await;
    let store = upgraded(&path).await;
    for (id, step, workflow) in [
        ("own", Some("review"), Some("mine")),
        ("bare", None, None),
        ("asked", Some("review"), Some("pr-review")),
    ] {
        let task = store.get_task(id).await.unwrap();
        assert_eq!(task.status(), TaskStatus::InProgress);
        assert_eq!(
            (task.parent_id.as_ref(), task.subtask_ordinal),
            (None, None)
        );
        assert_eq!(task.step.as_deref(), step);
        assert_eq!(task.branch, format!("b-{id}"));
        assert_eq!(task.updated_at, "then");
        assert_eq!(store.task_workflow(id).await.unwrap().as_deref(), workflow);
    }
    let own = store.get_task("own").await.unwrap();
    assert_eq!(
        ids(&store.task_steps(&own).await.unwrap()),
        ["build", "review"]
    );
    let bare = store.get_task("bare").await.unwrap();
    assert!(store.task_has_no_workflow(&bare).await.unwrap());
    store.close().await;
    assert_eq!(
        rows(
            &path,
            "SELECT task_id || ' ' || operation FROM task_pull_requests WHERE open = 1"
        )
        .await,
        ["asked review"]
    );
}

#[tokio::test]
async fn a_user_workflow_under_the_reserved_name_is_renamed() {
    for (taken, name) in [(false, "plan-build-2"), (true, "plan-build-3")] {
        let dir = tempfile::tempdir().unwrap();
        let path = present_release(dir.path()).await;
        let pool = SqlitePool::connect(&format!("sqlite://{}", path.display()))
            .await
            .unwrap();
        for stored in ["plan-build", "plan-build-2"]
            .iter()
            .take(1 + usize::from(taken))
        {
            sqlx::query("INSERT INTO workflows (name, document, builtin, created_at, updated_at) VALUES (?, ?, 0, 'then', 'then')")
                .bind(stored)
                .bind(PLAN_BUILD.replace("workflow plan-build", &format!("workflow {stored}")))
                .execute(&pool)
                .await
                .unwrap();
        }
        run(
            &pool,
            "UPDATE repositories SET default_workflow = 'plan-build' WHERE id = 'beta';
                    UPDATE goals SET workflow = 'plan-build' WHERE id = 'completed';
                    UPDATE task_workflows SET workflow = 'plan-build' WHERE task_id = 'own'",
        )
        .await;
        pool.close().await;

        let store = upgraded(&path).await;
        assert!(matches!(
            store.get_workflow("plan-build").await,
            Err(StoreError::NotFound { .. })
        ));
        let moved = store.get_workflow(name).await.unwrap().parsed().unwrap();
        assert_eq!(moved.name, name);
        assert_eq!(moved.steps.len(), 2);
        if taken {
            let kept = store.get_workflow("plan-build-2").await.unwrap();
            assert_eq!(kept.parsed().unwrap().name, "plan-build-2");
        }
        assert_eq!(
            store.get_repository("beta").await.unwrap().default_workflow,
            name
        );
        for task in ["own", "completed-finished"] {
            assert_eq!(
                store.task_workflow(task).await.unwrap().as_deref(),
                Some(name)
            );
        }
        // A task from a goal has the reserved name all the same.
        assert_eq!(
            store.task_workflow("completed").await.unwrap().as_deref(),
            Some("plan-build")
        );
        let refused = store
            .create_workflow(NewWorkflow {
                name: "plan-build".into(),
                document: "name: plan-build\nsteps:\n  - id: build\n    skills: [coding]\n".into(),
            })
            .await
            .unwrap_err();
        assert!(refused.to_string().contains("reserved"), "{refused}");
    }
}

#[tokio::test]
async fn no_row_of_work_is_lost() {
    let dir = tempfile::tempdir().unwrap();
    let path = present_release(dir.path()).await;
    // Each row that is work of the user, and what it says.
    const KEPT: [&str; 6] = [
        "SELECT id || title FROM tasks",
        "SELECT id || model || internal_session_id || created_at FROM agent_sessions",
        "SELECT id || session_id || kind || payload || created_at FROM agent_events",
        "SELECT session_id || source || input_tokens || ' ' || cached_input_tokens || ' ' || output_tokens FROM session_usage",
        "SELECT a.id || a.task_id || a.step || a.model || a.brief || s.skill_name
           FROM task_agents a JOIN task_agent_skills s ON s.agent_id = a.id WHERE a.brief IS NOT NULL",
        "SELECT task_id || ' ' || depends_on_task_id FROM task_dependencies",
    ];
    let mut before = Vec::new();
    for sql in KEPT {
        before.push(rows(&path, sql).await.into_iter().collect::<BTreeSet<_>>());
    }
    let goals = rows(&path, "SELECT id || title FROM goals").await;
    assert_eq!((before[0].len(), before[1].len(), goals.len()), (27, 29, 4));
    let transitions = rows(&path, "SELECT id FROM task_transitions").await;

    let store = upgraded(&path).await;
    let new = replacement(&store).await;
    store.close().await;

    before[0].extend(goals);
    before[0].insert(format!("{}{}", new.id, new.title));
    for (sql, before) in KEPT.iter().zip(before) {
        let after: BTreeSet<String> = rows(&path, sql).await.into_iter().collect();
        assert_eq!(after, before, "{sql}");
    }
    let after: BTreeSet<String> = rows(&path, "SELECT id FROM task_transitions")
        .await
        .into_iter()
        .collect();
    assert!(transitions.iter().all(|id| after.contains(id)));
    // Each row of work names its task.
    assert_eq!(
        rows(
            &path,
            "SELECT session_id FROM agent_events WHERE task_id IS NULL
             UNION SELECT id FROM agent_sessions WHERE task_id IS NULL OR goal_id IS NOT NULL
             UNION SELECT goal_id FROM plan_document_revisions UNION SELECT goal_id FROM goal_steps"
        )
        .await,
        Vec::<String>::new()
    );
    assert_eq!(
        rows(
            &path,
            "SELECT task_id FROM agent_events WHERE session_id = 'active-talk'"
        )
        .await,
        ["active"]
    );
}

/// A far task of the worker draft protocol, and a legacy one that no host has
/// yet.
async fn with_far_tasks(dir: &Path) -> PathBuf {
    let path = present_release(dir).await;
    let pool = SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    run(
        &pool,
        "INSERT INTO source_task_references (id, goal_id, repo_id, host, worker_id, cache, created_at, updated_at)
         VALUES ('far', 'active', 'alpha', 'box', 'box-id',
                 '{\"title\":\"Far\",\"description\":\"d\",\"status\":\"in_progress\",\"step\":\"review\",\"branch\":\"b-far\",\"goal_id\":\"active\",\"usage\":{\"total\":{\"input_tokens\":1000,\"output_tokens\":5}}}',
                 '2026-12-01T10:30:00.000Z', 'then');
         INSERT INTO tasks (id, goal_id, repo_id, title, description, status, branch, host, created_at, updated_at)
         VALUES ('unsent', 'active', 'alpha', 'Unsent', 'The ticket', 'pending', 'b-unsent', 'box', '2026-12-01T10:40:00.000Z', 'then');
         INSERT INTO task_agents (id, task_id, step, ordinal, model) VALUES ('unsent-agent', 'unsent', 'develop', 0, 'stub:small');
         INSERT INTO task_dependencies (task_id, depends_on_task_id) VALUES ('unsent', 'far'), ('far', 'active-finished');",
    )
    .await;
    pool.close().await;
    path
}

#[tokio::test]
async fn a_far_task_becomes_a_far_subtask() {
    let dir = tempfile::tempdir().unwrap();
    let store = upgraded(&with_far_tasks(dir.path()).await).await;
    let far = store.get_task("far").await.unwrap();
    assert_eq!(far.parent_id.as_deref(), Some("active"));
    assert_eq!(far.parent_step.as_deref(), Some("plan"));
    assert_eq!(far.goal_id, None);
    assert_eq!(
        (far.status(), far.step.as_deref()),
        (TaskStatus::InProgress, Some("review"))
    );
    assert_eq!(far.host.as_deref(), Some("box"));
    assert_eq!(
        store.list_task_dependencies("far").await.unwrap(),
        ["active-finished"]
    );
    let subtasks = store.subtasks("active").await.unwrap();
    assert!(subtasks.iter().any(|task| task.id == "far"));
    assert!(
        store
            .tree_task_ids("active")
            .await
            .unwrap()
            .contains(&"far".to_string())
    );
    assert_eq!(store.top_task_id("far").await.unwrap(), "active");
}

/// The worker of a far task holds the id of the goal, and is not upgraded with
/// its source: each report that names that goal still arrives.
#[tokio::test]
async fn the_next_report_of_a_far_subtask_arrives() {
    let dir = tempfile::tempdir().unwrap();
    let store = upgraded(&with_far_tasks(dir.path()).await).await;
    let source = store.daemon_id().await.unwrap();
    let report = |goal: &str| {
        serde_json::json!({
            "id": "far", "title": "Far", "description": "d", "status": "finished",
            "step": "merge", "branch": "b-far", "goal_id": goal, "updated_at": "2026-12-02",
            "execution_context": {"execution_owner": "box-id", "source_daemon_id": source},
        })
    };
    assert!(
        store
            .cache_source_task("far", "box-id", &report("another"), true)
            .await
            .is_err()
    );
    store
        .cache_source_task("far", "box-id", &report("active"), true)
        .await
        .unwrap();
    // Its parent has no branch, so no squash is due there.
    assert_eq!(
        store.get_task("far").await.unwrap().status(),
        TaskStatus::Finished
    );
}

#[tokio::test]
async fn a_far_failure_that_was_told_is_not_told_again() {
    for told in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let path = with_far_tasks(dir.path()).await;
        let pool = SqlitePool::connect(&format!("sqlite://{}", path.display()))
            .await
            .unwrap();
        run(
            &pool,
            "UPDATE source_task_references
                SET progress_id = 'p1', progress_at = 'then', cache = json_set(cache, '$.status', 'failed') WHERE id = 'far'",
        )
        .await;
        if told {
            run(
                &pool,
                "UPDATE goals SET orchestrator_answered_failed_task_ids =
                     '[[\"active-failed\",\"01a-active-failed\"],[\"far\",\"p1\"]]' WHERE id = 'active'",
            )
            .await;
        }
        pool.close().await;
        let store = upgraded(&path).await;
        let active = store.get_task("active").await.unwrap();
        let untold = store.untold_subtask_failures(&active).await.unwrap();
        let untold: Vec<&str> = untold.iter().map(|f| f.subtask.id.as_str()).collect();
        assert_eq!(untold, if told { vec![] } else { vec!["far"] });
        // The attention list knows the failure by the report that said it.
        let (failure, _) = store
            .latest_transition_to_with_time("far", TaskStatus::Failed)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            store.subtask_failure_told("far", &failure).await.unwrap(),
            told
        );
    }
}

/// The parent counts, cancels and deletes a far subtask as each other one.
#[tokio::test]
async fn a_tree_from_a_goal_holds_its_far_subtasks() {
    let dir = tempfile::tempdir().unwrap();
    let store = upgraded(&with_far_tasks(dir.path()).await).await;
    let active = store.get_task("active").await.unwrap();
    let parts = store
        .task_list_parts(std::slice::from_ref(&active))
        .await
        .unwrap();
    let count = &parts.subtasks["active"][0];
    assert_eq!((count.all, count.done, count.failed), (8, 2, 1));
    // The orchestrator and six local agents spent 100 each.
    assert_eq!(parts.tree_usage["active"].input_tokens, 7 * 100 + 1000);

    store
        .transition_task("active", TaskStatus::Cancelled, Actor::User, None, None)
        .await
        .unwrap();
    let far = store.source_task_reference("far").await.unwrap().unwrap();
    assert_eq!(far.cancel_requested, 1);
    assert_eq!(
        store.get_task("unsent").await.unwrap().status(),
        TaskStatus::Cancelled
    );
    // Its worker has still to end it.
    assert!(matches!(
        store.delete_task("active").await,
        Err(StoreError::Conflict(_))
    ));
}

#[tokio::test]
async fn an_unsent_linked_task_becomes_a_subtask() {
    let dir = tempfile::tempdir().unwrap();
    let store = upgraded(&with_far_tasks(dir.path()).await).await;
    let unsent = store.get_task("unsent").await.unwrap();
    assert_eq!(unsent.parent_id.as_deref(), Some("active"));
    assert_eq!(unsent.parent_step.as_deref(), Some("plan"));
    assert_eq!(unsent.subtask_ordinal, Some(7));
    assert_eq!(unsent.status(), TaskStatus::Pending);
    assert_eq!(unsent.host.as_deref(), Some("box"));
    assert_eq!((unsent.far_goal_id, unsent.far_task_id), (None, None));
    assert_eq!(unsent.description, "The ticket");
    assert_eq!(
        store.list_task_dependencies("unsent").await.unwrap(),
        ["far"]
    );
    assert_eq!(
        store.list_task_agents("unsent").await.unwrap()[0].id,
        "unsent-agent"
    );
}

/// The database of the first release, whose goal names its repository in a
/// table of its own.
async fn first_release(dir: &Path) -> PathBuf {
    let path = dir.join("store.db");
    let pool = release(&path, 1).await;
    run(
        &pool,
        "INSERT OR IGNORE INTO workflows (name, document, builtin, created_at, updated_at)
         VALUES ('develop-review-merge', NULL, 1, 'then', 'then');
         INSERT INTO repositories (id, path, base_branch, default_workflow, created_at, updated_at)
         VALUES ('alpha', '/src/alpha', 'main', 'develop-review-merge', 'then', 'then');
         INSERT INTO goals (id, title, description, status, model, workflow, created_at, updated_at)
         VALUES ('old', 'Old', 'd', 'active', 'stub:big', 'develop-review-merge', 'then', 'then');
         INSERT INTO goal_repositories (goal_id, repository_id) VALUES ('old', 'alpha');
         INSERT INTO goal_steps (goal_id, ordinal, id, title, description, skills, ranks)
         VALUES ('old', 0, 'develop', 'Develop', 'd', '[\"coding\"]', '[]');
         INSERT INTO tasks (id, goal_id, repo_id, title, description, status, branch, created_at, updated_at)
         VALUES ('old-task', 'old', 'alpha', 'Old task', 'd', 'pending', 'b', 'then', 'then');",
    )
    .await;
    pool.close().await;
    path
}

#[tokio::test]
async fn the_first_release_upgrades_too() {
    let dir = tempfile::tempdir().unwrap();
    let store = upgraded(&first_release(dir.path()).await).await;
    assert!(store.get_task("old").await.unwrap().waits_for_subtasks());
    let task = store.get_task("old-task").await.unwrap();
    assert_eq!(task.parent_id.as_deref(), Some("old"));
    assert_eq!(ids(&store.task_steps(&task).await.unwrap()), ["develop"]);
}

#[tokio::test]
async fn a_second_open_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = with_far_tasks(dir.path()).await;
    let tables = rows(
        &path,
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name LIKE '%task%'
         UNION SELECT 'agent_sessions' UNION SELECT 'agent_events' UNION SELECT 'goals'",
    )
    .await;
    let mut opens = Vec::new();
    for _ in 0..2 {
        upgraded(&path).await.close().await;
        let mut dump = Vec::new();
        for table in &tables {
            let columns = rows(
                &path,
                &format!("SELECT group_concat('quote(' || name || ')', '||') FROM pragma_table_info('{table}')"),
            )
            .await;
            dump.push((
                table.clone(),
                rows(
                    &path,
                    &format!("SELECT {} FROM {table} ORDER BY 1", columns[0]),
                )
                .await,
            ));
        }
        opens.push(dump);
    }
    assert!(
        opens[0]
            .iter()
            .any(|(table, rows)| table == "tasks" && !rows.is_empty())
    );
    assert_eq!(opens[0], opens[1]);
}
