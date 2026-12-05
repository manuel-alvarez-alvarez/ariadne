//! A task with no running agent moves to another host (037):
//! `POST /v1/tasks/{id}/move`.

use axum::http::StatusCode;
use serde_json::{Value, json};

use ariadne_api::goals::GoalDto;
use ariadne_api::hosts::{HostDto, HostStatus};
use ariadne_api::stream::DomainEvent;
use ariadne_api::tasks::{LOCAL_HOST, TaskDto};
use ariadne_core::{Actor, TaskStatus};

use crate::common::{Harness, TIMEOUT, eventually, harness, post, post_json};
use crate::far_tasks::{
    Front, Pair, activate, back, forge_repository, go_away, goal_on, host, pair, pair_limited,
    task, task_body,
};
use crate::host_load::FULL;

/// A pair whose daemons hold the same repository, with a goal on it, and
/// the goal's daemon listing the models of the far one.
async fn setup() -> (Pair, GoalDto) {
    on(pair().await).await
}

async fn on(p: Pair) -> (Pair, GoalDto) {
    p.local.state.agent_registry.discover().await;
    let repo = forge_repository(&p.local, "source", "owner/moves").await;
    forge_repository(&p.far, "worker", "owner/moves").await;
    let goal = goal_on(&p.local, &repo).await;
    (p, goal)
}

async fn create(p: &Pair, goal: &GoalDto, title: &str, extra: Value) -> TaskDto {
    p.local
        .json(
            post_json(
                &format!("/v1/goals/{}/tasks", goal.id),
                task_body(goal, title, &p.model, extra),
            ),
            StatusCode::CREATED,
        )
        .await
}

fn move_to(id: &str, host: Option<&str>) -> axum::http::Request<axum::body::Body> {
    let body = match host {
        Some(host) => json!({ "host": host }),
        None => json!({}),
    };
    post_json(&format!("/v1/tasks/{id}/move"), body)
}

async fn moved(h: &Harness, id: &str, host: Option<&str>) -> TaskDto {
    h.json(move_to(id, host), StatusCode::OK).await
}

async fn refused(h: &Harness, id: &str, host: Option<&str>, status: StatusCode) -> String {
    h.error(move_to(id, host), status).await.error.message
}

/// The copy of task `id` on `far`, once it is `status`.
async fn until_copy_is(far: &Harness, id: &str, status: TaskStatus) {
    eventually(TIMEOUT, "the copy on the host in the status", async || {
        task(far, id).await.status == status
    })
    .await;
}

/// The staffing of a task, as what moves with it.
fn staffing(task: &TaskDto) -> Vec<(String, String)> {
    task.agents
        .iter()
        .map(|agent| (agent.step.clone(), agent.model.clone()))
        .collect()
}

#[tokio::test]
async fn a_local_task_moves_to_a_far_host_with_its_id_ticket_agents_and_dependencies() {
    let (p, goal) = setup().await;
    let upstream = create(&p, &goal, "Upstream", json!({"host": LOCAL_HOST})).await;
    let mover = create(
        &p,
        &goal,
        "Mover",
        json!({"host": LOCAL_HOST, "description": "The ticket.", "depends_on": [upstream.id]}),
    )
    .await;
    let mut events = p.local.state.events.subscribe();

    let answer = moved(&p.local, &mover.id, Some("far")).await;

    assert_eq!(answer.id, mover.id);
    assert_eq!(answer.host, "far");
    assert_eq!(answer.status, TaskStatus::Pending);
    assert_eq!(answer.title, "Mover");
    assert_eq!(answer.description, "The ticket.");
    assert_eq!(answer.goal_id.as_ref(), Some(&goal.id));
    assert_eq!(answer.depends_on, vec![upstream.id.clone()]);
    assert_eq!(staffing(&answer), staffing(&mover));
    let copy = task(&p.far, &mover.id).await;
    assert_eq!(copy.title, "Mover");
    assert_eq!(staffing(&copy), staffing(&mover));
    assert!(!copy.execution_context.unwrap().authorized);
    let listed: Vec<TaskDto> = p.local.get(&format!("/v1/tasks?goal={}", goal.id)).await;
    let listed = listed.iter().find(|t| t.id == mover.id).unwrap();
    assert_eq!(listed.host, "far");
    let published = loop {
        let event = events.recv().await.unwrap();
        if let DomainEvent::TaskUpdated(update) = event.event
            && update.task.id == mover.id
        {
            break update.task;
        }
    };
    assert_eq!(published.host, "far", "the event stream gives the new host");

    // The upstream moves too, and the dependent still waits on it.
    let upstream = moved(&p.local, &upstream.id, Some("far")).await;
    assert_eq!(upstream.host, "far");
    assert_eq!(
        task(&p.local, &mover.id).await.depends_on,
        vec![upstream.id.clone()]
    );
}

#[tokio::test]
async fn a_far_task_moves_to_this_daemon_and_its_copy_on_the_host_is_cancelled() {
    let (p, goal) = setup().await;
    let mover = create(&p, &goal, "Home", json!({"host": "far"})).await;

    let answer = moved(&p.local, &mover.id, Some(LOCAL_HOST)).await;

    assert_eq!(answer.id, mover.id);
    assert_eq!(answer.host, LOCAL_HOST);
    assert_eq!(answer.status, TaskStatus::Pending);
    assert_eq!(answer.title, "Home");
    assert_eq!(staffing(&answer), staffing(&mover));
    until_copy_is(&p.far, &mover.id, TaskStatus::Cancelled).await;
    assert!(
        p.local
            .store
            .revoked_task_copies("far")
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn an_omitted_host_places_the_task_on_another_host() {
    let (p, goal) = setup().await;
    let mover = create(&p, &goal, "Anywhere", json!({"host": LOCAL_HOST})).await;
    assert_eq!(moved(&p.local, &mover.id, None).await.host, "far");
    assert_eq!(moved(&p.local, &mover.id, None).await.host, LOCAL_HOST);
}

/// The copy on a host that does not answer is revoked. It is cancelled when
/// the host answers again, and it never gets authorization meanwhile.
#[tokio::test]
async fn a_move_off_an_unreachable_host_revokes_its_copy_until_the_host_answers() {
    let (p, goal) = setup().await;
    let mover = create(&p, &goal, "Stranded", json!({"host": "far"})).await;
    go_away(&p).await;

    let answer = moved(&p.local, &mover.id, Some(LOCAL_HOST)).await;

    assert_eq!(answer.host, LOCAL_HOST);
    let revoked = p.local.store.revoked_task_copies("far").await.unwrap();
    assert_eq!(revoked.len(), 1);
    assert_eq!(revoked[0].task_id, mover.id);
    activate(&p.local, &goal).await;
    back(&p).await;
    until_copy_is(&p.far, &mover.id, TaskStatus::Cancelled).await;
    let copy = task(&p.far, &mover.id).await;
    assert!(!copy.execution_context.unwrap().authorized);
    eventually(TIMEOUT, "the revoked copy is forgotten", async || {
        p.local
            .store
            .revoked_task_copies("far")
            .await
            .unwrap()
            .is_empty()
    })
    .await;
    assert_eq!(task(&p.local, &mover.id).await.host, LOCAL_HOST);
}

#[tokio::test]
async fn a_task_moves_back_to_a_host_that_ran_it_before() {
    let (p, goal) = setup().await;
    let mover = create(&p, &goal, "Round trip", json!({"host": "far"})).await;
    moved(&p.local, &mover.id, Some(LOCAL_HOST)).await;
    until_copy_is(&p.far, &mover.id, TaskStatus::Cancelled).await;

    let answer = moved(&p.local, &mover.id, Some("far")).await;

    assert_eq!(answer.host, "far");
    assert_eq!(answer.status, TaskStatus::Pending);
    let copy = task(&p.far, &mover.id).await;
    assert_eq!(copy.status, TaskStatus::Pending);
    assert!(!copy.execution_context.unwrap().authorized);
    activate(&p.local, &goal).await;
    eventually(TIMEOUT, "the new copy gets authorization", async || {
        task(&p.far, &mover.id)
            .await
            .execution_context
            .unwrap()
            .authorized
    })
    .await;
}

/// A failed task starts again on the column it failed in, on its new host.
#[tokio::test]
async fn a_failed_task_starts_on_its_current_column_on_the_new_host() {
    let (p, goal) = setup().await;
    activate(&p.local, &goal).await;
    let column = goal.steps[1].id.clone();
    let mover = create(&p, &goal, "Second column", json!({"host": "far"})).await;
    eventually(TIMEOUT, "the copy gets authorization", async || {
        task(&p.far, &mover.id).await.status == TaskStatus::Ready
    })
    .await;
    let store = &p.far.store;
    store.start_first_step(&mover.id).await.unwrap();
    store
        .move_step(&mover.id, &column, Actor::Agent, "done", None)
        .await
        .unwrap();
    store
        .transition_task(
            &mover.id,
            TaskStatus::Failed,
            Actor::Agent,
            Some("broke"),
            None,
        )
        .await
        .unwrap();
    eventually(TIMEOUT, "the failure reaches this daemon", async || {
        task(&p.local, &mover.id).await.status == TaskStatus::Failed
    })
    .await;

    moved(&p.local, &mover.id, Some(LOCAL_HOST)).await;

    let store = &p.local.store;
    store
        .transition_task(&mover.id, TaskStatus::Ready, Actor::Daemon, None, None)
        .await
        .unwrap();
    let started = store.start_first_step(&mover.id).await.unwrap();
    assert_eq!(started.step.as_ref(), Some(&column));
}

/// A failed local task starts on the column it failed in, on its worker.
#[tokio::test]
async fn a_failed_local_task_starts_on_its_current_column_on_its_worker() {
    let (p, goal) = setup().await;
    activate(&p.local, &goal).await;
    let column = goal.steps[1].id.clone();
    let mover = create(&p, &goal, "Failed here", json!({"host": LOCAL_HOST})).await;
    let store = &p.local.store;
    store
        .transition_task(&mover.id, TaskStatus::Ready, Actor::Daemon, None, None)
        .await
        .unwrap();
    store.start_first_step(&mover.id).await.unwrap();
    store
        .move_step(&mover.id, &column, Actor::Agent, "done", None)
        .await
        .unwrap();
    store
        .transition_task(
            &mover.id,
            TaskStatus::Failed,
            Actor::Agent,
            Some("broke"),
            None,
        )
        .await
        .unwrap();

    moved(&p.local, &mover.id, Some("far")).await;

    until_copy_is(&p.far, &mover.id, TaskStatus::Ready).await;
    let started = p.far.store.start_first_step(&mover.id).await.unwrap();
    assert_eq!(started.step.as_ref(), Some(&column));
}

/// A task that the source authorized, and that waits for its held host to
/// start it, moves.
#[tokio::test]
async fn a_ready_task_that_waits_on_a_held_host_moves() {
    let (p, goal) = on(pair_limited(FULL).await).await;
    eventually(TIMEOUT, "far held", async || {
        host(&p.local, "far").await.held
    })
    .await;
    let mover = create(&p, &goal, "Held", json!({"host": "far"})).await;
    activate(&p.local, &goal).await;
    eventually(TIMEOUT, "the task waits on its host", async || {
        task(&p.local, &mover.id).await.status == TaskStatus::Ready
    })
    .await;

    let answer = moved(&p.local, &mover.id, Some(LOCAL_HOST)).await;

    assert_eq!(answer.host, LOCAL_HOST);
    until_copy_is(&p.far, &mover.id, TaskStatus::Cancelled).await;
}

#[tokio::test]
async fn a_task_in_another_status_cannot_move() {
    let (p, goal) = setup().await;
    let mover = create(&p, &goal, "Gone", json!({"host": LOCAL_HOST})).await;
    let _: TaskDto = p
        .local
        .json(
            post(&format!("/v1/tasks/{}/cancel", mover.id)),
            StatusCode::OK,
        )
        .await;
    let reason = refused(&p.local, &mover.id, Some("far"), StatusCode::CONFLICT).await;
    assert!(reason.contains("cancelled task cannot move"), "{reason}");
    let running = create(&p, &goal, "Running", json!({"host": LOCAL_HOST})).await;
    activate(&p.local, &goal).await;
    p.local
        .store
        .transition_task(&running.id, TaskStatus::Ready, Actor::Daemon, None, None)
        .await
        .unwrap();
    p.local.store.start_first_step(&running.id).await.unwrap();
    let reason = refused(&p.local, &running.id, Some("far"), StatusCode::CONFLICT).await;
    assert!(reason.contains("in_progress task cannot move"), "{reason}");
    assert_eq!(task(&p.local, &running.id).await.host, LOCAL_HOST);
}

#[tokio::test]
async fn a_move_the_new_host_cannot_take_is_refused_and_changes_nothing() {
    let (p, goal) = setup().await;
    let mover = create(&p, &goal, "Stay", json!({"host": LOCAL_HOST})).await;
    let reason = refused(
        &p.local,
        &mover.id,
        Some("nowhere"),
        StatusCode::BAD_REQUEST,
    )
    .await;
    assert!(reason.contains("unknown host nowhere"), "{reason}");
    let reason = refused(&p.local, &mover.id, Some("dead"), StatusCode::CONFLICT).await;
    assert!(reason.contains("host dead is"), "{reason}");
    let reason = refused(&p.local, &mover.id, Some(LOCAL_HOST), StatusCode::CONFLICT).await;
    assert!(reason.contains("already on host local"), "{reason}");
    p.far
        .store
        .set_model_enabled(&p.model, false)
        .await
        .unwrap();
    let reason = refused(&p.local, &mover.id, Some("far"), StatusCode::BAD_REQUEST).await;
    assert!(reason.contains("turned off"), "{reason}");
    let after = task(&p.local, &mover.id).await;
    assert_eq!(after.host, LOCAL_HOST);
    assert_eq!(after.status, TaskStatus::Pending);
    assert_eq!(staffing(&after), staffing(&mover));
    let (status, _) = p
        .far
        .send(crate::common::get(&format!("/v1/tasks/{}", mover.id)))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "the host got no copy");
}

/// A third daemon, `far2`, beside the pair, holding the same repository.
async fn add_far2(p: &Pair) -> (Harness, Front) {
    let far2 = harness().await;
    forge_repository(&far2, "worker2", "owner/moves").await;
    let front = Front::default();
    let address = front.serve(&far2).await;
    let _: HostDto = p
        .local
        .json(
            post_json(
                "/v1/hosts",
                json!({"name": "far2", "endpoint": format!("http://{address}")}),
            ),
            StatusCode::CREATED,
        )
        .await;
    eventually(TIMEOUT, "the host far2 is ready", async || {
        let hosts: Vec<HostDto> = p.local.get("/v1/hosts").await;
        hosts
            .iter()
            .any(|h| h.name == "far2" && h.status == HostStatus::Ready)
    })
    .await;
    (far2, front)
}

#[tokio::test]
async fn a_far_task_moves_to_another_far_host() {
    let (p, goal) = setup().await;
    let (far2, _front) = add_far2(&p).await;
    let mover = create(&p, &goal, "Across", json!({"host": "far"})).await;

    let answer = moved(&p.local, &mover.id, Some("far2")).await;

    assert_eq!(answer.host, "far2");
    assert_eq!(answer.id, mover.id);
    assert_eq!(staffing(&answer), staffing(&mover));
    let copy = task(&far2, &mover.id).await;
    assert_eq!(copy.status, TaskStatus::Pending);
    until_copy_is(&p.far, &mover.id, TaskStatus::Cancelled).await;
    activate(&p.local, &goal).await;
    eventually(TIMEOUT, "the copy on far2 gets authorization", async || {
        task(&far2, &mover.id)
            .await
            .execution_context
            .unwrap()
            .authorized
    })
    .await;
    assert_eq!(task(&p.local, &mover.id).await.host, "far2");
}
