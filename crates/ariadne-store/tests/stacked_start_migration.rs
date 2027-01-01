//! Upgrading records the dependencies a started task still has from its start,
//! and none for a task that went back to pending, which may have replaced them.
use ariadne_store::Store;

#[tokio::test]
async fn an_upgrade_records_the_start_of_a_task_unless_its_dependencies_may_have_changed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store.db");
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
                .filter(|m| m.version <= 50)
                .cloned()
                .collect(),
        ),
        ..sqlx::migrate::Migrator::DEFAULT
    };
    previous.run(&pool).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO repositories (id,path,base_branch,created_at,updated_at) VALUES ('repo','/repo','main','then','then');
        INSERT INTO goals (id,title,description,status,orchestrated,model,workflow,created_at,updated_at) VALUES ('goal','Goal','Instructions','active',1,'stub:model','develop-review-pr','then','then');
        INSERT INTO goal_repositories (goal_id,repository_id) VALUES ('goal','repo');
        INSERT INTO tasks (id,goal_id,repo_id,title,description,status,branch,created_at,updated_at) VALUES ('up','goal','repo','Up','d','in_progress','up-b','then','then');
        INSERT INTO tasks (id,goal_id,repo_id,title,description,status,branch,created_at,updated_at) VALUES ('other','goal','repo','Other','d','in_progress','other-b','then','then');
        INSERT INTO tasks (id,goal_id,repo_id,title,description,status,branch,created_at,updated_at) VALUES ('once','goal','repo','Once','d','in_progress','once-b','then','then');
        INSERT INTO tasks (id,goal_id,repo_id,title,description,status,branch,created_at,updated_at) VALUES ('retried','goal','repo','Retried','d','in_progress','retried-b','then','then');
        INSERT INTO tasks (id,goal_id,repo_id,title,description,status,branch,created_at,updated_at) VALUES ('same','goal','repo','Same','d','in_progress','same-b','then','then');
        INSERT INTO task_dependencies (task_id,depends_on_task_id) VALUES ('same','up');
        INSERT INTO task_transitions (id,task_id,from_status,to_status,actor,created_at) VALUES ('02A','same','ready','in_progress','daemon','then');
        INSERT INTO task_transitions (id,task_id,from_status,to_status,actor,created_at) VALUES ('02B','same','in_progress','failed','daemon','then');
        INSERT INTO task_transitions (id,task_id,from_status,to_status,actor,created_at) VALUES ('02C','same','failed','ready','user','then');
        INSERT INTO task_transitions (id,task_id,from_status,to_status,actor,created_at) VALUES ('02D','same','ready','in_progress','daemon','then');
        INSERT INTO task_dependencies (task_id,depends_on_task_id) VALUES ('once','up');
        INSERT INTO task_dependencies (task_id,depends_on_task_id) VALUES ('retried','other');
        INSERT INTO task_transitions (id,task_id,from_status,to_status,actor,created_at) VALUES ('01A','once','ready','in_progress','daemon','then');
        INSERT INTO task_transitions (id,task_id,from_status,to_status,actor,created_at) VALUES ('01B','retried','ready','in_progress','daemon','then');
        INSERT INTO task_transitions (id,task_id,from_status,to_status,actor,created_at) VALUES ('01C','retried','in_progress','failed','daemon','then');
        INSERT INTO task_transitions (id,task_id,from_status,to_status,actor,created_at) VALUES ('01D','retried','failed','ready','user','then');
        INSERT INTO task_transitions (id,task_id,from_status,to_status,actor,created_at) VALUES ('01D2','retried','ready','pending','orchestrator','then');
        INSERT INTO task_transitions (id,task_id,from_status,to_status,actor,created_at) VALUES ('01E','retried','ready','in_progress','daemon','then');",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;

    let store = Store::open(&path).await.unwrap();
    assert_eq!(store.task_stacked_on("once").await.unwrap(), vec!["up"]);
    assert_eq!(store.task_stacked_on("same").await.unwrap(), vec!["up"]);
    assert!(store.task_stacked_on("retried").await.unwrap().is_empty());
}
