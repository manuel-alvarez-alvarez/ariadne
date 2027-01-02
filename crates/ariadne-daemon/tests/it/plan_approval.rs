//! The approval of a plan document (plan-documents):
//! `POST /v1/goals/{id}/plan/approve`.
//!
//! One approval creates every task of the document and starts the goal, or it
//! changes nothing. A task that it creates is what `POST
//! /v1/goals/{goal_id}/tasks` makes of the same values.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::{Value, json};

use ariadne_api::goals::GoalDto;
use ariadne_api::plan_documents::{PlanApprovalDto, PlanDocumentDto};
use ariadne_api::stream::DomainEvent;
use ariadne_api::tasks::TaskDto;
use ariadne_core::plan_document::PlanDocumentAuthor;
use ariadne_core::{GoalStatus, SessionStatus, TaskStatus};
use ariadne_store::NewPlanRevision;

use crate::common::{
    Harness, TIMEOUT, delete, eventually, eventually_some, harness, next_event, post_json,
    put_json, test_pin,
};
use crate::far_tasks::{Pair, forge_repository, pair, task};
use crate::plan_documents::{PLAN, both_hold, by, plan, planner, save, saved, uri};

/// A plan of three tasks. The first one depends on the two after it.
const THREE: &str = "# Plan: Ship it

## Summary
## Decisions

## Task ui: Show the widget
Depends on: store, docs

### Objective
A widget shows.
### Criteria
1. It shows.
### Interfaces
The route of `store`.
### Out of scope
The colours.
### Agents
#### develop
Model: stub:one
Effort: high
Skills: documentation, coding
Brief: Read the store first.
Then the page.
#### review
Model: stub:one

## Task store: Store the widget
Host: local

### Objective
A widget is stored.
### Criteria
1. It is stored.
### Interfaces
### Out of scope
### Agents
#### develop
Model: stub:one
#### review
Model: stub:one

## Task docs: Describe the widget

### Objective
A page describes it.
### Criteria
1. It is there.
### Interfaces
### Out of scope
### Agents
#### develop
Model: stub:one
#### review
Model: stub:one
";

fn approve(goal: &str, revision: i64) -> Request<Body> {
    post_json(
        &format!("{}/approve", uri(goal)),
        json!({"revision": revision}),
    )
}

async fn approved(h: &Harness, goal: &str, revision: i64) -> PlanApprovalDto {
    h.json(approve(goal, revision), StatusCode::OK).await
}

/// The refusal of an approval, which left the goal in planning with no task.
async fn refused(h: &Harness, goal: &str, revision: i64) -> String {
    let error = h.error(approve(goal, revision), StatusCode::CONFLICT).await;
    nothing_started(h, goal).await;
    error.error.message
}

async fn nothing_started(h: &Harness, goal: &str) {
    let after: GoalDto = h.get(&format!("/v1/goals/{goal}")).await;
    assert_eq!(after.status, GoalStatus::Planning);
    assert!(tasks(h, goal).await.is_empty());
    let document: PlanDocumentDto = h.get(&uri(goal)).await;
    assert_eq!(document.approved_revision, None);
}

async fn tasks(h: &Harness, goal: &str) -> Vec<TaskDto> {
    h.tasks(&format!("/v1/tasks?goal={goal}")).await
}

/// What a task states, without what belongs to one creation of it alone.
fn stated(task: &TaskDto) -> Value {
    let mut stated = serde_json::to_value(task).unwrap();
    for own in ["id", "branch", "created_at", "updated_at"] {
        stated.as_object_mut().unwrap().remove(own);
    }
    if let Some(context) = stated["execution_context"].as_object_mut() {
        context.remove("revision");
    }
    for agent in stated["agents"].as_array_mut().unwrap() {
        agent.as_object_mut().unwrap().remove("id");
    }
    stated
}

/// An approval creates each task of the document with all that the document
/// says of it, and starts the goal.
#[tokio::test]
async fn an_approval_creates_every_task_and_starts_the_goal() {
    let (_dir, h) = planner().await;
    let goal = h.planning_goal().await;
    let document = saved(&h, save(&goal.id, 0, THREE)).await;
    assert_eq!(document.problems, []);

    let approval = approved(&h, &goal.id, 1).await;

    assert_eq!(approval.status, GoalStatus::Active);
    let keys: Vec<&str> = approval.tasks.iter().map(|t| t.key.as_str()).collect();
    assert_eq!(keys, ["ui", "store", "docs"]);
    let started: GoalDto = h.get(&format!("/v1/goals/{}", goal.id)).await;
    assert_eq!(started.status, GoalStatus::Active);
    assert_eq!(tasks(&h, &goal.id).await.len(), 3);

    let [ui, store, docs] = [0, 1, 2].map(|at: usize| approval.tasks[at].id.clone());
    let ui: TaskDto = task(&h, &ui).await;
    assert_eq!(ui.title, "Show the widget");
    assert_eq!(
        ui.description,
        "## Objective\n\nA widget shows.\n\n## Criteria\n\n1. It shows.\n\n\
         ## Interfaces\n\nThe route of `store`.\n\n## Out of scope\n\nThe colours."
    );
    assert_eq!(ui.status, TaskStatus::Pending);
    assert_eq!(ui.repo_id, started.repository.id);
    let mut upstream = ui.depends_on.clone();
    upstream.sort();
    let mut expected = vec![store.clone(), docs.clone()];
    expected.sort();
    assert_eq!(upstream, expected);
    let develop = &ui.agents[0];
    assert_eq!(develop.step, "develop");
    assert_eq!(develop.model, "stub:one");
    assert_eq!(develop.effort.as_deref(), Some("high"));
    // The merge column runs in this agent's session, and adds its skill.
    assert_eq!(develop.skills, ["documentation", "coding", "merge"]);
    assert_eq!(
        develop.brief.as_deref(),
        Some("Read the store first.\nThen the page.")
    );
    assert_eq!(ui.agents[1].step, "review");

    let store = task(&h, &store).await;
    assert_eq!((store.host.as_str(), store.host_pending), ("local", false));
    let docs = task(&h, &docs).await;
    assert!(
        docs.host_pending,
        "the daemon chooses the host at the start"
    );
    assert_eq!(docs.depends_on, Vec::<String>::new());
}

/// A task of the document is what a task creation makes of the same values.
#[tokio::test]
async fn a_task_is_what_a_task_creation_makes_of_it() {
    let (_dir, h) = planner().await;
    let repo = h.repository(&h.at("repo")).await;
    let goal: GoalDto = h
        .create_goal(
            json!({"title": "Ship it", "description": "", "repository_id": repo.id,
                    "model": "stub:one"}),
        )
        .await;
    let text = plan("Host: local", "Host: local");
    let document = saved(&h, save(&goal.id, 0, &text)).await;
    assert_eq!(document.problems, []);

    let approval = approved(&h, &goal.id, 1).await;
    let created: TaskDto = h
        .json(
            post_json(
                &format!("/v1/goals/{}/tasks", goal.id),
                json!({
                    "title": "Store the widget",
                    "description": "## Objective\n\nA widget is stored.\n\n## Criteria\n\n\
                        1. It is stored.\n\n## Interfaces\n\nNone\n\n## Out of scope\n\nNone",
                    "repo_id": repo.id,
                    "host": "local",
                    "agents": [
                        {"step": "develop", "model": "stub:one", "effort": "low",
                            "skills": ["coding"]},
                        {"step": "review", "model": "stub:one"},
                    ],
                }),
            ),
            StatusCode::CREATED,
        )
        .await;

    let planned = task(&h, &approval.tasks[0].id).await;
    let created = task(&h, &created.id).await;
    assert_eq!(stated(&planned), stated(&created));
    assert_eq!(planned.repo_id, repo.id);
}

/// A task of a plan names no repository: it takes the one of its goal.
#[tokio::test]
async fn each_task_of_a_plan_works_in_the_repository_of_the_goal() {
    let (_dir, h) = planner().await;
    let goal = h.planning_goal().await;
    saved(&h, save(&goal.id, 0, THREE)).await;

    let approval = approved(&h, &goal.id, 1).await;

    for created in &approval.tasks {
        assert_eq!(task(&h, &created.id).await.repo_id, goal.repository_id);
    }
    assert_eq!(approval.tasks.len(), 3);
}

/// A revision from before a goal had one repository was saved with no
/// problem: the approval checks it again and refuses its line.
#[tokio::test]
async fn an_old_revision_with_a_repository_line_is_refused_at_the_approval() {
    let (_dir, h) = planner().await;
    let goal = h.planning_goal().await;
    h.store
        .save_plan_document(NewPlanRevision {
            goal_id: goal.id.clone(),
            base_revision: 0,
            author: PlanDocumentAuthor::User,
            text: plan("Host: local", "Repository: repo\nHost: local"),
            problems: Vec::new(),
        })
        .await
        .unwrap();

    let why = refused(&h, &goal.id, 1).await;

    assert!(
        why.ends_with("line 7: a goal has one repository; remove this `Repository:` line"),
        "{why}"
    );
}

/// The call is the user's: no agent of the goal or of another one approves.
#[tokio::test]
async fn only_the_user_approves() {
    let (_dir, h) = planner().await;
    let cast = h.cast().await;
    saved(&h, save(&cast.goal.id, 0, PLAN)).await;
    let orchestrator = h.orchestrator_session(&cast.goal).await;
    let agent = h.agent_session(&cast, "develop").await;
    let repo = h.repository(&h.at("other")).await;
    let other = h.goal_on(&repo, test_pin()).await;
    let stranger = h.orchestrator_session(&other).await;

    for session in [&orchestrator, &agent, &stranger] {
        let refusal = h
            .error(
                by(session, approve(&cast.goal.id, 1)),
                StatusCode::FORBIDDEN,
            )
            .await;
        assert_eq!(refusal.error.message, "only the user may approve the plan");
    }
    let after: GoalDto = h.get(&format!("/v1/goals/{}", cast.goal.id)).await;
    assert_eq!(after.status, GoalStatus::Planning);
}

/// Only the last revision, with a task and with no problem, starts a goal.
#[tokio::test]
async fn a_revision_that_cannot_start_the_goal_is_refused() {
    let (_dir, h) = planner().await;
    let goal = h.planning_goal().await;
    let why = refused(&h, &goal.id, 0).await;
    assert!(why.contains("no plan document"), "{why}");

    saved(&h, save(&goal.id, 0, PLAN)).await;
    let broken = plan("Effort: low", "Effort: absurd");
    let document = saved(&h, save(&goal.id, 1, &broken)).await;
    for stale in [1, 3] {
        let why = refused(&h, &goal.id, stale).await;
        assert!(why.contains("at revision 2"), "{why}");
    }
    let why = refused(&h, &goal.id, 2).await;
    let problem = &document.problems[0];
    let line = format!("line {}: {}", problem.line, problem.message);
    assert!(why.ends_with(&line), "{why}");

    let empty = &PLAN[..PLAN.find("## Task").unwrap()];
    saved(&h, save(&goal.id, 2, empty)).await;
    let why = refused(&h, &goal.id, 3).await;
    assert!(why.contains("has no task"), "{why}");
}

/// A goal that left planning takes no approval, and of two approvals at once
/// one creates the tasks.
#[tokio::test]
async fn a_goal_is_approved_once() {
    let (_dir, h) = planner().await;
    let goal = h.planning_goal().await;
    saved(&h, save(&goal.id, 0, PLAN)).await;

    let (one, two) = tokio::join!(h.send(approve(&goal.id, 1)), h.send(approve(&goal.id, 1)));
    let mut statuses = [one.0, two.0];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CONFLICT]);
    let refusal = h.error(approve(&goal.id, 1), StatusCode::CONFLICT).await;
    assert_eq!(refusal.error.message, "goal is active, expected planning");
    assert_eq!(tasks(&h, &goal.id).await.len(), 1);
}

/// The catalogs can change after a save: the approval checks the document
/// again, as the author of its save, and its own revision keeps no problem.
#[tokio::test]
async fn an_approval_checks_the_document_again() {
    let (_dir, h) = planner().await;
    let goal = h.planning_goal().await;
    let orchestrator = h.orchestrator_session(&goal).await;
    let switch =
        |model: &str, on: bool| put_json("/v1/models/enabled", json!({"id": model, "enabled": on}));
    // One model stays on, whatever this test turns off.
    let _: Value = h.json(switch("stub:two", true), StatusCode::OK).await;
    let whole = saved(&h, by(&orchestrator, save(&goal.id, 0, PLAN))).await;
    assert_eq!(whole.problems, []);

    let _: Value = h.json(switch("stub:one", false), StatusCode::OK).await;
    let why = refused(&h, &goal.id, 1).await;
    assert!(why.contains("line 17: "), "{why}");
    let kept: PlanDocumentDto = h.get(&uri(&goal.id)).await;
    assert_eq!(kept.problems, []);

    let _: Value = h.json(switch("stub:one", true), StatusCode::OK).await;
    let document = "---\nname: juggling\ndescription: Juggles.\n---\nJuggle.";
    let _: Value = h
        .json(
            post_json(
                "/v1/skills",
                json!({"name": "juggling", "document": document}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let text = plan("Skills: coding", "Skills: juggling");
    let whole = saved(&h, save(&goal.id, 1, &text)).await;
    assert_eq!(whole.problems, []);
    let (status, _) = h.send(delete("/v1/skills/juggling")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let why = refused(&h, &goal.id, 2).await;
    assert!(
        why.ends_with("line 19: no skill is called juggling"),
        "{why}"
    );

    // The user can name a model that is off, in a save and so in its approval.
    let _: Value = h.json(switch("stub:one", false), StatusCode::OK).await;
    let theirs = saved(&h, save(&goal.id, 2, PLAN)).await;
    assert_eq!(theirs.problems, []);
    approved(&h, &goal.id, 3).await;
}

/// Each read of the document names the approved revision, the approval is one
/// event of the document, and no save comes after it.
#[tokio::test]
async fn the_approved_revision_is_recorded_and_takes_no_save() {
    let (_dir, h) = planner().await;
    let goal = h.planning_goal().await;
    let orchestrator = h.orchestrator_session(&goal).await;
    saved(&h, save(&goal.id, 0, THREE)).await;
    let last = saved(&h, save(&goal.id, 1, PLAN)).await;
    assert_eq!(last.approved_revision, None);
    let mut events = h.bus.subscribe();

    approved(&h, &goal.id, 2).await;

    let told = next_event(&mut events, |event| {
        // The event of the save itself can still be on its way.
        matches!(&event.event, DomainEvent::PlanDocumentUpdated(document)
            if document.approved_revision.is_some())
    })
    .await;
    let read: PlanDocumentDto = h.get(&uri(&goal.id)).await;
    assert_eq!((read.revision, read.approved_revision), (2, Some(2)));
    assert_eq!(read.text, PLAN);
    let DomainEvent::PlanDocumentUpdated(told) = told.event else {
        unreachable!()
    };
    assert_eq!(
        serde_json::to_value(&told).unwrap(),
        serde_json::to_value(&read).unwrap()
    );
    let older: PlanDocumentDto = h.get(&format!("{}?revision=1", uri(&goal.id))).await;
    assert_eq!((older.revision, older.approved_revision), (1, Some(2)));

    h.error(save(&goal.id, 2, THREE), StatusCode::CONFLICT)
        .await;
    let late = by(&orchestrator, save(&goal.id, 2, THREE));
    h.error(late, StatusCode::CONFLICT).await;
}

/// A plan of one task for this daemon and `far` tasks for the host `far`,
/// with the first task last in line.
fn far_plan(p: &Pair, far: usize) -> String {
    let (head, task) = PLAN.split_at(PLAN.find("## Task").unwrap());
    let task = task.replace("Effort: low\nSkills: coding\n", "");
    let mut text = format!("{head}{}\n", task.replace("stub:one", "stub:test-model"));
    for at in 1..=far {
        let title = format!("## Task far-{at}: Far {at}");
        text += &task
            .replace("## Task store: Store the widget", &title)
            .replace("Host: local", "Host: far\nDepends on: store")
            .replace("stub:one", &p.model);
        text += "\n";
    }
    text
}

/// A pair with a goal whose plan has `far` far tasks.
async fn far_goal(far: usize) -> (Pair, GoalDto) {
    let p = pair().await;
    let (_repo, goal) = both_hold(&p).await;
    forge_repository(&p.far, "theirs", "acme/widgets").await;
    let document = saved(&p.local, save(&goal.id, 0, &far_plan(&p, far))).await;
    assert_eq!(document.problems, []);
    (p, goal)
}

/// The tasks that the far daemon holds, whatever goal they name.
async fn on_far(p: &Pair) -> Vec<TaskDto> {
    p.far.tasks("/v1/tasks").await
}

/// A task that names a far host is a draft on its worker, as the one of a
/// task creation is, with the same id on both daemons.
#[tokio::test]
async fn a_far_task_is_what_a_task_creation_makes_on_that_host() {
    let (p, goal) = far_goal(1).await;
    let creation = |goal: &GoalDto, description: &str, upstream: &str| {
        let extra = json!({"host": "far", "description": description, "depends_on": [upstream]});
        crate::far_tasks::task_body(goal, "Far 1", &p.model, extra)
    };

    let approval = approved(&p.local, &goal.id, 1).await;

    let (store, far) = (&approval.tasks[0], &approval.tasks[1]);
    assert_eq!(far.key, "far-1");
    let planned = task(&p.local, &far.id).await;
    assert_eq!(planned.host, "far");
    assert_eq!(planned.depends_on, std::slice::from_ref(&store.id));
    let there = on_far(&p).await;
    assert_eq!(there.len(), 1);
    assert_eq!(there[0].id, far.id);
    assert_eq!(there[0].branch, planned.branch);

    let created: TaskDto = p
        .local
        .json(
            post_json(
                &format!("/v1/goals/{}/tasks", goal.id),
                creation(&goal, &planned.description, &store.id),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(stated(&planned), stated(&created));
}

/// A worker that refuses one draft refuses the whole plan: no task is made
/// here, and the draft that another task has already is revoked.
#[tokio::test]
async fn a_plan_that_a_worker_refuses_creates_nothing() {
    let (p, goal) = far_goal(2).await;
    p.front.hold_after("create remote task");
    let approval = p.local.send(approve(&goal.id, 1));
    let second_is_refused = async {
        eventually(TIMEOUT, "the first draft to be made", async || {
            p.front.waiting() == 1
        })
        .await;
        p.front.conflict_next("create remote task");
        p.front.release_kind("create remote task");
    };
    let ((status, body), ()) = tokio::join!(approval, second_is_refused);

    let body = String::from_utf8_lossy(&body).into_owned();
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("a race"), "{body}");
    nothing_started(&p.local, &goal.id).await;
    eventually(TIMEOUT, "the first draft to be revoked", async || {
        let there = on_far(&p).await;
        there.len() == 1 && there[0].status == TaskStatus::Cancelled
    })
    .await;

    // The same revision starts the goal once the worker takes its drafts.
    let approval = approved(&p.local, &goal.id, 1).await;
    assert_eq!(approval.tasks.len(), 3);
    assert_eq!(tasks(&p.local, &goal.id).await.len(), 3);
}

/// A save that comes while the drafts go out makes the revision an old one:
/// the approval creates nothing, and gives its draft up.
#[tokio::test]
async fn a_save_during_an_approval_refuses_it() {
    let (p, goal) = far_goal(1).await;
    p.front.hold_after("create remote task");
    let save_meanwhile = async {
        eventually(TIMEOUT, "the draft to be made", async || {
            p.front.waiting() == 1
        })
        .await;
        saved(&p.local, save(&goal.id, 1, &far_plan(&p, 2))).await;
        p.front.release_kind("create remote task");
    };
    let (why, _) = tokio::join!(
        p.local.error(approve(&goal.id, 1), StatusCode::CONFLICT),
        save_meanwhile
    );

    assert!(
        why.error.message.contains("at revision 2"),
        "{}",
        why.error.message
    );
    nothing_started(&p.local, &goal.id).await;
    eventually(TIMEOUT, "the draft to be revoked", async || {
        let there = on_far(&p).await;
        there.len() == 1 && there[0].status == TaskStatus::Cancelled
    })
    .await;
}

/// Another worker answers at the host than the one the draft was made for: the
/// approval creates nothing, and the draft is revoked on the worker that has it.
#[tokio::test]
async fn a_draft_that_another_worker_took_is_revoked_there() {
    let (p, goal) = far_goal(1).await;
    // The daemon reads worker A at the endpoint. The draft reaches worker B.
    let mut protocol: Value = p.far.get("/v1/remote-tasks/protocol").await;
    protocol["daemon_id"] = json!("worker-a");
    *p.front.protocol_override.lock().unwrap() = Some(protocol);

    // A worker of this release checks the name, and makes no copy.
    let why = refused(&p.local, &goal.id, 1).await;
    assert!(why.contains("another worker than worker-a"), "{why}");
    assert!(why.contains("host far"), "{why}");
    assert!(on_far(&p).await.is_empty());

    // One that does not check it takes the draft.
    p.front
        .unnamed_worker
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let why = refused(&p.local, &goal.id, 1).await;

    assert!(why.contains("another worker than worker-a"), "{why}");
    let there = on_far(&p).await;
    assert_eq!(there.len(), 1);

    // The endpoint tells who it is, and so the revoke can go out.
    *p.front.protocol_override.lock().unwrap() = None;
    eventually(TIMEOUT, "the draft to be revoked", async || {
        on_far(&p).await[0].status == TaskStatus::Cancelled
    })
    .await;
    eventually(TIMEOUT, "each record of the draft to go", async || {
        let kept = p.local.store.revoked_task_copies("far").await.unwrap();
        kept.is_empty()
    })
    .await;
}

/// A lost answer of a worker is no refusal, as in a task creation: the plan
/// starts, and the host gets the same draft again.
#[tokio::test]
async fn a_lost_answer_of_a_worker_starts_the_plan() {
    let (p, goal) = far_goal(1).await;
    p.front.lose_next("create remote task");

    let approval = approved(&p.local, &goal.id, 1).await;

    let far = &approval.tasks[1].id;
    eventually(TIMEOUT, "the worker's answer to be recorded", async || {
        !task(&p.local, far).await.branch.is_empty()
    })
    .await;
    let there = on_far(&p).await;
    assert_eq!(there.len(), 1);
    assert_eq!((&there[0].id, there[0].status), (far, TaskStatus::Pending));
}

/// The scheduler starts each task of the plan, and its orchestrator hears once
/// that the plan started, with the id of each task beside its key.
#[tokio::test]
async fn an_approval_starts_the_tasks_and_tells_the_orchestrator() {
    let h = harness().scheduler().await;
    h.git_repo("repo");
    let goal = h.planning_goal().await;
    h.notify_goal(&goal.id);
    let orchestrator = eventually_some(TIMEOUT, "the orchestrator to be idle", || async {
        let session = h.sessions_of_goal(&goal.id).await.pop()?;
        (session.status() == SessionStatus::Idle).then_some(session)
    })
    .await;
    let text = plan("Effort: low\nSkills: coding\n", "").replace("stub:one", &test_pin().model);
    let document = saved(&h, save(&goal.id, 0, &text)).await;
    assert_eq!(document.problems, []);

    let approval = approved(&h, &goal.id, 1).await;

    let created = &approval.tasks[0];
    let line = format!("- `store`: task `{}`", created.id);
    eventually(
        TIMEOUT,
        "the orchestrator to hear of the start",
        async || h.prompted(&orchestrator).contains(&line),
    )
    .await;
    assert!(
        h.prompted(&orchestrator)
            .contains("The user approved revision 1 of the plan document. The plan started.")
    );
    eventually(TIMEOUT, "the task to start", async || {
        h.status(&created.id).await == TaskStatus::InProgress
    })
    .await;
    for _ in 0..3 {
        h.notify_goal(&goal.id);
        h.flush_scheduler().await;
    }
    assert_eq!(h.prompted(&orchestrator).matches(&line).count(), 1);
}

/// With no live orchestrator at the approval, the news waits for the one that
/// the scheduler puts back.
#[tokio::test]
async fn the_news_of_an_approval_waits_for_a_live_orchestrator() {
    let h = harness().scheduler().await;
    h.git_repo("repo");
    let goal = h.planning_goal().await;
    let text = plan("Effort: low\nSkills: coding\n", "").replace("stub:one", &test_pin().model);
    saved(&h, save(&goal.id, 0, &text)).await;
    assert!(h.sessions_of_goal(&goal.id).await.is_empty());

    let approval = approved(&h, &goal.id, 1).await;

    let line = format!("- `store`: task `{}`", approval.tasks[0].id);
    eventually(TIMEOUT, "a later orchestrator to hear of it", async || {
        let sessions = h.sessions_of_goal(&goal.id).await;
        sessions
            .iter()
            .filter(|session| session.task_id.is_none())
            .any(|session| h.told(&session.id).contains(&line))
    })
    .await;
}

/// A task that is in the goal already starts with the plan, so one with a
/// column that nobody works refuses the approval by the name of the column.
#[tokio::test]
async fn a_task_with_no_agent_on_a_column_refuses_the_approval() {
    let (_dir, h) = planner().await;
    let cast = h.cast().await;
    h.unstaff_column(&cast.task, "review").await;
    saved(&h, save(&cast.goal.id, 0, PLAN)).await;

    let refusal = h
        .error(approve(&cast.goal.id, 1), StatusCode::CONFLICT)
        .await;

    let why = refusal.error.message;
    assert!(why.contains("has no agent on column review"), "{why}");
    assert_eq!(tasks(&h, &cast.goal.id).await.len(), 1);
}
