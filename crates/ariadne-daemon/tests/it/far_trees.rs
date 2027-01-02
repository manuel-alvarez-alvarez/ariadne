//! A whole tree of tasks on one named host (hosts, "Tree on a named host"),
//! and the work between two daemons on two releases.

use std::path::PathBuf;

use ariadne_api::attention::AttentionListDto;
use ariadne_api::events::AgentEventDto;
use ariadne_api::sessions::SessionDto;
use ariadne_api::tasks::{LOCAL_HOST, TaskDto};
use ariadne_core::{Actor, TaskStatus, TaskWait};
use ariadne_store::{AgentSession, Task};
use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::common::{
    Harness, QUIET, TIMEOUT, as_session, delete, eventually, eventually_some, patch_json, post,
    post_json, put_json, sh,
};
use crate::far_subtasks::{LANDING_FAN, commit, landed, staffed};
use crate::far_tasks::{Pair, go_away, pair_with_remote, task};
use crate::subtasks::{FAN, SOLO, workflow};
use crate::workflow_steps::session_at;

/// A task on [`FAN`] that the source put on the host `far`, on its step
/// `plan` there, with the session of the agent of that step.
async fn far_tree() -> (Pair, Task, AgentSession) {
    far_tree_on("fan", FAN, &["specify", "plan", "validate"]).await
}

/// The same on the workflow `name`, whose top level has `steps`.
async fn far_tree_on(name: &str, document: &str, steps: &[&str]) -> (Pair, Task, AgentSession) {
    let (p, repo, _) = pair_with_remote().await;
    workflow(&p.local, name, document).await;
    let made: TaskDto = p
        .local
        .json(
            post_json(
                "/v1/tasks",
                json!({"title": "Add the search", "repo_id": repo.id, "host": "far",
                       "workflow": name, "agents": staffed(&p.model, steps)}),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(made.host, "far");
    let top = p.far.store.get_task(&made.id).await.unwrap();
    if steps.contains(&"specify") {
        let specify = session_at(&p.far, &top, "specify").await;
        p.far
            .complete_step(&top, &specify, "The specification is written.")
            .await;
    }
    let plan = session_at(&p.far, &top, "plan").await;
    let top = p.far.store.get_task(&made.id).await.unwrap();
    (p, top, plan)
}

fn subtask_body(p: &Pair, parent: &Task, title: &str) -> Value {
    json!({"title": title, "parent_id": parent.id, "agents": staffed(&p.model, &["build"])})
}

/// A subtask that the agent of `plan` creates on the far daemon.
async fn planned(p: &Pair, parent: &Task, plan: &AgentSession, title: &str) -> TaskDto {
    let body = subtask_body(p, parent, title);
    p.far
        .json(as_session("/v1/tasks", &plan.id, body), StatusCode::CREATED)
        .await
}

/// Subtask `id` as the source shows it.
async fn shown(h: &Harness, id: &str) -> TaskDto {
    eventually_some(TIMEOUT, "the subtask on the source", async || {
        let (status, body) = h.send(crate::common::get(&format!("/v1/tasks/{id}"))).await;
        (status == StatusCode::OK).then(|| serde_json::from_slice::<TaskDto>(&body).unwrap())
    })
    .await
}

#[tokio::test]
async fn a_far_tree_shows_on_the_source() {
    let (p, top, plan) = far_tree().await;

    // The worker makes its subtasks, and the source records each one.
    let first = planned(&p, &top, &plan, "Write the index").await;
    assert_eq!(first.host, LOCAL_HOST);
    let here = shown(&p.local, &first.id).await;
    assert_eq!(here.host, "far");
    assert_eq!(here.parent_id.as_deref(), Some(top.id.as_str()));
    assert_eq!(here.parent_step.as_deref(), Some("plan"));
    assert_eq!(here.title, "Write the index");

    // A subtask of this tree goes to no other host.
    let mut body = subtask_body(&p, &top, "Elsewhere");
    body["host"] = json!("crate");
    let refused = p
        .far
        .error(
            as_session("/v1/tasks", &plan.id, body.clone()),
            StatusCode::BAD_REQUEST,
        )
        .await;
    assert!(refused.error.message.contains("crate"), "{refused:?}");
    let refused = p
        .local
        .error(
            post_json("/v1/tasks", body.clone()),
            StatusCode::BAD_REQUEST,
        )
        .await;
    assert!(refused.error.message.contains("host far"), "{refused:?}");

    // A create of the user at the source goes to the worker.
    body["title"] = json!("Write the route");
    body["host"] = json!("far");
    let second: TaskDto = p
        .local
        .json(post_json("/v1/tasks", body.clone()), StatusCode::CREATED)
        .await;
    assert_eq!(second.host, "far");
    assert_eq!(second.parent_id.as_deref(), Some(top.id.as_str()));
    assert_eq!(task(&p.far, &second.id).await.title, "Write the route");

    // One that is made while the link is down comes with the batched read.
    p.front.stream_cut.send_replace(true);
    go_away(&p).await;
    let refused = p
        .local
        .error(post_json("/v1/tasks", body), StatusCode::CONFLICT)
        .await;
    assert!(
        refused.error.message.contains("host far is down"),
        "{refused:?}"
    );
    let third = planned(&p, &top, &plan, "Write the page").await;
    p.front.stream_cut.send_replace(false);
    crate::far_tasks::back(&p).await;
    let here = shown(&p.local, &third.id).await;
    assert_eq!(here.parent_id.as_deref(), Some(top.id.as_str()));

    // The pass on the worker starts them there.
    p.far
        .complete_step(&top, &plan, "The work is planned.")
        .await;
    for made in [&first, &second, &third] {
        let subtask = p.far.store.get_task(&made.id).await.unwrap();
        crate::subtasks::finish(&p.far, &subtask).await;
        eventually(TIMEOUT, "the end of the subtask here", async || {
            task(&p.local, &made.id).await.status == TaskStatus::Finished
        })
        .await;
    }
    eventually(TIMEOUT, "the next step of the far parent", async || {
        task(&p.local, &top.id).await.step.as_deref() == Some("validate")
    })
    .await;

    // The list of the tree has the sessions of the worker.
    let page: Value = p
        .local
        .get(&format!("/v1/sessions?tree={}&all=true", top.id))
        .await;
    for id in [&top.id, &first.id] {
        let listed = page["sessions"].as_array().unwrap().iter();
        assert!(
            listed.clone().any(|s| s["task_id"] == id.as_str()),
            "{page}"
        );
    }
}

/// The source reads and edits a subtask that the worker made as each other far
/// task, and never starts it: the worker does (hosts, "Subtasks of a far task",
/// "Checks before a read of far events").
#[tokio::test]
async fn a_subtask_that_the_worker_made_is_read_and_edited_at_the_source() {
    let (p, top, plan) = far_tree().await;
    let first = planned(&p, &top, &plan, "Write the index").await;
    let second = planned(&p, &top, &plan, "Write the route").await;
    shown(&p.local, &first.id).await;
    shown(&p.local, &second.id).await;
    let edit = async |body: Value| {
        let edited: TaskDto = p
            .local
            .json(
                patch_json(&format!("/v1/tasks/{}", second.id), body),
                StatusCode::OK,
            )
            .await;
        edited
    };
    assert_eq!(
        edit(json!({"title": "Write the page"})).await.title,
        "Write the page"
    );
    edit(json!({"depends_on": [first.id]})).await;
    let there = task(&p.far, &second.id).await;
    assert_eq!(there.title, "Write the page");
    assert_eq!(there.depends_on, std::slice::from_ref(&first.id));

    p.far
        .complete_step(&top, &plan, "The work is planned.")
        .await;
    let subtask = p.far.store.get_task(&first.id).await.unwrap();
    let build = session_at(&p.far, &subtask, "build").await;

    // The second one waits for the first on the worker. The source has no
    // part in that start: it pushes no branch and gives no reason.
    eventually(TIMEOUT, "the far parent to wait here", async || {
        task(&p.local, &top.id).await.wait == Some(TaskWait::Subtasks)
    })
    .await;
    edit(json!({"description": "With a table."})).await;
    tokio::time::sleep(QUIET).await;
    let waiting = task(&p.local, &second.id).await;
    assert_eq!(waiting.status, TaskStatus::Pending);
    assert_eq!(waiting.reason, None);

    // Its session and its events.
    let far_session = format!("far~{}~{}", first.id, build.id);
    let session: SessionDto = p.local.get(&format!("/v1/sessions/{far_session}")).await;
    assert_eq!(session.host, "far");
    for scope in [
        format!("session={far_session}"),
        format!("task={}", first.id),
    ] {
        eventually(TIMEOUT, "the events of the worker", async || {
            let events: Vec<AgentEventDto> = p.local.get(&format!("/v1/events?{scope}")).await;
            !events.is_empty()
                && events.iter().all(|event| {
                    event.session_id.as_deref() == Some(&far_session)
                        && event.task_id.as_deref() == Some(&first.id)
                })
        })
        .await;
    }
    let switched: SessionDto = p
        .local
        .json(
            post_json(
                &format!("/v1/sessions/{far_session}/switch"),
                json!({"model": p.model}),
            ),
            StatusCode::OK,
        )
        .await;
    assert!(switched.id.starts_with(&format!("far~{}~", first.id)));

    // The worker starts the second one after the end of the first.
    crate::subtasks::finish(&p.far, &subtask).await;
    let subtask = p.far.store.get_task(&second.id).await.unwrap();
    session_at(&p.far, &subtask, "build").await;
}

/// The approval of a subtask that the worker made is raised at the source
/// alone (hosts, "Attention item of a far approval").
#[tokio::test]
async fn an_approval_in_a_far_tree_is_raised_at_the_source() {
    let asks = LANDING_FAN.replace(
        "      - id: land\n        title: Land\n        session: build\n        gate: landed\n",
        "",
    );
    let asks = asks.replace("title: Build\n", "title: Build\n        gate: approved\n");
    let (p, top, plan) = far_tree_on("landing-fan", &asks, &["plan", "validate"]).await;
    let made = planned(&p, &top, &plan, "Write the index").await;
    p.far
        .complete_step(&top, &plan, "The work is planned.")
        .await;
    let subtask = p.far.store.get_task(&made.id).await.unwrap();
    let build = session_at(&p.far, &subtask, "build").await;
    p.far
        .complete_step(&subtask, &build, "The index is built.")
        .await;
    let item = format!("approval:{}", made.id);
    let raised = async |h: &Harness| {
        let list: AttentionListDto = h.get("/v1/attention").await;
        list.items.iter().any(|entry| entry.id == item)
    };
    eventually(TIMEOUT, "the approval at the source", async || {
        raised(&p.local).await
    })
    .await;
    assert!(!raised(&p.far).await);
}

/// A subtask of a far tree lands on the branch of its parent on the worker, and
/// the source takes nothing (hosts, "Subtasks of a far task").
#[tokio::test]
async fn a_far_subtask_lands_in_its_tree() {
    let (p, top, plan) = far_tree_on("landing-fan", LANDING_FAN, &["plan", "validate"]).await;
    let made = planned(&p, &top, &plan, "Write the index").await;
    p.far
        .complete_step(&top, &plan, "The work is planned.")
        .await;
    let subtask = p.far.store.get_task(&made.id).await.unwrap();
    let build = session_at(&p.far, &subtask, "build").await;
    let worktree = PathBuf::from(build.worktree_path.as_deref().unwrap());
    commit(&worktree, "index.txt", "found");
    p.far
        .complete_step(&subtask, &build, "The index is built.")
        .await;
    let sha = sh(&worktree, "git rev-parse HEAD");
    sh(
        &worktree,
        &format!("git push -q origin HEAD:{}", top.branch),
    );
    let parent = PathBuf::from(top.worktree_path.as_deref().unwrap());
    sh(&parent, &format!("git merge -q --ff-only {sha}"));
    let _: Value = p
        .far
        .json(landed(&subtask, &build, &sha), StatusCode::OK)
        .await;

    eventually(TIMEOUT, "the landed subtask here", async || {
        let now = task(&p.local, &made.id).await;
        now.status == TaskStatus::Finished && now.merge_commit.as_deref() == Some(&sha)
    })
    .await;
    eventually(TIMEOUT, "the next step of the far parent", async || {
        task(&p.local, &top.id).await.step.as_deref() == Some("validate")
    })
    .await;
    assert!(parent.join("index.txt").is_file());
}

#[tokio::test]
async fn a_far_subtask_is_cancelled_from_the_source() {
    let (p, top, plan) = far_tree().await;
    let first = planned(&p, &top, &plan, "Write the index").await;
    let second = planned(&p, &top, &plan, "Write the route").await;
    shown(&p.local, &first.id).await;
    shown(&p.local, &second.id).await;
    p.far
        .complete_step(&top, &plan, "The work is planned.")
        .await;

    // A retry of a failed one.
    let subtask = p.far.store.get_task(&first.id).await.unwrap();
    let build = session_at(&p.far, &subtask, "build").await;
    p.far
        .fail_step(&subtask, &build, "The index is broken.")
        .await;
    eventually(TIMEOUT, "the failure here", async || {
        task(&p.local, &first.id).await.status == TaskStatus::Failed
    })
    .await;
    let _: TaskDto = p
        .local
        .json(
            post(&format!("/v1/tasks/{}/retry", first.id)),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the retry on the worker", async || {
        p.far.status(&first.id).await == TaskStatus::InProgress
    })
    .await;

    let _: TaskDto = p
        .local
        .json(
            post(&format!("/v1/tasks/{}/cancel", first.id)),
            StatusCode::OK,
        )
        .await;
    for h in [&p.far, &p.local] {
        eventually(TIMEOUT, "the cancel of the subtask", async || {
            task(h, &first.id).await.status == TaskStatus::Cancelled
        })
        .await;
    }
    assert!(!task(&p.far, &top.id).await.status.is_terminal());

    // The cancel of the far parent takes what is left, and so does its
    // deletion.
    let _: TaskDto = p
        .local
        .json(
            post(&format!("/v1/tasks/{}/cancel", top.id)),
            StatusCode::OK,
        )
        .await;
    for id in [&top.id, &second.id] {
        eventually(TIMEOUT, "the cancel of the tree", async || {
            task(&p.far, id).await.status == TaskStatus::Cancelled
                && task(&p.local, id).await.status == TaskStatus::Cancelled
        })
        .await;
    }
    let (status, _) = p.local.send(delete(&format!("/v1/tasks/{}", top.id))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(p.local.tasks("/v1/tasks").await.is_empty());
    assert!(p.far.tasks("/v1/tasks").await.is_empty());
}

/// Answer the protocol route as a host of the release before, which takes no
/// tree of tasks.
async fn without_trees(p: &Pair) {
    let mut protocol: Value = p.far.get("/v1/remote-tasks/protocol").await;
    protocol["capabilities"]
        .as_array_mut()
        .unwrap()
        .retain(|c| c != ariadne_api::tasks::TASK_TREE);
    *p.front.protocol_override.lock().unwrap() = Some(protocol);
}

#[tokio::test]
async fn a_host_with_no_task_tree_gets_no_new_task() {
    let (p, repo, _) = pair_with_remote().await;
    without_trees(&p).await;
    let body = |host: Value| {
        json!({"title": "Alone", "repo_id": repo.id, "host": host,
               "agents": crate::common::staffed(&p.model)})
    };
    let refused = p
        .local
        .error(
            post_json("/v1/tasks", body(json!("far"))),
            StatusCode::CONFLICT,
        )
        .await;
    assert!(
        refused.error.message.contains("update Ariadne on host far"),
        "{refused:?}"
    );
    assert!(p.local.tasks("/v1/tasks").await.is_empty());

    // The placement leaves it out.
    let free: TaskDto = p
        .local
        .json(
            post_json("/v1/tasks", body(Value::Null)),
            StatusCode::CREATED,
        )
        .await;
    eventually(TIMEOUT, "the task placed here", async || {
        let now = task(&p.local, &free.id).await;
        !now.host_pending && now.host == LOCAL_HOST && now.agents[0].session_id.is_some()
    })
    .await;
    // A move to it is refused too, and the task stays.
    p.local
        .store
        .transition_task(
            &free.id,
            TaskStatus::Failed,
            Actor::Agent,
            Some("No."),
            None,
        )
        .await
        .unwrap();
    eventually(TIMEOUT, "the agent of the task to end", async || {
        let agents = task(&p.local, &free.id).await.agents;
        agents.iter().all(|agent| agent.session_id.is_none())
    })
    .await;
    let refused = p
        .local
        .error(
            post_json(
                &format!("/v1/tasks/{}/move", free.id),
                json!({"host": "far"}),
            ),
            StatusCode::CONFLICT,
        )
        .await;
    assert!(
        refused.error.message.contains("task-tree-v1"),
        "{refused:?}"
    );
    assert_eq!(task(&p.local, &free.id).await.host, LOCAL_HOST);
    let _: TaskDto = p
        .local
        .json(
            post(&format!("/v1/tasks/{}/cancel", free.id)),
            StatusCode::OK,
        )
        .await;
    assert!(p.far.tasks("/v1/tasks").await.is_empty());
}

/// A far task that its worker took before one of the two daemons was updated
/// goes on to its end.
#[tokio::test]
async fn work_between_two_releases_ends() {
    let (p, repo, _) = pair_with_remote().await;
    workflow(&p.local, "solo", SOLO).await;
    let create = || {
        post_json(
            "/v1/tasks",
            json!({"title": "Under way", "repo_id": repo.id, "host": "far",
                   "workflow": "solo", "agents": [{"step": "build", "model": p.model}]}),
        )
    };
    // The draft waits for its authorization while the host turns out to be one
    // of the release before.
    p.front.hold_before("authorize");
    let made: TaskDto = p.local.json(create(), StatusCode::CREATED).await;
    eventually(TIMEOUT, "the authorization to wait", async || {
        p.front.waiting() == 1
    })
    .await;
    without_trees(&p).await;
    p.front.release();
    let copy = p.far.store.get_task(&made.id).await.unwrap();
    let session = session_at(&p.far, &copy, "build").await;
    p.far.complete_step(&copy, &session, "Done.").await;
    eventually(TIMEOUT, "the end of the task here", async || {
        task(&p.local, &made.id).await.status == TaskStatus::Finished
    })
    .await;

    // A draft of the release before that no worker answered yet: this release
    // adds the landing that the source has for it.
    *p.front.protocol_override.lock().unwrap() = None;
    p.front.broken.lock().unwrap().push("create remote task");
    let old: TaskDto = p.local.json(create(), StatusCode::CREATED).await;
    let reference = p.local.store.source_task_reference(&old.id).await.unwrap();
    let request = reference.unwrap().request.unwrap();
    let mut request: Value = serde_json::from_str(&request).unwrap();
    request.as_object_mut().unwrap().remove("landing");
    p.local.store_request(&old.id, &request.to_string()).await;
    p.front.broken.lock().unwrap().clear();
    eventually(TIMEOUT, "the old draft on the worker", async || {
        p.far.store.get_task(&old.id).await.is_ok()
    })
    .await;
}

#[tokio::test]
async fn a_draft_of_an_old_source_is_refused() {
    let (p, _, _) = pair_with_remote().await;
    // The older source checks what it knows of the worker, and then sends.
    let protocol: Value = p.far.get("/v1/remote-tasks/protocol").await;
    let capabilities = protocol["capabilities"].as_array().unwrap();
    for needed in ["goal-less-tasks-v1", ariadne_api::tasks::TASK_TREE] {
        assert!(capabilities.contains(&json!(needed)), "{protocol}");
    }
    let theirs: Vec<ariadne_api::repositories::RepositoryDto> = p.far.get("/v1/repositories").await;
    let refused = p
        .far
        .error(
            put_json(
                "/v1/remote-tasks/oldtask",
                json!({
                    "repo_id": theirs[0].id, "title": "Old", "source_goal": null,
                    "source_daemon_id": "older-source",
                    "workflow": {"name": "", "steps": []},
                    "agents": [{"model": p.model}],
                }),
            ),
            StatusCode::CONFLICT,
        )
        .await;
    assert!(
        refused
            .error
            .message
            .contains("update Ariadne on the source"),
        "{refused:?}"
    );
    assert!(p.far.tasks("/v1/tasks").await.is_empty());
}
