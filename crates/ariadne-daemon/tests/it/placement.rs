//! Placement of a task that names no host (hosts): the daemon picks the best
//! eligible host when the task can start.
//!
//! The goal's daemon of each test samples no machine, so `local` has no
//! stats, and the harness's far daemon does only where a test says so.

use ariadne_api::hosts::{HostLimitsDto, HostStatsDto, PressureLevel};
use ariadne_api::tasks::{LOCAL_HOST, TaskDto};
use ariadne_core::{Actor, TaskStatus};
use ariadne_daemon::http::placement::{Needs, place_task};
use ariadne_daemon::timeouts::Timeouts;
use axum::http::StatusCode;
use futures_util::future::join_all;
use serde_json::{Value, json};
use tokio::time::Instant;

use crate::common::{
    Harness, QUIET, TIMEOUT, eventually, eventually_some, patch_json, post, post_json,
};
use crate::far_tasks::{
    Pair, activate, forge_repository, goal_on, held_body, host, pair, pair_limited, pair_on,
    pair_timed, pair_timeouts, task, task_body,
};
use ariadne_api::goals::GoalDto;
use ariadne_api::repositories::RepositoryDto;

/// What a task of a goal on `repo` needs, with `models` and no named base.
fn needs<'a>(repo: &'a ariadne_store::Repository, models: &'a [String]) -> Needs<'a> {
    Needs {
        repo,
        models,
        goal_less: false,
        title_source: None,
        named_base: None,
        local_only: false,
        issue: false,
    }
}

/// The `[host_limits]` section that warns on any machine and holds none.
const WARN: &str = "cpu_percent = {}\nload_per_core = {}\nmemory_percent = { warn = 0 }\n\
                    swap_used_gb = {}\ndisk_free_gb = {}\n";

/// `p`, with the goal's daemon listing the models of the far one, and a
/// goal on a repository that both hold.
async fn both(p: &Pair) -> (RepositoryDto, GoalDto) {
    p.local.state.agent_registry.discover().await;
    let repo = forge_repository(&p.local, "mine", "acme/widgets").await;
    forge_repository(&p.far, "theirs", "acme/widgets").await;
    let goal = goal_on(&p.local, &repo).await;
    (repo, goal)
}

/// [`both`] on a pair whose goal's daemon runs its scheduler, with the goal
/// active: each task gets its host once it can start.
async fn running() -> (Pair, RepositoryDto, GoalDto) {
    let p = pair_on(true).await;
    let (repo, goal) = both(&p).await;
    activate(&p.local, &goal).await;
    (p, repo, goal)
}

/// Create a task in `goal` on the model of the pair, with `extra` fields.
async fn create(p: &Pair, goal: &GoalDto, title: &str, extra: Value) -> TaskDto {
    let extra = held_body(&p.local, goal, extra).await;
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

/// A task with no host of a goal in planning, as the approval of its plan
/// writes one just before the goal is active.
async fn planned(p: &Pair, goal: &GoalDto, title: &str) -> TaskDto {
    let columns = goal.steps.iter().filter(|step| step.session.is_none());
    let new = ariadne_store::NewTask {
        goal_id: goal.id.clone(),
        repo_id: goal.repository.id.clone(),
        title: title.into(),
        description: String::new(),
        agents: columns
            .map(|step| {
                let pin = ariadne_store::AgentPin {
                    model: p.model.clone(),
                    effort: None,
                };
                ariadne_store::NewTaskAgent::new(step.id.clone(), Vec::<String>::new(), pin)
            })
            .collect(),
        depends_on: vec![],
    };
    let new = p.local.store.create_unplaced_task(new).await.unwrap();
    task(&p.local, &new.id).await
}

/// Create a task with no goal and no host.
async fn create_loose(p: &Pair, repo: &RepositoryDto, title: &str) -> TaskDto {
    let body =
        json!({"repo_id": repo.id, "title": title, "agents": crate::common::staffed(&p.model)});
    p.local
        .json(post_json("/v1/tasks", body), StatusCode::CREATED)
        .await
}

/// The host of `task`, once the daemon chose it.
async fn placed(p: &Pair, task: &TaskDto) -> String {
    eventually_some(TIMEOUT, "the task has its host", async || {
        let now = self::task(&p.local, &task.id).await;
        (!now.host_pending).then_some(now.host)
    })
    .await
}

/// [`create`] with no host, and the host the daemon then chooses.
async fn create_placed(p: &Pair, goal: &GoalDto, title: &str) -> String {
    let task = create(p, goal, title, json!({})).await;
    assert!(task.host_pending, "the create chooses no host");
    placed(p, &task).await
}

/// Record a memory use of `percent` on the machine of `h` at `at`, against a
/// hold level of 90 %.
fn sample(h: &Harness, percent: f64, at: Instant) {
    let stats: HostStatsDto = serde_json::from_value(json!({
        "sampled_at": "2026-12-29T00:00:00Z", "cpu_percent": 1.0, "load_per_core": 0.0,
        "cores": 1, "memory_used_percent": percent, "memory_total_bytes": 1,
        "memory_available_bytes": 1, "swap_used_bytes": 0, "disk_free_bytes": 1,
        "disk_total_bytes": 1,
    }))
    .unwrap();
    let limits: HostLimitsDto = serde_json::from_value(json!({
        "cpu_percent": {}, "load_per_core": {}, "memory_percent": {"hold": 90.0},
        "swap_used_gb": {}, "disk_free_gb": {},
    }))
    .unwrap();
    let settle = h.timeouts.host_hold_settle;
    h.launcher.cfg.load.record(stats, &limits, settle, at);
}

/// Wait until the goal's daemon reads host `far` as held, or not.
async fn far_held(p: &Pair, held: bool) {
    eventually(TIMEOUT, "the hold of far", async || {
        let _: Value = p
            .local
            .json(post("/v1/hosts/far/reconnect"), StatusCode::OK)
            .await;
        host(&p.local, "far").await.held == held
    })
    .await;
}

/// The case of 2026-12-29: `far` is idle but still in its settle time while
/// the orchestrator writes a batch. No task gets a host then. Once the plan
/// runs and both hosts are free, the batch spreads over both.
#[tokio::test]
async fn a_batch_made_while_a_host_settles_spreads_once_both_are_free() {
    let p = pair_on(true).await;
    let (_, goal) = both(&p).await;
    let settle = p.far.timeouts.host_hold_settle;
    let start = Instant::now();
    sample(&p.far, 95.0, start);
    sample(&p.far, 1.0, start + settle / 60);
    far_held(&p, true).await;

    let mut batch = Vec::new();
    for n in 0..6 {
        batch.push(planned(&p, &goal, &format!("Batch {n}")).await);
    }
    assert!(batch.iter().all(|task| task.host_pending));
    assert!(host(&p.local, "far").await.held, "far still settles");

    sample(&p.far, 1.0, start + settle * 2);
    far_held(&p, false).await;
    activate(&p.local, &goal).await;
    p.local.state.notify_scheduler_goal(&goal.id);
    let hosts = join_all(batch.iter().map(|task| placed(&p, task))).await;
    let far = hosts.iter().filter(|host| *host == "far").count();
    assert_eq!(far, 3, "six tasks over two free hosts: {hosts:?}");
}

/// With every host held, the create is taken and the task waits with the
/// reason. The first host that is free gets it.
#[tokio::test]
async fn a_task_waits_with_a_reason_while_every_host_is_held() {
    let (p, _, goal) = running().await;
    let start = Instant::now();
    sample(&p.local, 95.0, start);
    sample(&p.far, 95.0, start);
    far_held(&p, true).await;

    let task = create(&p, &goal, "Waits", json!({})).await;
    let reason = eventually_some(TIMEOUT, "the reason of the wait", async || {
        self::task(&p.local, &task.id).await.reason
    })
    .await;
    for host in ["local", "far"] {
        assert!(
            reason.contains(&format!("host {host} is held: memory")),
            "{reason}"
        );
    }
    let waits = self::task(&p.local, &task.id).await;
    assert!(waits.host_pending);
    assert_eq!(waits.status, TaskStatus::Ready);

    let settle = p.far.timeouts.host_hold_settle;
    sample(&p.far, 1.0, start + settle);
    sample(&p.far, 1.0, start + settle * 3);
    far_held(&p, false).await;
    assert_eq!(placed(&p, &task).await, "far");
    assert_eq!(self::task(&p.local, &task.id).await.reason, None);
}

/// The host of a task is chosen when its dependencies finish, by the load of
/// that moment: `far` was the best one at the create, and is held by then.
#[tokio::test]
async fn a_task_gets_its_host_when_its_dependencies_finish() {
    let (p, _, goal) = running().await;
    let upstream = create(&p, &goal, "Upstream", json!({"host": "far"})).await;
    let task = create(&p, &goal, "After", json!({"depends_on": [upstream.id]})).await;
    eventually(TIMEOUT, "the upstream can start on far", async || {
        self::task(&p.far, &upstream.id).await.status == TaskStatus::Ready
    })
    .await;
    let waits = self::task(&p.local, &task.id).await;
    assert!(waits.host_pending);
    assert_eq!(waits.status, TaskStatus::Pending);

    sample(&p.far, 95.0, Instant::now());
    far_held(&p, true).await;
    p.far.store.start_first_step(&upstream.id).await.unwrap();
    crate::far_tasks::merge_on_far(&p.far, &upstream.id, "f00d").await;
    assert_eq!(placed(&p, &task).await, LOCAL_HOST);
}

/// A task that waits for its dependencies is no work of its host yet.
#[tokio::test]
async fn a_task_that_waits_for_dependencies_does_not_count_on_its_host() {
    let (p, _, goal) = running().await;
    let upstream = create(&p, &goal, "Upstream", json!({"host": LOCAL_HOST})).await;
    for n in 0..2 {
        let extra = json!({"host": "far", "depends_on": [upstream.id]});
        create(&p, &goal, &format!("Later {n}"), extra).await;
    }
    // One task runs on `local`, and none on `far`.
    assert_eq!(create_placed(&p, &goal, "Now").await, "far");
}

/// A goal of `p` whose tasks start on the branches of upstreams that keep a
/// request.
async fn stacked_goal(p: &Pair) -> GoalDto {
    let (repo, _) = both(p).await;
    p.local.land_by_request(&repo.id).await;
    p.local
        .create_goal(json!({
            "title": "Stacked", "description": "On a branch.",
            "repository_id": repo.id, "model": p.model,
            "workflow": "develop-review-land",
        }))
        .await
}

/// Move `upstream` to its request column: it passed its review.
async fn pass_review(p: &Pair, goal: &GoalDto, upstream: &TaskDto) {
    for step in &goal.steps[1..] {
        p.local
            .store
            .move_step(&upstream.id, &step.id, Actor::Daemon, "done", None)
            .await
            .unwrap();
    }
}

/// A task whose upstream passed its review starts on the upstream's branch,
/// which is on this daemon, though `far` has less work.
#[tokio::test]
async fn a_task_that_starts_on_an_upstream_branch_runs_where_the_branch_is() {
    let p = pair_on(true).await;
    let goal = stacked_goal(&p).await;
    activate(&p.local, &goal).await;
    let upstream = create(&p, &goal, "Upstream", json!({"host": LOCAL_HOST})).await;
    let task = create(&p, &goal, "Stacked", json!({"depends_on": [upstream.id]})).await;
    eventually(TIMEOUT, "the upstream runs", async || {
        self::task(&p.local, &upstream.id).await.status == TaskStatus::InProgress
    })
    .await;
    assert!(self::task(&p.local, &task.id).await.host_pending);
    pass_review(&p, &goal, &upstream).await;
    p.local.notify(&upstream.id);
    assert_eq!(placed(&p, &task).await, LOCAL_HOST);
}

/// A pair, an upstream in its request column, and a task that is ready to
/// start on the upstream's branch but waits, since `local` turned its model
/// off. Only an event wakes the scheduler: its own pass comes too late.
async fn stacked_and_waiting() -> (Pair, GoalDto, TaskDto, TaskDto) {
    let timeouts = Timeouts {
        full_reconcile: TIMEOUT * 4,
        ..pair_timeouts()
    };
    let p = pair_timed(true, None, timeouts).await;
    let goal = stacked_goal(&p).await;
    activate(&p.local, &goal).await;
    let upstream = create(&p, &goal, "Upstream", json!({"host": LOCAL_HOST})).await;
    p.local.notify(&upstream.id);
    eventually(TIMEOUT, "the upstream runs", async || {
        self::task(&p.local, &upstream.id).await.status == TaskStatus::InProgress
    })
    .await;
    let task = create(&p, &goal, "Stacked", json!({"depends_on": [upstream.id]})).await;
    local_model(&p, false).await;
    pass_review(&p, &goal, &upstream).await;
    p.local.notify(&upstream.id);
    eventually(TIMEOUT, "the task waits for local", async || {
        let now = self::task(&p.local, &task.id).await;
        now.status == TaskStatus::Ready
            && now.host_pending
            && now
                .reason
                .is_some_and(|reason| reason.starts_with("Waiting:"))
    })
    .await;
    (p, goal, upstream, task)
}

/// Turn the model of the pair on or off on the goal's daemon.
async fn local_model(p: &Pair, enabled: bool) {
    p.local
        .store
        .set_model_enabled(&p.model, enabled)
        .await
        .unwrap();
}

/// A task that waits for its host fails with its upstream, and never gets one.
#[tokio::test]
async fn a_task_that_waits_for_its_host_fails_when_its_upstream_is_cancelled() {
    let (p, _, upstream, task) = stacked_and_waiting().await;
    let _: TaskDto = p
        .local
        .json(
            post(&format!("/v1/tasks/{}/cancel", upstream.id)),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the task fails", async || {
        self::task(&p.local, &task.id).await.status == TaskStatus::Failed
    })
    .await;
    assert!(self::task(&p.local, &task.id).await.host_pending);
}

/// A task that waits for `local`, where its upstream's branch is, can go to
/// any host once the upstream finished.
#[tokio::test]
async fn a_task_that_waits_for_its_host_looks_again_when_its_upstream_finishes() {
    let (p, _, upstream, task) = stacked_and_waiting().await;
    p.local
        .store
        .transition_task(
            &upstream.id,
            TaskStatus::Finished,
            Actor::Daemon,
            None,
            None,
        )
        .await
        .unwrap();
    p.local.notify(&upstream.id);
    assert_eq!(placed(&p, &task).await, "far");
}

/// An upstream that left its request column takes the start of the task with
/// it: a host that is free then does not get the task.
#[tokio::test]
async fn a_task_whose_upstream_went_back_waits_again_and_gets_no_host() {
    let (p, goal, upstream, task) = stacked_and_waiting().await;
    p.local
        .store
        .move_step(
            &upstream.id,
            &goal.steps[goal.steps.len() - 2].id,
            Actor::Daemon,
            "again",
            None,
        )
        .await
        .unwrap();
    local_model(&p, true).await;
    // The news of a free host wakes the placement, and not the scheduler.
    p.local.bus.host_updated(host(&p.local, "far").await);
    eventually(TIMEOUT, "the task waits for its upstream", async || {
        self::task(&p.local, &task.id).await.status == TaskStatus::Pending
    })
    .await;
    assert!(self::task(&p.local, &task.id).await.host_pending);
}

/// A move names the host of a task that has none yet.
#[tokio::test]
async fn a_move_gives_a_task_with_no_host_the_host_it_names() {
    let p = pair().await;
    let (_, goal) = both(&p).await;
    for to in [LOCAL_HOST, "far"] {
        let task = create(&p, &goal, &format!("To {to}"), json!({})).await;
        assert!(task.host_pending);
        let moved: TaskDto = p
            .local
            .json(
                post_json(&format!("/v1/tasks/{}/move", task.id), json!({"host": to})),
                StatusCode::OK,
            )
            .await;
        assert!(!moved.host_pending);
        assert_eq!(moved.host, to);
    }
}

/// An edit of a task with no host yet is checked as its create is.
#[tokio::test]
async fn an_edit_to_a_model_that_no_host_runs_is_refused_before_the_task_has_a_host() {
    let p = pair().await;
    let (_, goal) = both(&p).await;
    let task = create(&p, &goal, "Edited", json!({})).await;
    let edit = |model: &str| {
        let agents = task_body(&goal, "", model, json!({}))["agents"].clone();
        patch_json(&format!("/v1/tasks/{}", task.id), json!({"agents": agents}))
    };
    p.local
        .error(edit("stub:nowhere"), StatusCode::CONFLICT)
        .await;
    // A model that only `far` runs now is fine.
    p.local
        .store
        .set_model_enabled(&p.model, false)
        .await
        .unwrap();
    let _: TaskDto = p.local.json(edit(&p.model), StatusCode::OK).await;
}

/// An edit that waits while the task goes to a far host changes neither copy,
/// or both: the source and its worker never disagree.
#[tokio::test]
async fn an_edit_that_meets_the_send_of_its_task_never_changes_one_copy_alone() {
    let p = pair().await;
    let (_, goal) = both(&p).await;
    let task = create(&p, &goal, "Before", json!({})).await;
    let agents = task_body(&goal, "", &p.model, json!({}))["agents"].clone();
    let path = format!("/v1/tasks/{}", task.id);

    // The send is first in line for the placement, and the edit is after it.
    let placing = p.local.state.placement.clone().lock_owned().await;
    let mut send = Box::pin(
        p.local
            .send(post_json(&format!("{path}/move"), json!({"host": "far"}))),
    );
    assert!(tokio::time::timeout(QUIET, &mut send).await.is_err());
    let mut edit = Box::pin(p.local.send(patch_json(
        &path,
        json!({"title": "After", "agents": agents}),
    )));
    assert!(tokio::time::timeout(QUIET, &mut edit).await.is_err());
    drop(placing);
    let ((sent, _), (edited, body)) = tokio::join!(send, edit);

    assert_eq!(sent, StatusCode::OK);
    // A slow machine can put the edit first, and then the send carries it.
    let title = match edited {
        StatusCode::CONFLICT => "Before",
        StatusCode::OK => "After",
        _ => panic!("{edited}: {}", String::from_utf8_lossy(&body)),
    };
    assert_eq!(self::task(&p.local, &task.id).await.title, title);
    assert_eq!(self::task(&p.far, &task.id).await.title, title);
}

/// An edit of a task that waits for a host looks at the hosts again at once,
/// not on the next pass of the scheduler.
#[tokio::test]
async fn an_edit_of_a_task_that_waits_for_a_host_looks_at_the_hosts_again() {
    let timeouts = Timeouts {
        full_reconcile: TIMEOUT * 4,
        ..pair_timeouts()
    };
    let p = pair_timed(true, None, timeouts).await;
    let (_, goal) = both(&p).await;
    let task = planned(&p, &goal, "Waits").await;
    // The news of a held host wakes no placement, so only the edit does.
    sample(&p.far, 95.0, Instant::now());
    far_held(&p, true).await;
    p.local
        .store
        .set_model_enabled(&p.model, false)
        .await
        .unwrap();
    activate(&p.local, &goal).await;
    p.local.notify(&task.id);
    eventually(TIMEOUT, "the task waits for a host", async || {
        self::task(&p.local, &task.id).await.reason.is_some()
    })
    .await;

    p.local
        .store
        .set_model_enabled(&p.model, true)
        .await
        .unwrap();
    let edit = patch_json(&format!("/v1/tasks/{}", task.id), json!({"title": "Again"}));
    let _: TaskDto = p.local.json(edit, StatusCode::OK).await;
    assert_eq!(placed(&p, &task).await, LOCAL_HOST);
}

/// Equal hosts tie by name, so `far` is first, and the task it then holds
/// makes `local` first. A task that has ended counts no more.
#[tokio::test]
async fn a_task_with_no_host_goes_to_the_host_with_the_fewest_active_tasks() {
    let (p, _, goal) = running().await;
    assert_eq!(create_placed(&p, &goal, "First").await, "far");
    let second = create(&p, &goal, "Second", json!({})).await;
    assert_eq!(placed(&p, &second).await, LOCAL_HOST);
    let _: TaskDto = p
        .local
        .json(
            post(&format!("/v1/tasks/{}/cancel", second.id)),
            StatusCode::OK,
        )
        .await;
    let third = create_placed(&p, &goal, "Third").await;
    assert_eq!(third, LOCAL_HOST, "far holds one task, local none");
}

#[tokio::test]
async fn a_named_host_pins_the_task() {
    let p = pair().await;
    let (_, goal) = both(&p).await;
    let local = create(&p, &goal, "Here", json!({"host": LOCAL_HOST})).await;
    assert_eq!(local.host, LOCAL_HOST);
    let again = create(&p, &goal, "Here again", json!({"host": LOCAL_HOST})).await;
    assert_eq!(again.host, LOCAL_HOST);
    let there = create(&p, &goal, "There", json!({"host": "far"})).await;
    assert_eq!(there.host, "far");
}

#[tokio::test]
async fn a_host_with_no_checkout_of_the_repository_gets_no_task() {
    let p = pair_on(true).await;
    p.local.state.agent_registry.discover().await;
    // A repository with no forge pairs with nothing.
    let path = p.local.git_repo("alone");
    let repo = p.local.repository(&path).await;
    let repo: RepositoryDto = p.local.get(&format!("/v1/repositories/{}", repo.id)).await;
    let goal = goal_on(&p.local, &repo).await;
    activate(&p.local, &goal).await;
    assert_eq!(create_placed(&p, &goal, "Alone").await, LOCAL_HOST);
}

#[tokio::test]
async fn a_host_that_turned_a_staffed_model_off_gets_no_task() {
    let (p, _, goal) = running().await;
    p.far
        .store
        .set_model_enabled(&p.model, false)
        .await
        .unwrap();
    assert_eq!(create_placed(&p, &goal, "Off").await, LOCAL_HOST);
}

/// `far` warns and holds nothing, so it stays eligible. The first task goes
/// to the calm `local` on the tie of tasks per core. The second one goes to
/// `far`, which has fewer tasks per core, even though it warns.
#[tokio::test]
async fn a_host_under_pressure_still_gets_a_task_with_fewer_per_core() {
    let p = pair_limited(WARN).await;
    eventually(TIMEOUT, "far under pressure", async || {
        host(&p.local, "far")
            .await
            .pressure
            .is_some_and(|pressure| pressure.level == PressureLevel::Warn)
    })
    .await;
    let (repo, goal) = both(&p).await;
    activate(&p.local, &goal).await;
    let repo = p.local.store.get_repository(&repo.id).await.unwrap();
    let models = [p.model.clone()];
    let best = async || {
        place_task(&p.local.state, needs(&repo, &models), &[])
            .await
            .unwrap()
            .unwrap()
    };
    assert_eq!(best().await, LOCAL_HOST);
    create(&p, &goal, "First", json!({"host": LOCAL_HOST})).await;
    assert_eq!(best().await, "far");
}

#[tokio::test]
async fn a_held_host_gets_no_task() {
    let (p, _, goal) = running().await;
    sample(&p.far, 95.0, Instant::now());
    far_held(&p, true).await;
    assert_eq!(create_placed(&p, &goal, "Held").await, LOCAL_HOST);
}

/// With no eligible host the create is refused, and the refusal names each
/// host with the reason it is not one.
#[tokio::test]
async fn a_task_that_no_host_can_run_is_refused_with_each_reason() {
    let p = pair().await;
    p.local.state.agent_registry.discover().await;
    let path = p.local.git_repo("alone");
    let repo = p.local.repository(&path).await;
    let repo: RepositoryDto = p.local.get(&format!("/v1/repositories/{}", repo.id)).await;
    let goal = goal_on(&p.local, &repo).await;
    p.local
        .store
        .set_model_enabled(&p.model, false)
        .await
        .unwrap();
    p.local.takes_tasks(&goal.id).await;
    let refused = p
        .local
        .error(
            post_json(
                &format!("/v1/goals/{}/tasks", goal.id),
                task_body(&goal, "Nowhere", &p.model, json!({})),
            ),
            StatusCode::CONFLICT,
        )
        .await
        .error
        .message;
    for reason in [
        format!("host local has the model {} turned off", p.model),
        "host far lacks repository alone".to_string(),
        "host dead is".to_string(),
    ] {
        assert!(refused.contains(&reason), "{reason}: {refused}");
    }
    let tasks = p.local.tasks(&format!("/v1/tasks?goal={}", goal.id)).await;
    assert!(tasks.is_empty());
}

#[tokio::test]
async fn a_task_with_no_goal_and_no_host_is_placed_too() {
    let (p, repo, _) = running().await;
    let task = create_loose(&p, &repo, "Loose").await;
    assert!(task.host_pending);
    assert_eq!(placed(&p, &task).await, "far");
}

/// A task of a linked goal is placed as any other. One that runs the far task
/// of another daemon stays here, since only this daemon holds its replay key.
#[tokio::test]
async fn a_linked_goal_places_each_task_but_the_one_with_an_origin_task() {
    let (p, repo, goal) = running().await;
    let linked: GoalDto = p
        .local
        .json(
            post_json(
                "/v1/goals",
                json!({
                    "title": "Linked", "description": "From elsewhere.",
                    "repository_id": repo.id, "model": p.model,
                    "workflow": goal.workflow,
                    "linked": {"origin_goal_id": "origin"},
                }),
            ),
            StatusCode::CREATED,
        )
        .await;
    let sent = create(
        &p,
        &linked,
        "Sent here",
        json!({"origin_task_id": "far-task"}),
    )
    .await;
    assert!(!sent.host_pending);
    assert_eq!(sent.host, LOCAL_HOST);
    assert_eq!(create_placed(&p, &linked, "Its own").await, "far");
}

/// Creates that arrive together each see the tasks placed before them, so
/// they spread over the hosts.
#[tokio::test]
async fn creates_that_arrive_together_spread_over_the_hosts() {
    let (p, repo, goal) = running().await;
    let (p, goal, repo) = (&p, &goal, &repo);
    let in_goal =
        (0..3).map(|n| async move { create(p, goal, &format!("Burst {n}"), json!({})).await });
    let loose = (0..3).map(|n| async move { create_loose(p, repo, &format!("Loose {n}")).await });
    let (in_goal, loose) = tokio::join!(join_all(in_goal), join_all(loose));
    let hosts = join_all(in_goal.iter().chain(&loose).map(|task| placed(p, task))).await;
    let far = hosts.iter().filter(|host| *host == "far").count();
    assert_eq!(far, 3, "six tasks over two equal hosts");
}

/// A host whose daemon cannot take a task from here is not eligible, so the
/// next best one gets it.
#[tokio::test]
async fn a_host_without_the_remote_task_protocol_gets_no_task() {
    let (p, _, goal) = running().await;
    p.front.absent.lock().unwrap().push("protocol");
    assert_eq!(create_placed(&p, &goal, "Old worker").await, LOCAL_HOST);
    p.local
        .store
        .set_model_enabled(&p.model, false)
        .await
        .unwrap();
    p.local.takes_tasks(&goal.id).await;
    let refused = p
        .local
        .error(
            post_json(
                &format!("/v1/goals/{}/tasks", goal.id),
                task_body(&goal, "Nowhere", &p.model, json!({})),
            ),
            StatusCode::CONFLICT,
        )
        .await
        .error
        .message;
    assert!(
        refused.contains("upgrade Ariadne on host far: remote-tasks-v1 is required"),
        "{refused}"
    );
}

/// A host's own error message names no host, and the refusal still does.
#[tokio::test]
async fn a_refusal_names_the_host_whose_own_error_does_not() {
    let p = pair().await;
    let (_, goal) = both(&p).await;
    p.front.broken.lock().unwrap().push("protocol");
    p.local
        .store
        .set_model_enabled(&p.model, false)
        .await
        .unwrap();
    p.local.takes_tasks(&goal.id).await;
    let refused = p
        .local
        .error(
            post_json(
                &format!("/v1/goals/{}/tasks", goal.id),
                task_body(&goal, "Broken", &p.model, json!({})),
            ),
            StatusCode::CONFLICT,
        )
        .await
        .error
        .message;
    assert!(
        refused.contains("far: internal database error"),
        "{refused}"
    );
}

/// Only a task with no goal needs a host that takes goal-less tasks.
#[tokio::test]
async fn a_host_that_takes_no_goal_less_task_gets_only_tasks_of_a_goal() {
    let (p, repo, goal) = running().await;
    let mut protocol: Value = p.far.get("/v1/remote-tasks/protocol").await;
    protocol["capabilities"]
        .as_array_mut()
        .unwrap()
        .retain(|capability| capability != "goal-less-tasks-v1");
    *p.front.protocol_override.lock().unwrap() = Some(protocol);
    let loose = create_loose(&p, &repo, "Loose").await;
    assert_eq!(placed(&p, &loose).await, LOCAL_HOST);
    assert_eq!(create_placed(&p, &goal, "Planned").await, "far");
}

/// Only a task whose title the daemon made needs a host that takes such
/// titles. With no other host, its create is refused.
#[tokio::test]
async fn a_host_that_takes_no_daemon_title_gets_only_titled_tasks() {
    let (p, repo, _) = running().await;
    let mut protocol: Value = p.far.get("/v1/remote-tasks/protocol").await;
    protocol["capabilities"]
        .as_array_mut()
        .unwrap()
        .retain(|capability| capability != ariadne_api::tasks::TASK_TITLES);
    *p.front.protocol_override.lock().unwrap() = Some(protocol);
    let untitled = json!({
        "repo_id": repo.id, "description": "Name me", "agents": crate::common::staffed(&p.model),
    });
    let task: TaskDto = p
        .local
        .json(
            post_json("/v1/tasks", untitled.clone()),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(placed(&p, &task).await, LOCAL_HOST);

    p.local
        .store
        .set_model_enabled(&p.model, false)
        .await
        .unwrap();
    let refused = p
        .local
        .error(post_json("/v1/tasks", untitled), StatusCode::CONFLICT)
        .await
        .error
        .message;
    assert!(
        refused.contains("upgrade Ariadne on host far: task-titles-v1 is required"),
        "{refused}"
    );
    let titled = create_loose(&p, &repo, "Titled").await;
    assert_eq!(placed(&p, &titled).await, "far");
}

#[tokio::test]
async fn placement_leaves_out_the_excluded_hosts() {
    let p = pair().await;
    let (repo, _) = both(&p).await;
    let repo = p.local.store.get_repository(&repo.id).await.unwrap();
    let models = [p.model.clone()];
    let chosen = place_task(&p.local.state, needs(&repo, &models), &[])
        .await
        .unwrap();
    assert_eq!(chosen.unwrap(), "far");
    let chosen = place_task(&p.local.state, needs(&repo, &models), &["far".into()])
        .await
        .unwrap();
    assert_eq!(chosen.unwrap(), LOCAL_HOST);
    let refused = place_task(
        &p.local.state,
        needs(&repo, &models),
        &["far".into(), LOCAL_HOST.into()],
    )
    .await
    .unwrap()
    .unwrap_err();
    let hosts: Vec<&str> = refused.iter().map(|r| r.host.as_str()).collect();
    assert_eq!(hosts, ["dead"]);
}

#[tokio::test]
async fn a_named_base_goes_to_no_host_without_support() {
    let (p, repo, _) = running().await;
    crate::far_tasks::without_named_base_support(&p).await;
    let body = json!({
        "repo_id":repo.id, "title":"Named base", "base_branch":"next",
        "agents": crate::common::staffed(&p.model),
    });
    let task: TaskDto = p
        .local
        .json(post_json("/v1/tasks", body.clone()), StatusCode::CREATED)
        .await;
    assert_eq!(placed(&p, &task).await, LOCAL_HOST);
    p.local
        .store
        .set_model_enabled(&p.model, false)
        .await
        .unwrap();
    let error = p
        .local
        .error(post_json("/v1/tasks", body), StatusCode::CONFLICT)
        .await;
    assert!(
        error
            .error
            .message
            .contains("upgrade Ariadne on host far: named-base-v1 is required"),
        "{error:?}"
    );
}

#[tokio::test]
async fn a_task_with_no_named_base_still_goes_to_an_older_host() {
    let (p, repo, _) = running().await;
    crate::far_tasks::without_named_base_support(&p).await;
    p.local
        .store
        .set_model_enabled(&p.model, false)
        .await
        .unwrap();
    let task = create_loose(&p, &repo, "Repository base").await;
    assert_eq!(placed(&p, &task).await, "far");
}

/// Each subtask that names no host gets one of its own when it can start, as
/// each other task (hosts, "Placement of a subtask").
#[tokio::test]
async fn a_free_subtask_goes_to_a_free_host() {
    let t = crate::far_subtasks::tree().await;
    let first = t.subtask("Write the index", json!({})).await;
    let second = t.subtask("Write the route", json!({})).await;
    assert!(first.host_pending && second.host_pending);
    assert!(task(&t.p.local, &first.id).await.host_pending);
    t.pass().await;

    let mut hosts = Vec::new();
    for made in [&first, &second] {
        hosts.push(placed(&t.p, made).await);
    }
    hosts.sort();
    assert_eq!(hosts, ["far", LOCAL_HOST]);
}

/// A parent that waits runs no agent, so it takes no room on its host
/// (hosts, "Tasks that are not active").
#[tokio::test]
async fn a_waiting_parent_does_not_count_on_its_host() {
    let t = crate::far_subtasks::tree().await;
    let active = async |host: &str| {
        let active = t.p.local.store.active_tasks_by_host().await.unwrap();
        active.get(host).copied().unwrap_or(0)
    };
    assert_eq!(active(LOCAL_HOST).await, 1, "the agent of plan works");
    let far = t.far_subtask("Write the index").await;
    assert_eq!(active("far").await, 0, "no pass lets the subtask start");
    t.pass().await;
    assert_eq!(active(LOCAL_HOST).await, 0);
    assert_eq!(active("far").await, 1);
    // The worker counts no task of another daemon.
    let _ = t.on_far(&far.id, "build").await;
    let there = t.p.far.store.active_tasks_by_host().await.unwrap();
    assert!(there.values().all(|count| *count == 0), "{there:?}");

    // A wait for the approval of the user is no work either.
    let h = crate::common::harness().scheduler().await;
    let steps = ["plan", "validate"];
    let fan = crate::subtasks::APPROVED_FAN;
    let approved = crate::subtasks::task_on(&h, "approved-fan", fan, &steps).await;
    let plan = crate::workflow_steps::session_at(&h, &approved, "plan").await;
    let waits = h.complete_step(&approved, &plan, "It is planned.").await;
    assert_eq!(waits["wait"], "approval");
    let active = h.store.active_tasks_by_host().await.unwrap();
    assert_eq!(active.get(LOCAL_HOST).copied().unwrap_or(0), 0);
}

/// A task with a fan-out step that names no host stays on this daemon, so that
/// each of its subtasks can go to each host (hosts, "Task with a fan-out step
/// and no host").
#[tokio::test]
async fn a_task_with_a_fan_out_step_and_no_host_runs_here() {
    use crate::subtasks::{FAN, workflow};

    let (p, repo, _) = crate::far_tasks::pair_with_remote().await;
    workflow(&p.local, "fan", FAN).await;
    let create = |model: &str| {
        let agents: Vec<Value> = ["specify", "plan", "validate"]
            .iter()
            .map(|step| json!({"step": step, "model": model}))
            .collect();
        post_json(
            "/v1/tasks",
            json!({"title": "Add the search", "repo_id": repo.id, "workflow": "fan",
                   "agents": agents}),
        )
    };
    let refused = p
        .local
        .error(create("stub:no-such-model"), StatusCode::CONFLICT)
        .await;
    for words in [
        "host local does not list",
        "only where its create names one",
    ] {
        assert!(refused.error.message.contains(words), "{refused:?}");
    }

    // A hold of this daemon makes it wait, with a far host that is free.
    let start = Instant::now();
    sample(&p.local, 95.0, start);
    eventually(TIMEOUT, "the hold of local", async || {
        host(&p.local, LOCAL_HOST).await.held
    })
    .await;
    let made: TaskDto = p.local.json(create(&p.model), StatusCode::CREATED).await;
    let reason = eventually_some(TIMEOUT, "the reason of the wait", async || {
        task(&p.local, &made.id).await.reason
    })
    .await;
    assert!(reason.contains("host local is held"), "{reason}");

    let settle = p.local.timeouts.host_hold_settle;
    sample(&p.local, 1.0, start + settle / 60);
    sample(&p.local, 1.0, start + settle * 2);
    assert_eq!(placed(&p, &made).await, LOCAL_HOST);
}
