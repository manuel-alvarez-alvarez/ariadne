//! Sending an edited plan document back to the orchestrator for review (046):
//! `POST /v1/goals/{id}/plan/review`.

use std::path::PathBuf;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::{Value, json};

use ariadne_api::plan_documents::{PlanDocumentDto, PlanReviewDto};
use ariadne_api::stream::DomainEvent;
use ariadne_core::SessionStatus;
use ariadne_store::AgentSession;

use crate::common::acp::{StubAcpAgent, discovery_settled, registry_home, script, stub_acp_agent};
use crate::common::{
    Harness, TIMEOUT, eventually, eventually_some, harness, next_event, post, post_json, test_pin,
};
use crate::plan_documents::{PLAN, by, plan, save, saved, uri};

fn review(goal: &str, revision: i64) -> Request<Body> {
    post_json(
        &format!("{}/review", uri(goal)),
        json!({"revision": revision}),
    )
}

fn approve(goal: &str, revision: i64) -> Request<Body> {
    post_json(
        &format!("{}/approve", uri(goal)),
        json!({"revision": revision}),
    )
}

/// A harness with a live orchestrator whose second turn runs `review_turn`.
async fn live_orchestrator(
    review_turn: Value,
) -> (
    tempfile::TempDir,
    StubAcpAgent,
    Harness,
    String,
    AgentSession,
) {
    let dir = tempfile::tempdir().unwrap();
    let mut cfg = script();
    cfg["prompts"] = json!([{}, review_turn]);
    let stub = stub_acp_agent(dir.path(), cfg);
    let h = harness()
        .home(registry_home(&stub))
        .discover_agents()
        .scheduler()
        .await;
    discovery_settled(&h, &stub).await;
    h.git_repo("repo");
    let goal = h.planning_goal().await;
    h.notify_goal(&goal.id);
    let orchestrator = eventually_some(TIMEOUT, "the orchestrator to be idle", || async {
        let session = h.sessions_of_goal(&goal.id).await.pop()?;
        (session.status() == SessionStatus::Idle).then_some(session)
    })
    .await;
    (dir, stub, h, goal.id, orchestrator)
}

fn clean(model: &str) -> String {
    plan("Effort: low\nSkills: coding\n", "").replace("stub:one", model)
}

/// On a send back, the daemon gives the orchestrator the last revision and its
/// unified difference from the orchestrator's own last revision, skipping
/// intermediate user revisions — and from an empty document when the
/// orchestrator has saved none.
#[tokio::test]
async fn a_send_back_gives_the_orchestrator_the_last_revision_and_its_diff() {
    let (_dir, stub, h, goal_id, orchestrator) = live_orchestrator(json!({})).await;
    let base = clean(&test_pin().model);
    let first = saved(&h, by(&orchestrator, save(&goal_id, 0, &base))).await;
    assert_eq!(first.revision, 1);

    let mid = base.replace("A widget is stored.", "A first edit.");
    let second = saved(&h, save(&goal_id, 1, &mid)).await;
    assert_eq!(second.revision, 2);

    let final_text = base.replace("A widget is stored.", "Two widgets are stored.");
    let third = saved(&h, save(&goal_id, 2, &final_text)).await;
    assert_eq!(third.revision, 3);

    let started: PlanReviewDto = h.json(review(&goal_id, 3), StatusCode::OK).await;
    assert_eq!(
        started,
        PlanReviewDto {
            revision: 3,
            session_id: orchestrator.id.clone(),
        }
    );

    eventually(
        TIMEOUT,
        "the orchestrator to receive the review prompt",
        || async { stub.prompts_for(&orchestrator.id).len() >= 2 },
    )
    .await;
    let prompts = stub.prompts_for(&orchestrator.id);
    let sent = prompts.last().unwrap();
    assert!(
        sent.contains("The user sent revision 3 of the plan document back for review."),
        "{sent}"
    );
    assert!(sent.contains("--- revision 1 (orchestrator)"), "{sent}");
    assert!(sent.contains("+++ revision 3 (user)"), "{sent}");
    assert!(sent.contains("-A widget is stored."), "{sent}");
    assert!(sent.contains("+Two widgets are stored."), "{sent}");
    assert!(!sent.contains("A first edit."), "{sent}");
    assert!(
        sent.contains(&format!("## Revision 3\n\n{final_text}")),
        "{sent}"
    );
}

/// Each revision reports the highest earlier revision saved by the other
/// author, or none before the other author has saved one.
#[tokio::test]
async fn each_revision_names_the_last_revision_of_the_other_author() {
    let h = harness().await;
    let goal = h.planning_goal().await;
    let orchestrator = h.orchestrator_session(&goal).await;

    let empty: PlanDocumentDto = h.get(&uri(&goal.id)).await;
    assert_eq!(empty.other_author_revision, None);

    let rev1 = saved(&h, by(&orchestrator, save(&goal.id, 0, PLAN))).await;
    assert_eq!(rev1.other_author_revision, None);

    let rev2 = saved(&h, save(&goal.id, 1, PLAN)).await;
    assert_eq!(rev2.other_author_revision, Some(1));

    let rev3 = saved(&h, save(&goal.id, 2, PLAN)).await;
    assert_eq!(rev3.other_author_revision, Some(1));

    let rev4 = saved(&h, by(&orchestrator, save(&goal.id, 3, PLAN))).await;
    assert_eq!(rev4.other_author_revision, Some(3));

    let rev5 = saved(&h, by(&orchestrator, save(&goal.id, 4, PLAN))).await;
    assert_eq!(rev5.other_author_revision, Some(3));

    let read_rev2: PlanDocumentDto = h.get(&format!("{}?revision=2", uri(&goal.id))).await;
    assert_eq!(read_rev2.other_author_revision, Some(1));
    let read_rev4: PlanDocumentDto = h.get(&format!("{}?revision=4", uri(&goal.id))).await;
    assert_eq!(read_rev4.other_author_revision, Some(3));
}

/// While a review turn runs, the daemon reports it on reads and events, refuses
/// user saves, approvals and duplicate reviews, still lets the orchestrator
/// save a new revision, and clears the state when the turn ends.
#[tokio::test]
async fn while_a_review_runs_user_saves_and_approvals_are_refused_and_it_ends_with_the_turn() {
    let gate_dir = tempfile::tempdir().unwrap();
    let release: PathBuf = gate_dir.path().join("release");
    let reached = PathBuf::from(format!("{}.reached", release.display()));
    let (_dir, _stub, h, goal_id, orchestrator) =
        live_orchestrator(json!({"wait_for": release.to_string_lossy()})).await;
    let base = clean(&test_pin().model);
    let rev1 = saved(&h, by(&orchestrator, save(&goal_id, 0, &base))).await;
    assert_eq!(rev1.problems, []);
    let edited = base.replace("A widget is stored.", "Two widgets are stored.");
    let rev2 = saved(&h, save(&goal_id, 1, &edited)).await;
    assert_eq!(rev2.problems, []);

    let mut events = h.bus.subscribe();
    let started: PlanReviewDto = h.json(review(&goal_id, 2), StatusCode::OK).await;
    assert_eq!(started.revision, 2);
    assert_eq!(started.session_id, orchestrator.id);

    eventually(TIMEOUT, "the review turn to be running", || async {
        reached.exists()
    })
    .await;

    // The read and the event stream both report the active review.
    let during: PlanDocumentDto = h.get(&uri(&goal_id)).await;
    assert_eq!(during.review.as_ref(), Some(&started));
    let started_event = next_event(&mut events, |event| {
        matches!(&event.event, DomainEvent::PlanDocumentUpdated(doc)
            if doc.goal_id == goal_id && doc.review.as_ref() == Some(&started))
    })
    .await;
    assert!(matches!(
        started_event.event,
        DomainEvent::PlanDocumentUpdated(_)
    ));

    // User saves, user approvals, and a second send back are all refused.
    let save_err = h
        .error(save(&goal_id, 2, &edited), StatusCode::CONFLICT)
        .await;
    assert!(
        save_err.error.message.contains("reviewing"),
        "{}",
        save_err.error.message
    );
    let approve_err = h.error(approve(&goal_id, 2), StatusCode::CONFLICT).await;
    assert!(
        approve_err.error.message.contains("reviewing"),
        "{}",
        approve_err.error.message
    );
    let second_err = h.error(review(&goal_id, 2), StatusCode::CONFLICT).await;
    assert!(
        second_err.error.message.contains("already running"),
        "{}",
        second_err.error.message
    );

    // The orchestrator itself can still save a new revision during its review,
    // and its event keeps the live review state until the turn ends.
    let repaired = base.replace("A widget is stored.", "Two widgets are stored safely.");
    let rev3 = saved(&h, by(&orchestrator, save(&goal_id, 2, &repaired))).await;
    assert_eq!(rev3.revision, 3);
    assert_eq!(rev3.review.as_ref(), Some(&started));
    let mid_event = next_event(&mut events, |event| {
        matches!(&event.event, DomainEvent::PlanDocumentUpdated(doc)
            if doc.goal_id == goal_id && doc.revision == 3 && doc.review.as_ref() == Some(&started))
    })
    .await;
    assert!(matches!(
        mid_event.event,
        DomainEvent::PlanDocumentUpdated(_)
    ));

    // Release the review turn; the review state ends and announces itself.
    std::fs::write(&release, "go").unwrap();
    let ended_event = next_event(&mut events, |event| {
        matches!(&event.event, DomainEvent::PlanDocumentUpdated(doc)
            if doc.goal_id == goal_id && doc.revision == 3 && doc.review.is_none())
    })
    .await;
    assert!(matches!(
        ended_event.event,
        DomainEvent::PlanDocumentUpdated(_)
    ));

    let after: PlanDocumentDto = h.get(&uri(&goal_id)).await;
    assert_eq!(after.revision, 3);
    assert_eq!(after.review, None);

    // Now the user can save or approve again.
    let rev4 = saved(&h, save(&goal_id, 3, &repaired)).await;
    assert_eq!(rev4.revision, 4);
    let _: Value = h.json(approve(&goal_id, 4), StatusCode::OK).await;
}

/// The review state ends when the review turn fails with an ACP error.
#[tokio::test]
async fn a_review_ends_when_its_turn_fails() {
    let gate_dir = tempfile::tempdir().unwrap();
    let release: PathBuf = gate_dir.path().join("release");
    let reached = PathBuf::from(format!("{}.reached", release.display()));
    let (_dir, _stub, h, goal_id, orchestrator) = live_orchestrator(json!({
        "wait_for": release.to_string_lossy(),
        "end_error": {"code": -32603, "message": "provider failed"},
    }))
    .await;
    let base = clean(&test_pin().model);
    saved(&h, by(&orchestrator, save(&goal_id, 0, &base))).await;
    saved(&h, save(&goal_id, 1, &base)).await;

    let mut events = h.bus.subscribe();
    let started: PlanReviewDto = h.json(review(&goal_id, 2), StatusCode::OK).await;
    next_event(&mut events, |event| {
        matches!(&event.event, DomainEvent::PlanDocumentUpdated(doc)
            if doc.goal_id == goal_id && doc.review.as_ref() == Some(&started))
    })
    .await;
    eventually(TIMEOUT, "the review turn to start", || async {
        reached.exists()
    })
    .await;
    let during: PlanDocumentDto = h.get(&uri(&goal_id)).await;
    assert_eq!(during.review, Some(started));

    std::fs::write(&release, "fail").unwrap();
    next_event(&mut events, |event| {
        matches!(&event.event, DomainEvent::PlanDocumentUpdated(doc)
            if doc.goal_id == goal_id && doc.review.is_none())
    })
    .await;

    let after: PlanDocumentDto = h.get(&uri(&goal_id)).await;
    assert_eq!(after.review, None);
    let rev3 = saved(&h, save(&goal_id, 2, &base)).await;
    assert_eq!(rev3.revision, 3);
}

/// The review state ends when the orchestrator session stops mid-review.
#[tokio::test]
async fn a_review_ends_when_the_orchestrator_session_stops() {
    let gate_dir = tempfile::tempdir().unwrap();
    let release: PathBuf = gate_dir.path().join("release");
    let reached = PathBuf::from(format!("{}.reached", release.display()));
    let (_dir, _stub, h, goal_id, orchestrator) =
        live_orchestrator(json!({"wait_for": release.to_string_lossy()})).await;
    let base = clean(&test_pin().model);
    saved(&h, by(&orchestrator, save(&goal_id, 0, &base))).await;
    saved(&h, save(&goal_id, 1, &base)).await;

    let mut events = h.bus.subscribe();
    let started: PlanReviewDto = h.json(review(&goal_id, 2), StatusCode::OK).await;
    next_event(&mut events, |event| {
        matches!(&event.event, DomainEvent::PlanDocumentUpdated(doc)
            if doc.goal_id == goal_id && doc.review.as_ref() == Some(&started))
    })
    .await;
    eventually(TIMEOUT, "the review turn to start", || async {
        reached.exists()
    })
    .await;
    let during: PlanDocumentDto = h.get(&uri(&goal_id)).await;
    assert_eq!(during.review, Some(started));

    let (status, _) = h
        .send(post(&format!("/v1/sessions/{}/kill", orchestrator.id)))
        .await;
    assert_eq!(status, StatusCode::OK);

    next_event(&mut events, |event| {
        matches!(&event.event, DomainEvent::PlanDocumentUpdated(doc)
            if doc.goal_id == goal_id && doc.review.is_none())
    })
    .await;

    let after: PlanDocumentDto = h.get(&uri(&goal_id)).await;
    assert_eq!(after.review, None);
    let rev3 = saved(&h, save(&goal_id, 2, &base)).await;
    assert_eq!(rev3.revision, 3);
}

/// A send back is refused when the goal is not in planning, has no live
/// orchestrator session, has no document, names a stale revision, or is called
/// by an agent session.
#[tokio::test]
async fn a_send_back_is_refused_outside_planning_without_a_live_orchestrator_or_by_an_agent() {
    let h = harness().await;
    let cast = h.cast().await;
    let goal = &cast.goal;
    let orchestrator = h.orchestrator_session(goal).await;
    let agent = h.agent_session(&cast, "develop").await;

    // No document yet.
    let no_doc = h.error(review(&goal.id, 0), StatusCode::CONFLICT).await;
    assert!(
        no_doc.error.message.contains("no plan document"),
        "{}",
        no_doc.error.message
    );

    saved(&h, save(&goal.id, 0, PLAN)).await;

    // Non-user callers are forbidden.
    for session in [&orchestrator, &agent] {
        let forbidden = h
            .error(by(session, review(&goal.id, 1)), StatusCode::FORBIDDEN)
            .await;
        assert_eq!(
            forbidden.error.message,
            "only the user may send the plan document back for review"
        );
    }

    // Stale revision is refused.
    let stale = h.error(review(&goal.id, 2), StatusCode::CONFLICT).await;
    assert!(
        stale.error.message.contains("at revision 1"),
        "{}",
        stale.error.message
    );

    // Store row exists, but no ACP agent is running -> no live orchestrator session.
    let no_live = h.error(review(&goal.id, 1), StatusCode::CONFLICT).await;
    assert_eq!(
        no_live.error.message,
        "the goal has no live orchestrator session"
    );

    // Goal no longer in planning -> refused.
    h.activate(goal).await;
    let active = h.error(review(&goal.id, 1), StatusCode::CONFLICT).await;
    assert_eq!(active.error.message, "goal is active, expected planning");
}
