//! A task with no running agent moves to another host (hosts):
//! `POST /v1/tasks/{id}/move`.

use axum::http::StatusCode;
use serde_json::{Value, json};

use ariadne_api::hosts::{HostDto, HostStatus};
use ariadne_api::stream::DomainEvent;
use ariadne_api::tasks::{LOCAL_HOST, RevokeOutcome, RevokeRemoteTaskResponse, TaskDto};
use ariadne_core::{Actor, TaskStatus};

use crate::common::{
    Harness, TIMEOUT, eventually, eventually_some, harness, patch_json, post, post_json,
};
use crate::far_tasks::{
    Front, Pair, activate, back, forge_repository, go_away, host, pair, pair_limited, pair_on,
    parent_in, task, task_body,
};
use crate::host_load::FULL;

/// A pair whose daemons hold the same repository, with a parent on it, and
/// the source listing the models of the far one.
async fn setup() -> (Pair, TaskDto) {
    on(pair().await).await
}

async fn on(p: Pair) -> (Pair, TaskDto) {
    p.local.state.agent_registry.seed_default_stub().await;
    let repo = forge_repository(&p.local, "source", "owner/moves").await;
    forge_repository(&p.far, "worker", "owner/moves").await;
    let parent = parent_in(&p.local, &repo).await;
    (p, parent)
}

/// The ids of the steps that each subtask of `parent` runs.
fn subflow(parent: &TaskDto) -> Vec<String> {
    let steps = serde_json::to_value(&parent.steps[0].subflow).unwrap();
    let steps = steps.as_array().unwrap().iter();
    steps
        .map(|step| step["id"].as_str().unwrap().into())
        .collect()
}

async fn create(p: &Pair, parent: &TaskDto, title: &str, extra: Value) -> TaskDto {
    p.local
        .json(
            post_json("/v1/tasks", task_body(parent, title, &p.model, extra)),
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
    let (p, parent) = setup().await;
    let upstream = create(&p, &parent, "Upstream", json!({"host": LOCAL_HOST})).await;
    let mover = create(
        &p,
        &parent,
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
    assert_eq!(answer.parent_id.as_ref(), Some(&parent.id));
    assert_eq!(answer.depends_on, vec![upstream.id.clone()]);
    assert_eq!(staffing(&answer), staffing(&mover));
    let copy = task(&p.far, &mover.id).await;
    assert_eq!(copy.title, "Mover");
    assert_eq!(staffing(&copy), staffing(&mover));
    assert!(!copy.execution_context.unwrap().authorized);
    let listed = p
        .local
        .tasks(&format!("/v1/tasks?parent={}", parent.id))
        .await;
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
async fn an_old_task_moves_to_a_host_with_its_own_repository() {
    let p = pair().await;
    p.local.state.agent_registry.seed_default_stub().await;
    let home = forge_repository(&p.local, "widgets", "owner/widgets").await;
    let gadgets = forge_repository(&p.local, "gadgets", "owner/gadgets").await;
    let worker = forge_repository(&p.far, "far-gadgets", "owner/gadgets").await;
    let parent = parent_in(&p.local, &home).await;
    let old = create(&p, &parent, "Old task", json!({"host": LOCAL_HOST})).await;
    p.local.legacy_task_repository(&old.id, &gadgets.id).await;

    let answer = moved(&p.local, &old.id, Some("far")).await;
    assert_eq!(answer.repo_id, gadgets.id);
    assert_eq!(answer.host, "far");
    let copy = task(&p.far, &old.id).await;
    assert_eq!(copy.repo_id, worker.id);
    assert_eq!(copy.branch, old.branch);
}

#[tokio::test]
async fn a_far_task_moves_to_this_daemon_and_its_copy_on_the_host_is_cancelled() {
    let (p, parent) = setup().await;
    let mover = create(&p, &parent, "Home", json!({"host": "far"})).await;

    let answer = moved(&p.local, &mover.id, Some(LOCAL_HOST)).await;

    assert_eq!(answer.id, mover.id);
    assert_eq!(answer.host, LOCAL_HOST);
    assert_eq!(answer.status, TaskStatus::Pending);
    assert_eq!(answer.title, "Home");
    assert_eq!(staffing(&answer), staffing(&mover));
    // The old worker revoked its copy before the move answered.
    assert_eq!(task(&p.far, &mover.id).await.status, TaskStatus::Cancelled);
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
    let (p, parent) = setup().await;
    let mover = create(&p, &parent, "Anywhere", json!({"host": LOCAL_HOST})).await;
    assert_eq!(moved(&p.local, &mover.id, None).await.host, "far");
    assert_eq!(moved(&p.local, &mover.id, None).await.host, LOCAL_HOST);
}

/// The copy on a host that does not answer is revoked. It is cancelled when
/// the host answers again, and it never gets authorization meanwhile.
#[tokio::test]
async fn a_move_off_an_unreachable_host_revokes_its_copy_until_the_host_answers() {
    let (p, parent) = setup().await;
    let mover = create(&p, &parent, "Stranded", json!({"host": "far"})).await;
    go_away(&p).await;

    let answer = moved(&p.local, &mover.id, Some(LOCAL_HOST)).await;

    assert_eq!(answer.host, LOCAL_HOST);
    let revoked = p.local.store.revoked_task_copies("far").await.unwrap();
    assert_eq!(revoked.len(), 1);
    assert_eq!(revoked[0].task_id, mover.id);
    activate(&p.local, &parent).await;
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
    let (p, parent) = setup().await;
    let mover = create(&p, &parent, "Round trip", json!({"host": "far"})).await;
    moved(&p.local, &mover.id, Some(LOCAL_HOST)).await;
    assert_eq!(task(&p.far, &mover.id).await.status, TaskStatus::Cancelled);

    let answer = moved(&p.local, &mover.id, Some("far")).await;

    assert_eq!(answer.host, "far");
    assert_eq!(answer.status, TaskStatus::Pending);
    let copy = task(&p.far, &mover.id).await;
    assert_eq!(copy.status, TaskStatus::Pending);
    assert!(!copy.execution_context.unwrap().authorized);
    activate(&p.local, &parent).await;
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
    let (p, parent) = setup().await;
    activate(&p.local, &parent).await;
    let column = subflow(&parent)[1].clone();
    let mover = create(&p, &parent, "Second column", json!({"host": "far"})).await;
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
    let (p, parent) = setup().await;
    activate(&p.local, &parent).await;
    let column = subflow(&parent)[1].clone();
    let mover = create(&p, &parent, "Failed here", json!({"host": LOCAL_HOST})).await;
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
    let (p, parent) = on(pair_limited(FULL).await).await;
    eventually(TIMEOUT, "far held", async || {
        host(&p.local, "far").await.held
    })
    .await;
    let mover = create(&p, &parent, "Held", json!({"host": "far"})).await;
    activate(&p.local, &parent).await;
    eventually(TIMEOUT, "the task waits on its host", async || {
        task(&p.local, &mover.id).await.status == TaskStatus::Ready
    })
    .await;

    let answer = moved(&p.local, &mover.id, Some(LOCAL_HOST)).await;

    assert_eq!(answer.host, LOCAL_HOST);
    // The held worker revoked its copy before the move answered, so the
    // copy cannot start when the hold lifts.
    assert_eq!(task(&p.far, &mover.id).await.status, TaskStatus::Cancelled);
}

#[tokio::test]
async fn a_task_in_another_status_cannot_move() {
    let (p, parent) = setup().await;
    let mover = create(&p, &parent, "Gone", json!({"host": LOCAL_HOST})).await;
    let _: TaskDto = p
        .local
        .json(
            post(&format!("/v1/tasks/{}/cancel", mover.id)),
            StatusCode::OK,
        )
        .await;
    let reason = refused(&p.local, &mover.id, Some("far"), StatusCode::CONFLICT).await;
    assert!(reason.contains("cancelled task cannot move"), "{reason}");
    let running = create(&p, &parent, "Running", json!({"host": LOCAL_HOST})).await;
    activate(&p.local, &parent).await;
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
    let (p, parent) = setup().await;
    let mover = create(&p, &parent, "Stay", json!({"host": LOCAL_HOST})).await;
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
    let (p, parent) = setup().await;
    let (far2, _front) = add_far2(&p).await;
    let mover = create(&p, &parent, "Across", json!({"host": "far"})).await;

    let answer = moved(&p.local, &mover.id, Some("far2")).await;

    assert_eq!(answer.host, "far2");
    assert_eq!(answer.id, mover.id);
    assert_eq!(staffing(&answer), staffing(&mover));
    let copy = task(&far2, &mover.id).await;
    assert_eq!(copy.status, TaskStatus::Pending);
    until_copy_is(&p.far, &mover.id, TaskStatus::Cancelled).await;
    activate(&p.local, &parent).await;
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

/// A worker answers a revoke of its copy.
async fn revoke(far: &Harness, id: &str, move_id: &str, force: bool) -> RevokeOutcome {
    let answer: RevokeRemoteTaskResponse = far
        .json(
            post_json(
                &format!("/v1/remote-tasks/{id}/revoke"),
                json!({"move_id": move_id, "force": force}),
            ),
            StatusCode::OK,
        )
        .await;
    answer.outcome
}

/// A far subtask of `parent` that the source authorized, as its worker made it
/// ready.
async fn authorized_copy(p: &Pair, parent: &TaskDto, title: &str) -> TaskDto {
    activate(&p.local, parent).await;
    let mover = create(p, parent, title, json!({"host": "far"})).await;
    until_copy_is(&p.far, &mover.id, TaskStatus::Ready).await;
    eventually(TIMEOUT, "this daemon reads the copy ready", async || {
        task(&p.local, &mover.id).await.status == TaskStatus::Ready
    })
    .await;
    mover
}

/// Fail the far copy of `id` on `column`, as its agent would, and wait for
/// this daemon to read it.
async fn fail_on_far(p: &Pair, id: &str, column: &str) {
    let store = &p.far.store;
    store.start_first_step(id).await.unwrap();
    if task(&p.far, id).await.step.as_deref() != Some(column) {
        store
            .move_step(id, column, Actor::Agent, "done", None)
            .await
            .unwrap();
    }
    store
        .transition_task(id, TaskStatus::Failed, Actor::Agent, Some("broke"), None)
        .await
        .unwrap();
    eventually(TIMEOUT, "the failure reaches this daemon", async || {
        task(&p.local, id).await.status == TaskStatus::Failed
    })
    .await;
}

/// A copy that can start does not move off a host that does not answer:
/// nothing could stop it there.
#[tokio::test]
async fn an_authorized_copy_does_not_move_off_a_host_that_does_not_answer() {
    let (p, parent) = setup().await;
    let mover = authorized_copy(&p, &parent, "Can start").await;
    go_away(&p).await;

    let refusal = p
        .local
        .error(move_to(&mover.id, Some(LOCAL_HOST)), StatusCode::CONFLICT)
        .await;

    // A refusal, not a move that waits: the task stays as it was.
    assert_eq!(refusal.error.code, "conflict");
    assert!(
        refusal.error.message.contains("does not answer"),
        "{}",
        refusal.error.message
    );
    assert_eq!(task(&p.local, &mover.id).await.host, "far");
    assert!(
        p.local
            .store
            .revoked_task_copies("far")
            .await
            .unwrap()
            .is_empty()
    );
}

/// The worker revokes a copy in one write that a start cannot cross: a copy
/// that started is left as it is, and the move is refused.
#[tokio::test]
async fn a_copy_that_started_on_its_worker_is_not_revoked_and_does_not_move() {
    let (p, parent) = setup().await;
    let mover = authorized_copy(&p, &parent, "Started there").await;
    p.far.store.start_first_step(&mover.id).await.unwrap();

    assert_eq!(
        revoke(&p.far, &mover.id, "", false).await,
        RevokeOutcome::Running
    );
    let reason = refused(&p.local, &mover.id, Some(LOCAL_HOST), StatusCode::CONFLICT).await;

    assert!(
        reason.contains("started on host far") || reason.contains("in_progress task"),
        "{reason}"
    );
    assert_eq!(task(&p.far, &mover.id).await.status, TaskStatus::InProgress);
    assert_eq!(task(&p.local, &mover.id).await.host, "far");
}

/// An authorization under way when the move starts reaches a copy that the
/// worker revoked already, so the copy never starts.
#[tokio::test]
async fn an_authorization_under_way_never_starts_a_revoked_copy() {
    let (p, parent) = setup().await;
    let mover = create(&p, &parent, "Racing", json!({"host": "far"})).await;
    // The move may end the source's wait for the answer. The authorization
    // is sent by then, so the worker gets it all the same.
    p.front.hold_in_flight("authorize");
    activate(&p.local, &parent).await;
    eventually(TIMEOUT, "the authorization waits", async || {
        p.front.waiting() == 1
    })
    .await;

    let answer = moved(&p.local, &mover.id, Some(LOCAL_HOST)).await;
    p.front.release();

    assert_eq!(answer.host, LOCAL_HOST);
    eventually(TIMEOUT, "the authorization is over", async || {
        p.front.answers("authorize") == 1
    })
    .await;
    let copy = task(&p.far, &mover.id).await;
    assert_eq!(copy.status, TaskStatus::Cancelled);
    assert!(!copy.execution_context.unwrap().authorized);
}

/// A revoke names the move that made the copy: a revoke that arrives late,
/// after the task came back to the worker, leaves the new copy as it is. The
/// new copy runs on new agent rows, so no session of the old run resumes.
#[tokio::test]
async fn a_late_revoke_of_an_earlier_copy_leaves_the_copy_of_a_return_alone() {
    let (p, parent) = setup().await;
    let mover = authorized_copy(&p, &parent, "Ran there").await;
    fail_on_far(&p, &mover.id, &subflow(&parent)[0]).await;
    let first: Vec<String> = task(&p.far, &mover.id)
        .await
        .agents
        .into_iter()
        .map(|a| a.id)
        .collect();
    moved(&p.local, &mover.id, Some(LOCAL_HOST)).await;

    moved(&p.local, &mover.id, Some("far")).await;

    assert_eq!(
        revoke(&p.far, &mover.id, "", true).await,
        RevokeOutcome::Newer
    );
    // The parent waits for its subtasks, so the new copy may have its authorization by now.
    let copy = task(&p.far, &mover.id).await;
    assert!(
        matches!(copy.status, TaskStatus::Pending | TaskStatus::Ready),
        "{:?}",
        copy.status
    );
    assert!(copy.agents.iter().all(|a| !first.contains(&a.id)));
    eventually(TIMEOUT, "the new copy gets authorization", async || {
        task(&p.far, &mover.id)
            .await
            .execution_context
            .unwrap()
            .authorized
    })
    .await;
}

/// An edit while the draft is under way makes the move refuse the stale
/// task. The task stays as edited, and the draft is revoked.
#[tokio::test]
async fn an_edit_during_the_move_refuses_the_move() {
    let (p, parent) = setup().await;
    let mover = create(&p, &parent, "Before", json!({"host": LOCAL_HOST})).await;
    p.front.hold_before("create remote task");
    let edit = async {
        eventually(TIMEOUT, "the draft waits", async || p.front.waiting() == 1).await;
        let _: TaskDto = p
            .local
            .json(
                patch_json(
                    &format!("/v1/tasks/{}", mover.id),
                    json!({"title": "After"}),
                ),
                StatusCode::OK,
            )
            .await;
        p.front.release();
    };

    let ((status, _), ()) = tokio::join!(p.local.send(move_to(&mover.id, Some("far"))), edit);

    assert_eq!(status, StatusCode::CONFLICT);
    let after = task(&p.local, &mover.id).await;
    assert_eq!(
        (after.host.as_str(), after.title.as_str()),
        (LOCAL_HOST, "After")
    );
    until_copy_is(&p.far, &mover.id, TaskStatus::Cancelled).await;
}

/// A draft whose answer is lost is revoked: no partial copy stays.
#[tokio::test]
async fn a_draft_whose_answer_is_lost_is_revoked() {
    let (p, parent) = setup().await;
    let mover = create(&p, &parent, "Lost", json!({"host": LOCAL_HOST})).await;
    p.front.lose_next("create remote task");

    let (status, _) = p.local.send(move_to(&mover.id, Some("far"))).await;

    assert_ne!(status, StatusCode::OK);
    assert_eq!(task(&p.local, &mover.id).await.host, LOCAL_HOST);
    until_copy_is(&p.far, &mover.id, TaskStatus::Cancelled).await;
    eventually(TIMEOUT, "the draft is forgotten", async || {
        p.local
            .store
            .revoked_task_copies("far")
            .await
            .unwrap()
            .is_empty()
    })
    .await;
}

/// A task keeps its branch on every host, also after a rename.
#[tokio::test]
async fn a_renamed_task_keeps_its_branch_on_every_host() {
    let (p, parent) = setup().await;
    let mover = create(&p, &parent, "First name", json!({"host": LOCAL_HOST})).await;
    let _: TaskDto = p
        .local
        .json(
            patch_json(
                &format!("/v1/tasks/{}", mover.id),
                json!({"title": "Second name"}),
            ),
            StatusCode::OK,
        )
        .await;

    moved(&p.local, &mover.id, Some("far")).await;
    assert_eq!(task(&p.far, &mover.id).await.branch, mover.branch);
    let back = moved(&p.local, &mover.id, Some(LOCAL_HOST)).await;

    assert_eq!(back.branch, mover.branch);
    assert_eq!(back.title, "Second name");
}

/// A task that moves again before it starts keeps the column it waits to
/// start on.
#[tokio::test]
async fn a_task_moved_twice_before_it_starts_keeps_its_start_column() {
    let (p, parent) = setup().await;
    let column = subflow(&parent)[1].clone();
    let mover = authorized_copy(&p, &parent, "Twice").await;
    fail_on_far(&p, &mover.id, &column).await;
    moved(&p.local, &mover.id, Some(LOCAL_HOST)).await;

    moved(&p.local, &mover.id, Some("far")).await;

    until_copy_is(&p.far, &mover.id, TaskStatus::Ready).await;
    let started = p.far.store.start_first_step(&mover.id).await.unwrap();
    assert_eq!(started.step.as_ref(), Some(&column));
}

/// Two host names of one worker are one host: a move between them is
/// refused, so the move cannot revoke the copy it keeps.
#[tokio::test]
async fn a_move_to_another_name_of_the_same_worker_is_refused() {
    let (p, parent) = setup().await;
    let mover = create(&p, &parent, "Alias", json!({"host": "far"})).await;
    let _: HostDto = p
        .local
        .json(
            post_json(
                "/v1/hosts",
                json!({"name": "alias", "endpoint": format!("http://{}", p.address)}),
            ),
            StatusCode::CREATED,
        )
        .await;
    eventually(TIMEOUT, "the host alias is ready", async || {
        host(&p.local, "alias").await.status == HostStatus::Ready
    })
    .await;

    let reason = refused(&p.local, &mover.id, Some("alias"), StatusCode::CONFLICT).await;

    assert!(reason.contains("is the worker the task is on"), "{reason}");
    assert_eq!(task(&p.far, &mover.id).await.status, TaskStatus::Pending);
    assert_eq!(task(&p.local, &mover.id).await.host, "far");
}

/// An authorization that the source claimed before the move marked the task
/// counts: the copy can start, so it does not move off a host that does not
/// answer.
#[tokio::test]
async fn a_claimed_authorization_keeps_the_copy_on_a_host_that_does_not_answer() {
    let (p, parent) = setup().await;
    let mover = create(&p, &parent, "Claimed", json!({"host": "far"})).await;
    p.front.hold_before("authorize");
    activate(&p.local, &parent).await;
    eventually(TIMEOUT, "the authorization waits", async || {
        p.front.waiting() == 1
    })
    .await;
    go_away(&p).await;

    let reason = refused(&p.local, &mover.id, Some(LOCAL_HOST), StatusCode::CONFLICT).await;

    assert!(reason.contains("does not answer"), "{reason}");
    assert_eq!(task(&p.local, &mover.id).await.host, "far");
    p.front.release();
}

/// A revoke whose answer is lost leaves the move waiting: the task keeps its
/// mark, and the follower of the old host asks again. The worker answers the
/// same revoke the same, so the follower finishes the move.
#[tokio::test]
async fn a_lost_revoke_answer_leaves_the_move_to_the_follower_of_the_host() {
    let (p, parent) = setup().await;
    let mover = authorized_copy(&p, &parent, "Lost answer").await;
    p.front.lose_next("revoke task");

    let pending = p
        .local
        .error(move_to(&mover.id, Some(LOCAL_HOST)), StatusCode::CONFLICT)
        .await;

    assert_eq!(pending.error.code, "move_pending");
    assert_eq!(task(&p.far, &mover.id).await.status, TaskStatus::Cancelled);
    eventually(TIMEOUT, "the follower finishes the move", async || {
        task(&p.local, &mover.id).await.host == LOCAL_HOST
    })
    .await;
    assert_eq!(task(&p.local, &mover.id).await.status, TaskStatus::Pending);
}

/// A change of the copy on its worker during the move, such as an edit that
/// passed before the mark, makes the revoke leave the copy and the move
/// refuse.
#[tokio::test]
async fn a_change_on_the_worker_during_the_move_refuses_it() {
    let (p, parent) = setup().await;
    let mover = create(&p, &parent, "Before", json!({"host": "far"})).await;
    p.front.hold_before("revoke task");
    let edit = async {
        eventually(TIMEOUT, "the revoke waits", async || p.front.waiting() == 1).await;
        let _: TaskDto = p
            .far
            .json(
                patch_json(
                    &format!("/v1/tasks/{}", mover.id),
                    json!({"title": "Edited there"}),
                ),
                StatusCode::OK,
            )
            .await;
        p.front.release();
    };

    let ((status, body), ()) =
        tokio::join!(p.local.send(move_to(&mover.id, Some(LOCAL_HOST))), edit);

    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "{}",
        String::from_utf8_lossy(&body)
    );
    assert!(String::from_utf8_lossy(&body).contains("changed on host far"));
    let copy = task(&p.far, &mover.id).await;
    assert_eq!(
        (copy.status, copy.title.as_str()),
        (TaskStatus::Pending, "Edited there")
    );
    assert_eq!(task(&p.local, &mover.id).await.host, "far");
}

/// The worker records each copy that the source revoked. A create of that
/// copy that arrives late makes no copy, before or after a later copy of the
/// task was made.
#[tokio::test]
async fn a_late_create_of_a_revoked_copy_makes_no_copy() {
    let (p, parent) = setup().await;
    let created = create(&p, &parent, "Generations", json!({"host": "far"})).await;
    let request: Value = serde_json::from_str(
        &p.far
            .store
            .remote_task_context(&created.id)
            .await
            .unwrap()
            .unwrap()
            .request,
    )
    .unwrap();
    let put = |id: &str, move_id: &str| {
        let mut body = request.clone();
        body["moved"] = json!({"id": move_id, "step": null, "branch": created.branch});
        axum::http::Request::builder()
            .method("PUT")
            .uri(format!("/v1/remote-tasks/{id}"))
            .header("content-type", "application/json")
            .body(axum::body::Body::from(body.to_string()))
            .unwrap()
    };
    // The cleanup of a draft arrives before the draft.
    assert_eq!(
        revoke(&p.far, "neverseen", "m1", true).await,
        RevokeOutcome::Missing
    );
    let (status, _) = p.far.send(put("neverseen", "m1")).await;
    assert_eq!(status, StatusCode::CONFLICT);
    // The create of an abandoned move arrives after a later move's draft.
    let (status, _) = p.far.send(put(&created.id, "m2")).await;
    assert!(status.is_success(), "{status}");
    assert_eq!(
        revoke(&p.far, &created.id, "m2", true).await,
        RevokeOutcome::Revoked
    );
    let (status, _) = p.far.send(put(&created.id, "m3")).await;
    assert!(status.is_success(), "{status}");

    let (status, _) = p.far.send(put(&created.id, "m2")).await;

    assert_eq!(status, StatusCode::CONFLICT);
    let copy = task(&p.far, &created.id).await;
    assert_eq!(copy.execution_context.unwrap().move_id, "m3");
    assert_eq!(copy.status, TaskStatus::Pending);
}

/// A create that its worker has not acknowledged moves with the branch the
/// worker names every create with.
#[tokio::test]
async fn an_unacknowledged_create_moves_with_its_branch() {
    let (p, parent) = setup().await;
    let id = "unacknowledgedtask";
    let title = "Not acknowledged";
    let agents = crate::common::staffed(&p.model);
    let workflow = json!({"name": "develop-review-land", "steps": [
        {"id": "develop", "title": "Develop", "description": "", "skills": [], "ranks": [],
         "gate": null},
        {"id": "review", "title": "Review", "description": "", "skills": [], "ranks": [],
         "gate": null}]});
    let at = "2026-01-01T00:00:00Z";
    // The reservation as a create writes it before its first send.
    let cache = json!({"id": id, "parent_id": parent.id, "parent_step": "plan", "repo_id": parent.repo_id,
        "title": title, "description": "", "workflow": null, "steps": [],
        "status": "pending", "step": null, "branch": "", "agents": [], "depends_on": [],
        "worktree_path": null, "stalled": false, "merge_commit": null, "pr_url": null,
        "reason": null, "usage": {"total": {"input_tokens": 0, "cached_input_tokens": 0,
        "output_tokens": 0}, "agents": []}, "created_at": at, "updated_at": at});
    p.local
        .store
        .reserve_source_task(
            ariadne_store::SourceTaskReference {
                id: id.into(),
                parent_id: Some(parent.id.clone()),
                parent_step: Some("plan".into()),
                repo_id: parent.repo_id.clone(),
                base_branch: None,
                landing: "merge".into(),
                host: "far".into(),
                worker_id: p.far.store.daemon_id().await.unwrap(),
                request: Some(
                    json!({
                        "repo_id": "worker-repository", "title": title, "description": "",
                        "source_daemon_id": p.local.store.daemon_id().await.unwrap(),
                        "parent": {"id": parent.id, "title": parent.title, "step": "plan"},
                        "landing": "merge", "workflow": workflow,
                        "agents": agents,
                    })
                    .to_string(),
                ),
                cache: cache.to_string(),
                stale: 1,
                cancel_requested: 0,
                retry_requested: 0,
                dependency_failure: None,
                failure_operation_id: None,
                failure_revision: None,
                authorization_revision: None,
                progress_id: None,
                progress_at: None,
                created_at: at.into(),
                updated_at: at.into(),
                move_id: String::new(),
                start_step: None,
                moving: None,
                move_plan: None,
                move_waits: 0,
                ..Default::default()
            },
            &[],
        )
        .await
        .unwrap();
    assert!(task(&p.local, id).await.branch.is_empty());

    let answer = moved(&p.local, id, Some(LOCAL_HOST)).await;

    assert_eq!(answer.host, LOCAL_HOST);
    assert_eq!(answer.branch, ariadne_store::branch_name(title, id));
    assert!(!answer.branch.is_empty());
    assert_eq!(answer.agents.len(), 2);
}

/// The reference of `id` on this daemon, once no move holds it.
async fn until_no_move_holds(h: &Harness, id: &str) {
    eventually(TIMEOUT, "no move holds the task", async || {
        h.store
            .source_task_reference(id)
            .await
            .unwrap()
            .is_some_and(|reference| reference.moving.is_none())
    })
    .await;
}

/// A revoke that went out and got no answer leaves the move waiting, also
/// for a copy with no authorization: only the worker's answer decides.
#[tokio::test]
async fn a_lost_revoke_answer_waits_also_for_a_copy_with_no_authorization() {
    let (p, parent) = setup().await;
    let mover = create(&p, &parent, "Lost too", json!({"host": "far"})).await;
    p.front.lose_next("revoke task");

    let pending = p
        .local
        .error(move_to(&mover.id, Some(LOCAL_HOST)), StatusCode::CONFLICT)
        .await;

    assert_eq!(pending.error.code, "move_pending");
    eventually(TIMEOUT, "the follower finishes the move", async || {
        task(&p.local, &mover.id).await.host == LOCAL_HOST
    })
    .await;
}

/// A worker that kept a changed copy and whose answer was lost keeps the
/// change: the follower asks again, and the move ends.
#[tokio::test]
async fn a_lost_changed_answer_ends_the_move_and_keeps_the_change() {
    let (p, parent) = setup().await;
    let mover = create(&p, &parent, "Before", json!({"host": "far"})).await;
    p.front.hold_before("revoke task");
    p.front.lose_next("revoke task");
    let edit = async {
        eventually(TIMEOUT, "the revoke waits", async || p.front.waiting() == 1).await;
        let _: TaskDto = p
            .far
            .json(
                patch_json(
                    &format!("/v1/tasks/{}", mover.id),
                    json!({"title": "Edited there"}),
                ),
                StatusCode::OK,
            )
            .await;
        p.front.release();
    };

    let ((status, body), ()) =
        tokio::join!(p.local.send(move_to(&mover.id, Some(LOCAL_HOST))), edit);

    assert_eq!(status, StatusCode::CONFLICT);
    assert!(String::from_utf8_lossy(&body).contains("move_pending"));
    until_no_move_holds(&p.local, &mover.id).await;
    let copy = task(&p.far, &mover.id).await;
    assert_eq!(
        (copy.status, copy.title.as_str()),
        (TaskStatus::Pending, "Edited there")
    );
    assert_eq!(task(&p.local, &mover.id).await.host, "far");
}

/// A parent cancelled after the old worker revoked its copy ends the move: the
/// mark goes, and nothing waits on a refusal that holds.
#[tokio::test]
async fn a_parent_cancelled_during_the_move_ends_it() {
    let (p, parent) = setup().await;
    let mover = create(&p, &parent, "Gone parent", json!({"host": "far"})).await;
    p.front.hold_after("revoke task");
    let cancel = async {
        eventually(TIMEOUT, "the revoke answer waits", async || {
            p.front.waiting() == 1
        })
        .await;
        p.local.cancel(&parent.id).await;
        p.front.release();
    };

    let ((status, _), ()) =
        tokio::join!(p.local.send(move_to(&mover.id, Some(LOCAL_HOST))), cancel);

    assert_eq!(status, StatusCode::CONFLICT);
    if let Some(reference) = p
        .local
        .store
        .source_task_reference(&mover.id)
        .await
        .unwrap()
    {
        assert!(reference.moving.is_none());
    }
}

/// A worker without `task-moves-v1` cannot check which worker a cancel is
/// for, nor record the revoke of a copy it does not hold. A move off it while
/// it answers is refused. A copy left on it when it did not answer gets no
/// plain cancel: its record stays, and the copy, with no authorization,
/// cannot start. Once the worker lists `task-moves-v1`, the named revoke
/// cancels the copy.
#[tokio::test]
async fn an_older_worker_keeps_the_record_until_it_can_revoke() {
    let (p, parent) = setup().await;
    let mut protocol: Value = p.far.get("/v1/remote-tasks/protocol").await;
    protocol["capabilities"]
        .as_array_mut()
        .unwrap()
        .retain(|c| c != ariadne_api::tasks::TASK_MOVES);
    *p.front.protocol_override.lock().unwrap() = Some(protocol);
    let mover = create(&p, &parent, "Old worker", json!({"host": "far"})).await;

    let reason = refused(&p.local, &mover.id, Some(LOCAL_HOST), StatusCode::CONFLICT).await;
    assert!(reason.contains("upgrade Ariadne on host far"), "{reason}");

    go_away(&p).await;
    moved(&p.local, &mover.id, Some(LOCAL_HOST)).await;
    back(&p).await;
    let read = p.front.count("protocol");
    eventually(TIMEOUT, "the follower tries the record twice", async || {
        p.front.count("protocol") >= read + 2
    })
    .await;
    assert_eq!(p.front.count("cancel task"), 0, "no plain cancel goes out");
    let kept = p.local.store.revoked_task_copies("far").await.unwrap();
    assert_eq!(kept.len(), 1);
    let copy = task(&p.far, &mover.id).await;
    assert_eq!(copy.status, TaskStatus::Pending);
    assert!(!copy.execution_context.unwrap().authorized);

    // The worker is upgraded: the named revoke cancels the copy.
    *p.front.protocol_override.lock().unwrap() = None;
    until_copy_is(&p.far, &mover.id, TaskStatus::Cancelled).await;
    eventually(TIMEOUT, "the record goes", async || {
        p.local
            .store
            .revoked_task_copies("far")
            .await
            .unwrap()
            .is_empty()
    })
    .await;
}

/// The draft names the worker that discovery read at the endpoint. Another
/// worker that answers the draft refuses it and makes no copy, and the move
/// is refused.
#[tokio::test]
async fn a_draft_for_another_worker_than_the_endpoint_holds_makes_no_copy() {
    let (p, parent) = setup().await;
    let mover = create(&p, &parent, "Switched", json!({"host": LOCAL_HOST})).await;
    // Discovery reads worker A at the endpoint; the draft reaches the far
    // daemon, worker B.
    let mut protocol: Value = p.far.get("/v1/remote-tasks/protocol").await;
    protocol["daemon_id"] = json!("worker-a");
    *p.front.protocol_override.lock().unwrap() = Some(protocol);

    let reason = refused(&p.local, &mover.id, Some("far"), StatusCode::CONFLICT).await;

    assert!(reason.contains("not worker worker-a"), "{reason}");
    assert_eq!(task(&p.local, &mover.id).await.host, LOCAL_HOST);
    let (status, _) = p
        .far
        .send(crate::common::get(&format!("/v1/tasks/{}", mover.id)))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "worker B made no copy");
}

/// A copy that an abandoned move left on a worker is revoked before the next
/// draft goes there, also under another host name of the worker. A late
/// create of the abandoned copy then makes no copy.
#[tokio::test]
async fn an_abandoned_draft_is_revoked_before_a_draft_under_another_name() {
    let (p, parent) = setup().await;
    let mover = create(&p, &parent, "Two names", json!({"host": LOCAL_HOST})).await;
    p.front.lose_next("create remote task");
    p.front.refuse.lock().unwrap().push("revoke task");
    let (status, _) = p.local.send(move_to(&mover.id, Some("far"))).await;
    assert_ne!(status, StatusCode::OK);
    let abandoned = task(&p.far, &mover.id)
        .await
        .execution_context
        .unwrap()
        .move_id;
    let _: HostDto = p
        .local
        .json(
            post_json(
                "/v1/hosts",
                json!({"name": "alias", "endpoint": format!("http://{}", p.address)}),
            ),
            StatusCode::CREATED,
        )
        .await;
    eventually(TIMEOUT, "the host alias is ready", async || {
        host(&p.local, "alias").await.status == HostStatus::Ready
    })
    .await;

    moved(&p.local, &mover.id, Some("alias")).await;

    let copy = task(&p.far, &mover.id).await;
    let current = copy.execution_context.unwrap().move_id;
    assert_ne!(current, abandoned);
    let mut late: Value = serde_json::from_str(
        &p.far
            .store
            .remote_task_context(&mover.id)
            .await
            .unwrap()
            .unwrap()
            .request,
    )
    .unwrap();
    late["moved"]["id"] = json!(abandoned);
    let (status, _) = p
        .far
        .send(
            axum::http::Request::builder()
                .method("PUT")
                .uri(format!("/v1/remote-tasks/{}", mover.id))
                .header("content-type", "application/json")
                .body(axum::body::Body::from(late.to_string()))
                .unwrap(),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        task(&p.far, &mover.id)
            .await
            .execution_context
            .unwrap()
            .move_id,
        current
    );
}

/// A revoke names the worker it is for: another worker behind the endpoint
/// refuses it and keeps its copies.
#[tokio::test]
async fn a_revoke_for_another_worker_is_refused() {
    let (p, parent) = setup().await;
    let mover = create(&p, &parent, "Named worker", json!({"host": "far"})).await;

    let error = p
        .far
        .error(
            post_json(
                &format!("/v1/remote-tasks/{}/revoke", mover.id),
                json!({"move_id": "", "force": true, "worker_id": "another-worker"}),
            ),
            StatusCode::CONFLICT,
        )
        .await;

    assert!(
        error.error.message.contains("not worker another-worker"),
        "{}",
        error.error.message
    );
    assert_eq!(task(&p.far, &mover.id).await.status, TaskStatus::Pending);
}

/// A draft whose answer is lost, and whose first cleanup fails, is revoked
/// later on a link that stays open: the record wakes the follower, and the
/// follower tries again.
#[tokio::test]
async fn a_draft_is_revoked_when_its_first_cleanup_fails() {
    let (p, parent) = setup().await;
    let mover = create(&p, &parent, "Cleanup", json!({"host": LOCAL_HOST})).await;
    p.front.lose_next("create remote task");
    p.front.refuse.lock().unwrap().push("revoke task");

    let (status, _) = p.local.send(move_to(&mover.id, Some("far"))).await;

    assert_ne!(status, StatusCode::OK);
    assert_eq!(task(&p.local, &mover.id).await.host, LOCAL_HOST);
    until_copy_is(&p.far, &mover.id, TaskStatus::Cancelled).await;
    eventually(TIMEOUT, "the draft record goes", async || {
        p.local
            .store
            .revoked_task_copies("far")
            .await
            .unwrap()
            .is_empty()
    })
    .await;
}

/// of the waiting move stays as it is, and the move finishes on it.
#[tokio::test]
async fn a_task_that_moves_already_takes_no_second_move() {
    let (p, parent) = setup().await;
    let (far2, _front) = add_far2(&p).await;
    let mover = create(&p, &parent, "Twice", json!({"host": "far"})).await;
    p.front.lose_next_then_hold("revoke task", "revoke task");
    let pending = p
        .local
        .error(move_to(&mover.id, Some("far2")), StatusCode::CONFLICT)
        .await;
    assert_eq!(pending.error.code, "move_pending");
    let draft = task(&far2, &mover.id).await.execution_context.unwrap();

    let again = p
        .local
        .error(move_to(&mover.id, Some("far2")), StatusCode::CONFLICT)
        .await;

    assert_eq!(again.error.code, "conflict");
    assert!(
        again.error.message.contains("moving"),
        "{}",
        again.error.message
    );
    let copy = task(&far2, &mover.id).await;
    assert_eq!(copy.status, TaskStatus::Pending);
    assert_eq!(copy.execution_context.unwrap().move_id, draft.move_id);
    p.front.release();
    eventually(TIMEOUT, "the follower finishes the move", async || {
        task(&p.local, &mover.id).await.host == "far2"
    })
    .await;
}

/// moved task.
#[tokio::test]
async fn a_refused_create_that_arrives_after_a_move_keeps_the_moved_task() {
    let (p, parent) = setup().await;
    let (far2, _front) = add_far2(&p).await;
    p.front.hold_before("create remote task");
    let create = create(&p, &parent, "Slow create", json!({"host": "far"}));
    let moving = async {
        let id = eventually_some(TIMEOUT, "the reservation is listed", async || {
            let listed = p
                .local
                .tasks(&format!("/v1/tasks?parent={}", parent.id))
                .await;
            let slow = listed.into_iter().find(|task| task.title == "Slow create");
            slow.map(|task| task.id)
        })
        .await;
        eventually(TIMEOUT, "the create waits", async || p.front.waiting() >= 1).await;
        moved(&p.local, &id, Some("far2")).await;
        p.front.release();
        id
    };

    let (created, id) = tokio::join!(create, moving);

    assert_eq!(created.id, id);
    assert_eq!(created.host, "far2");
    assert_eq!(task(&p.local, &id).await.host, "far2");
    assert_eq!(task(&far2, &id).await.status, TaskStatus::Pending);
}

/// first: a worker without `task-moves-v1`.
#[tokio::test]
async fn an_omitted_host_skips_a_worker_without_task_moves() {
    let (p, parent) = setup().await;
    let (far2, front) = add_far2(&p).await;
    let mut protocol: Value = far2.get("/v1/remote-tasks/protocol").await;
    protocol["capabilities"]
        .as_array_mut()
        .unwrap()
        .retain(|c| c != ariadne_api::tasks::TASK_MOVES);
    *front.protocol_override.lock().unwrap() = Some(protocol);
    create(&p, &parent, "Filler", json!({"host": "far"})).await;
    let mover = create(&p, &parent, "Skips old", json!({"host": LOCAL_HOST})).await;

    assert_eq!(moved(&p.local, &mover.id, None).await.host, "far");
}

/// A worker without `task-titles-v1` ranks first, and a task whose title the
/// daemon made goes to the next host.
#[tokio::test]
async fn an_omitted_host_skips_a_worker_without_task_titles() {
    let (p, _) = setup().await;
    let (far2, front) = add_far2(&p).await;
    let mut protocol: Value = far2.get("/v1/remote-tasks/protocol").await;
    protocol["capabilities"]
        .as_array_mut()
        .unwrap()
        .retain(|c| c != ariadne_api::tasks::TASK_TITLES);
    *front.protocol_override.lock().unwrap() = Some(protocol);
    let repos: Vec<Value> = p.local.get("/v1/repositories").await;
    let loose = json!({
        "repo_id": repos[0]["id"], "description": "Name me",
        "host": LOCAL_HOST, "agents": crate::common::staffed(&p.model),
    });
    // A task with no parent can start at once, so far2 ranks first.
    let mut filler = loose.clone();
    filler["title"] = json!("Filler");
    filler["host"] = json!("far");
    let _: TaskDto = p
        .local
        .json(post_json("/v1/tasks", filler), StatusCode::CREATED)
        .await;
    let mover: TaskDto = p
        .local
        .json(post_json("/v1/tasks", loose), StatusCode::CREATED)
        .await;

    assert_eq!(moved(&p.local, &mover.id, None).await.host, "far");
}

/// first.
#[tokio::test]
async fn an_omitted_host_skips_another_name_of_the_same_worker() {
    let (p, parent) = setup().await;
    let mover = create(&p, &parent, "Skips alias", json!({"host": "far"})).await;
    create(&p, &parent, "Filler", json!({"host": LOCAL_HOST})).await;
    let _: HostDto = p
        .local
        .json(
            post_json(
                "/v1/hosts",
                json!({"name": "alias", "endpoint": format!("http://{}", p.address)}),
            ),
            StatusCode::CREATED,
        )
        .await;
    eventually(TIMEOUT, "the host alias is ready", async || {
        host(&p.local, "alias").await.status == HostStatus::Ready
    })
    .await;

    assert_eq!(moved(&p.local, &mover.id, None).await.host, LOCAL_HOST);
}

/// the move waits for the worker it named.
#[tokio::test]
async fn another_workers_refusal_keeps_a_waiting_move() {
    let (p, parent) = setup().await;
    let mover = create(&p, &parent, "Wrong worker", json!({"host": "far"})).await;
    p.front.hold_after("revoke task");
    p.front.lose_next("revoke task");
    let wrong = async {
        eventually(TIMEOUT, "the revoke answer waits", async || {
            p.front.waiting() == 1
        })
        .await;
        // The next revoke is answered as another worker answers it.
        p.front.conflict_next("revoke task");
        p.front.release();
    };

    let ((status, body), ()) =
        tokio::join!(p.local.send(move_to(&mover.id, Some(LOCAL_HOST))), wrong);

    assert_eq!(status, StatusCode::CONFLICT);
    assert!(String::from_utf8_lossy(&body).contains("move_pending"));
    eventually(TIMEOUT, "the follower finishes the move", async || {
        task(&p.local, &mover.id).await.host == LOCAL_HOST
    })
    .await;
}

/// A task that moves to this daemon starts on the branch of its unfinished
/// upstream as a task created here does: it shows `stacked_on` and the
/// reason that names the upstream.
#[tokio::test]
async fn a_task_that_moves_here_and_starts_stacked_shows_its_upstreams() {
    let (p, _) = on(pair_on(true).await).await;
    let repo = p.local.store.list_repositories().await.unwrap().remove(0);
    p.local.land_by_request(&repo.id).await;
    let parent: TaskDto = p
        .local
        .create_parent(json!({
            "title": "Ship the widgets",
            "description": "Across the machines.",
            "repo_id": repo.id,
            "agents": [{"step": "plan", "model": crate::common::test_pin().model}],
            "workflow": "develop-review-land",
        }))
        .await;
    let upstream = create(&p, &parent, "Upstream", json!({"host": LOCAL_HOST})).await;
    p.local.task_lands_by_request(&upstream.id).await;
    let mover = create(
        &p,
        &parent,
        "Mover",
        json!({"host": "far", "depends_on": [upstream.id]}),
    )
    .await;
    let here = moved(&p.local, &mover.id, Some(LOCAL_HOST)).await;
    // The far model is not one this daemon launches: staff the columns with
    // its own.
    let agents: Vec<Value> = here
        .agents
        .iter()
        .map(|agent| json!({"step": agent.step, "model": crate::common::test_pin().model}))
        .collect();
    let _: TaskDto = p
        .local
        .json(
            patch_json(
                &format!("/v1/tasks/{}", mover.id),
                json!({"agents": agents}),
            ),
            StatusCode::OK,
        )
        .await;
    // The upstream's branch, which its column agents would have cut. The
    // fake forge remote is dropped: nothing answers at it.
    crate::common::sh(
        std::path::Path::new(&repo.path),
        &format!(
            "git remote remove origin && git branch {} main",
            upstream.branch
        ),
    );
    activate(&p.local, &parent).await;
    let upstream_row = p.local.store.get_task(&upstream.id).await.unwrap();
    p.local.advance_to(&upstream_row, "land").await;
    p.local.notify(&mover.id);
    p.local.flush_scheduler().await;

    eventually(TIMEOUT, "the mover to start on its upstream", async || {
        task(&p.local, &mover.id).await.status == TaskStatus::InProgress
    })
    .await;
    let started = task(&p.local, &mover.id).await;
    assert_eq!(started.host, LOCAL_HOST);
    assert_eq!(started.stacked_on, vec![upstream.id.clone()]);
    let reasons: Vec<String> = p
        .local
        .store
        .list_task_transitions(&mover.id)
        .await
        .unwrap()
        .into_iter()
        .filter(|t| t.to_status == "ready")
        .filter_map(|t| t.reason)
        .collect();
    let reason = reasons.last().expect("a ready transition with a reason");
    assert!(
        reason.contains(&format!("\"Upstream\" ({})", upstream.branch)),
        "{reason}"
    );
}

/// A started dependent keeps `stacked_on` when its upstream moves to another
/// host, and learns when the upstream finishes there.
#[tokio::test]
async fn a_moved_upstream_stays_in_stacked_on_until_it_finishes_on_its_host() {
    let (p, parent) = setup().await;
    activate(&p.local, &parent).await;
    let upstream = create(&p, &parent, "Upstream", json!({"host": LOCAL_HOST})).await;
    let dependent = create(
        &p,
        &parent,
        "Dependent",
        json!({"host": LOCAL_HOST, "depends_on": [upstream.id]}),
    )
    .await;
    let store = &p.local.store;
    store
        .transition_task(&dependent.id, TaskStatus::Ready, Actor::Daemon, None, None)
        .await
        .unwrap();
    store.start_first_step(&dependent.id).await.unwrap();
    assert_eq!(
        task(&p.local, &dependent.id).await.stacked_on,
        vec![upstream.id.clone()]
    );

    moved(&p.local, &upstream.id, Some("far")).await;
    assert_eq!(
        task(&p.local, &dependent.id).await.stacked_on,
        vec![upstream.id.clone()]
    );

    eventually(TIMEOUT, "the copy gets authorization", async || {
        task(&p.far, &upstream.id).await.status == TaskStatus::Ready
    })
    .await;
    let mut events = p.local.state.events.subscribe();
    p.far.store.start_first_step(&upstream.id).await.unwrap();
    crate::far_tasks::merge_on_far(&p.far, &upstream.id, "abc123").await;
    crate::common::next_event(&mut events, |e| {
        matches!(&e.event, DomainEvent::TaskUpdated(u)
            if u.task.id == dependent.id && u.task.stacked_on.is_empty())
    })
    .await;
    assert!(task(&p.local, &dependent.id).await.stacked_on.is_empty());
}

/// A started task that changes its dependencies in a retry, moves away and
/// comes back keeps what it first started on: the move drops its
/// transitions, not the first start.
#[tokio::test]
async fn a_task_that_moves_away_and_back_keeps_what_it_first_started_on() {
    let (p, parent) = setup().await;
    activate(&p.local, &parent).await;
    let first = create(&p, &parent, "First", json!({"host": LOCAL_HOST})).await;
    let second = create(&p, &parent, "Second", json!({"host": LOCAL_HOST})).await;
    let mover = create(
        &p,
        &parent,
        "Mover",
        json!({"host": LOCAL_HOST, "depends_on": [first.id]}),
    )
    .await;
    let store = &p.local.store;
    let go = async |to: TaskStatus| {
        store
            .transition_task(&mover.id, to, Actor::Daemon, None, None)
            .await
            .unwrap();
    };
    go(TaskStatus::Ready).await;
    store.start_first_step(&mover.id).await.unwrap();
    go(TaskStatus::Failed).await;
    go(TaskStatus::Ready).await;
    store
        .set_task_dependencies(&mover.id, std::slice::from_ref(&second.id))
        .await
        .unwrap();

    moved(&p.local, &mover.id, Some("far")).await;
    moved(&p.local, &mover.id, Some(LOCAL_HOST)).await;
    go(TaskStatus::Ready).await;
    store.start_first_step(&mover.id).await.unwrap();

    assert_eq!(
        task(&p.local, &mover.id).await.stacked_on,
        vec![first.id.clone()]
    );
}

/// A started stacked task that moves to another host keeps its badge on the
/// source daemon: the cache of the new copy holds no start records, so the
/// source reads them from its own store.
#[tokio::test]
async fn a_stacked_task_on_another_host_keeps_stacked_on_in_the_source_read() {
    let (p, parent) = setup().await;
    activate(&p.local, &parent).await;
    let upstream = create(&p, &parent, "Upstream", json!({"host": LOCAL_HOST})).await;
    let mover = create(
        &p,
        &parent,
        "Mover",
        json!({"host": LOCAL_HOST, "depends_on": [upstream.id]}),
    )
    .await;
    let store = &p.local.store;
    for to in [TaskStatus::Ready, TaskStatus::Failed] {
        if to == TaskStatus::Failed {
            store.start_first_step(&mover.id).await.unwrap();
        }
        store
            .transition_task(&mover.id, to, Actor::Daemon, None, None)
            .await
            .unwrap();
    }

    let answer = moved(&p.local, &mover.id, Some("far")).await;

    assert_eq!(answer.stacked_on, vec![upstream.id.clone()]);
    assert_eq!(
        task(&p.local, &mover.id).await.stacked_on,
        vec![upstream.id.clone()]
    );
}

fn gone(id: &str) -> axum::http::Request<axum::body::Body> {
    crate::common::delete(&format!("/v1/tasks/{id}"))
}

/// hosts, "Deletion of a far task" and "Deletion of a copy on its worker".
#[tokio::test]
async fn deleting_a_failed_far_task_deletes_its_copy_on_the_worker() {
    let (p, parent) = setup().await;
    let far = authorized_copy(&p, &parent, "Broken").await;
    let refused = p.local.error(gone(&far.id), StatusCode::CONFLICT).await;
    assert!(refused.error.message.contains("cancel"), "{refused:?}");
    fail_on_far(&p, &far.id, "develop").await;

    let refused = p.far.error(gone(&far.id), StatusCode::CONFLICT).await;
    assert!(
        refused.error.message.contains("another daemon owns"),
        "{refused:?}"
    );

    let (status, body) = p.local.send(gone(&far.id)).await;
    assert_eq!(
        status,
        StatusCode::NO_CONTENT,
        "{}",
        String::from_utf8_lossy(&body)
    );
    for h in [&p.local, &p.far] {
        h.error(
            crate::common::get(&format!("/v1/tasks/{}", far.id)),
            StatusCode::NOT_FOUND,
        )
        .await;
    }
}

/// hosts, "Deletion of a far task while its host is away".
#[tokio::test]
async fn a_failed_far_task_is_kept_while_its_host_is_away() {
    let (p, parent) = setup().await;
    let far = authorized_copy(&p, &parent, "Broken").await;
    fail_on_far(&p, &far.id, "develop").await;
    go_away(&p).await;
    p.local.error(gone(&far.id), StatusCode::CONFLICT).await;
    assert_eq!(task(&p.local, &far.id).await.status, TaskStatus::Failed);
    assert_eq!(task(&p.far, &far.id).await.status, TaskStatus::Failed);
}

async fn named_standalone(p: &Pair, parent: &TaskDto) -> TaskDto {
    let staffing = task_body(parent, "Named base", &p.model, json!({}));
    p.local
        .json(
            post_json(
                "/v1/tasks",
                json!({
                    "repo_id":parent.repo_id, "title":"Named base", "base_branch":"next",
                    "host":"local", "workflow":"develop-review-land", "agents":staffing["agents"],
                }),
            ),
            StatusCode::CREATED,
        )
        .await
}

#[tokio::test]
async fn a_move_to_a_host_without_named_base_support_is_refused() {
    let (p, parent) = setup().await;
    crate::far_tasks::without_named_base_support(&p).await;
    let original = named_standalone(&p, &parent).await;
    let message = refused(&p.local, &original.id, Some("far"), StatusCode::CONFLICT).await;
    assert_eq!(
        message,
        "upgrade Ariadne on host far: named-base-v1 is required"
    );
    let current = task(&p.local, &original.id).await;
    assert_eq!(current.host, LOCAL_HOST);
    assert_eq!(current.base_branch, "next");
    assert!(!p.front.seen.lock().unwrap().contains(&"create remote task"));
}

#[tokio::test]
async fn a_moved_task_keeps_its_named_base() {
    // Let each move own the copy. A follower can authorize a standalone
    // draft at any time and change it while the next move is in progress.
    let (p, parent) = on(crate::far_tasks::pair_setup(false).await).await;
    let (far2, _front) = add_far2(&p).await;
    let original = named_standalone(&p, &parent).await;
    for (host, worker) in [("far", &p.far), ("far2", &far2), (LOCAL_HOST, &p.local)] {
        let current = moved(&p.local, &original.id, Some(host)).await;
        assert_eq!(current.base_branch, "next", "{host}");
        let copy = task(worker, &original.id).await;
        assert_eq!(copy.base_branch, "next", "{host}");
        assert_eq!(copy.branch, original.branch, "{host}");
    }
    let local = p.local.store.get_task(&original.id).await.unwrap();
    assert_eq!(local.base_branch.as_deref(), Some("next"));
}

#[tokio::test]
async fn a_moved_branch_never_pushed_restarts_from_the_named_base() {
    use crate::common::sh;
    let (p, parent) = setup().await;
    let original = named_standalone(&p, &parent).await;
    let checkout = p.far.at("worker");
    let origin = p.far.forge_origin("owner/moves");
    sh(
        &checkout,
        &format!("git remote set-url origin '{}'", origin.display()),
    );
    sh(&checkout, &format!("git branch {} main", original.branch));
    let expected = sh(&checkout, "git rev-parse next");
    sh(&checkout, "git branch -D next");

    let new = moved(&p.local, &original.id, Some("far")).await;
    assert_eq!(new.base_branch, "next");
    let copy = task(&p.far, &original.id).await;
    let context = copy.execution_context.unwrap();
    p.far
        .json::<Value>(
            post_json(
                &format!("/v1/remote-tasks/{}/authorize", original.id),
                json!({"revision":context.revision, "move_id":context.move_id}),
            ),
            StatusCode::OK,
        )
        .await;
    let stored = p.far.store.get_task(&original.id).await.unwrap();
    let agent = p.far.start_agent(&stored, &subflow(&parent)[0]).await;
    let tree = std::path::Path::new(agent.worktree_path.as_deref().unwrap());
    assert_eq!(sh(tree, "git rev-parse HEAD"), expected);
    assert_eq!(sh(&checkout, "git branch --list next"), "");
}

/// A tree stays where its top task is: a task with a subtask does not move
/// (hosts, "Other refused moves").
#[tokio::test]
async fn a_task_with_a_subtask_does_not_move() {
    let t = crate::far_subtasks::tree().await;
    let made = t.subtask("Write the index", json!({"host": "local"})).await;
    t.pass().await;
    let local = &t.p.local;
    let subtask = local.store.get_task(&made.id).await.unwrap();
    let _ = crate::workflow_steps::session_at(local, &subtask, "build").await;
    local
        .store
        .transition_task(
            &t.parent.id,
            TaskStatus::Failed,
            Actor::Agent,
            Some("The plan is wrong."),
            None,
        )
        .await
        .unwrap();
    let why = refused(local, &t.parent.id, Some("far"), StatusCode::CONFLICT).await;
    assert!(why.contains("subtask"), "{why}");
    assert_eq!(task(local, &t.parent.id).await.host, LOCAL_HOST);
    assert!(t.p.far.tasks("/v1/tasks").await.is_empty());
}

/// A subtask moves as each other task: it keeps its parent, and the branch of
/// that parent is on the remote before it starts on the new host. Only its own
/// orchestrator moves it (hosts, "Branch of the parent before a move", "Tasks
/// that an orchestrator moves").
#[tokio::test]
async fn a_failed_subtask_moves_to_a_far_host_and_back() {
    use crate::common::as_session;

    let t = crate::far_subtasks::tree().await;
    let local = &t.p.local;
    let made = t.subtask("Write the index", json!({"host": "local"})).await;
    t.pass().await;
    let subtask = local.store.get_task(&made.id).await.unwrap();
    let build = crate::workflow_steps::session_at(local, &subtask, "build").await;
    local
        .store
        .transition_task(
            &made.id,
            TaskStatus::Failed,
            Actor::Agent,
            Some("No."),
            None,
        )
        .await
        .unwrap();
    eventually(TIMEOUT, "the agent of the subtask to end", async || {
        let agents = task(local, &made.id).await.agents;
        agents.iter().all(|agent| agent.session_id.is_none())
    })
    .await;

    // An agent of another task moves nothing.
    let path = format!("/v1/tasks/{}/move", made.id);
    let (status, _) = local
        .send(as_session(&path, &build.id, json!({"host": "far"})))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = local
        .send(as_session(
            &format!("/v1/tasks/{}/move", t.parent.id),
            &t.plan.id,
            json!({"host": "far"}),
        ))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let there: TaskDto = local
        .json(
            as_session(&path, &t.plan.id, json!({"host": "far"})),
            StatusCode::OK,
        )
        .await;
    assert_eq!(there.host, "far");
    assert_eq!(there.status, TaskStatus::Pending);
    assert_eq!(there.parent_id.as_deref(), Some(t.parent.id.as_str()));
    let (_, session) = t.on_far(&made.id, "build").await;
    assert_eq!(task(&t.p.far, &made.id).await.base_branch, t.parent.branch);

    // It fails there, and comes home with the same parent and base.
    let copy = t.p.far.store.get_task(&made.id).await.unwrap();
    t.p.far.fail_step(&copy, &session, "No.").await;
    eventually(TIMEOUT, "the failure here", async || {
        let now = task(local, &made.id).await;
        now.status == TaskStatus::Failed
            && now.agents.iter().all(|agent| agent.session_id.is_none())
    })
    .await;
    let home = moved(local, &made.id, Some("local")).await;
    assert_eq!(home.host, LOCAL_HOST);
    assert_eq!(home.parent_id.as_deref(), Some(t.parent.id.as_str()));
    assert_eq!(home.base_branch, t.parent.branch);
    eventually(TIMEOUT, "the subtask to run here", async || {
        task(local, &made.id).await.status == TaskStatus::InProgress
    })
    .await;
}
