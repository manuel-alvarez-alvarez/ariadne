//! Upgrade a database past the release that made each goal a task: no table
//! and no column of a goal or of a plan document is left, and the work stays.

use std::path::Path;

use ariadne_core::{SessionStatus, TaskStatus};
use ariadne_store::{EventFilter, SessionFilter, Store};
use sqlx::SqlitePool;

/// The database of the release before the conversion, at migration 83, with
/// an active goal that has a plan document and one running task.
async fn release(path: &Path) {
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
                .filter(|m| m.version <= 83)
                .cloned()
                .collect(),
        ),
        ..sqlx::migrate::Migrator::DEFAULT
    };
    release.run(&pool).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO repositories (id, path, base_branch, created_at, updated_at)
         VALUES ('repo', '/src/repo', 'main', 'then', 'then');
         INSERT INTO goals (id, title, description, status, model, workflow, repository_id, created_at, updated_at)
         VALUES ('work', 'Ship it', 'Do it.', 'active', 'stub:big', 'develop-review-land', 'repo', 'then', 'then');
         INSERT INTO goal_steps (goal_id, ordinal, id, title, description, skills, ranks)
         VALUES ('work', 0, 'develop', 'Develop', '', '[\"coding\"]', '[]');
         INSERT INTO plan_document_revisions (goal_id, revision, author, text, problems, created_at)
         VALUES ('work', 1, 'orchestrator', 'Plan 1', '[]', 'then');
         INSERT INTO plan_approvals (goal_id, revision, tasks, notice, approved_at)
         VALUES ('work', 1, '[]', 'told', 'then');
         INSERT INTO tasks (id, goal_id, repo_id, title, description, status, step, branch, created_at, updated_at)
         VALUES ('item', 'work', 'repo', 'Item', 'd', 'in_progress', 'develop', 'b-item', 'then', 'then');
         INSERT INTO task_agents (id, task_id, step, ordinal, model)
         VALUES ('item-agent', 'item', 'develop', 0, 'stub:small');
         INSERT INTO agent_sessions (id, goal_id, task_id, seat, task_agent_id, status, created_at, model)
         VALUES ('talk', 'work', NULL, 'orchestrator', NULL, 'idle', 'then', 'stub:big'),
                ('build', 'work', 'item', 'agent', 'item-agent', 'running', 'then', 'stub:small');
         INSERT INTO agent_events (id, session_id, task_id, kind, payload, payload_codec, created_at)
         VALUES ('event', 'build', 'item', 'stop', '{}', 'none', '2026-12-01T10:00:00.000Z');",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;
}

#[tokio::test]
async fn the_goal_tables_are_gone_and_the_work_stays() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store.db");
    release(&path).await;
    // The second open is the one of a later start.
    Store::open(&path).await.unwrap().close().await;
    let store = Store::open(&path).await.unwrap();

    let pool = SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    let named: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM (
             SELECT name FROM sqlite_master
             UNION ALL
             SELECT t.name || '.' || c.name FROM sqlite_master t, pragma_table_info(t.name) c)
          WHERE name LIKE '%goal%' OR name LIKE '%plan_document%' OR name LIKE '%plan_approval%'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(named, Vec::<String>::new());
    let broken: Vec<(String,)> = sqlx::query_as("SELECT \"table\" FROM pragma_foreign_key_check")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(broken, []);
    pool.close().await;

    let parent = store.get_task("work").await.unwrap();
    assert_eq!(parent.title, "Ship it");
    assert_eq!(parent.status(), TaskStatus::InProgress);
    let subtasks = store.subtasks("work").await.unwrap();
    assert_eq!(subtasks.len(), 1);
    assert_eq!(subtasks[0].id, "item");
    assert_eq!(subtasks[0].step.as_deref(), Some("develop"));
    for (task, session, status) in [
        ("work", "talk", SessionStatus::Idle),
        ("item", "build", SessionStatus::Running),
    ] {
        let sessions = store
            .list_sessions(SessionFilter {
                task_id: Some(task.into()),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(sessions.len(), 1, "{task}");
        assert_eq!(
            (sessions[0].id.as_str(), sessions[0].status()),
            (session, status)
        );
    }
    let events = store.list_events(EventFilter::default()).await.unwrap();
    assert!(events.iter().any(|event| event.id == "event"));
}
