//! Placement of a new task that pins no host (037): the daemon picks the
//! best eligible host.
//!
//! The goal's daemon of each test samples no machine, so `local` has no
//! stats, and the harness's far daemon does only where a test says so.

use ariadne_api::tasks::{LOCAL_HOST, TaskDto};
use ariadne_daemon::http::placement::place_task;
use axum::http::StatusCode;
use futures_util::future::join_all;
use serde_json::{Value, json};

use crate::common::{TIMEOUT, eventually, post, post_json};
use crate::far_tasks::{Pair, forge_repository, goal_on, host, pair, pair_limited, task_body};
use crate::host_load::FULL;
use ariadne_api::goals::GoalDto;
use ariadne_api::hosts::PressureLevel;
use ariadne_api::repositories::RepositoryDto;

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

/// Create a task in `goal` on the model of the pair, with `extra` fields.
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

/// Equal hosts tie by name, so `far` is first, and the task it then holds
/// makes `local` first. A task that has ended counts no more.
#[tokio::test]
async fn a_task_with_no_host_goes_to_the_host_with_the_fewest_active_tasks() {
    let p = pair().await;
    let (_, goal) = both(&p).await;
    let first = create(&p, &goal, "First", json!({})).await;
    assert_eq!(first.host, "far");
    let second = create(&p, &goal, "Second", json!({})).await;
    assert_eq!(second.host, LOCAL_HOST);
    let _: TaskDto = p
        .local
        .json(
            post(&format!("/v1/tasks/{}/cancel", second.id)),
            StatusCode::OK,
        )
        .await;
    let third = create(&p, &goal, "Third", json!({})).await;
    assert_eq!(third.host, LOCAL_HOST, "far holds one task, local none");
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
    let p = pair().await;
    p.local.state.agent_registry.discover().await;
    // A repository with no forge pairs with nothing.
    let path = p.local.git_repo("alone");
    let repo = p.local.repository(&path).await;
    let repo: RepositoryDto = p.local.get(&format!("/v1/repositories/{}", repo.id)).await;
    let goal = goal_on(&p.local, &repo).await;
    let task = create(&p, &goal, "Alone", json!({})).await;
    assert_eq!(task.host, LOCAL_HOST);
}

#[tokio::test]
async fn a_host_that_turned_a_staffed_model_off_gets_no_task() {
    let p = pair().await;
    let (_, goal) = both(&p).await;
    p.far
        .store
        .set_model_enabled(&p.model, false)
        .await
        .unwrap();
    let task = create(&p, &goal, "Off", json!({})).await;
    assert_eq!(task.host, LOCAL_HOST);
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
    let (_, goal) = both(&p).await;
    let first = create(&p, &goal, "First", json!({})).await;
    assert_eq!(first.host, LOCAL_HOST);
    let second = create(&p, &goal, "Second", json!({})).await;
    assert_eq!(second.host, "far");
}

#[tokio::test]
async fn a_held_host_gets_no_task() {
    let p = pair_limited(FULL).await;
    eventually(TIMEOUT, "far held", async || {
        host(&p.local, "far").await.held
    })
    .await;
    let (_, goal) = both(&p).await;
    let task = create(&p, &goal, "Held", json!({})).await;
    assert_eq!(task.host, LOCAL_HOST);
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
    let tasks: Vec<TaskDto> = p.local.get(&format!("/v1/tasks?goal={}", goal.id)).await;
    assert!(tasks.is_empty());
}

#[tokio::test]
async fn a_task_with_no_goal_and_no_host_is_placed_too() {
    let p = pair().await;
    let (repo, _) = both(&p).await;
    let task: TaskDto = p
        .local
        .json(
            post_json(
                "/v1/tasks",
                json!({"repo_id": repo.id, "title": "Loose", "agents": [{"model": p.model}]}),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(task.host, "far");
}

/// A task of a linked goal is placed as any other. One that runs the far task
/// of another daemon stays here, since only this daemon holds its replay key.
#[tokio::test]
async fn a_linked_goal_places_each_task_but_the_one_with_an_origin_task() {
    let p = pair().await;
    let (repo, goal) = both(&p).await;
    let linked: GoalDto = p
        .local
        .json(
            post_json(
                "/v1/goals",
                json!({
                    "title": "Linked", "description": "From elsewhere.",
                    "repository_ids": [repo.id], "model": p.model,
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
    assert_eq!(sent.host, LOCAL_HOST);
    let own = create(&p, &linked, "Its own", json!({})).await;
    assert_eq!(own.host, "far");
}

/// Creates that arrive together each see the tasks placed before them, so
/// they spread over the hosts.
#[tokio::test]
async fn creates_that_arrive_together_spread_over_the_hosts() {
    let p = pair().await;
    let (repo, goal) = both(&p).await;
    let (p, goal, repo) = (&p, &goal, &repo);
    let in_goal =
        (0..3).map(|n| async move { create(p, goal, &format!("Burst {n}"), json!({})).await });
    let loose = (0..3).map(|n| async move {
        let body = json!({"repo_id": repo.id, "title": format!("Loose {n}"),
                          "agents": [{"model": p.model}]});
        p.local
            .json::<TaskDto>(post_json("/v1/tasks", body), StatusCode::CREATED)
            .await
    });
    let (in_goal, loose) = tokio::join!(join_all(in_goal), join_all(loose));
    let far = in_goal
        .iter()
        .chain(&loose)
        .filter(|task| task.host == "far")
        .count();
    assert_eq!(far, 3, "six tasks over two equal hosts");
}

/// A host whose daemon cannot take a task from here is not eligible, so the
/// next best one gets it.
#[tokio::test]
async fn a_host_without_the_remote_task_protocol_gets_no_task() {
    let p = pair().await;
    let (_, goal) = both(&p).await;
    p.front.absent.lock().unwrap().push("protocol");
    let task = create(&p, &goal, "Old worker", json!({})).await;
    assert_eq!(task.host, LOCAL_HOST);
    p.local
        .store
        .set_model_enabled(&p.model, false)
        .await
        .unwrap();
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
    let p = pair().await;
    let (repo, goal) = both(&p).await;
    let mut protocol: Value = p.far.get("/v1/remote-tasks/protocol").await;
    protocol["capabilities"]
        .as_array_mut()
        .unwrap()
        .retain(|capability| capability != "goal-less-tasks-v1");
    *p.front.protocol_override.lock().unwrap() = Some(protocol);
    let loose: TaskDto = p
        .local
        .json(
            post_json(
                "/v1/tasks",
                json!({"repo_id": repo.id, "title": "Loose", "agents": [{"model": p.model}]}),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(loose.host, LOCAL_HOST);
    let planned = create(&p, &goal, "Planned", json!({})).await;
    assert_eq!(planned.host, "far");
}

#[tokio::test]
async fn placement_leaves_out_the_excluded_hosts() {
    let p = pair().await;
    let (repo, _) = both(&p).await;
    let repo = p.local.store.get_repository(&repo.id).await.unwrap();
    let models = [p.model.clone()];
    let chosen = place_task(&p.local.state, &repo, &models, false, &[])
        .await
        .unwrap();
    assert_eq!(chosen.unwrap(), "far");
    let chosen = place_task(&p.local.state, &repo, &models, false, &["far".into()])
        .await
        .unwrap();
    assert_eq!(chosen.unwrap(), LOCAL_HOST);
    let refused = place_task(
        &p.local.state,
        &repo,
        &models,
        false,
        &["far".into(), LOCAL_HOST.into()],
    )
    .await
    .unwrap()
    .unwrap_err();
    let hosts: Vec<&str> = refused.iter().map(|r| r.host.as_str()).collect();
    assert_eq!(hosts, ["dead"]);
}
