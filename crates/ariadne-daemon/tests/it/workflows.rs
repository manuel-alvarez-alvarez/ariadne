//! Integration tests for the workflow routes: CRUD, reset, parse, and the
//! fat events each write emits.

use axum::body::Body;
use axum::http::{Request, StatusCode};

use ariadne_api::stream::DomainEvent;
use ariadne_api::workflows::{
    ParsedWorkflowDto, StepForm, WorkflowDto, WorkflowEntryDto, WorkflowStepDto,
};
use ariadne_core::workflow::StepGate;

use ariadne_api::goals::GoalDto;
use ariadne_api::repositories::RepositoryDto;
use ariadne_api::tasks::TaskDto;

use crate::common;
use common::{Harness, delete, get, harness, next_event, post, post_json, put_json};

const DOC: &str = "name: api-design\nsteps:\n  - id: build\n    title: Build\n    description: Do the work.\n    skills: [coding]\n";

/// The step at `index` of `entries`.
fn step(entries: &[WorkflowEntryDto], index: usize) -> &WorkflowStepDto {
    match &entries[index] {
        WorkflowEntryDto::Step(step) => step,
        entry => panic!("{entry:?} is no step"),
    }
}

/// A workflow `name` whose list is `entries`, each indented by two spaces.
fn flow(name: &str, entries: &str) -> String {
    format!("name: {name}\nsteps:\n{entries}")
}

/// One step with the id `id`.
fn plain(id: &str) -> String {
    format!("  - id: {id}\n    title: Step\n")
}

async fn create(h: &Harness, name: &str, document: &str) -> WorkflowDto {
    h.json(
        post_json(
            "/v1/workflows",
            serde_json::json!({"name": name, "document": document}),
        ),
        StatusCode::CREATED,
    )
    .await
}

/// The message of the refusal with `status` of `request`.
async fn refused(h: &Harness, request: Request<Body>, status: StatusCode) -> String {
    h.error(request, status).await.error.message
}

fn save(name: &str, document: &str) -> Request<Body> {
    put_json(
        &format!("/v1/workflows/{name}"),
        serde_json::json!({"document": document}),
    )
}

/// A goal in `planning`, on a workflow named by the caller, on a freshly
/// registered repository.
async fn goal_on(h: &Harness, workflow: &str) -> GoalDto {
    let repo = h.git_repo("goal-on-workflow");
    let registered: RepositoryDto = h
        .json(
            post_json(
                "/v1/repositories",
                serde_json::json!({"path": repo.display().to_string(), "base_branch": "main"}),
            ),
            StatusCode::CREATED,
        )
        .await;
    h.create_goal(
        serde_json::json!({"title": "Ship it", "repository_id": registered.id,
                               "model": "stub:test-model", "workflow": workflow}),
    )
    .await
}

#[tokio::test]
async fn every_route_round_trips_and_emits_one_fat_event_per_write() {
    let h = harness().await;
    let mut rx = h.bus.subscribe();

    let (status, body) = h
        .send(post_json(
            "/v1/workflows",
            serde_json::json!({"name": "api-design", "document": DOC}),
        ))
        .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&body)
    );
    let created: WorkflowDto = serde_json::from_slice(&body).unwrap();
    assert_eq!(created.name, "api-design");
    assert!(!created.builtin);
    assert_eq!(created.steps.len(), 1);
    assert_eq!(step(&created.steps, 0).id, "build");
    assert_eq!(step(&created.steps, 0).skills, vec!["coding".to_string()]);

    let event = next_event(&mut rx, |e| e.event.kind() == "workflow_created").await;
    let DomainEvent::WorkflowCreated(fat) = event.event else {
        unreachable!("matched on kind above");
    };
    // Fat payload: the whole DTO, not just a name to refetch.
    assert_eq!(fat.name, "api-design");
    assert_eq!(fat.steps.len(), 1);

    let listed: Vec<WorkflowDto> = h.get("/v1/workflows").await;
    assert!(listed.iter().any(|w| w.name == "api-design"));

    let fetched: WorkflowDto = h.get("/v1/workflows/api-design").await;
    assert_eq!(fetched.document, DOC);

    let edited = "name: api-design\nsteps:\n  - id: build\n    title: Build\n    description: Do it differently.\n    skills: [coding]\n";
    let updated: WorkflowDto = h
        .json(
            put_json(
                "/v1/workflows/api-design",
                serde_json::json!({"document": edited}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(step(&updated.steps, 0).description, "Do it differently.");
    let event = next_event(&mut rx, |e| e.event.kind() == "workflow_updated").await;
    assert!(matches!(event.event, DomainEvent::WorkflowUpdated(_)));

    let (status, _) = h.send(delete("/v1/workflows/api-design")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let event = next_event(&mut rx, |e| e.event.kind() == "workflow_deleted").await;
    assert!(matches!(event.event, DomainEvent::WorkflowDeleted(_)));

    let (status, _) = h.send(get("/v1/workflows/api-design")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_missing_workflow_is_a_404_naming_workflow_not_found() {
    let h = harness().await;
    let err = h
        .error(get("/v1/workflows/nope"), StatusCode::NOT_FOUND)
        .await;
    assert_eq!(err.error.code, "workflow_not_found");
}

#[tokio::test]
async fn a_taken_name_is_a_409_and_a_built_in_refuses_delete_and_a_user_one_refuses_reset() {
    let h = harness().await;

    let (status, _) = h
        .send(post_json(
            "/v1/workflows",
            serde_json::json!({
                "name": "develop-review-land",
                "document": "name: develop-review-land\nsteps:\n  - id: a\n    title: A\n    description: Do it.\n    skills: [coding]\n",
            }),
        ))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);

    let (status, _) = h.send(delete("/v1/workflows/develop-review-land")).await;
    assert_eq!(status, StatusCode::CONFLICT);

    h.send(post_json(
        "/v1/workflows",
        serde_json::json!({"name": "api-design", "document": DOC}),
    ))
    .await;
    let (status, _) = h
        .send(post_json(
            "/v1/workflows/api-design/reset",
            serde_json::json!({}),
        ))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
}

/// A workflow that only goals and tasks name is free to delete, because each
/// of them saved its steps. A repository that names it blocks the delete
/// (workflows, "Workflow in use at a delete").
#[tokio::test]
async fn a_workflow_that_only_tasks_name_is_free_to_delete() {
    let h = harness().await;
    create(&h, "api-design", DOC).await;
    let goal = goal_on(&h, "api-design").await;
    let repo = &goal.repository.id;
    let task: TaskDto = h
        .json(
            post_json(
                "/v1/tasks",
                serde_json::json!({"title": "Work", "host": "local", "repo_id": repo,
                    "workflow": "api-design",
                    "agents": [{"step": "build", "model": "stub:test-model"}]}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let default_of = async |workflow: &str| {
        let _: RepositoryDto = h
            .json(
                put_json(
                    &format!("/v1/repositories/{repo}"),
                    serde_json::json!({"default_workflow": workflow}),
                ),
                StatusCode::OK,
            )
            .await;
    };
    default_of("api-design").await;
    let err = h
        .error(delete("/v1/workflows/api-design"), StatusCode::CONFLICT)
        .await;
    assert_eq!(err.error.code, "workflow_in_use");

    default_of("develop-review-land").await;
    let (status, _) = h.send(delete("/v1/workflows/api-design")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let kept: TaskDto = h.get(&format!("/v1/tasks/{}", task.id)).await;
    assert_eq!(kept.workflow.as_deref(), Some("api-design"));
    assert_eq!(kept.steps.len(), 1);
    let kept: GoalDto = h.get(&format!("/v1/goals/{}", goal.id)).await;
    assert_eq!(kept.workflow, "api-design");
    assert_eq!(kept.steps.len(), 1);
}

/// The text of `specification` that the user agreed to, word for word: the
/// head and the five steps of `workflows`, from "The specification workflow"
/// to "The last land step".
const AGREED_SPECIFICATION: &str = "name: specification
description: For a change of behavior. A specification is written, reviewed and approved. Subtasks build it. A validation proves the result before it lands.
steps:
  - id: specify
    title: Specify
    description: Write the specification of the task with the specification tool of the repository. Ask the user each open point. Commit it on the branch of the task.
    skills: [spec-writing]
    ranks: [frontier, flagship]
    gate: committed

  - id: review-spec
    title: Review specification
    description: Judge the specification against the task and the repository rules. Fail the step with the changes to make.
    skills: [spec-review]
    ranks: [balanced, frontier, flagship]
    gate: approved

  - id: plan
    title: Plan
    description: Split the work list of the specification into subtasks. Create and staff each one. Attend them until each one ends.
    skills: [orchestration]
    ranks: [frontier, flagship]
    subflow:
      - id: develop
        title: Develop
        description: Build the task on its branch and commit it.
        skills: [coding]
        ranks: [fast, balanced, frontier, flagship]
        gate: committed
      - id: review
        title: Review
        description: Judge the change against the task, the specification and the repository rules. Fail the step with the changes to make.
        skills: [code-review]
        ranks: [balanced, frontier, flagship]
      - id: land
        title: Land
        description: Land the task on the branch of its parent.
        session: develop
        gate: landed

  - id: validate
    title: Validate
    description: Run the full checks on the branch of the task. Judge each requirement of the specification. After a pass, close the specification with its tool and commit.
    skills: [validation]
    ranks: [frontier, flagship]
    gate: committed

  - id: land
    title: Land
    description: Land the task on the base branch, as the repository says.
    session: specify
    gate: landed
";

/// Ariadne ships `specification` with the agreed text, and no workflow but it
/// and `develop-review-land`. A task on it takes four agents, and none for
/// the last `land` (workflows, "The specification workflow", "The specify
/// step", "The review-spec step", "The plan step", "Subflow of the plan
/// step", "The validate step", "The last land step", "No other shipped
/// workflow").
#[tokio::test]
async fn the_specification_workflow_is_the_agreed_one() {
    use ariadne_core::models::ModelRank::{Balanced, Fast, Flagship, Frontier};

    let h = harness().await;
    let listed: Vec<WorkflowDto> = h.get("/v1/workflows").await;
    let names: Vec<&str> = listed.iter().map(|w| w.name.as_str()).collect();
    assert_eq!(names, ["develop-review-land", "specification"]);

    let shipped: WorkflowDto = h.get("/v1/workflows/specification").await;
    assert!(shipped.builtin);
    assert!(shipped.invalid.is_none());
    assert_eq!(shipped.document, AGREED_SPECIFICATION);
    assert_eq!(
        shipped.description.as_deref(),
        Some(
            "For a change of behavior. A specification is written, reviewed and approved. \
             Subtasks build it. A validation proves the result before it lands."
        )
    );

    // The five steps, as the daemon reads them: the skills, the ranks, the
    // session and the gates of each.
    let read = |entries: &[WorkflowEntryDto]| -> Vec<_> {
        (0..entries.len())
            .map(|n| {
                let step = step(entries, n);
                (
                    step.id.clone(),
                    step.skills.clone(),
                    step.ranks.clone(),
                    step.session.clone(),
                    step.gates.clone(),
                )
            })
            .collect()
    };
    let names = |skills: &[&str]| skills.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(
        read(&shipped.steps),
        [
            (
                "specify".to_string(),
                names(&["spec-writing"]),
                vec![Frontier, Flagship],
                None,
                vec![StepGate::Committed]
            ),
            (
                "review-spec".to_string(),
                names(&["spec-review"]),
                vec![Balanced, Frontier, Flagship],
                None,
                vec![StepGate::Approved]
            ),
            (
                "plan".to_string(),
                names(&["orchestration"]),
                vec![Frontier, Flagship],
                None,
                vec![]
            ),
            (
                "validate".to_string(),
                names(&["validation"]),
                vec![Frontier, Flagship],
                None,
                vec![StepGate::Committed]
            ),
            (
                "land".to_string(),
                names(&[]),
                vec![],
                Some("specify".to_string()),
                vec![StepGate::Landed]
            ),
        ]
    );
    let plan = step(&shipped.steps, 2);
    assert_eq!(plan.form, StepForm::Agent);
    let subflow = plan.subflow.as_deref().expect("the subflow of plan");
    assert_eq!(
        read(subflow),
        [
            (
                "develop".to_string(),
                names(&["coding"]),
                vec![Fast, Balanced, Frontier, Flagship],
                None,
                vec![StepGate::Committed]
            ),
            (
                "review".to_string(),
                names(&["code-review"]),
                vec![Balanced, Frontier, Flagship],
                None,
                vec![]
            ),
            (
                "land".to_string(),
                names(&[]),
                vec![],
                Some("develop".to_string()),
                vec![StepGate::Landed]
            ),
        ]
    );
    // Each skill that it names is a shipped skill.
    for (_, skills, ..) in read(&shipped.steps).into_iter().chain(read(subflow)) {
        for skill in skills {
            let (status, _) = h.send(get(&format!("/v1/skills/{skill}"))).await;
            assert_eq!(status, StatusCode::OK, "{skill}");
        }
    }

    // A task takes one agent for each of the four steps, and none for `land`.
    let repo = h.repository(&h.git_repo("specification-agents")).await;
    let staffed = |steps: &[&str]| {
        let agents: Vec<_> = steps
            .iter()
            .map(|step| serde_json::json!({"step": step, "model": "stub:test-model"}))
            .collect();
        post_json(
            "/v1/tasks",
            serde_json::json!({"title": "Add host notes", "repo_id": repo.id, "host": "local",
                               "workflow": "specification", "agents": agents}),
        )
    };
    let four = ["specify", "review-spec", "plan", "validate"];
    let message = refused(
        &h,
        staffed(&["specify", "review-spec", "plan", "validate", "land"]),
        StatusCode::BAD_REQUEST,
    )
    .await;
    assert!(message.contains("land"), "{message}");
    assert!(message.contains("specify"), "{message}");
    let task: TaskDto = h.json(staffed(&four), StatusCode::CREATED).await;
    let steps: Vec<&str> = task.agents.iter().map(|a| a.step.as_str()).collect();
    assert_eq!(steps, four);
}

/// The catalog ships the small workflow, whose last step lands the task as
/// its repository says (workflows, "The develop-review-land workflow").
#[tokio::test]
async fn the_shipped_catalog_has_develop_review_land() {
    let h = harness().await;
    let listed: Vec<WorkflowDto> = h.get("/v1/workflows").await;
    let names: Vec<&str> = listed.iter().map(|w| w.name.as_str()).collect();
    assert_eq!(names, ["develop-review-land", "specification"]);
    let shipped = &listed[0];
    assert!(shipped.builtin);
    assert!(shipped.description.is_some());
    let ids: Vec<&str> = (0..3)
        .map(|n| step(&shipped.steps, n).id.as_str())
        .collect();
    assert_eq!(ids, ["develop", "review", "land"]);
    let land = step(&shipped.steps, 2);
    assert_eq!(land.session.as_deref(), Some("develop"));
    assert_eq!(land.gates, [StepGate::Landed]);
    assert_eq!(land.skills, Vec::<String>::new());
    for gone in ["develop-review-merge", "develop-review-pr"] {
        let (status, _) = h.send(get(&format!("/v1/workflows/{gone}"))).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{gone}");
    }
}

#[tokio::test]
async fn resetting_a_built_in_drops_the_override() {
    let h = harness().await;
    h.send(put_json(
        "/v1/workflows/develop-review-land",
        serde_json::json!({"document": DOC}),
    ))
    .await;

    let (status, body) = h
        .send(post_json(
            "/v1/workflows/develop-review-land/reset",
            serde_json::json!({}),
        ))
        .await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let reset: WorkflowDto = serde_json::from_slice(&body).unwrap();
    assert_eq!(step(&reset.steps, 0).id, "develop");
}

#[tokio::test]
async fn the_parse_route_answers_the_steps_of_a_good_document_and_the_line_of_a_bad_one() {
    let h = harness().await;

    let parsed: ParsedWorkflowDto = h
        .json(
            post_json("/v1/workflows/parse", serde_json::json!({"document": DOC})),
            StatusCode::OK,
        )
        .await;
    assert_eq!(parsed.name, "api-design");
    assert_eq!(step(&parsed.steps, 0).id, "build");

    let err = h
        .error(
            post_json(
                "/v1/workflows/parse",
                serde_json::json!({"document": "not a workflow\n"}),
            ),
            StatusCode::BAD_REQUEST,
        )
        .await;
    assert_eq!(err.error.code, "workflow_invalid");
    assert_eq!(err.error.details.unwrap()["line"], 1);
}

const SESSION_DOC: &str = "name: shared\nsteps:\n  - id: build\n    title: Build\n    description: Do the work.\n    skills: [coding]\n  - id: check\n    title: Check\n    description: Check the work.\n    session: build\n";

#[tokio::test]
async fn a_session_key_reaches_the_parse_route_the_catalog_and_the_goal_snapshot() {
    let h = harness().await;

    let parsed: ParsedWorkflowDto = h
        .json(
            post_json(
                "/v1/workflows/parse",
                serde_json::json!({"document": SESSION_DOC}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(step(&parsed.steps, 0).session, None);
    assert_eq!(step(&parsed.steps, 1).session.as_deref(), Some("build"));

    let created: WorkflowDto = h
        .json(
            post_json(
                "/v1/workflows",
                serde_json::json!({"name": "shared", "document": SESSION_DOC}),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(step(&created.steps, 1).session.as_deref(), Some("build"));
    let fetched: WorkflowDto = h.get("/v1/workflows/shared").await;
    assert_eq!(step(&fetched.steps, 1).session.as_deref(), Some("build"));

    let goal = goal_on(&h, "shared").await;
    let goal: GoalDto = h.get(&format!("/v1/goals/{}", goal.id)).await;
    assert_eq!(goal.steps[0].session, None);
    assert_eq!(goal.steps[1].session.as_deref(), Some("build"));
}

#[tokio::test]
async fn the_parse_route_refuses_each_bad_session_key_naming_its_line() {
    let h = harness().await;
    for (document, line) in [
        (
            "name: x\nsteps:\n  - id: a\n    title: A\n    session: b\n  - id: b\n    title: B\n",
            5,
        ),
        (
            "name: x\nsteps:\n  - id: a\n    title: A\n    session: a\n",
            5,
        ),
        (
            "name: x\nsteps:\n  - id: a\n    title: A\n  - id: b\n    title: B\n    session: a\n  - id: c\n    title: C\n    session: b\n",
            10,
        ),
        (
            "name: x\nsteps:\n  - id: a\n    title: A\n  - id: b\n    title: B\n    ranks: [fast]\n    session: a\n",
            8,
        ),
    ] {
        let err = h
            .error(
                post_json(
                    "/v1/workflows/parse",
                    serde_json::json!({"document": document}),
                ),
                StatusCode::BAD_REQUEST,
            )
            .await;
        assert_eq!(err.error.code, "workflow_invalid", "{document}");
        assert_eq!(err.error.details.unwrap()["line"], line, "{document}");
    }
}

/// The catalog holds no workflow for a pull request operation
/// (reviewing-a-request, babysitting-a-request-by-hand): neither name is
/// listed, read or taken by a new workflow, and no ordinary goal or repository
/// default can name either.
#[tokio::test]
async fn the_catalog_holds_no_pull_request_operation_workflow() {
    let h = harness().await;
    let listed: Vec<WorkflowDto> = h.get("/v1/workflows").await;
    let names: Vec<&str> = listed.iter().map(|w| w.name.as_str()).collect();
    assert_eq!(names, ["develop-review-land", "specification"]);

    let repo = h.git_repo("pr-operation-default");
    let registered: RepositoryDto = h
        .json(
            post_json(
                "/v1/repositories",
                serde_json::json!({"path": repo.display().to_string(), "base_branch": "main"}),
            ),
            StatusCode::CREATED,
        )
        .await;
    for (name, column) in [("pr-review", "review"), ("pr-babysit", "babysit")] {
        let (status, _) = h.send(get(&format!("/v1/workflows/{name}"))).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{name}");
        let (status, _) = h
            .send(post_json(
                "/v1/workflows",
                serde_json::json!({"name": name, "document":
                    format!("name: {name}\nsteps:\n  - id: {column}\n    title: Column\n    skills: [coding]\n")}),
            ))
            .await;
        assert!(status.is_client_error(), "{name}: {status}");
        let (status, _) = h
            .send(post_json(
                "/v1/goals",
                serde_json::json!({"title": "Ship it", "repository_id": registered.id,
                                   "model": "stub:test-model", "workflow": name,
                                   "linked": {"origin_goal_id": "01arz3ndektsv4rrffq69g5fav"}}),
            ))
            .await;
        assert!(status.is_client_error(), "{name}: {status}");
        let (status, _) = h
            .send(put_json(
                &format!("/v1/repositories/{}", registered.id),
                serde_json::json!({"default_workflow": name}),
            ))
            .await;
        assert!(status.is_client_error(), "{name}: {status}");
    }
}

/// Write `document` over that of `name` in the database, past each check of a
/// save: the state that the upgrade leaves for a text it cannot read.
async fn store_unchecked(h: &Harness, name: &str, document: &str) {
    use sqlx::Connection;
    let options = sqlx::sqlite::SqliteConnectOptions::new().filename(h.at("test.db"));
    let mut db = sqlx::SqliteConnection::connect_with(&options)
        .await
        .unwrap();
    sqlx::query("UPDATE workflows SET document = ? WHERE name = ?")
        .bind(document)
        .bind(name)
        .execute(&mut db)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_save_checks_its_includes() {
    let h = harness().await;
    create(&h, "finish", &flow("finish", &plain("land"))).await;
    create(
        &h,
        "ship",
        &flow("ship", &format!("{}  - include: finish\n", plain("build"))),
    )
    .await;

    for (case, name, entries, line, words) in [
        (
            "an unknown name",
            "ship",
            format!("{}  - include: no-such-flow\n", plain("build")),
            5,
            "no-such-flow",
        ),
        ("itself", "ship", "  - include: ship\n".into(), 3, "ship"),
        (
            "a cycle through another one",
            "finish",
            format!("{}  - include: ship\n", plain("land")),
            5,
            "ship",
        ),
        (
            "an id of the included workflow",
            "ship",
            format!("{}  - include: finish\n", plain("land")),
            5,
            "land",
        ),
        (
            "one workflow two times",
            "ship",
            "  - include: finish\n  - include: finish\n".into(),
            4,
            "land",
        ),
    ] {
        let before: WorkflowDto = h.get(&format!("/v1/workflows/{name}")).await;
        let message = refused(
            &h,
            save(name, &flow(name, &entries)),
            StatusCode::BAD_REQUEST,
        )
        .await;
        assert!(
            message.contains(&format!("line {line}:")),
            "{case}: {message}"
        );
        assert!(message.contains(words), "{case}: {message}");
        let after: WorkflowDto = h.get(&format!("/v1/workflows/{name}")).await;
        assert_eq!(after.document, before.document, "{case}");
    }

    // A session can name a step that an include above it brings.
    let session = "  - include: finish\n  - id: deploy\n    title: Deploy\n    session: land\n";
    let _: WorkflowDto = h
        .json(save("ship", &flow("ship", session)), StatusCode::OK)
        .await;
}

#[tokio::test]
async fn an_included_workflow_cannot_be_deleted() {
    let h = harness().await;
    create(&h, "inner", &flow("inner", &plain("land"))).await;
    create(
        &h,
        "outer",
        &flow(
            "outer",
            "  - id: plan\n    title: Plan\n    subflow:\n      - include: inner\n",
        ),
    )
    .await;

    let err = h
        .error(delete("/v1/workflows/inner"), StatusCode::CONFLICT)
        .await;
    assert_eq!(err.error.code, "workflow_in_use");

    for name in ["outer", "inner"] {
        let (status, _) = h.send(delete(&format!("/v1/workflows/{name}"))).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{name}");
    }
}

#[tokio::test]
async fn a_save_that_breaks_an_including_workflow_is_refused() {
    let h = harness().await;
    let before = flow("finish", &plain("land"));
    create(&h, "finish", &before).await;
    create(&h, "middle", &flow("middle", "  - include: finish\n")).await;
    create(
        &h,
        "ship",
        &flow(
            "ship",
            &format!("{}  - include: middle\n", plain("prepare")),
        ),
    )
    .await;

    let breaks = flow("finish", &format!("{}{}", plain("prepare"), plain("land")));
    let message = refused(&h, save("finish", &breaks), StatusCode::CONFLICT).await;
    assert!(
        message.contains("workflow ship includes finish"),
        "{message}"
    );
    let kept: WorkflowDto = h.get("/v1/workflows/finish").await;
    assert_eq!(kept.document, before);

    let harmless = flow(
        "finish",
        "  - id: land\n    title: Land\n    description: Land it.\n",
    );
    let _: WorkflowDto = h.json(save("finish", &harmless), StatusCode::OK).await;
}

#[tokio::test]
async fn a_reset_checks_its_includes() {
    let h = harness().await;
    let shipped = "develop-review-land";
    let mine = flow(shipped, &plain("solo"));
    let _: WorkflowDto = h.json(save(shipped, &mine), StatusCode::OK).await;
    create(
        &h,
        "ship",
        &flow(
            "ship",
            &format!("{}  - include: {shipped}\n", plain("develop")),
        ),
    )
    .await;

    let reset = || post(&format!("/v1/workflows/{shipped}/reset"));
    let message = refused(&h, reset(), StatusCode::CONFLICT).await;
    assert!(message.contains("workflow ship includes"), "{message}");
    let kept: WorkflowDto = h.get(&format!("/v1/workflows/{shipped}")).await;
    assert_eq!(kept.document, mine);

    let harmless = flow("ship", &format!("  - include: {shipped}\n"));
    let _: WorkflowDto = h.json(save("ship", &harmless), StatusCode::OK).await;
    let back: WorkflowDto = h.json(reset(), StatusCode::OK).await;
    assert_eq!(step(&back.steps, 0).id, "develop");
}

#[tokio::test]
async fn the_old_form_is_refused_and_named() {
    let h = harness().await;
    let old = "workflow develop-review-land\n  solo[Solo]\n    skills: coding\n";
    let before: WorkflowDto = h.get("/v1/workflows/develop-review-land").await;

    let saved = h
        .error(save("develop-review-land", old), StatusCode::BAD_REQUEST)
        .await;
    let parsed = h
        .error(
            post_json("/v1/workflows/parse", serde_json::json!({"document": old})),
            StatusCode::BAD_REQUEST,
        )
        .await;
    assert_eq!(parsed.error.details.unwrap()["line"], 1);
    assert!(saved.error.message.contains("line 1"), "{saved:?}");
    for message in [saved.error.message, parsed.error.message] {
        assert!(message.contains("a workflow document is YAML"), "{message}");
    }
    let after: WorkflowDto = h.get("/v1/workflows/develop-review-land").await;
    assert_eq!(after.document, before.document);
}

/// A step with a subflow splits its task, so it alone can name `orchestration`.
/// Each other agent is refused by the name of its step and the line of the
/// skill (workflows, "Step that can name orchestration").
#[tokio::test]
async fn orchestration_needs_a_subflow() {
    let h = harness().await;
    create(
        &h,
        "fan-out",
        &flow(
            "fan-out",
            "  - id: implement\n    title: Implement\n    skills: [orchestration]\n    subflow:\n      - id: develop\n        title: Develop\n        skills: [coding]\n",
        ),
    )
    .await;
    for (step, line, entries) in [
        (
            "specify",
            5,
            "  - id: specify\n    title: Specify\n    skills: [orchestration]\n",
        ),
        (
            "style",
            10,
            "  - id: build\n    title: Build\n  - id: checks\n    title: Checks\n    parallel:\n      - id: style\n        title: Style\n        skills: [orchestration]\n      - id: tests\n        title: Tests\n",
        ),
        (
            "develop",
            8,
            "  - id: implement\n    title: Implement\n    subflow:\n      - id: develop\n        title: Develop\n        skills: [orchestration]\n",
        ),
    ] {
        let message = refused(
            &h,
            save("fan-out", &flow("fan-out", entries)),
            StatusCode::CONFLICT,
        )
        .await;
        for part in [
            step,
            &format!("line {line}:"),
            "orchestration needs a step with a subflow",
        ] {
            assert!(message.contains(part), "{part} is not in: {message}");
        }
    }
}

/// A goal runs agent steps alone: its create is refused on each other part, and
/// the refusal names the part. A task runs each of them.
#[tokio::test]
async fn a_form_that_cannot_run_yet_is_refused_at_the_create() {
    let h = harness().await;
    let repo = h.repository(&h.at("repo")).await;
    create(&h, "finish", &flow("finish", &plain("land"))).await;
    for (name, entries, part) in [
        (
            "fan-out",
            "  - id: plan\n    title: Plan\n    subflow:\n      - id: build\n        title: Build\n",
            "the subflow of the step plan",
        ),
        (
            "checks",
            "  - id: build\n    title: Build\n  - id: checks\n    title: Checks\n    parallel:\n      - id: one\n        title: One\n      - id: two\n        title: Two\n",
            "the parallel list of the step checks",
        ),
        ("ship", "  - include: finish\n", "the include of finish"),
    ] {
        create(&h, name, &flow(name, entries)).await;
        for request in [
            post_json(
                "/v1/tasks",
                serde_json::json!({"title": "Work", "host": "local", "repo_id": repo.id,
                                   "workflow": name, "agents": []}),
            ),
            post_json(
                "/v1/goals",
                serde_json::json!({"title": "Work", "repository_id": repo.id,
                                   "model": "stub:test-model", "workflow": name,
                                   "linked": {"origin_goal_id": "01arz3ndektsv4rrffq69g5fav"}}),
            ),
        ] {
            // The create of the task is refused for its missing agents alone.
            let of_task = request.uri().path() == "/v1/tasks";
            let message = refused(&h, request, StatusCode::BAD_REQUEST).await;
            if of_task {
                assert!(message.contains("none staffs"), "{message}");
                continue;
            }
            assert!(
                message.contains(&format!("a goal on the workflow {name} cannot run")),
                "{message}"
            );
            assert!(message.contains(part), "{message}");
        }
    }
    assert!(h.store.list_goals(&[]).await.unwrap().is_empty());
}

const EACH_FORM: &str = "name: each-form
description: Every part of the language.
steps:
  - id: build
    title: Build
    description: Do the work.
    skills: [coding]
    ranks: [fast, balanced]
    gate: [committed, approved]
  - id: plan
    title: Plan
    session: build
    subflow:
      - id: build
        title: Build a part
        gate: committed
  - id: checks
    title: Checks
    parallel:
      - id: style
        title: Style
        skills: [code-review]
        ranks: [balanced]
      - id: security
        title: Security
        description: Look for holes.
  - include: finish
";

#[tokio::test]
async fn a_read_gives_each_part_of_a_step() {
    let h = harness().await;
    create(&h, "finish", &flow("finish", &plain("land"))).await;
    create(&h, "each-form", EACH_FORM).await;
    let parsed: serde_json::Value = h
        .json(
            post_json(
                "/v1/workflows/parse",
                serde_json::json!({"document": EACH_FORM}),
            ),
            StatusCode::OK,
        )
        .await;
    let listed: Vec<serde_json::Value> = h.get("/v1/workflows").await;
    let listed = listed.iter().find(|w| w["name"] == "each-form").unwrap();
    let read: serde_json::Value = h.get("/v1/workflows/each-form").await;
    assert_eq!(read["invalid"], serde_json::Value::Null);
    let agent = |id: &str, title: &str| {
        serde_json::json!({"form": "agent", "id": id, "title": title, "description": "",
            "skills": [], "ranks": [], "session": null, "gates": [], "subflow": null,
            "members": null})
    };
    let mut build = agent("build", "Build");
    build["description"] = "Do the work.".into();
    build["skills"] = serde_json::json!(["coding"]);
    build["ranks"] = serde_json::json!(["fast", "balanced"]);
    build["gates"] = serde_json::json!(["committed", "approved"]);
    let mut part = agent("build", "Build a part");
    part["gates"] = serde_json::json!(["committed"]);
    let mut plan = agent("plan", "Plan");
    plan["session"] = "build".into();
    plan["subflow"] = serde_json::json!([part]);
    let mut checks = agent("checks", "Checks");
    checks["form"] = "parallel".into();
    checks["members"] = serde_json::json!([
        {"id": "style", "title": "Style", "description": "", "skills": ["code-review"],
         "ranks": ["balanced"]},
        {"id": "security", "title": "Security", "description": "Look for holes.",
         "skills": [], "ranks": []},
    ]);
    let include = serde_json::json!({"form": "include", "workflow": "finish"});
    let steps = serde_json::json!([build, plan, checks, include]);
    for answer in [&parsed, listed, &read] {
        assert_eq!(answer["description"], "Every part of the language.");
        assert_eq!(answer["steps"], steps);
    }

    // A document with no description has none.
    let finish: WorkflowDto = h.get("/v1/workflows/finish").await;
    assert_eq!(finish.description, None);
    assert_eq!(step(&finish.steps, 0).form, StepForm::Agent);
    assert_eq!(step(&finish.steps, 0).gates, Vec::<StepGate>::new());
}

#[tokio::test]
async fn a_listing_keeps_an_unreadable_document() {
    let h = harness().await;
    let broken = "\n  build[Build]\n";
    create(&h, "broken", &flow("broken", &plain("build"))).await;
    store_unchecked(&h, "broken", broken).await;

    let listed: Vec<WorkflowDto> = h.get("/v1/workflows").await;
    let entry = listed.iter().find(|w| w.name == "broken").unwrap();
    assert_eq!(entry.document, broken);
    assert!(entry.steps.is_empty());
    assert_eq!(entry.description, None);
    assert_eq!(entry.invalid.as_ref().unwrap().line, 2);
    assert!(!entry.invalid.as_ref().unwrap().message.is_empty());
    assert!(
        listed
            .iter()
            .filter(|w| w.name != "broken")
            .all(|w| w.invalid.is_none() && !w.steps.is_empty())
    );

    let repo = h.repository(&h.at("repo")).await;
    let task = || {
        post_json(
            "/v1/tasks",
            serde_json::json!({"title": "Work", "host": "local", "repo_id": repo.id,
                "workflow": "broken",
                "agents": [{"step": "build", "model": common::test_pin().model}]}),
        )
    };
    let message = refused(&h, task(), StatusCode::BAD_REQUEST).await;
    assert!(
        message.contains("workflow broken cannot be read"),
        "{message}"
    );

    let _: WorkflowDto = h
        .json(
            save("broken", &flow("broken", &plain("build"))),
            StatusCode::OK,
        )
        .await;
    let created: serde_json::Value = h.json(task(), StatusCode::CREATED).await;
    assert_eq!(created["workflow"], "broken");
}

#[tokio::test]
async fn a_draft_with_an_include_parses() {
    let h = harness().await;
    create(&h, "finish", &flow("finish", &plain("land"))).await;
    let parse = |entries: String| {
        post_json(
            "/v1/workflows/parse",
            serde_json::json!({"document": flow("draft", &entries)}),
        )
    };

    let good = "  - include: finish\n  - id: deploy\n    title: Deploy\n    session: land\n";
    let parsed: ParsedWorkflowDto = h.json(parse(good.into()), StatusCode::OK).await;
    assert!(matches!(
        &parsed.steps[0],
        WorkflowEntryDto::Include(include) if include.workflow == "finish"
    ));

    for (entries, line) in [
        ("  - include: no-such-flow\n".to_string(), 3),
        (format!("{}  - include: finish\n", plain("land")), 5),
    ] {
        let err = h.error(parse(entries), StatusCode::BAD_REQUEST).await;
        assert_eq!(err.error.code, "workflow_invalid");
        assert_eq!(err.error.details.unwrap()["line"], line);
    }
}

/// The dialog of the desktop app opens on a template of its own, and no daemon
/// writes it: so the text of its source goes through the real parser here.
#[tokio::test]
async fn the_template_of_the_new_workflow_dialog_parses() {
    let h = harness().await;
    let source = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../ui/src/features/workflows/create-workflow-dialog.tsx"),
    )
    .unwrap();
    let (_, template) = source.split_once("const TEMPLATE = `").unwrap();
    let (template, _) = template.split_once('`').unwrap();
    let created = create(&h, "my-workflow", template).await;
    assert!(created.description.is_some());
    assert_eq!(created.steps.len(), 2);
}
