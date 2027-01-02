//! Upgrade the stored workflow documents of the text form to YAML.

use ariadne_core::models::ModelRank;
use ariadne_core::workflow::{StepGate, WorkflowEntry, WorkflowStep};
use ariadne_store::{Store, StoreError, Workflow};

const MINE: &str = "workflow mine

  build[Build  the   work]
    Build the task: on its branch,
      # and commit it.
    rank: high
    skills: coding, documentation
    ranks: fast, balanced
    gate: committed
  land[Land]
    session: build
    gate: merged
";
const UNREADABLE: &str = "no workflow line\n  build[Build]\n";

/// A database that holds `documents` as the release before stored them: on
/// workflows of the user, or over one that Ariadne ships.
async fn before_yaml(dir: &std::path::Path, documents: &[(&str, &str)]) -> std::path::PathBuf {
    let path = dir.join("store.db");
    Store::open(&path).await.unwrap().close().await;
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    for (name, document) in documents {
        sqlx::query(
            "INSERT INTO workflows (name, document, builtin, created_at, updated_at)
             VALUES (?, ?, 0, 'then', 'then')
             ON CONFLICT (name) DO UPDATE SET document = excluded.document, updated_at = 'then'",
        )
        .bind(name)
        .bind(document)
        .execute(&pool)
        .await
        .unwrap();
    }
    pool.close().await;
    path
}

/// The steps of `workflow`, each of which is no include.
fn steps(workflow: &Workflow) -> Vec<WorkflowStep> {
    let parsed = workflow.parsed().unwrap();
    assert_eq!(parsed.description, None);
    parsed
        .steps
        .into_iter()
        .map(|entry| match entry {
            WorkflowEntry::Step(step) => *step,
            entry => panic!("{entry:?} is no step"),
        })
        .collect()
}

#[tokio::test]
async fn a_converted_document_has_the_same_columns() {
    let dir = tempfile::tempdir().unwrap();
    let over_a_shipped_one = MINE.replace("workflow mine", "workflow develop-review-merge");
    let path = before_yaml(
        dir.path(),
        &[
            ("mine", MINE),
            ("develop-review-merge", &over_a_shipped_one),
        ],
    )
    .await;
    let store = Store::open(&path).await.unwrap();

    for (name, builtin) in [("mine", false), ("develop-review-merge", true)] {
        let workflow = store.get_workflow(name).await.unwrap();
        assert!(
            workflow
                .document_text()
                .starts_with(&format!("name: {name}\n")),
            "{}",
            workflow.document_text()
        );
        assert_eq!(workflow.is_builtin(), builtin);
        assert_eq!(workflow.updated_at, "then");
        let steps = steps(&workflow);
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0].id, "build");
        assert_eq!(steps[0].title, "Build the work");
        assert_eq!(
            steps[0].description,
            "Build the task: on its branch, # and commit it. rank: high"
        );
        assert_eq!(steps[0].skills, ["coding", "documentation"]);
        assert_eq!(steps[0].ranks, [ModelRank::Fast, ModelRank::Balanced]);
        assert_eq!(steps[0].session, None);
        assert_eq!(steps[0].gates, [StepGate::Committed]);
        assert_eq!(steps[1].id, "land");
        assert_eq!(steps[1].title, "Land");
        assert_eq!(steps[1].description, "");
        assert_eq!(steps[1].session.as_deref(), Some("build"));
        assert_eq!(steps[1].gates, [StepGate::Merged]);
    }
    store.close().await;
}

#[tokio::test]
async fn a_second_open_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = before_yaml(dir.path(), &[("broken", UNREADABLE), ("mine", MINE)]).await;
    let catalog = async || {
        let store = Store::open(&path).await.unwrap();
        let rows: Vec<(String, String, String)> = store
            .list_workflows()
            .await
            .unwrap()
            .into_iter()
            .map(|w| (w.name.clone(), w.document_text().into(), w.updated_at))
            .collect();
        store.close().await;
        rows
    };
    let first = catalog().await;
    assert_eq!(first.len(), 4);
    assert_eq!(catalog().await, first);
}

#[tokio::test]
async fn an_unreadable_document_stays_as_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let path = before_yaml(dir.path(), &[("broken", UNREADABLE), ("mine", MINE)]).await;
    let store = Store::open(&path).await.unwrap();

    let broken = store.get_workflow("broken").await.unwrap();
    assert_eq!(broken.document_text(), UNREADABLE);
    assert!(broken.parsed().is_err());
    assert_eq!(steps(&store.get_workflow("mine").await.unwrap()).len(), 2);

    // A workflow of the user has nothing to go back to, and a save repairs it.
    assert!(matches!(
        store.reset_workflow("broken").await,
        Err(StoreError::Conflict(_))
    ));
    let yaml = "name: broken\nsteps:\n  - id: build\n    title: Build\n";
    let repaired = store.set_workflow_document("broken", yaml).await.unwrap();
    assert_eq!(steps(&repaired)[0].id, "build");
    store.close().await;
}

/// A release can merge a skill into another one in the same upgrade.
#[tokio::test]
async fn a_converted_document_names_the_skill_that_absorbed_another() {
    let dir = tempfile::tempdir().unwrap();
    let old = "workflow old\n  build[Build]\n    skills: refactoring, coding\n";
    let path = before_yaml(dir.path(), &[("old", old)]).await;
    let store = Store::open(&path).await.unwrap();

    let workflow = store.get_workflow("old").await.unwrap();
    assert_eq!(steps(&workflow)[0].skills, ["coding"]);
    store.close().await;
}
