//! A task whose upstreams keep a request starts on their branches
//! (goal-and-task-lifecycle, "Start on the upstream branches"): once every
//! upstream has passed its review, before any of their requests merges. Its own
//! request column waits until every upstream request merged, then takes the
//! base branch in, so the request shows only the task's own change
//! (pull-requests, workflows).

use crate::common;

use std::path::{Path, PathBuf};

use ariadne_api::stream::DomainEvent;
use ariadne_api::tasks::TaskDto;
use ariadne_core::{Actor, TaskStatus};
use ariadne_store::{
    AgentSession, Goal, NewGoal, NewTask, NewTaskAgent, RepositoryUpdate, SessionFilter, Task,
};
use serde_json::json;

use common::{Harness, TIMEOUT, as_session, eventually, harness, next_event, sh, test_pin};

/// Upstream tasks and one task that depends on all of them, on an active
/// goal that runs `workflow` in a real repository.
struct Stack {
    h: Harness,
    path: PathBuf,
    upstreams: Vec<Task>,
    dependent: Task,
}

async fn stack(workflow: &str, upstreams: &[&str]) -> Stack {
    stack_on(workflow, upstreams, None).await
}

/// A [`stack`] whose goal names `base`.
async fn stack_on(workflow: &str, upstreams: &[&str], base: Option<&str>) -> Stack {
    let h = harness().scheduler().await;
    let path = h.git_repo("widgets");
    sh(
        &path,
        "git config user.name Test && git config user.email test@test",
    );
    let repo = h.repository(&path).await;
    let goal = h
        .store
        .create_goal(NewGoal {
            base_branch: base.map(Into::into),
            title: "Ship the UI".into(),
            description: "desc".into(),
            issue_url: None,
            repository_id: repo.id.clone(),
            pin: test_pin(),
            workflow: Some(workflow.into()),
        })
        .await
        .unwrap();
    let mut tasks = Vec::new();
    for title in upstreams {
        tasks.push(h.task_on(&goal, &repo, title, test_pin()).await);
    }
    let dependent = dependent_on(&h, &goal, &tasks).await;
    h.activate(&goal).await;
    Stack {
        h,
        path,
        upstreams: tasks,
        dependent,
    }
}

async fn dependent_on(h: &Harness, goal: &Goal, tasks: &[Task]) -> Task {
    let agents = h
        .store
        .goal_steps(&goal.id)
        .await
        .unwrap()
        .into_iter()
        .filter(|step| step.session.is_none())
        .map(|step| NewTaskAgent::new(step.id, Vec::<String>::new(), test_pin()))
        .collect();
    h.store
        .create_task(NewTask {
            goal_id: goal.id.clone(),
            repo_id: goal.repository_id.clone(),
            title: "Drive what the upstreams built".into(),
            description: "do things".into(),
            agents,
            depends_on: tasks.iter().map(|t| t.id.clone()).collect(),
        })
        .await
        .unwrap()
}

/// The session of `task`'s agent on `step`, once it has had its briefing.
async fn agent_session(h: &Harness, task: &Task, step: &str) -> AgentSession {
    let agent = h
        .store
        .list_task_agents(&task.id)
        .await
        .unwrap()
        .into_iter()
        .rfind(|a| a.step == step || (a.step == "develop" && matches!(step, "merge" | "pr")))
        .unwrap();
    let briefed = async || {
        h.store
            .list_sessions(SessionFilter {
                task_id: Some(task.id.clone()),
                ..Default::default()
            })
            .await
            .unwrap()
            .into_iter()
            .rev()
            .find(|s| s.task_agent_id.as_ref() == Some(&agent.id) && !h.prompts_to(s).is_empty())
    };
    eventually(
        TIMEOUT,
        "the column agent to receive its briefing",
        async || briefed().await.is_some(),
    )
    .await;
    briefed().await.unwrap()
}

fn worktree(session: &AgentSession) -> &Path {
    Path::new(session.worktree_path.as_deref().unwrap())
}

fn commit(dir: &Path, file: &str, content: &str) {
    sh(
        dir,
        &format!("echo {content} > {file} && git add {file} && git commit -qm 'feat: {file}'"),
    );
}

/// Commit `file` on the task's develop column and pass its review: the task
/// then stands in its request column.
async fn pass_review(h: &Harness, task: &Task, file: &str, content: &str) {
    let develop = agent_session(h, task, "develop").await;
    commit(worktree(&develop), file, content);
    h.complete_step(task, &develop, "The change is committed.")
        .await;
    let review = agent_session(h, task, "review").await;
    h.complete_step(task, &review, "The change passes review.")
        .await;
}

async fn last_reason(h: &Harness, task: &Task) -> String {
    h.store
        .list_task_transitions(&task.id)
        .await
        .unwrap()
        .last()
        .and_then(|t| t.reason.clone())
        .unwrap_or_default()
}

/// The dependent waits while its upstream is in review, and starts once the
/// upstream passes it: on a branch cut from the base, with the upstream
/// branch merged in.
#[tokio::test]
async fn a_dependent_starts_on_its_upstream_branch_once_the_upstream_passes_review() {
    let s = stack("develop-review-pr", &["Build the engine"]).await;
    let h = &s.h;
    let upstream = &s.upstreams[0];
    let develop = agent_session(h, upstream, "develop").await;
    commit(worktree(&develop), "engine", "v1");
    h.complete_step(upstream, &develop, "The change is committed.")
        .await;
    let review = agent_session(h, upstream, "review").await;
    h.notify(&s.dependent.id);
    h.flush_scheduler().await;
    assert_eq!(h.status(&s.dependent.id).await, TaskStatus::Pending);

    h.complete_step(upstream, &review, "The change passes review.")
        .await;
    let started = agent_session(h, &s.dependent, "develop").await;
    let tree = worktree(&started);
    assert_eq!(sh(tree, "cat engine"), "v1");
    sh(tree, "git merge-base --is-ancestor main HEAD");
    assert_eq!(
        sh(tree, "git branch --show-current"),
        s.dependent.branch,
        "the dependent works on its own branch"
    );
}

/// An upstream whose workflow lands it by a merge column, not a request,
/// starts nothing before it finishes.
#[tokio::test]
async fn a_dependent_waits_for_an_upstream_that_ends_in_a_merge_column() {
    let s = stack("develop-review-merge", &["Build the engine"]).await;
    let h = &s.h;
    h.advance_to(&s.upstreams[0], "merge").await;
    h.notify(&s.dependent.id);
    h.flush_scheduler().await;
    assert_eq!(h.status(&s.dependent.id).await, TaskStatus::Pending);
}

/// Two upstream branches that conflict keep the dependent from starting: it
/// fails naming the conflict, which is what tells the orchestrator, and its
/// branch is not left behind half merged.
#[tokio::test]
async fn upstream_branches_that_conflict_fail_the_dependent_before_it_starts() {
    let s = stack("develop-review-pr", &["Paint it red", "Paint it blue"]).await;
    let h = &s.h;
    pass_review(h, &s.upstreams[0], "color", "red").await;
    pass_review(h, &s.upstreams[1], "color", "blue").await;

    eventually(TIMEOUT, "the dependent to fail", async || {
        h.status(&s.dependent.id).await == TaskStatus::Failed
    })
    .await;
    let reason = last_reason(h, &s.dependent).await;
    assert!(
        reason.contains("do not merge cleanly") && reason.contains("color"),
        "the reason does not name the conflict: {reason}"
    );
    assert!(
        h.sessions_of(&s.dependent.id).await.is_empty(),
        "the dependent started an agent"
    );
    assert_eq!(
        sh(
            &s.path,
            &format!("git branch --list {}", s.dependent.branch)
        ),
        ""
    );
}

/// The dependent's develop and review columns run while the upstream request
/// is open. Its request column waits, and no request opens, until the
/// upstream finishes. Then the base branch is merged in, and the request
/// holds only the dependent's own change.
#[tokio::test]
async fn the_request_column_waits_for_every_upstream_and_then_takes_the_base_in() {
    let s = stack("develop-review-pr", &["Build the engine"]).await;
    let h = &s.h;
    let upstream = &s.upstreams[0];
    pass_review(h, upstream, "engine", "v1").await;

    let develop = agent_session(h, &s.dependent, "develop").await;
    commit(worktree(&develop), "driver", "v1");
    let (status, body) = h
        .send(as_session(
            &format!("/v1/tasks/{}/pull-request", s.dependent.id),
            &develop.id,
            json!({"title": "feat: drive it", "body": "Drive it."}),
        ))
        .await;
    let body = String::from_utf8_lossy(&body);
    assert_eq!(status, 409, "{body}");
    assert!(body.contains("upstream_unmerged"), "{body}");
    h.complete_step(&s.dependent, &develop, "The change is committed.")
        .await;
    let review = agent_session(h, &s.dependent, "review").await;
    h.complete_step(&s.dependent, &review, "The change passes review.")
        .await;
    h.flush_scheduler().await;
    let held = h.store.get_task(&s.dependent.id).await.unwrap();
    assert_eq!(held.step.as_deref(), Some("pr"));
    assert_eq!(
        h.store.task_wait(&held).as_deref(),
        Some("waits for every upstream request to merge")
    );
    assert!(
        !h.prompts_to(&develop)
            .iter()
            .any(|prompt| prompt.contains("Pull request")),
        "the request column was briefed before its upstream merged"
    );

    // The upstream request merges as one squashed commit on the base.
    sh(
        &s.path,
        &format!(
            "git merge -q --squash refs/heads/{} && git commit -qm 'feat: build the engine (#1)'",
            upstream.branch
        ),
    );
    let merged = sh(&s.path, "git rev-parse HEAD");
    h.store
        .transition_task(
            &upstream.id,
            TaskStatus::Finished,
            Actor::Daemon,
            Some("merged"),
            Some(&merged),
        )
        .await
        .unwrap();

    let opens = agent_session(h, &s.dependent, "pr").await;
    // The develop session already runs: the request column's briefing, which
    // follows the merge of the base, is what shows the column started.
    eventually(TIMEOUT, "the request column's briefing", || async {
        h.prompts_to(&opens)
            .iter()
            .any(|prompt| prompt.contains("Pull request"))
    })
    .await;
    let tree = worktree(&opens);
    sh(tree, "git merge-base --is-ancestor main HEAD");
    assert_eq!(sh(tree, "git diff --name-only main...HEAD"), "driver");
}

#[tokio::test]
async fn old_tasks_stack_only_in_the_same_repository() {
    let h = harness().scheduler().await;
    let home = h.repository(&h.git_repo("widgets")).await;
    let other_path = h.git_repo("gadgets");
    sh(
        &other_path,
        "git config user.name Test && git config user.email test@test",
    );
    let other = h.repository(&other_path).await;
    let other = h
        .store
        .update_repository(
            &other.id,
            RepositoryUpdate {
                base_branch: Some("next".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let goal = h
        .goal_running(&home, test_pin(), Some("develop-review-pr"))
        .await;
    let upstream = h
        .task_on(&goal, &home, "Build the engine", test_pin())
        .await;
    let upstream = h.legacy_task_repository(&upstream.id, &other.id).await;
    let same = dependent_on(&h, &goal, std::slice::from_ref(&upstream)).await;
    let same = h.legacy_task_repository(&same.id, &other.id).await;
    let different = dependent_on(&h, &goal, std::slice::from_ref(&upstream)).await;
    h.activate(&goal).await;

    pass_review(&h, &upstream, "engine", "v1").await;
    h.step_session(&upstream, "pr").await;
    let started = h.step_session(&same, "develop").await;
    let tree = worktree(&started);
    assert_eq!(sh(tree, "git branch --show-current"), same.branch);
    assert_eq!(sh(tree, "cat engine"), "v1");
    sh(tree, "git merge-base --is-ancestor next HEAD");
    sh(
        tree,
        &format!("git merge-base --is-ancestor {} HEAD", upstream.branch),
    );

    h.notify(&different.id);
    h.flush_scheduler().await;
    assert_eq!(h.status(&different.id).await, TaskStatus::Pending);
    h.store
        .transition_task(&upstream.id, TaskStatus::Finished, Actor::Agent, None, None)
        .await
        .unwrap();
    h.notify(&different.id);
    let started = h.step_session(&different, "develop").await;
    assert!(!worktree(&started).join("engine").exists());
}

/// An upstream that finishes while the dependent is still in develop leaves
/// the upstream commits unsquashed on the dependent's branch. The request
/// is refused until the branch holds the upstream's merge commit.
#[tokio::test]
async fn a_request_before_the_base_merge_is_refused() {
    let s = stack("develop-review-pr", &["Build the engine"]).await;
    let h = &s.h;
    let upstream = &s.upstreams[0];
    pass_review(h, upstream, "engine", "v1").await;
    let develop = agent_session(h, &s.dependent, "develop").await;
    let tree = worktree(&develop);
    commit(tree, "driver", "v1");
    sh(
        &s.path,
        &format!(
            "git merge -q --squash refs/heads/{} && git commit -qm 'feat: build the engine (#1)'",
            upstream.branch
        ),
    );
    let merged = sh(&s.path, "git rev-parse HEAD");
    h.store
        .transition_task(
            &upstream.id,
            TaskStatus::Finished,
            Actor::Daemon,
            Some("merged"),
            Some(&merged),
        )
        .await
        .unwrap();
    let open = || {
        as_session(
            &format!("/v1/tasks/{}/pull-request", s.dependent.id),
            &develop.id,
            json!({"title": "feat: drive it", "body": "Drive it."}),
        )
    };
    let (status, body) = h.send(open()).await;
    let body = String::from_utf8_lossy(&body);
    assert_eq!(status, 409, "{body}");
    assert!(body.contains("base_unmerged"), "{body}");

    // With the base merged in, the request passes this check and reaches
    // the forge check: this repository has no forge.
    sh(tree, "git merge -q --no-edit main");
    let (status, body) = h.send(open()).await;
    let body = String::from_utf8_lossy(&body);
    assert_eq!(status, 409, "{body}");
    assert!(body.contains("forge_unavailable"), "{body}");
}

/// A dependent at work on its upstream's branch fails, naming the upstream,
/// when that upstream fails or is cancelled.
async fn an_upstream_that_ends_unmerged_fails_the_dependent(ending: TaskStatus) {
    let s = stack("develop-review-pr", &["Build the engine"]).await;
    let h = &s.h;
    let upstream = &s.upstreams[0];
    pass_review(h, upstream, "engine", "v1").await;
    agent_session(h, &s.dependent, "develop").await;

    let actor = match ending {
        TaskStatus::Cancelled => Actor::User,
        _ => Actor::Daemon,
    };
    h.store
        .transition_task(&upstream.id, ending, actor, Some("ended"), None)
        .await
        .unwrap();
    eventually(TIMEOUT, "the dependent to fail", async || {
        h.status(&s.dependent.id).await == TaskStatus::Failed
    })
    .await;
    let reason = last_reason(h, &s.dependent).await;
    assert!(
        reason.starts_with(&format!("dependency \"{}\"", upstream.title)),
        "the reason does not name the upstream: {reason}"
    );
}

#[tokio::test]
async fn a_failed_upstream_fails_the_dependent_at_work_on_its_branch() {
    an_upstream_that_ends_unmerged_fails_the_dependent(TaskStatus::Failed).await;
}

#[tokio::test]
async fn a_cancelled_upstream_fails_the_dependent_at_work_on_its_branch() {
    an_upstream_that_ends_unmerged_fails_the_dependent(TaskStatus::Cancelled).await;
}

async fn dto(h: &Harness, task: &Task) -> TaskDto {
    h.get(&format!("/v1/tasks/{}", task.id)).await
}

/// A dependent that starts on the branches of two unfinished upstreams
/// names both ids in `stacked_on`, and its start names both by title and
/// branch. Until it starts, `stacked_on` is empty.
#[tokio::test]
async fn a_stacked_start_lists_its_upstreams_and_names_them_in_its_reason() {
    let s = stack(
        "develop-review-pr",
        &["Build the engine", "Build the wheels"],
    )
    .await;
    let h = &s.h;
    assert!(dto(h, &s.dependent).await.stacked_on.is_empty());
    pass_review(h, &s.upstreams[0], "engine", "v1").await;
    pass_review(h, &s.upstreams[1], "wheels", "v1").await;
    agent_session(h, &s.dependent, "develop").await;

    let mut ids: Vec<String> = s.upstreams.iter().map(|t| t.id.clone()).collect();
    ids.sort();
    assert_eq!(dto(h, &s.dependent).await.stacked_on, ids);
    let reasons: Vec<String> = h
        .store
        .list_task_transitions(&s.dependent.id)
        .await
        .unwrap()
        .into_iter()
        .filter(|t| t.to_status == "ready")
        .filter_map(|t| t.reason)
        .collect();
    let reason = reasons.last().expect("a ready transition with a reason");
    for upstream in &s.upstreams {
        assert!(
            reason.contains(&format!("\"{}\" ({})", upstream.title, upstream.branch)),
            "the reason does not name {}: {reason}",
            upstream.title
        );
    }
    assert!(dto(h, &s.upstreams[0]).await.stacked_on.is_empty());
}

/// When the last unfinished upstream finishes, `stacked_on` is empty and a
/// task event says so.
#[tokio::test]
async fn stacked_on_empties_and_a_task_event_follows_when_the_upstream_finishes() {
    let s = stack("develop-review-pr", &["Build the engine"]).await;
    let h = &s.h;
    let upstream = &s.upstreams[0];
    pass_review(h, upstream, "engine", "v1").await;
    agent_session(h, &s.dependent, "develop").await;
    assert_eq!(
        dto(h, &s.dependent).await.stacked_on,
        vec![upstream.id.clone()]
    );

    let mut rx = h.bus.subscribe();
    h.store
        .transition_task(
            &upstream.id,
            TaskStatus::Finished,
            Actor::Daemon,
            Some("merged"),
            None,
        )
        .await
        .unwrap();
    let event = next_event(&mut rx, |e| {
        matches!(&e.event, DomainEvent::TaskUpdated(u)
            if u.task.id == s.dependent.id && u.task.stacked_on.is_empty())
    })
    .await;
    let DomainEvent::TaskUpdated(update) = event.event else {
        unreachable!("matched on the variant above");
    };
    assert!(update.transition.is_none());
    assert!(dto(h, &s.dependent).await.stacked_on.is_empty());
}

/// A retry that replaces the dependencies of a started task leaves
/// `stacked_on` at what the task started on.
#[tokio::test]
async fn a_retry_with_new_dependencies_keeps_what_the_task_started_on() {
    let h = harness().await;
    let path = h.git_repo("widgets");
    let repo = h.repository(&path).await;
    let goal = h
        .store
        .create_goal(NewGoal {
            base_branch: None,
            workflow: Some("develop-review-pr".into()),
            issue_url: None,
            title: "Ship the UI".into(),
            description: "desc".into(),
            repository_id: repo.id.clone(),
            pin: test_pin(),
        })
        .await
        .unwrap();
    let first = h
        .task_on(&goal, &repo, "Build the engine", test_pin())
        .await;
    let second = h
        .task_on(&goal, &repo, "Build the wheels", test_pin())
        .await;
    let agents = h
        .store
        .goal_steps(&goal.id)
        .await
        .unwrap()
        .into_iter()
        .filter(|step| step.session.is_none())
        .map(|step| NewTaskAgent::new(step.id, Vec::<String>::new(), test_pin()))
        .collect();
    let dependent = h
        .store
        .create_task(NewTask {
            goal_id: goal.id.clone(),
            repo_id: repo.id.clone(),
            title: "Drive what the upstreams built".into(),
            description: "do things".into(),
            agents,
            depends_on: vec![first.id.clone()],
        })
        .await
        .unwrap();
    let go = async |to: TaskStatus| {
        let actor = Actor::Daemon;
        h.store
            .transition_task(&dependent.id, to, actor, Some("test"), None)
            .await
            .unwrap();
    };
    h.store
        .transition_task(&dependent.id, TaskStatus::Ready, Actor::Daemon, None, None)
        .await
        .unwrap();
    go(TaskStatus::InProgress).await;
    assert_eq!(dto(&h, &dependent).await.stacked_on, vec![first.id.clone()]);

    go(TaskStatus::Failed).await;
    go(TaskStatus::Ready).await;
    h.store
        .set_task_dependencies(&dependent.id, std::slice::from_ref(&second.id))
        .await
        .unwrap();
    assert_eq!(dto(&h, &dependent).await.stacked_on, vec![first.id.clone()]);
}

/// A stacked task of a goal with a named base starts on that base with the
/// upstream merged in, and its request column takes that base in, not the base
/// branch of the repository.
#[tokio::test]
async fn a_stacked_task_starts_from_and_merges_the_named_base() {
    let s = stack_on("develop-review-pr", &["Build the engine"], Some("next")).await;
    let h = &s.h;
    let upstream = &s.upstreams[0];
    pass_review(h, upstream, "engine", "v1").await;
    let develop = agent_session(h, &s.dependent, "develop").await;
    let tree = worktree(&develop);
    assert_eq!(sh(tree, "cat engine"), "v1");
    sh(tree, "git merge-base --is-ancestor next HEAD");
    commit(tree, "driver", "v1");

    // The upstream lands on the named base, and `main` moves on apart from it.
    sh(
        &s.path,
        &format!(
            "echo main > only-main && git add only-main && git commit -qm 'feat: main' && \
             git checkout -q next && git merge -q --squash refs/heads/{} && \
             git commit -qm 'feat: build the engine (#1)'",
            upstream.branch
        ),
    );
    let merged = sh(&s.path, "git rev-parse next");
    h.store
        .transition_task(
            &upstream.id,
            TaskStatus::Finished,
            Actor::Daemon,
            Some("merged"),
            Some(&merged),
        )
        .await
        .unwrap();
    h.complete_step(&s.dependent, &develop, "The change is committed.")
        .await;
    let review = agent_session(h, &s.dependent, "review").await;
    h.complete_step(&s.dependent, &review, "The change passes review.")
        .await;
    let opens = agent_session(h, &s.dependent, "pr").await;
    eventually(TIMEOUT, "the request column's briefing", || async {
        h.prompts_to(&opens)
            .iter()
            .any(|prompt| prompt.contains("Pull request"))
    })
    .await;

    sh(tree, &format!("git merge-base --is-ancestor {merged} HEAD"));
    assert!(!tree.join("only-main").exists(), "`main` was merged in");
    assert_eq!(sh(tree, "git diff --name-only next...HEAD"), "driver");
}
