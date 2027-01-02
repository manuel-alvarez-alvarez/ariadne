//! The parallel step (workflows, "Entry into a parallel step"): each member
//! starts at the entry, and the step ends when each of them ended.

use ariadne_api::stream::DomainEvent;
use ariadne_api::tasks::TaskDto;
use ariadne_core::{MemberStatus, SessionStatus, TaskStatus};
use ariadne_store::{AgentSession, Task, TaskTransition, member_entry};
use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::common::{
    Harness, TIMEOUT, as_session, assert_quiet, drain_events, eventually, get, harness, next_event,
    post_json,
};
use crate::subtasks::{on_step, read, task_on};
use crate::workflow_steps::session_at;

/// A parallel step `check` between two agent steps.
pub(crate) const CHECKS: &str = "name: checks
steps:
  - id: develop
    title: Develop
  - id: check
    title: Check
    description: Judge the change.
    parallel:
      - id: review-code
        title: Review code
        description: Read each changed line.
        skills: [code-review]
      - id: review-security
        title: Review security
        description: Look for holes.
        skills: [architecture-review]
  - id: land
    title: Land
";

/// A parallel step that is the last one.
const LAST: &str = "name: last
steps:
  - id: develop
    title: Develop
  - id: check
    title: Check
    parallel:
      - id: review-code
      - id: review-security
";

const MEMBERS: [&str; 2] = ["review-code", "review-security"];

/// A task on [`CHECKS`] that its agent of `develop` passed, with the session
/// of each member.
pub(crate) async fn checked(h: &Harness) -> (Task, AgentSession, [AgentSession; 2]) {
    let steps = ["develop", "review-code", "review-security", "land"];
    let task = task_on(h, "checks", CHECKS, &steps).await;
    let develop = session_at(h, &task, "develop").await;
    h.complete_step(&task, &develop, "The change is ready.")
        .await;
    let members = [
        session_at(h, &task, MEMBERS[0]).await,
        session_at(h, &task, MEMBERS[1]).await,
    ];
    (task, develop, members)
}

async fn history(h: &Harness, task: &Task) -> Vec<TaskTransition> {
    h.store.list_task_transitions(&task.id).await.unwrap()
}

/// The state of each member, as a read of the task gives it.
async fn states(h: &Harness, task: &Task) -> Vec<(String, MemberStatus, Option<String>)> {
    read(h, &task.id)
        .await
        .members
        .into_iter()
        .map(|member| (member.id, member.status, member.report))
        .collect()
}

fn step_call(task: &Task, by: &AgentSession, call: &str) -> axum::http::Request<axum::body::Body> {
    as_session(
        &format!("/v1/tasks/{}/step/{call}", task.id),
        &by.id,
        json!({"reason": "One more time."}),
    )
}

#[tokio::test]
async fn each_member_starts_at_the_entry() {
    let h = harness().scheduler().await;
    let (task, _, [code, security]) = checked(&h).await;
    assert_eq!(read(&h, &task.id).await.step.as_deref(), Some("check"));
    assert_ne!(code.id, security.id);
    for (session, title, work) in [
        (&code, "Review code", "Read each changed line."),
        (&security, "Review security", "Look for holes."),
    ] {
        assert!(h.agent_is_running(session));
        let told = h.prompted(session);
        for part in [title, work, "The change is ready."] {
            assert!(told.contains(part), "{part} is not in: {told}");
        }
    }

    // Each later pass briefs nobody again.
    for _ in 0..3 {
        h.notify(&task.id);
        h.flush_scheduler().await;
    }
    assert_eq!(h.prompts_to(&code).len(), 1);
    assert_eq!(h.prompts_to(&security).len(), 1);
}

#[tokio::test]
async fn a_failed_hand_off_to_one_member_is_tried_again_for_that_member() {
    let h = harness().scheduler().await;
    let (task, _, [code, security]) = checked(&h).await;
    let entry = history(&h, &task).await.pop().unwrap();
    let key = |member: &str| member_entry(&entry.id, member);
    for member in MEMBERS {
        assert!(h.store.step_briefed(&key(member)).await.unwrap());
    }

    // The hand-off to the second member gave its claim back.
    h.launcher.kill_session(&security.id).await.unwrap();
    h.store
        .release_step_briefing(&key(MEMBERS[1]), None)
        .await
        .unwrap();
    assert!(h.store.step_briefed(&key(MEMBERS[0])).await.unwrap());
    let seen = h.prompts_to(&security).len();
    h.notify(&task.id);
    eventually(TIMEOUT, "the second member to be briefed", || async {
        h.prompts_to(&security).len() > seen
    })
    .await;
    h.flush_scheduler().await;
    assert!(h.store.step_briefed(&key(MEMBERS[1])).await.unwrap());
    assert_eq!(h.prompts_to(&code).len(), 1);
}

#[tokio::test]
async fn the_step_ends_with_its_last_member() {
    let h = harness().scheduler().await;
    let (task, _, [code, security]) = checked(&h).await;
    let moves = history(&h, &task).await.len();

    h.complete_step(&task, &security, "No finding").await;
    assert_eq!(read(&h, &task.id).await.step.as_deref(), Some("check"));
    assert_eq!(history(&h, &task).await.len(), moves, "no move is written");

    // The member is ended: each later call of its agent is refused.
    for call in ["complete", "fail"] {
        let refused = h
            .error(step_call(&task, &security, call), StatusCode::CONFLICT)
            .await;
        assert!(refused.error.message.contains("completed"), "{refused:?}");
    }
    assert_eq!(
        states(&h, &task).await[1],
        (
            "review-security".into(),
            MemberStatus::Completed,
            Some("No finding".into())
        )
    );

    h.complete_step(&task, &code, "Two nits").await;
    let all = history(&h, &task).await;
    assert_eq!(all.len(), moves + 1);
    let end = all.last().unwrap();
    assert_eq!(end.from_step.as_deref(), Some("check"));
    assert_eq!(end.to_step.as_deref(), Some("land"));
    assert_eq!(end.actor, "agent");
    assert_eq!(
        end.reason.as_deref(),
        Some("review-code:\nTwo nits\n\nreview-security:\nNo finding")
    );
    let land = session_at(&h, &task, "land").await;
    let told = h.prompted(&land);
    for part in ["review-code:\nTwo nits", "review-security:\nNo finding"] {
        assert!(told.contains(part), "{part} is not in: {told}");
    }
}

#[tokio::test]
async fn two_last_calls_make_one_move() {
    let h = harness().scheduler().await;
    let (task, _, [code, security]) = checked(&h).await;
    let moves = history(&h, &task).await.len();
    tokio::join!(
        h.complete_step(&task, &code, "Two nits"),
        h.complete_step(&task, &security, "No finding"),
    );
    on_step(&h, &task, "land").await;
    assert_eq!(history(&h, &task).await.len(), moves + 1);
}

#[tokio::test]
async fn a_last_parallel_step_finishes_the_task() {
    let h = harness().scheduler().await;
    let steps = ["develop", "review-code", "review-security"];
    let task = task_on(&h, "last", LAST, &steps).await;
    let develop = session_at(&h, &task, "develop").await;
    h.complete_step(&task, &develop, "Ready.").await;
    for member in MEMBERS {
        let session = session_at(&h, &task, member).await;
        h.complete_step(&task, &session, "Good.").await;
    }
    assert_eq!(h.status(&task.id).await, TaskStatus::Finished);
}

#[tokio::test]
async fn a_failure_waits_for_the_other_members() {
    let h = harness().scheduler().await;
    let (task, develop, [code, security]) = checked(&h).await;
    let moves = history(&h, &task).await.len();

    h.fail_step(&task, &code, "The test is missing").await;
    assert_eq!(read(&h, &task.id).await.step.as_deref(), Some("check"));
    assert_eq!(history(&h, &task).await.len(), moves);
    assert_eq!(states(&h, &task).await[0].1, MemberStatus::Failed);

    h.complete_step(&task, &security, "No finding").await;
    let all = history(&h, &task).await;
    let end = all.last().unwrap();
    assert_eq!(all.len(), moves + 1);
    assert_eq!(end.from_step.as_deref(), Some("check"));
    assert_eq!(end.to_step.as_deref(), Some("develop"));
    assert_eq!(end.actor, "agent");
    assert_eq!(
        end.reason.as_deref(),
        Some("review-code:\nThe test is missing")
    );
    eventually(TIMEOUT, "the report to reach the step above", || async {
        h.prompted(&develop).contains("The test is missing")
    })
    .await;
}

#[tokio::test]
async fn a_failure_carries_each_report() {
    let h = harness().scheduler().await;
    let (task, develop, [code, security]) = checked(&h).await;
    h.fail_step(&task, &security, "A hole in the parser").await;
    h.fail_step(&task, &code, "The test is missing").await;
    on_step(&h, &task, "develop").await;
    eventually(TIMEOUT, "both reports to reach the step above", || async {
        h.prompted(&develop)
            .contains("review-code:\nThe test is missing\n\nreview-security:\nA hole in the parser")
    })
    .await;
}

/// The failure target of a step below a parallel step is the agent step above
/// that parallel step (workflows, "Failure target of a step").
#[tokio::test]
async fn a_failure_below_a_parallel_step_goes_to_the_agent_step_above_it() {
    let h = harness().scheduler().await;
    let (task, _, members) = checked(&h).await;
    for member in &members {
        h.complete_step(&task, member, "Good.").await;
    }
    let land = session_at(&h, &task, "land").await;
    h.fail_step(&task, &land, "The base moved.").await;
    assert_eq!(read(&h, &task.id).await.step.as_deref(), Some("develop"));
}

#[tokio::test]
async fn a_later_entry_runs_each_member() {
    let h = harness().scheduler().await;
    let (task, develop, [code, security]) = checked(&h).await;
    h.fail_step(&task, &code, "The test is missing").await;
    h.complete_step(&task, &security, "No finding").await;
    on_step(&h, &task, "develop").await;
    let seen = [h.prompts_to(&code).len(), h.prompts_to(&security).len()];
    eventually(TIMEOUT, "the return to develop", || async {
        h.prompted(&develop).contains("The test is missing")
    })
    .await;
    h.complete_step(&task, &develop, "The test is written.")
        .await;
    for (session, seen) in [&code, &security].into_iter().zip(seen) {
        eventually(TIMEOUT, "each member to run again", || async {
            h.prompts_to(session).len() > seen
                && h.prompted(session).contains("The test is written.")
        })
        .await;
    }
    for (_, status, report) in states(&h, &task).await {
        assert_eq!((status, report), (MemberStatus::Running, None));
    }
}

#[tokio::test]
async fn a_read_gives_each_member() {
    let h = harness().scheduler().await;
    let (task, _, [code, security]) = checked(&h).await;
    let mut events = h.bus.subscribe();
    drain_events(&mut events);
    h.complete_step(&task, &code, "Two nits").await;

    let of = |members: &Value| -> Vec<(String, String, String, Option<String>)> {
        let text = |value: &Value| value.as_str().map(str::to_string);
        members
            .as_array()
            .expect("a list of members")
            .iter()
            .map(|m| {
                (
                    text(&m["id"]).unwrap(),
                    text(&m["title"]).unwrap(),
                    text(&m["status"]).unwrap(),
                    text(&m["report"]),
                )
            })
            .collect()
    };
    let member = |id: &str, title: &str, status: &str, report: Option<&str>| {
        (
            id.to_string(),
            title.to_string(),
            status.to_string(),
            report.map(str::to_string),
        )
    };
    let task_read: Value = h.get(&format!("/v1/tasks/{}", task.id)).await;
    assert_eq!(
        of(&task_read["members"]),
        [
            member("review-code", "Review code", "completed", Some("Two nits")),
            member("review-security", "Review security", "running", None),
        ]
    );

    // A row has the members with no report, and the names of each member of
    // its steps.
    let rows: Value = h.get("/v1/tasks").await;
    let row = &rows["tasks"][0];
    assert_eq!(
        of(&row["members"]),
        [
            member("review-code", "Review code", "completed", None),
            member("review-security", "Review security", "running", None),
        ]
    );
    assert!(row["members"][0].get("report").is_none(), "{row}");
    assert_eq!(
        row["steps"][1]["members"],
        json!([{"id": "review-code", "title": "Review code"},
               {"id": "review-security", "title": "Review security"}])
    );

    // The end of a member is an update that carries the whole task.
    next_event(&mut events, |event| {
        matches!(&event.event, DomainEvent::TaskUpdated(update)
            if update.task.id == task.id
                && update.transition.is_none()
                && update.task.members[0].status == MemberStatus::Completed)
    })
    .await;

    h.complete_step(&task, &security, "No finding").await;
    let moved: TaskDto = read(&h, &task.id).await;
    assert_eq!(moved.step.as_deref(), Some("land"));
    assert!(moved.members.is_empty());
}

/// The agent of a member that ended has no work, and the daemon asks nothing
/// of it while another member runs.
#[tokio::test]
async fn an_ended_member_gets_no_work() {
    let h = harness().scheduler().await;
    let (task, develop, [code, security]) = checked(&h).await;
    h.complete_step(&task, &code, "Two nits").await;
    assert!(!ariadne_daemon::attention::work_is_active(&h.store, &code).await);
    assert!(ariadne_daemon::attention::work_is_active(&h.store, &security).await);

    let seen = h.prompts_to(&code).len();
    eventually(TIMEOUT, "the ended member to be idle", || async {
        h.session_status(&code).await == SessionStatus::Idle
    })
    .await;
    h.backdate(
        &["last_activity_at", "launched_at"],
        &code,
        ariadne_daemon::scheduler::QUIET_NUDGE_SECS + 5,
    )
    .await;
    h.notify(&task.id);
    h.flush_scheduler().await;
    assert_quiet(async || assert_eq!(h.prompts_to(&code).len(), seen)).await;

    // The agent of another step makes no step call here.
    let refused = h
        .error(
            step_call(&task, &develop, "complete"),
            StatusCode::FORBIDDEN,
        )
        .await;
    assert!(refused.error.message.contains("current"), "{refused:?}");
}

/// A post names a member, and reaches the agent of that member.
#[tokio::test]
async fn a_post_reaches_a_running_member() {
    let h = harness().scheduler().await;
    let (task, _, [code, security]) = checked(&h).await;
    let post = |to: &str| {
        as_session(
            &format!("/v1/tasks/{}/posts", task.id),
            &code.id,
            json!({"to": to, "body": "Do you read the parser?"}),
        )
    };
    let _: Value = h.json(post("review-security"), StatusCode::OK).await;
    eventually(TIMEOUT, "the post to reach the other member", || async {
        h.prompted(&security).contains("Do you read the parser?")
    })
    .await;
    h.error(post("review-code"), StatusCode::BAD_REQUEST).await;

    h.complete_step(&task, &security, "No finding").await;
    let refused = h
        .error(post("review-security"), StatusCode::BAD_REQUEST)
        .await;
    assert!(refused.error.message.contains("review-security"));
}

/// A parallel step takes no agent, and each of its members takes one
/// (workflows, "No agent for a parallel step").
#[tokio::test]
async fn a_staffing_names_each_member() {
    let h = harness().await;
    let repo = h.repository(&h.git_repo("staffing-repo")).await;
    let _: Value = h
        .json(
            post_json(
                "/v1/workflows",
                json!({"name": "checks", "document": CHECKS}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let create = |steps: &[&str]| {
        let agents: Vec<Value> = steps
            .iter()
            .map(|step| json!({"step": step, "model": "stub:test-model"}))
            .collect();
        post_json(
            "/v1/tasks",
            json!({"title": "Build", "repo_id": repo.id, "host": "local",
                   "workflow": "checks", "agents": agents}),
        )
    };
    for (steps, named) in [
        (
            vec!["develop", "check", "review-code", "review-security", "land"],
            "check",
        ),
        (vec!["develop", "review-code", "land"], "review-security"),
    ] {
        let refused = h.error(create(&steps), StatusCode::BAD_REQUEST).await;
        assert!(refused.error.message.contains(named), "{refused:?}");
    }
    let (_, body) = h.send(get("/v1/tasks")).await;
    let listed: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(listed["tasks"], json!([]), "a refused create makes no task");
    let _: TaskDto = h
        .json(
            create(&["develop", "review-code", "review-security", "land"]),
            StatusCode::CREATED,
        )
        .await;
}
