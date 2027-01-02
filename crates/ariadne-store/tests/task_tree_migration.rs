//! Upgrade a database of the release before the tree of tasks: each task keeps
//! its saved steps, and no task has a parent.

use ariadne_core::workflow::StepGate;
use ariadne_store::Store;

/// A database of the release before the tree of tasks, with a task on steps
/// of its own, a task of a goal and a task with no workflow.
async fn before_the_tree(dir: &std::path::Path) -> std::path::PathBuf {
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
                .filter(|m| m.version <= 79)
                .cloned()
                .collect(),
        ),
        ..sqlx::migrate::Migrator::DEFAULT
    };
    previous.run(&pool).await.unwrap();
    sqlx::raw_sql(
        "INSERT OR IGNORE INTO workflows (name, document, builtin, created_at, updated_at)
         VALUES ('develop-review-land', NULL, 1, 'then', 'then');
         INSERT INTO repositories (id, path, base_branch, default_workflow, created_at, updated_at)
         VALUES ('repo', '/src/repo', 'main', 'develop-review-land', 'then', 'then');
         INSERT INTO goals
             (id, title, description, status, model, workflow, created_at, updated_at, repository_id)
         VALUES ('goal', 'Goal', 'd', 'active', 'stub:model', 'develop-review-land', 'then', 'then', 'repo');
         INSERT INTO goal_steps (goal_id, ordinal, id, title, description, skills, ranks, gates, session)
         VALUES ('goal', 0, 'develop', 'Develop', 'd', '[\"coding\"]', '[]', '[\"committed\"]', NULL),
                ('goal', 1, 'land', 'Land', 'd', '[]', '[]', '[\"landed\"]', 'develop');
         INSERT INTO tasks (id, goal_id, repo_id, title, description, status, step, branch, created_at, updated_at)
         VALUES ('own', NULL, 'repo', 'Own steps', 'd', 'in_progress', 'review', 'a', 'then', 'then'),
                ('of-goal', 'goal', 'repo', 'Of a goal', 'd', 'pending', NULL, 'b', 'then', 'then'),
                ('bare', NULL, 'repo', 'No workflow', 'd', 'ready', NULL, 'c', 'then', 'then');
         INSERT INTO task_workflows (task_id, workflow) VALUES ('own', 'mine');
         INSERT INTO remote_task_steps (task_id, ordinal, id, title, description, skills, ranks, session, gates)
         VALUES ('own', 0, 'build', 'Build', 'Write it.', '[\"coding\"]', '[\"fast\",\"balanced\"]', NULL, '[\"committed\",\"approved\"]'),
                ('own', 1, 'review', 'Review', '', '[\"code-review\"]', '[]', NULL, '[]'),
                ('own', 2, 'ship', 'Ship', '', '[]', '[]', 'build', '[\"landed\"]');",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;
    path
}

/// What a step keeps: its id, title, description, skills, ranks, session and
/// gates.
type Kept = (
    String,
    String,
    String,
    String,
    String,
    Option<String>,
    Vec<StepGate>,
);

async fn steps(store: &Store, id: &str) -> Vec<Kept> {
    let task = store.get_task(id).await.unwrap();
    let steps = store.task_steps(&task).await.unwrap();
    steps
        .into_iter()
        .map(|step| {
            assert!(step.subflow.is_none(), "{id} has no fan-out step");
            let gates = step.gates().unwrap();
            (
                step.id,
                step.title,
                step.description,
                step.skills,
                step.ranks,
                step.session,
                gates,
            )
        })
        .collect()
}

#[tokio::test]
async fn each_task_keeps_its_steps() {
    let dir = tempfile::tempdir().unwrap();
    let path = before_the_tree(dir.path()).await;
    // The second open finds the upgrade done and changes nothing.
    for _ in 0..2 {
        let store = Store::open(&path).await.unwrap();
        let kept = |id: &str, title: &str, description: &str, skills: &str, ranks: &str| {
            (
                id.to_string(),
                title.to_string(),
                description.to_string(),
                skills.to_string(),
                ranks.to_string(),
            )
        };
        let with =
            |(id, title, description, skills, ranks): (String, String, String, String, String),
             session: Option<&str>,
             gates: &[StepGate]| {
                (
                    id,
                    title,
                    description,
                    skills,
                    ranks,
                    session.map(str::to_string),
                    gates.to_vec(),
                )
            };
        assert_eq!(
            steps(&store, "own").await,
            [
                with(
                    kept(
                        "build",
                        "Build",
                        "Write it.",
                        "[\"coding\"]",
                        "[\"fast\",\"balanced\"]"
                    ),
                    None,
                    &[StepGate::Committed, StepGate::Approved]
                ),
                with(
                    kept("review", "Review", "", "[\"code-review\"]", "[]"),
                    None,
                    &[]
                ),
                with(
                    kept("ship", "Ship", "", "[]", "[]"),
                    Some("build"),
                    &[StepGate::Landed]
                ),
            ]
        );
        assert_eq!(
            steps(&store, "of-goal").await,
            [
                with(
                    kept("develop", "Develop", "d", "[\"coding\"]", "[]"),
                    None,
                    &[StepGate::Committed]
                ),
                with(
                    kept("land", "Land", "d", "[]", "[]"),
                    Some("develop"),
                    &[StepGate::Landed]
                ),
            ]
        );
        assert!(steps(&store, "bare").await.is_empty());
        for (id, parent, step) in [
            ("own", None, None),
            ("of-goal", Some("goal"), Some("plan")),
            ("bare", None, None),
        ] {
            let task = store.get_task(id).await.unwrap();
            assert_eq!(task.parent_id.as_deref(), parent, "{id}");
            assert_eq!(task.parent_step.as_deref(), step, "{id}");
        }
        assert_eq!(
            store.get_task("own").await.unwrap().step.as_deref(),
            Some("review")
        );
        store.close().await;
    }
}
