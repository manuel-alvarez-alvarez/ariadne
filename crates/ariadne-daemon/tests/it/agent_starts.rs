//! The order and the pace of the agents that the scheduler starts on one host,
//! and the limit on the agents at work there
//! (scheduler-attention-and-watchdogs, "One agent start at a time" to "End of a
//! waiting reason").
//!
//! No test here reads the machine. Each one records the load samples itself,
//! and sets the wait between two starts: [`LONG`] never ends in a test, and no
//! wait at all leaves only the sample to wait for. The periodic pass is far
//! off, so what starts work is what the test did.

use std::path::{Path, PathBuf};
use std::time::Duration;

use ariadne_api::hosts::{HostLimitsDto, HostStatsDto};
use ariadne_api::tasks::TaskDto;
use ariadne_core::{Actor, GoalStatus, Seat, SessionStatus, TaskStatus};
use ariadne_daemon::scheduler::{
    QUIET_FLAG_SECS, QUIET_NUDGE_SECS, QUIET_RELAUNCH_SECS, SPAWN_RETRY_BUDGET, SchedEvent,
};
use ariadne_daemon::timeouts::Timeouts;
use ariadne_store::{AgentSession, NewGoal, NewTask, NewTaskAgent, SessionFilter, Task};
use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::common::acp::script;
use crate::common::{
    Harness, TIMEOUT, as_session, eventually, eventually_some, harness, heard_from, post, put_json,
    sh, test_pin,
};
use crate::host_load::timeouts;

/// A wait between two starts that no test sits out.
const LONG: Duration = TIMEOUT.saturating_mul(2);

/// Record a sample of a 16-core machine with `memory` percent in use. One
/// sample at the hold level starts a hold, and it lifts with the first sample
/// below that level.
pub(crate) fn sample(h: &Harness, memory: f64) {
    const GIB: u64 = 1024 * 1024 * 1024;
    h.launcher.cfg.load.record(
        HostStatsDto {
            sampled_at: "2026-12-29T02:40:00Z".into(),
            cpu_percent: 10.0,
            load_per_core: 1.0,
            cores: 16,
            memory_used_percent: memory,
            memory_total_bytes: 64 * GIB,
            memory_available_bytes: 32 * GIB,
            swap_used_bytes: 0,
            disk_free_bytes: 100 * GIB,
            disk_total_bytes: 500 * GIB,
        },
        &HostLimitsDto::default(),
        Duration::ZERO,
        tokio::time::Instant::now(),
    );
}

pub(crate) const CALM: f64 = 10.0;
const OVER: f64 = 95.0;

pub(crate) fn wait_between_starts(h: &Harness, settle: Duration) {
    send(h, SchedEvent::StartSettleForTest(settle));
}

fn send(h: &Harness, event: SchedEvent) {
    h.sched.as_ref().unwrap().send(event).unwrap();
}

/// One full pass, run to its end.
pub(crate) async fn full_pass(h: &Harness) {
    send(h, SchedEvent::FullReconcile);
    h.flush_scheduler().await;
}

/// Set the limit on the agents at work, as a source daemon pushes it.
pub(crate) async fn push_agent_limit(h: &Harness, limit: u32) {
    let current: Value = h.get("/v1/config/sync").await;
    let mut settings = current["configuration"].clone();
    settings["host_agent_limit"] = json!(limit);
    let applied: Value = h
        .json(put_json("/v1/config/sync", settings), StatusCode::OK)
        .await;
    assert_eq!(applied["state"], "in_sync", "{applied}");
}

async fn paced_harness(settle: Duration) -> Harness {
    harness()
        .scheduler()
        .timeouts(Timeouts {
            agent_start_settle: settle,
            ..timeouts()
        })
        .await
}

/// `count` tasks of one active goal, oldest first, that no event told the
/// scheduler about.
async fn tasks(h: &Harness, count: usize) -> Vec<Task> {
    let path = h.git_repo("starts-repo");
    let repo = h.repository(&path).await;
    let goal = h
        .store
        .create_goal(NewGoal {
            base_branch: None,
            title: "Run the tasks".into(),
            description: "Build and land the changes.".into(),
            issue_url: None,
            repository_id: repo.id.clone(),
            pin: test_pin(),
            workflow: Some("develop-review-merge".into()),
        })
        .await
        .unwrap();
    let mut tasks = Vec::new();
    for n in 1..=count {
        let agents = ["develop", "review"]
            .into_iter()
            .map(|step| NewTaskAgent::new(step, Vec::<String>::new(), test_pin()))
            .collect();
        tasks.push(
            h.store
                .create_task(NewTask {
                    goal_id: goal.id.clone(),
                    repo_id: repo.id.clone(),
                    title: format!("Task {n}"),
                    description: "Commit the change.".into(),
                    agents,
                    depends_on: vec![],
                })
                .await
                .unwrap(),
        );
    }
    h.store
        .set_goal_status(&goal.id, GoalStatus::Active)
        .await
        .unwrap();
    tasks
}

/// The sessions of the column agents of every task, in the order they
/// started.
async fn agents(h: &Harness) -> Vec<AgentSession> {
    let mut sessions: Vec<AgentSession> = h
        .store
        .list_sessions(SessionFilter::default())
        .await
        .unwrap()
        .into_iter()
        .filter(|s| s.seat() == Some(Seat::Agent))
        .collect();
    sessions.sort_by(|a, b| a.id.cmp(&b.id));
    sessions
}

/// The tasks whose agents started, in that order.
async fn started(h: &Harness) -> Vec<String> {
    agents(h)
        .await
        .into_iter()
        .map(|s| s.task_id.unwrap())
        .collect()
}

/// Wait until the agents of `tasks` started, in that order, and no other.
async fn until_started(h: &Harness, tasks: &[&Task]) {
    let wanted: Vec<String> = tasks.iter().map(|t| t.id.clone()).collect();
    eventually(TIMEOUT, "the next start", || async {
        started(h).await.len() >= wanted.len()
    })
    .await;
    h.flush_scheduler().await;
    assert_eq!(started(h).await, wanted);
}

/// The session of `task`'s latest agent, once its turn is over.
async fn idle(h: &Harness, task: &Task) -> AgentSession {
    eventually_some(TIMEOUT, "the agent to end its turn", || async {
        agents(h)
            .await
            .into_iter()
            .rfind(|s| s.task_id.as_ref() == Some(&task.id))
            .filter(|s| s.status() == SessionStatus::Idle && !h.prompts_to(s).is_empty())
    })
    .await
}

async fn reason(h: &Harness, task: &Task) -> String {
    let dto: TaskDto = h.get(&format!("/v1/tasks/{}", task.id)).await;
    dto.reason.unwrap_or_default()
}

fn waits_for_hold(reason: &str) -> bool {
    reason.starts_with("Waiting: host ") && reason.ends_with(" is over capacity (memory 95 %)")
}

pub(crate) fn waits_for_pace(reason: &str) -> bool {
    reason.starts_with("Waiting: host ") && reason.ends_with(" starts one agent at a time")
}

pub(crate) fn waits_for_limit(reason: &str, limit: u32) -> bool {
    reason.starts_with("Waiting: host ")
        && reason.ends_with(&format!(" is at its agent limit ({limit})"))
}

/// Hold the first turn of each agent started from now on open until `file`
/// exists, where its prompt has the text `marker`.
pub(crate) fn hold_turns(h: &Harness, marker: &str, file: &Path) {
    let mut scripted = script();
    scripted["stored_sessions"] = json!(["uuid-1234", "stub-session"]);
    scripted["prompts"][0]["wait_for_prompt"] = json!(marker);
    scripted["prompts"][0]["wait_for"] = json!(file.display().to_string());
    h.agent.reprogram(scripted);
}

/// Kill the agent of `session` and revive it as a user does. The agent is up,
/// its session says running, and it has no turn.
///
/// The resume answers before the new agent reports `session_start`. That
/// report stamps `last_activity_at` and undoes an earlier backdate, so this
/// waits for it.
pub(crate) async fn revive(h: &Harness, session: &AgentSession) {
    for action in ["kill", "resume"] {
        let _: Value = h
            .json(
                post(&format!("/v1/sessions/{}/{action}", session.id)),
                StatusCode::OK,
            )
            .await;
    }
    eventually(TIMEOUT, "the report of the revived agent", async || {
        heard_from(&h.store.get_session(&session.id).await.unwrap())
    })
    .await;
    assert!(h.launcher.acp.is_running(&session.id));
    assert_eq!(h.session_status(session).await, SessionStatus::Running);
}

/// Complete the develop column of `task` with a commit.
async fn complete_develop(h: &Harness, task: &Task, develop: &AgentSession) {
    let worktree = PathBuf::from(develop.worktree_path.clone().unwrap());
    sh(
        &worktree,
        "echo change > feature && git add feature && git -c user.name=Test -c user.email=test@test commit -qm 'feat: add the feature'",
    );
    let moved: Value = h
        .json(
            as_session(
                &format!("/v1/tasks/{}/step/complete", task.id),
                &develop.id,
                json!({"reason": "The feature is committed."}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(moved["step"], "review");
}

/// The lift of a hold starts one of the tasks that waited, the oldest. The
/// next starts only after the interval and a sample newer than that start.
/// More passes than the launch budget fail no task that waits.
#[tokio::test]
async fn a_lift_starts_one_task_and_the_next_after_the_interval_and_a_newer_sample() {
    let h = paced_harness(LONG).await;
    sample(&h, OVER);
    let tasks = tasks(&h, 3).await;
    let [first, second, third] = &tasks[..] else {
        unreachable!()
    };
    full_pass(&h).await;
    for task in &tasks {
        assert!(waits_for_hold(&reason(&h, task).await));
    }
    assert!(started(&h).await.is_empty());

    sample(&h, CALM);
    until_started(&h, &[first]).await;
    sample(&h, CALM);
    for _ in 0..=SPAWN_RETRY_BUDGET {
        full_pass(&h).await;
    }
    assert_eq!(
        started(&h).await,
        std::slice::from_ref(&first.id),
        "a newer sample alone starts nothing: the interval runs"
    );
    assert_eq!(reason(&h, first).await, "");
    for task in [second, third] {
        assert!(waits_for_pace(&reason(&h, task).await));
        assert_eq!(h.status(&task.id).await, TaskStatus::Ready);
    }

    wait_between_starts(&h, Duration::ZERO);
    full_pass(&h).await;
    until_started(&h, &[first, second]).await;
    full_pass(&h).await;
    assert_eq!(
        started(&h).await.len(),
        2,
        "the interval alone starts nothing: no sample is newer than the start"
    );
    assert!(waits_for_pace(&reason(&h, third).await));

    // The sample itself wakes the scheduler.
    sample(&h, CALM);
    until_started(&h, &[first, second, third]).await;
    assert_eq!(reason(&h, third).await, "");
}

/// The end of the interval wakes the scheduler: no pass and no sample comes
/// after it.
#[tokio::test]
async fn the_end_of_the_interval_starts_the_next_task() {
    let h = paced_harness(crate::common::RUNS_OUT).await;
    sample(&h, OVER);
    let tasks = tasks(&h, 2).await;
    full_pass(&h).await;
    sample(&h, CALM);
    until_started(&h, &[&tasks[0]]).await;
    sample(&h, CALM);
    until_started(&h, &[&tasks[0], &tasks[1]]).await;
}

/// A host that returns to `hold` between two starts keeps the rest waiting
/// until the next lift.
#[tokio::test]
async fn a_new_hold_between_two_starts_keeps_the_rest_waiting() {
    let h = paced_harness(Duration::ZERO).await;
    sample(&h, OVER);
    let tasks = tasks(&h, 2).await;
    full_pass(&h).await;
    sample(&h, CALM);
    until_started(&h, &[&tasks[0]]).await;

    sample(&h, OVER);
    for _ in 0..=SPAWN_RETRY_BUDGET {
        full_pass(&h).await;
    }
    assert_eq!(started(&h).await, [tasks[0].id.clone()]);
    assert!(waits_for_hold(&reason(&h, &tasks[1]).await));
    assert_eq!(h.status(&tasks[1].id).await, TaskStatus::Ready);

    sample(&h, CALM);
    until_started(&h, &[&tasks[0], &tasks[1]]).await;
}

/// All that waits starts in the end: the next column of the task under way
/// first, then the new tasks, the oldest first, though each of those is older
/// than the task under way.
#[tokio::test]
async fn waiting_work_starts_with_the_next_column_and_then_the_oldest_task() {
    let h = paced_harness(Duration::ZERO).await;
    let tasks = tasks(&h, 3).await;
    let [old, newer, under_way] = &tasks[..] else {
        unreachable!()
    };
    sample(&h, CALM);
    h.notify(&under_way.id);
    let develop = idle(&h, under_way).await;
    sample(&h, OVER);
    complete_develop(&h, under_way, &develop).await;
    full_pass(&h).await;
    for task in &tasks {
        assert!(waits_for_hold(&reason(&h, task).await));
    }

    sample(&h, CALM);
    until_started(&h, &[under_way, under_way]).await;
    sample(&h, CALM);
    until_started(&h, &[under_way, under_way, old]).await;
    sample(&h, CALM);
    until_started(&h, &[under_way, under_way, old, newer]).await;
}

/// A wake about a new task does not put it ahead of an older one that waits.
#[tokio::test]
async fn a_new_task_that_wakes_the_scheduler_gives_way_to_one_that_waits() {
    let h = paced_harness(LONG).await;
    let tasks = tasks(&h, 3).await;
    let [first, waits, new] = &tasks[..] else {
        unreachable!()
    };
    sample(&h, CALM);
    h.notify(&first.id);
    until_started(&h, &[first]).await;
    h.notify(&waits.id);
    h.flush_scheduler().await;
    assert!(waits_for_pace(&reason(&h, waits).await));

    sample(&h, CALM);
    wait_between_starts(&h, Duration::ZERO);
    h.notify(&new.id);
    until_started(&h, &[first, waits]).await;
    assert!(waits_for_pace(&reason(&h, new).await));
}

/// The limit counts the agents that owe a turn. An idle one leaves its place,
/// and its stop wakes the scheduler. The orchestrator takes no place.
#[tokio::test]
async fn an_agent_that_stops_frees_its_place_for_the_next_task() {
    let h = paced_harness(Duration::ZERO).await;
    push_agent_limit(&h, 1).await;
    let release = h.at("release");
    // Every prompt is held, the orchestrator's briefing too.
    hold_turns(&h, "", &release);
    let tasks = tasks(&h, 2).await;
    sample(&h, CALM);
    full_pass(&h).await;
    until_started(&h, &[&tasks[0]]).await;
    let orchestrator = h
        .store
        .list_sessions(SessionFilter::default())
        .await
        .unwrap()
        .into_iter()
        .find(|s| s.seat() == Some(Seat::Orchestrator))
        .expect("the goal has its orchestrator");
    assert_eq!(
        h.session_status(&orchestrator).await,
        SessionStatus::Running
    );

    sample(&h, CALM);
    for _ in 0..=SPAWN_RETRY_BUDGET {
        full_pass(&h).await;
    }
    assert_eq!(started(&h).await, [tasks[0].id.clone()]);
    assert!(waits_for_limit(&reason(&h, &tasks[1]).await, 1));
    assert_eq!(h.status(&tasks[1].id).await, TaskStatus::Ready);

    std::fs::write(&release, "").unwrap();
    until_started(&h, &[&tasks[0], &tasks[1]]).await;
    let first = idle(&h, &tasks[0]).await;
    assert!(
        h.launcher.acp.is_running(&first.id),
        "it is idle, not ended"
    );
    assert_eq!(reason(&h, &tasks[1]).await, "");
}

/// An agent that the daemon kills frees its place at once.
#[tokio::test]
async fn an_agent_that_is_killed_frees_its_place_for_the_next_task() {
    let h = paced_harness(Duration::ZERO).await;
    push_agent_limit(&h, 1).await;
    let never = h.at("never");
    hold_turns(&h, "Task 1", &never);
    let tasks = tasks(&h, 2).await;
    sample(&h, CALM);
    full_pass(&h).await;
    until_started(&h, &[&tasks[0]]).await;
    sample(&h, CALM);
    full_pass(&h).await;
    assert!(waits_for_limit(&reason(&h, &tasks[1]).await, 1));

    h.store
        .transition_task(
            &tasks[0].id,
            TaskStatus::Cancelled,
            Actor::User,
            Some("not wanted"),
            None,
        )
        .await
        .unwrap();
    h.notify(&tasks[0].id);
    until_started(&h, &[&tasks[0], &tasks[1]]).await;
}

/// A limit of 0 is no limit, and the default of a 16-core machine is 8.
#[tokio::test]
async fn the_default_limit_follows_the_cores_and_0_is_no_limit() {
    let h = paced_harness(Duration::ZERO).await;
    let never = h.at("never");
    hold_turns(&h, "Task ", &never);
    let tasks = tasks(&h, 9).await;
    let order: Vec<&Task> = tasks.iter().collect();
    for count in 1..=8 {
        sample(&h, CALM);
        full_pass(&h).await;
        until_started(&h, &order[..count]).await;
    }
    sample(&h, CALM);
    full_pass(&h).await;
    assert_eq!(started(&h).await.len(), 8);
    assert!(waits_for_limit(&reason(&h, &tasks[8]).await, 8));

    push_agent_limit(&h, 0).await;
    full_pass(&h).await;
    until_started(&h, &order).await;
}

/// The relaunch of a quiet agent is a start: it waits for the interval too.
#[tokio::test]
async fn the_relaunch_of_a_quiet_agent_waits_for_the_pacing() {
    let h = paced_harness(LONG).await;
    let tasks = tasks(&h, 1).await;
    sample(&h, CALM);
    h.notify(&tasks[0].id);
    let agent = idle(&h, &tasks[0]).await;
    sample(&h, CALM);
    h.backdate(
        &["last_activity_at", "launched_at"],
        &agent,
        QUIET_RELAUNCH_SECS + 5,
    )
    .await;
    let launch = h.store.get_session(&agent.id).await.unwrap().launch_id;
    full_pass(&h).await;
    assert_eq!(
        h.store.get_session(&agent.id).await.unwrap().launch_id,
        launch
    );

    wait_between_starts(&h, Duration::ZERO);
    full_pass(&h).await;
    assert_ne!(
        h.store.get_session(&agent.id).await.unwrap().launch_id,
        launch
    );
}

/// A revived agent says running and has no turn. Its nudge waits for a place
/// under the limit, past each time in `quiet`. It gets that nudge once there
/// is a place, and is not flagged stalled or relaunched instead. Its silence
/// then counts from the nudge.
async fn the_nudge_waits_for_a_place(quiet: &[i64]) {
    let h = paced_harness(Duration::ZERO).await;
    push_agent_limit(&h, 1).await;
    let release = h.at("release");
    hold_turns(&h, "Task 2", &release);
    let tasks = tasks(&h, 2).await;
    sample(&h, CALM);
    full_pass(&h).await;
    let agent = idle(&h, &tasks[0]).await;
    sample(&h, CALM);
    full_pass(&h).await;
    until_started(&h, &[&tasks[0], &tasks[1]]).await;

    revive(&h, &agent).await;
    let launch = h.store.get_session(&agent.id).await.unwrap().launch_id;
    let told = h.prompts_to(&agent).len();
    let quiet_for = async |secs: i64| {
        h.backdate(&["last_activity_at", "launched_at"], &agent, secs + 5)
            .await;
    };
    let is_left_alone = async |prompts: usize, when: &str| {
        let session = h.store.get_session(&agent.id).await.unwrap();
        assert_eq!(h.prompts_to(&agent).len(), prompts, "{when}");
        assert_eq!(session.attention_reason(), None, "{when}");
        assert_eq!(session.launch_id, launch, "{when}");
    };
    for secs in quiet {
        quiet_for(*secs).await;
        full_pass(&h).await;
        is_left_alone(told, &format!("waits, quiet for {secs} s")).await;
    }

    sample(&h, CALM);
    std::fs::write(&release, "").unwrap();
    eventually(TIMEOUT, "the nudge", async || {
        h.prompts_to(&agent).len() == told + 1
            && h.session_status(&agent).await == SessionStatus::Idle
    })
    .await;
    is_left_alone(told + 1, "nudged").await;

    // The row is as old as before the nudge.
    quiet_for(*quiet.last().unwrap()).await;
    full_pass(&h).await;
    is_left_alone(told + 1, "just after the nudge").await;
}

#[tokio::test]
async fn the_nudge_of_a_revived_agent_waits_for_a_place_under_the_agent_limit() {
    the_nudge_waits_for_a_place(&[QUIET_NUDGE_SECS, QUIET_FLAG_SECS]).await;
}

#[tokio::test]
async fn a_nudge_that_waits_past_the_relaunch_time_under_the_agent_limit_is_still_sent() {
    the_nudge_waits_for_a_place(&[QUIET_NUDGE_SECS, QUIET_FLAG_SECS, QUIET_RELAUNCH_SECS]).await;
}

/// The settings file holds the limit. Left out, it is not set.
#[test]
fn the_settings_file_holds_the_agent_limit() {
    for (text, limit) in [("", None), ("host_agent_limit = 3\n", Some(3))] {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(home.path().join("config.toml"), text).unwrap();
        let config = ariadne_daemon::config::Config::load(Some(home.path().into())).unwrap();
        assert_eq!(config.live_settings().host_agent_limit, limit);
    }
}
