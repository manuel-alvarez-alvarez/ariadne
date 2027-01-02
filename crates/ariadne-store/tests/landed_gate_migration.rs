//! Upgrade a database that names the workflows `develop-review-merge` and
//! `develop-review-pr`, which Ariadne no longer ships.

use ariadne_core::workflow::StepGate;
use ariadne_core::{Actor, Landing, TaskStatus};
use ariadne_store::{Store, StoreError};

const EDITED: &str = "workflow develop-review-pr

  build[Build]
    skills: coding
  pr[Keep the request]
    session: build
    gate: request-merged
";

/// A database of the release before the landing of a repository. Its two
/// shipped workflows have no document of the user, but for `edited`.
async fn before_the_landing(dir: &std::path::Path, edited: Option<&str>) -> std::path::PathBuf {
    let path = dir.join("store.db");
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(&path)
                .create_if_missing(true),
        )
        .await
        .unwrap();
    let all = sqlx::migrate::Migrator::new(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations"),
    )
    .await
    .unwrap();
    let previous = sqlx::migrate::Migrator {
        migrations: std::borrow::Cow::Owned(
            all.migrations
                .iter()
                .filter(|m| m.version <= 75)
                .cloned()
                .collect(),
        ),
        ..sqlx::migrate::Migrator::DEFAULT
    };
    previous.run(&pool).await.unwrap();
    sqlx::raw_sql(
        "INSERT OR IGNORE INTO workflows (name, document, builtin, created_at, updated_at)
         VALUES ('develop-review-merge', NULL, 1, 'then', 'then'),
                ('develop-review-pr', NULL, 1, 'then', 'then'),
                ('mine', 'workflow mine\n  build[Build]\n    skills: coding\n', 0, 'then', 'then');
         INSERT INTO repositories (id, path, base_branch, default_workflow, created_at, updated_at)
         VALUES ('by-merge', '/src/merge', 'main', 'develop-review-merge', 'then', 'then'),
                ('by-request', '/src/request', 'main', 'develop-review-pr', 'then', 'then'),
                ('own', '/src/own', 'main', 'mine', 'then', 'then');
         INSERT INTO goals
             (id, title, description, status, model, workflow, created_at, updated_at, repository_id)
         VALUES ('merging', 'Merging', 'd', 'active', 'stub:model', 'develop-review-merge', 'then', 'then', 'by-merge'),
                ('requesting', 'Requesting', 'd', 'active', 'stub:model', 'develop-review-pr', 'then', 'then', 'by-request');
         INSERT INTO goal_steps (goal_id, ordinal, id, title, description, skills, ranks, gate, session)
         VALUES ('merging', 0, 'develop', 'Develop', 'd', '[\"coding\"]', '[]', 'committed', NULL),
                ('merging', 1, 'review', 'Review', 'd', '[\"code-review\"]', '[]', NULL, NULL),
                ('merging', 2, 'merge', 'Merge', 'd', '[\"merge\"]', '[]', 'merged', 'develop'),
                ('requesting', 0, 'develop', 'Develop', 'd', '[\"coding\"]', '[]', 'committed', NULL),
                ('requesting', 1, 'review', 'Review', 'd', '[\"code-review\"]', '[]', NULL, NULL),
                ('requesting', 2, 'pr', 'Pull request', 'd', '[\"pr-babysit\"]', '[]', 'request_merged', 'develop');
         INSERT INTO tasks (id, goal_id, repo_id, title, description, status, step, branch, created_at, updated_at)
         VALUES ('in-review', 'merging', 'by-merge', 'In review', 'd', 'in_progress', 'review', 'a', 'then', 'then'),
                ('failed', 'requesting', 'by-request', 'Failed', 'd', 'failed', NULL, 'b', 'then', 'then');",
    )
    .execute(&pool)
    .await
    .unwrap();
    if let Some(document) = edited {
        sqlx::query("UPDATE workflows SET document = ? WHERE name = 'develop-review-pr'")
            .bind(document)
            .execute(&pool)
            .await
            .unwrap();
    }
    pool.close().await;
    path
}

async fn names(store: &Store) -> Vec<String> {
    let workflows = store.list_workflows().await.unwrap();
    workflows.into_iter().map(|w| w.name).collect()
}

/// The columns that the task saved: the id and the gates of each.
async fn columns(store: &Store, id: &str) -> Vec<(String, Vec<StepGate>)> {
    let task = store.get_task(id).await.unwrap();
    let steps = store.task_steps(&task).await.unwrap();
    steps
        .into_iter()
        .map(|step| (step.id.clone(), task.gate_of(&step).into_iter().collect()))
        .collect()
}

/// A repository whose default workflow leaves the catalog is on
/// `specification`, and keeps the landing of the workflow that it had
/// (repositories-branches-and-worktrees, "Default workflow at the upgrade").
#[tokio::test]
async fn a_removed_default_moves_to_specification() {
    let dir = tempfile::tempdir().unwrap();
    let path = before_the_landing(dir.path(), None).await;
    // The second open finds the upgrade done and changes nothing.
    for _ in 0..2 {
        let store = Store::open(&path).await.unwrap();
        assert_eq!(
            names(&store).await,
            ["develop-review-land", "mine", "specification"]
        );
        for (id, workflow, landing) in [
            ("by-merge", "specification", Landing::Merge),
            ("by-request", "specification", Landing::Pr),
            ("own", "mine", Landing::Merge),
        ] {
            let repository = store.get_repository(id).await.unwrap();
            assert_eq!(repository.default_workflow, workflow, "{id}");
            assert_eq!(repository.landing(), landing, "{id}");
        }
        store.close().await;
    }
}

#[tokio::test]
async fn a_changed_document_stays() {
    let dir = tempfile::tempdir().unwrap();
    let path = before_the_landing(dir.path(), Some(EDITED)).await;
    let store = Store::open(&path).await.unwrap();

    assert_eq!(
        names(&store).await,
        [
            "develop-review-land",
            "develop-review-pr",
            "mine",
            "specification"
        ]
    );
    let edited = store.get_workflow("develop-review-pr").await.unwrap();
    assert!(!edited.is_builtin());
    assert_eq!(edited.parsed().unwrap().steps.len(), 2);
    assert!(
        edited
            .document_text()
            .starts_with("name: develop-review-pr\n"),
        "{}",
        edited.document_text()
    );
    assert!(matches!(
        store.reset_workflow("develop-review-pr").await,
        Err(StoreError::Conflict(_))
    ));
    let repository = store.get_repository("by-request").await.unwrap();
    assert_eq!(repository.default_workflow, "develop-review-pr");
    assert_eq!(repository.landing(), Landing::Pr);
    store.close().await;
}

#[tokio::test]
async fn an_old_task_ends_on_its_own_steps() {
    let dir = tempfile::tempdir().unwrap();
    let path = before_the_landing(dir.path(), None).await;
    let store = Store::open(&path).await.unwrap();

    // Each task of a goal keeps the name of the workflow that it ran on.
    for (id, workflow) in [
        ("merging", "develop-review-merge"),
        ("requesting", "develop-review-pr"),
    ] {
        let parent = store.get_task(id).await.unwrap();
        assert_eq!(parent.updated_at, "then");
        for subtask in store.subtasks(id).await.unwrap() {
            assert_eq!(
                store.task_workflow(&subtask.id).await.unwrap().as_deref(),
                Some(workflow)
            );
        }
    }

    let own = [
        ("develop".to_string(), vec![StepGate::Committed]),
        ("review".to_string(), vec![]),
        ("merge".to_string(), vec![StepGate::Merged]),
    ];
    assert_eq!(columns(&store, "in-review").await, own);
    let merging = store
        .move_step("in-review", "merge", Actor::Agent, "passed", None)
        .await
        .unwrap();
    assert_eq!(merging.step.as_deref(), Some("merge"));
    let finished = store
        .transition_task("in-review", TaskStatus::Finished, Actor::Agent, None, None)
        .await
        .unwrap();
    assert_eq!(finished.status(), TaskStatus::Finished);

    let own = [
        ("develop".to_string(), vec![StepGate::Committed]),
        ("review".to_string(), vec![]),
        ("pr".to_string(), vec![StepGate::RequestMerged]),
    ];
    let retried = store
        .transition_task("failed", TaskStatus::Ready, Actor::User, None, None)
        .await
        .unwrap();
    assert_eq!(retried.landing(), Landing::Pr);
    let started = store
        .transition_task("failed", TaskStatus::InProgress, Actor::Daemon, None, None)
        .await
        .unwrap();
    assert_eq!(started.step.as_deref(), Some("develop"));
    assert_eq!(columns(&store, "failed").await, own);
    store.close().await;
}
