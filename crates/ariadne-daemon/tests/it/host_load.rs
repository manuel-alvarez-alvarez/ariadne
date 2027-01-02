//! The load of each host's machine, and the hold of new work on a host over
//! its limits (hosts; the scheduler's half is
//! scheduler-attention-and-watchdogs).
//!
//! Each test sets every limit itself: the machine running the tests can be
//! over the default ones. A memory hold level of 0 % holds any machine, and
//! no level holds none.

use std::path::PathBuf;

use crate::common::{
    Harness, RUNS_OUT, TIMEOUT, as_session, eventually, eventually_some, harness, next_event,
    patch_json, put_json, sh, store_copy, test_pin,
};
use crate::host_health::{Health, listed, serve_on_tcp};
use ariadne_api::HealthResponse;
use ariadne_api::hosts::{HostColor, HostDto, HostStatus, PressureLevel};
use ariadne_api::stream::DomainEvent;
use ariadne_api::tasks::TaskDto;
use ariadne_core::{GoalStatus, TaskStatus};
use ariadne_daemon::scheduler::{QUIET_RELAUNCH_SECS, SPAWN_RETRY_BUDGET, SchedEvent};
use ariadne_daemon::timeouts::Timeouts;
use ariadne_store::{AgentSession, NewGoal, NewTask, NewTaskAgent, SessionFilter, Task};
use axum::http::StatusCode;
use serde_json::{Value, json};

/// The `[host_limits]` section that holds nothing: no level on any metric.
const CALM: &str = "cpu_percent = {}\nload_per_core = {}\nmemory_percent = {}\n\
                    swap_used_gb = {}\ndisk_free_gb = {}\n";

/// The `[host_limits]` section that holds any machine.
pub(crate) const FULL: &str = "cpu_percent = {}\nload_per_core = {}\nmemory_percent = { hold = 0 }\n\
                    swap_used_gb = {}\ndisk_free_gb = {}\n";

/// The limits as the settings push carries them: a memory hold level of
/// `memory_hold`, and no other level.
pub(crate) fn limits(memory_hold: Option<f64>) -> Value {
    json!({
        "cpu_percent": {}, "load_per_core": {}, "swap_used_gb": {}, "disk_free_gb": {},
        "memory_percent": {"hold": memory_hold},
    })
}

/// A sample at each 50 ms, a settle time that runs out, and no periodic
/// pass of the scheduler: what starts held work is the lift itself.
pub(crate) fn timeouts() -> Timeouts {
    Timeouts {
        host_check: RUNS_OUT / 10,
        host_hold_settle: RUNS_OUT / 3,
        agent_start_settle: RUNS_OUT / 10,
        full_reconcile: TIMEOUT * 2,
        cancel_grace: RUNS_OUT,
        turn_end_grace: RUNS_OUT,
        ..Timeouts::default()
    }
}

/// `local`, as `GET /v1/hosts` lists it.
async fn local(h: &Harness) -> HostDto {
    let hosts: Vec<HostDto> = h.get("/v1/hosts").await;
    hosts[0].clone()
}

/// Wait until `local` is held, or not.
pub(crate) async fn held(h: &Harness, held: bool) -> HostDto {
    eventually_some(TIMEOUT, "the hold of the local host", || async {
        let host = local(h).await;
        (host.held == held).then_some(host)
    })
    .await
}

/// Push `limits` to the daemon as a source daemon does, with its other
/// settings as they are.
pub(crate) async fn push_limits(h: &Harness, limits: Value) {
    let current: Value = h.get("/v1/config/sync").await;
    let mut settings = current["configuration"].clone();
    settings["host_limits"] = limits;
    let applied: Value = h
        .json(put_json("/v1/config/sync", settings), StatusCode::OK)
        .await;
    assert_eq!(applied["state"], "in_sync", "{applied}");
}

/// A task of an active goal on the develop-review-merge workflow.
async fn stepped(h: &Harness) -> Task {
    let path = h.git_repo("load-repo");
    let repo = h.repository(&path).await;
    let goal = h
        .store
        .create_goal(NewGoal {
            base_branch: None,
            title: "Run the columns".into(),
            description: "Build and land a change.".into(),
            issue_url: None,
            repository_id: repo.id.clone(),
            pin: test_pin(),
            workflow: Some("develop-review-merge".into()),
        })
        .await
        .unwrap();
    let agents = ["develop", "review"]
        .into_iter()
        .map(|step| {
            let mut pin = test_pin();
            pin.model = format!("stub:{step}-model");
            NewTaskAgent::new(step, Vec::<String>::new(), pin)
        })
        .collect();
    let task = h
        .store
        .create_task(NewTask {
            goal_id: goal.id.clone(),
            repo_id: repo.id,
            title: "Build the feature".into(),
            description: "Commit the change.".into(),
            agents,
            depends_on: vec![],
        })
        .await
        .unwrap();
    h.store
        .set_goal_status(&goal.id, GoalStatus::Active)
        .await
        .unwrap();
    h.notify(&task.id);
    task
}

/// The sessions of `task` for its agent on `step`.
async fn sessions_at(h: &Harness, task: &Task, step: &str) -> Vec<AgentSession> {
    let agent = h
        .store
        .list_task_agents(&task.id)
        .await
        .unwrap()
        .into_iter()
        .find(|a| a.step == step)
        .unwrap();
    h.store
        .list_sessions(SessionFilter {
            task_id: Some(task.id.clone()),
            ..Default::default()
        })
        .await
        .unwrap()
        .into_iter()
        .filter(|s| s.task_agent_id.as_ref() == Some(&agent.id))
        .collect()
}

/// The session of the agent on `step`, once it has its briefing.
async fn briefed_at(h: &Harness, task: &Task, step: &str) -> AgentSession {
    eventually_some(TIMEOUT, "the column agent's briefing", || async {
        sessions_at(h, task, step)
            .await
            .into_iter()
            .find(|s| !h.prompts_to(s).is_empty())
    })
    .await
}

/// The task's `reason`, as `GET /v1/tasks/{id}` gives it.
async fn reason(h: &Harness, task: &Task) -> Option<String> {
    let dto: TaskDto = h.get(&format!("/v1/tasks/{}", task.id)).await;
    dto.reason
}

/// Whether `reason` says the task waits on this host for its memory, in
/// the words of the task's reason: "Waiting: host NAME is over capacity
/// (memory N %)".
pub(crate) fn waits_on_memory(reason: &str) -> bool {
    reason
        .strip_prefix("Waiting: host ")
        .and_then(|rest| rest.split_once(" is over capacity (memory "))
        .is_some_and(|(name, value)| !name.is_empty() && value.ends_with(" %)"))
}

/// The daemon samples its machine at each host check. `GET /v1/health`
/// gives the latest sample, and `local` carries it with its pressure, and a
/// `host_updated` event with each change.
#[tokio::test]
async fn the_health_and_the_local_host_carry_the_latest_sample_of_the_machine() {
    let h = harness().timeouts(timeouts()).host_load(CALM).await;
    let mut events = h.bus.subscribe();
    let first = next_event(
        &mut events,
        |event| matches!(&event.event, DomainEvent::HostUpdated(host) if host.name == "local"),
    )
    .await;
    let DomainEvent::HostUpdated(published) = first.event else {
        unreachable!()
    };
    let stats = published
        .stats
        .clone()
        .expect("the event carries the stats");
    assert!(stats.cores >= 1);
    assert!(stats.memory_total_bytes > 0);
    assert!(stats.memory_available_bytes <= stats.memory_total_bytes);
    assert!(stats.disk_total_bytes > 0);
    assert!(stats.disk_free_bytes <= stats.disk_total_bytes);
    assert_eq!(
        published.pressure.map(|p| p.level),
        Some(PressureLevel::Ok),
        "no level is set"
    );
    assert!(!published.held);
    assert_eq!(published.held_reason, None);

    let health: HealthResponse = h.get("/v1/health").await;
    let sampled = health.stats.expect("the health carries the sample");
    assert_eq!(sampled.cores, stats.cores);
    assert_eq!(sampled.memory_total_bytes, stats.memory_total_bytes);
    assert_eq!(health.pressure.map(|p| p.level), Some(PressureLevel::Ok));

    let listed = local(&h).await;
    assert_eq!(listed.stats.map(|s| s.cores), Some(stats.cores));
    assert!(listed.pressure.is_some());
}

/// The `host_updated` event of a sample carries the whole row of `local`, its
/// selected colour included: a client replaces its row with the event's.
#[tokio::test]
async fn a_sample_publishes_the_local_host_with_its_color() {
    let h = harness().timeouts(timeouts()).host_load(CALM).await;
    let _: Value = h
        .json(
            patch_json(
                "/v1/hosts/local",
                json!({"color": "orange", "icon": "laptop-minimal"}),
            ),
            StatusCode::OK,
        )
        .await;
    let mut events = h.bus.subscribe();
    // Only a sample moves the hold, so the held row is one a sample published.
    push_limits(&h, limits(Some(0.0))).await;
    let sampled = next_event(
        &mut events,
        |event| matches!(&event.event, DomainEvent::HostUpdated(host) if host.name == "local" && host.held),
    )
    .await;
    let DomainEvent::HostUpdated(published) = sampled.event else {
        unreachable!()
    };
    assert_eq!(published.color, Some(HostColor::Orange));
    assert_eq!(published.icon.as_deref(), Some("laptop-minimal"));
}

/// A daemon that samples nothing yet has no stats in its health, and
/// `local` has null stats and pressure and no hold.
#[tokio::test]
async fn a_daemon_with_no_sample_gives_null_stats_and_no_hold() {
    let h = harness().await;
    let health: Value = h.get("/v1/health").await;
    assert_eq!(health["stats"], Value::Null);
    assert_eq!(health["pressure"], Value::Null);
    let host: Value = h.get::<Vec<Value>>("/v1/hosts").await[0].clone();
    assert_eq!(
        (
            &host["stats"],
            &host["pressure"],
            &host["held"],
            &host["held_reason"]
        ),
        (&Value::Null, &Value::Null, &json!(false), &Value::Null)
    );
}

/// The settings file's `[host_limits]` section sets the levels, a metric it
/// does not name keeps its defaults, and a level it refuses names itself.
#[test]
fn the_settings_file_holds_the_limits_and_their_defaults() {
    let home = tempfile::tempdir().unwrap();
    std::fs::write(
        home.path().join("config.toml"),
        "[host_limits]\nmemory_percent = { warn = 70, hold = 97 }\nswap_used_gb = {}\n",
    )
    .unwrap();
    let config = ariadne_daemon::config::Config::load(Some(home.path().into())).unwrap();
    let limits = config.host_limits;
    assert_eq!(
        (limits.memory_percent.warn, limits.memory_percent.hold),
        (Some(70.0), Some(97.0))
    );
    assert_eq!(
        (limits.swap_used_gb.warn, limits.swap_used_gb.hold),
        (None, None)
    );
    assert_eq!(
        (limits.load_per_core.warn, limits.load_per_core.hold),
        (None, None)
    );
    assert_eq!(
        (limits.disk_free_gb.warn, limits.disk_free_gb.hold),
        (Some(20.0), Some(5.0))
    );
    assert_eq!(
        (limits.cpu_percent.warn, limits.cpu_percent.hold),
        (Some(80.0), Some(90.0))
    );
    assert_eq!(config.live_settings().host_limits, limits);

    std::fs::write(
        home.path().join("config.toml"),
        "[host_limits]\nload_per_core = { hold = -1 }\n",
    )
    .unwrap();
    let refused = ariadne_daemon::config::Config::load(Some(home.path().into()))
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("host_limits.load_per_core.hold"),
        "{refused}"
    );
}

/// While the host is held, a task that is ready waits with the reason, and
/// no agent starts. When the hold lifts, the scheduler wakes and starts it
/// with no user action: the periodic pass is far off.
#[tokio::test]
async fn a_held_host_starts_no_new_task_until_the_hold_lifts() {
    let h = harness()
        .scheduler()
        .timeouts(timeouts())
        .host_load(FULL)
        .await;
    let host = held(&h, true).await;
    let held_reason = host.held_reason.clone().unwrap();
    assert!(held_reason.starts_with("memory "), "{held_reason}");
    assert!(held_reason.ends_with(" %"), "{held_reason}");
    assert_eq!(host.pressure.unwrap().memory, PressureLevel::Hold);

    let task = stepped(&h).await;
    h.flush_scheduler().await;
    eventually(TIMEOUT, "the reason of the waiting task", || async {
        reason(&h, &task)
            .await
            .is_some_and(|reason| waits_on_memory(&reason))
    })
    .await;
    assert_eq!(
        h.store.get_task(&task.id).await.unwrap().status(),
        TaskStatus::Ready
    );
    assert!(sessions_at(&h, &task, "develop").await.is_empty());

    push_limits(&h, limits(None)).await;
    held(&h, false).await;
    let develop = briefed_at(&h, &task, "develop").await;
    assert!(h.prompted(&develop).contains("Build the feature"));
    assert_eq!(reason(&h, &task).await, None);
}

/// A hold that starts while a column's agent is at work lets it go on: its
/// step call moves the task on. The next column does not start while the
/// host is held, and the watchdog fails nothing: the passes spend no launch
/// and the quiet agent of the column before is left alone. When the hold
/// lifts, the next column starts.
#[tokio::test]
async fn a_hold_between_columns_waits_without_the_watchdog_and_lifts() {
    let h = harness()
        .scheduler()
        .timeouts(timeouts())
        .host_load(CALM)
        .await;
    let task = stepped(&h).await;
    let develop = briefed_at(&h, &task, "develop").await;
    let worktree = PathBuf::from(develop.worktree_path.clone().unwrap());

    push_limits(&h, limits(Some(0.0))).await;
    held(&h, true).await;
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
    eventually(TIMEOUT, "the reason of the held column", || async {
        reason(&h, &task)
            .await
            .is_some_and(|reason| waits_on_memory(&reason))
    })
    .await;

    eventually(TIMEOUT, "the develop agent to end its turn", || async {
        h.store.get_session(&develop.id).await.unwrap().status()
            == ariadne_core::SessionStatus::Idle
    })
    .await;
    let develop_prompts = h.prompts_to(&develop).len();
    h.backdate(
        &["last_activity_at", "launched_at"],
        &develop,
        QUIET_RELAUNCH_SECS + 5,
    )
    .await;
    for _ in 0..=SPAWN_RETRY_BUDGET {
        h.sched
            .as_ref()
            .unwrap()
            .send(SchedEvent::FullReconcile)
            .unwrap();
        h.flush_scheduler().await;
    }
    let waiting_task = h.store.get_task(&task.id).await.unwrap();
    assert_eq!(waiting_task.status(), TaskStatus::InProgress);
    assert_eq!(waiting_task.step.as_deref(), Some("review"));
    assert!(sessions_at(&h, &task, "review").await.is_empty());
    assert_eq!(h.prompts_to(&develop).len(), develop_prompts);
    assert!(h.launcher.acp.is_running(&develop.id));
    assert!(
        h.store
            .get_session(&develop.id)
            .await
            .unwrap()
            .attention_reason()
            .is_none()
    );

    push_limits(&h, limits(None)).await;
    held(&h, false).await;
    let review = briefed_at(&h, &task, "review").await;
    assert!(h.prompted(&review).contains("The feature is committed."));
    assert_eq!(reason(&h, &task).await, None);
}

/// A briefed agent that stays quiet past the relaunch threshold while the host
/// is held is not killed and started again: a relaunch starts a process.
#[tokio::test]
async fn a_hold_defers_the_relaunch_of_a_quiet_agent() {
    let h = harness()
        .scheduler()
        .timeouts(timeouts())
        .host_load(CALM)
        .await;
    let task = stepped(&h).await;
    let develop = briefed_at(&h, &task, "develop").await;
    eventually(TIMEOUT, "the develop agent to end its turn", || async {
        h.store.get_session(&develop.id).await.unwrap().status()
            == ariadne_core::SessionStatus::Idle
    })
    .await;
    push_limits(&h, limits(Some(0.0))).await;
    held(&h, true).await;
    h.backdate(
        &["last_activity_at", "launched_at"],
        &develop,
        QUIET_RELAUNCH_SECS + 5,
    )
    .await;
    let launched = h.store.get_session(&develop.id).await.unwrap().launched_at;
    h.sched
        .as_ref()
        .unwrap()
        .send(SchedEvent::FullReconcile)
        .unwrap();
    h.flush_scheduler().await;
    let after = h.store.get_session(&develop.id).await.unwrap();
    assert_eq!(after.launched_at, launched);
    assert!(h.launcher.acp.is_running(&develop.id));
}

/// The daemon samples its machine before the scheduler starts: the first pass
/// of a started `ariadned` reads a hold, never an unmeasured machine. A task
/// persisted `ready` before the start is left `ready`, with its reason.
#[tokio::test]
async fn the_first_sample_is_in_before_the_scheduler_starts() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("config.toml"), format!("[host_limits]\n{FULL}")).unwrap();
    let db = home.join("ariadne.db");
    store_copy(&db).await;
    let store = ariadne_store::Store::open(&db).await.unwrap();
    let path = dir.path().join("repo");
    std::fs::create_dir_all(&path).unwrap();
    let repo = store
        .create_repository(ariadne_store::NewRepository {
            auto_merge: None,
            landing: None,
            specification: None,
            default_workflow: None,
            path: path.display().to_string(),
            base_branch: "main".into(),
            description: None,
            permission_mode: None,
        })
        .await
        .unwrap();
    let goal = store
        .create_goal(NewGoal {
            base_branch: None,
            title: "Run the columns".into(),
            description: "Build and land a change.".into(),
            issue_url: None,
            repository_id: repo.id.clone(),
            pin: test_pin(),
            workflow: Some("develop-review-merge".into()),
        })
        .await
        .unwrap();
    let agents = ["develop", "review"]
        .into_iter()
        .map(|step| NewTaskAgent::new(step, Vec::<String>::new(), test_pin()))
        .collect();
    let task = store
        .create_task(NewTask {
            goal_id: goal.id.clone(),
            repo_id: repo.id,
            title: "Build the feature".into(),
            description: "Commit the change.".into(),
            agents,
            depends_on: vec![],
        })
        .await
        .unwrap();
    store
        .set_goal_status(&goal.id, GoalStatus::Active)
        .await
        .unwrap();
    store.close().await;

    let _daemon = crate::common::daemon::Daemon::spawn(&home, &[]);
    let client = ariadne_client::Client::for_home(Some(home));
    let held = eventually_some(TIMEOUT, "the reason of the held task", || async {
        let held: TaskDto = client
            .get_json(&format!("/v1/tasks/{}", task.id))
            .await
            .ok()?;
        held.reason
            .as_deref()
            .is_some_and(waits_on_memory)
            .then_some(held)
    })
    .await;
    assert_eq!(held.status, TaskStatus::Ready, "{held:?}");
}

/// The row that says `ready` already carries the hold of the answer that made
/// it so: a host over its limits is never ready and clear.
#[tokio::test]
async fn the_first_ready_row_carries_the_hold_of_the_answer() {
    let far = harness().timeouts(timeouts()).host_load(FULL).await;
    let endpoint = format!("http://{}", serve_on_tcp(&far, &Health::default()).await);
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(
        home.join("host-fixture.toml"),
        format!("[hosts.far]\nendpoint = \"{endpoint}\"\n"),
    )
    .unwrap();
    let source = harness().home(home).timeouts(timeouts()).await;
    source.state.hosts.start();
    let ready = eventually_some(TIMEOUT, "the far host ready", || async {
        let host = listed(&source).await;
        (host.status == HostStatus::Ready).then_some(host)
    })
    .await;
    assert!(ready.held, "{ready:?}");
    assert!(ready.stats.is_some());
}

/// A host reports its stats and pressure in its health, and the source
/// daemon pushes its limits to it with the other settings. The host holds
/// on them, and `GET /v1/hosts` shows its stats and its hold. A host that is
/// down, or that sends no stats, has null stats and pressure.
#[tokio::test]
async fn a_host_reports_its_stats_and_holds_on_the_pushed_limits() {
    let far = harness().timeouts(timeouts()).host_load(CALM).await;
    let health = Health::default();
    let endpoint = format!("http://{}", serve_on_tcp(&far, &health).await);
    let old = harness().await;
    let old_endpoint = format!("http://{}", serve_on_tcp(&old, &Health::default()).await);

    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(
        home.join("host-fixture.toml"),
        format!(
            "[hosts.far]\nendpoint = \"{endpoint}\"\n[hosts.old]\nendpoint = \"{old_endpoint}\"\n"
        ),
    )
    .unwrap();
    std::fs::write(
        home.join("config.toml"),
        format!("host_agent_limit = 3\n[host_limits]\n{FULL}"),
    )
    .unwrap();
    let source = harness()
        .home(home)
        .timeouts(Timeouts {
            host_unanswered: RUNS_OUT,
            ..timeouts()
        })
        .await;
    source.state.hosts.start();

    let pushed = eventually_some(TIMEOUT, "the limits pushed to the host", || async {
        let synced: Value = far.get("/v1/config/sync").await;
        let limits = synced["configuration"]["host_limits"].clone();
        (limits["memory_percent"]["hold"] == json!(0.0)).then_some(limits)
    })
    .await;
    assert_eq!(pushed["load_per_core"], json!({"warn": null, "hold": null}));
    assert_eq!(
        far.launcher.cfg.live_settings().host_agent_limit,
        Some(3),
        "the agent limit goes with the same push"
    );
    let far_host = eventually_some(TIMEOUT, "the far host held", || async {
        let host = listed(&source).await;
        host.held.then_some(host)
    })
    .await;
    assert_eq!(far_host.name, "far");
    assert!(far_host.stats.is_some());
    assert_eq!(far_host.pressure.unwrap().level, PressureLevel::Hold);
    assert!(
        far_host
            .held_reason
            .as_deref()
            .is_some_and(|r| r.starts_with("memory ")),
        "{far_host:?}"
    );

    let hosts: Vec<HostDto> = source.get("/v1/hosts").await;
    let old_host = hosts.iter().find(|h| h.name == "old").unwrap();
    assert_eq!(old_host.status, HostStatus::Ready, "{old_host:?}");
    assert_eq!(
        (&old_host.stats, &old_host.pressure, old_host.held),
        (&None, &None, false)
    );

    health.set_off(true);
    let down = eventually_some(TIMEOUT, "the far host down", || async {
        let host = listed(&source).await;
        (host.status == HostStatus::Down).then_some(host)
    })
    .await;
    assert_eq!(
        (&down.stats, &down.pressure, down.held, &down.held_reason),
        (&None, &None, false, &None)
    );
}
