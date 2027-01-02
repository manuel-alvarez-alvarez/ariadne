use std::path::PathBuf;

use crate::common::{
    Harness, QUIET, TIMEOUT, acp, as_session, eventually, sh, test_pin, with_forge,
};
use ariadne_api::sessions::SessionDto;
use ariadne_core::SessionStatus;
use ariadne_core::{Actor, GoalStatus, Landing, Seat, TaskStatus};
use ariadne_daemon::timeouts::Timeouts;
use ariadne_store::{
    AgentSession, NewGoal, NewSession, NewTask, NewTaskAgent, SessionFilter, Task,
};
use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::common::{harness, post_json};

/// A goal created with no workflow runs on its repository's default and
/// exposes that workflow's columns; one that names a workflow snapshots it.
#[tokio::test]
async fn a_goal_takes_the_repository_default_and_snapshots_its_workflow() {
    let h = harness().await;
    let (defaulted, repo) = h.goal().await;
    let defaulted: ariadne_api::goals::GoalDto =
        h.get(&format!("/v1/goals/{}", defaulted.id)).await;
    assert_eq!(defaulted.workflow, repo.default_workflow);
    assert_eq!(defaulted.workflow, "develop-review-land");
    assert_eq!(
        defaulted
            .steps
            .iter()
            .map(|s| s.id.as_str())
            .collect::<Vec<_>>(),
        ["develop", "review", "land"]
    );
    assert!(defaulted.usage.agents.is_empty());
    let _: Value = h
        .json(
            post_json(
                "/v1/workflows",
                json!({"name": "by-request", "document": "name: by-request\nsteps:\n  - id: build\n    title: Build\n  - id: request\n    title: Request\n    session: build\n    gate: request-merged\n"}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let goal: Value = h
        .json(
            post_json(
                "/v1/goals",
                json!({
                    "title": "Build a change", "description": "Run its workflow.",
                    "repository_id": repo.id, "model": "stub:test-model",
                    "workflow": "by-request"
                }),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(goal["workflow"], "by-request");
    assert_eq!(
        goal["steps"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["build", "request"]
    );
}

/// A session's `step` is the workflow column its staffed agent works, read
/// back over `GET /v1/sessions/{id}`. The listing's own `GET /v1/sessions`
/// carries no such field: its JSON is unchanged, and the CLI reads a row's
/// step off the task behind it instead.
#[tokio::test]
async fn a_sessions_step_is_its_staffed_agents_column() {
    let h = harness().await;
    let task = stepped(&h).await;
    let agent = h
        .store
        .list_task_agents(&task.id)
        .await
        .unwrap()
        .into_iter()
        .find(|a| a.step == "develop")
        .unwrap();
    let session = h
        .store
        .create_session(NewSession {
            goal_id: task.goal_id.clone(),
            task_id: Some(task.id.clone()),
            seat: Some(Seat::Agent),
            task_agent_id: Some(agent.id.clone()),
            model: "stub:develop-model".into(),
            effort: None,
            worktree_path: None,
            pull_request_id: None,
        })
        .await
        .unwrap();

    let dto: SessionDto = h.get(&format!("/v1/sessions/{}", session.id)).await;
    assert_eq!(dto.step.as_deref(), Some("develop"));

    let page: Value = h.get(&format!("/v1/sessions?task={}", task.id)).await;
    let entry = page["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == session.id)
        .unwrap();
    assert_eq!(entry["step"], "develop");

    let orchestrator = h
        .store
        .create_session(NewSession {
            goal_id: task.goal_id.clone(),
            task_id: None,
            seat: Some(Seat::Orchestrator),
            task_agent_id: None,
            model: "stub:orchestrator-model".into(),
            effort: None,
            worktree_path: None,
            pull_request_id: None,
        })
        .await
        .unwrap();
    let dto: SessionDto = h.get(&format!("/v1/sessions/{}", orchestrator.id)).await;
    assert_eq!(dto.step, None);
}

async fn stepped(h: &Harness) -> Task {
    let path = h.git_repo("steps-repo");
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
            workflow: Some("develop-review-land".into()),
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
    if h.sched.is_some() {
        h.notify(&task.id);
    }
    task
}

pub(crate) async fn session_at(h: &Harness, task: &Task, step: &str) -> AgentSession {
    let agent = h
        .store
        .list_task_agents(&task.id)
        .await
        .unwrap()
        .into_iter()
        .rfind(|a| a.step == step || (a.step == "develop" && step == "land"))
        .unwrap();
    eventually(
        TIMEOUT,
        "the column agent to receive its briefing",
        || async {
            h.store
                .list_sessions(SessionFilter {
                    task_id: Some(task.id.clone()),
                    ..Default::default()
                })
                .await
                .unwrap()
                .iter()
                .any(|s| s.task_agent_id.as_ref() == Some(&agent.id) && !h.prompts_to(s).is_empty())
        },
    )
    .await;
    h.store
        .list_sessions(SessionFilter {
            task_id: Some(task.id.clone()),
            ..Default::default()
        })
        .await
        .unwrap()
        .into_iter()
        .rev()
        .find(|s| s.task_agent_id.as_ref() == Some(&agent.id))
        .unwrap()
}

async fn call(
    h: &Harness,
    task: &Task,
    session: &AgentSession,
    action: &str,
    reason: &str,
) -> Value {
    h.json(
        as_session(
            &format!("/v1/tasks/{}/step/{action}", task.id),
            &session.id,
            json!({"reason": reason}),
        ),
        StatusCode::OK,
    )
    .await
}

#[tokio::test]
async fn a_task_walks_develop_review_land_with_one_agent_per_column() {
    let h = harness().scheduler().await;
    let task = stepped(&h).await;
    let develop = session_at(&h, &task, "develop").await;
    let worktree = develop.worktree_path.as_deref().unwrap();
    assert_eq!(
        sh(std::path::Path::new(worktree), "git branch --show-current").trim(),
        task.branch
    );
    assert_eq!(
        h.store.get_task(&task.id).await.unwrap().step.as_deref(),
        Some("develop")
    );
    assert_eq!(
        h.store
            .list_sessions(SessionFilter {
                task_id: Some(task.id.clone()),
                ..Default::default()
            })
            .await
            .unwrap()
            .len(),
        1
    );
    let refused = h
        .error(
            as_session(
                &format!("/v1/tasks/{}/step/complete", task.id),
                &develop.id,
                json!({"reason":"Ready."}),
            ),
            StatusCode::CONFLICT,
        )
        .await;
    assert_eq!(refused.error.code, "step_gate_failed");
    sh(
        std::path::Path::new(worktree),
        "echo change > feature && git add feature && git -c user.name=Test -c user.email=test@test commit -qm 'feat: add the feature'",
    );
    let dirty = std::path::Path::new(worktree).join("uncommitted");
    std::fs::write(&dirty, "unfinished change").unwrap();
    let refused = h
        .error(
            as_session(
                &format!("/v1/tasks/{}/step/complete", task.id),
                &develop.id,
                json!({"reason":"Ready."}),
            ),
            StatusCode::CONFLICT,
        )
        .await;
    assert_eq!(refused.error.code, "step_gate_failed");
    assert_eq!(
        h.store.get_task(&task.id).await.unwrap().step.as_deref(),
        Some("develop")
    );
    std::fs::remove_file(dirty).unwrap();
    assert_eq!(
        call(&h, &task, &develop, "complete", "The feature is committed.").await["step"],
        "review"
    );
    let review = session_at(&h, &task, "review").await;
    assert_eq!(review.worktree_path, develop.worktree_path);
    assert!(h.prompted(&review).contains("The feature is committed."));
    assert_eq!(
        call(&h, &task, &review, "fail", "Fix the edge case.").await["step"],
        "develop"
    );
    eventually(TIMEOUT, "the return feedback", || async {
        h.prompted(&develop).contains("Fix the edge case.")
    })
    .await;
    assert!(
        h.prompted(&develop)
            .contains("A later column sent the task back.")
    );
    call(&h, &task, &develop, "complete", "The edge case is fixed.").await;
    eventually(TIMEOUT, "the second review briefing", || async {
        h.prompted(&review).contains("The edge case is fixed.")
    })
    .await;
    assert!(
        h.prompted(&review)
            .contains("The column before this one sent the task forward again.")
    );
    call(&h, &task, &review, "complete", "The change passes review.").await;
    let merge = session_at(&h, &task, "land").await;
    assert_eq!(
        merge.id, develop.id,
        "the landing step runs in the develop session"
    );
    for (session, step, skill) in [
        (&develop, "develop", "coding"),
        (&review, "review", "code-review"),
        (&develop, "develop", "merge"),
    ] {
        assert_eq!(session.model, format!("stub:{step}-model"));
        let launch = h.launch_file(&session.id).unwrap();
        assert_eq!(launch.model, format!("{step}-model"));
        let document = h
            .launcher
            .cfg
            .run_dir
            .join(&session.id)
            .join("skills")
            .join(skill)
            .join("SKILL.md");
        assert!(
            launch
                .system_prompt
                .contains(&document.display().to_string())
        );
        assert!(!std::fs::read_to_string(document).unwrap().is_empty());
    }
    let refused = h
        .error(
            as_session(
                &format!("/v1/tasks/{}/step/complete", task.id),
                &merge.id,
                json!({"reason":"Landed."}),
            ),
            StatusCode::CONFLICT,
        )
        .await;
    assert_eq!(refused.error.code, "step_gate_failed");
    let repo = h.store.get_repository(&task.repo_id).await.unwrap();
    let unmerged_sha = sh(std::path::Path::new(worktree), "git rev-parse HEAD");
    let refused = h
        .error(
            as_session(
                &format!("/v1/tasks/{}/step/complete", task.id),
                &merge.id,
                json!({"reason":"Landed.", "merge_commit":unmerged_sha.trim()}),
            ),
            StatusCode::CONFLICT,
        )
        .await;
    assert_eq!(refused.error.code, "step_gate_failed");
    assert_eq!(
        h.store.get_task(&task.id).await.unwrap().step.as_deref(),
        Some("land")
    );
    let refused = h
        .error(
            as_session(
                &format!("/v1/tasks/{}/step/complete", task.id),
                &merge.id,
                json!({"reason":"Landed.", "merge_commit":"-oops"}),
            ),
            StatusCode::UNPROCESSABLE_ENTITY,
        )
        .await;
    assert_eq!(refused.error.code, "invalid_request");
    sh(
        std::path::Path::new(&repo.path),
        &format!("git merge --ff-only {}", task.branch),
    );
    let sha = sh(std::path::Path::new(&repo.path), "git rev-parse HEAD");
    let finished: Value = h
        .json(
            as_session(
                &format!("/v1/tasks/{}/step/complete", task.id),
                &merge.id,
                json!({"reason":"The change is on the base.","merge_commit":sha.trim()}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(finished["status"], "finished");
    let transitions = h.store.list_task_transitions(&task.id).await.unwrap();
    let moves: Vec<_> = transitions
        .iter()
        .filter(|t| t.actor == "agent")
        .map(|t| {
            (
                t.from_step.as_deref(),
                t.to_step.as_deref(),
                t.reason.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        moves,
        [
            (
                Some("develop"),
                Some("review"),
                Some("The feature is committed.")
            ),
            (Some("review"), Some("develop"), Some("Fix the edge case.")),
            (
                Some("develop"),
                Some("review"),
                Some("The edge case is fixed.")
            ),
            (
                Some("review"),
                Some("land"),
                Some("The change passes review.")
            ),
            (
                Some("land"),
                Some("land"),
                Some("The change is on the base.")
            ),
        ]
    );
    eventually(TIMEOUT, "all task agents to stop", || async {
        [&develop, &review]
            .iter()
            .all(|s| !h.launcher.acp.is_running(&s.id))
    })
    .await;
    assert_eq!(
        h.store
            .list_sessions(SessionFilter {
                task_id: Some(task.id.clone()),
                ..Default::default()
            })
            .await
            .unwrap()
            .len(),
        2,
        "two agents, two sessions"
    );
    let env = h.launch_file(&develop.id).unwrap().mcp_servers[0]
        .env
        .clone();
    assert!(
        env.iter()
            .any(|v| v.name == "ARIADNE_SEAT" && v.value == "agent")
    );
}

#[tokio::test]
async fn a_first_column_failure_retries_on_develop_with_the_same_session() {
    let h = harness().scheduler().await;
    let task = stepped(&h).await;
    let develop = session_at(&h, &task, "develop").await;
    let failed = call(&h, &task, &develop, "fail", "The input is missing.").await;
    assert_eq!(failed["status"], "failed");
    assert_eq!(failed["reason"], "The input is missing.");
    eventually(TIMEOUT, "the failed agent to stop", || async {
        !h.launcher.acp.is_running(&develop.id)
    })
    .await;
    let _: Value = h
        .json(
            post_json(&format!("/v1/tasks/{}/retry", task.id), json!({})),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the retry briefing", || async {
        h.prompted(&develop)
            .contains("The orchestrator retried the task.")
    })
    .await;
    assert_eq!(
        h.store.get_task(&task.id).await.unwrap().step.as_deref(),
        Some("develop")
    );
    assert_eq!(
        h.store
            .list_sessions(SessionFilter {
                task_id: Some(task.id.clone()),
                ..Default::default()
            })
            .await
            .unwrap()
            .len(),
        1
    );
}

/// A retry puts a task back on its first column, so every column has to be
/// staffed before it: a failed task with a column nobody staffs is refused by
/// that column's name, and the task stays failed until `update_task` staffs
/// it, after which the same retry is taken.
#[tokio::test]
async fn a_retry_refuses_a_task_with_an_unstaffed_column_by_name() {
    let h = harness().await;
    let task = stepped(&h).await;
    h.advance(&task, TaskStatus::InProgress).await;
    h.store
        .transition_task(
            &task.id,
            TaskStatus::Failed,
            Actor::Agent,
            Some("the input is missing"),
            None,
        )
        .await
        .unwrap();
    // The review column has no agent, the way a database written before
    // workflows leaves a task of a request goal with no agent on `pr`
    // (0023). No edit produces that on an active goal, so the row goes the
    // way the migration left it: straight from the table.
    h.unstaff_column(&task, "review").await;
    let unstaffed: Value = h.get(&format!("/v1/tasks/{}", task.id)).await;
    assert_eq!(unstaffed["agents"].as_array().unwrap().len(), 1);

    let refused = h
        .error(
            post_json(&format!("/v1/tasks/{}/retry", task.id), json!({})),
            StatusCode::CONFLICT,
        )
        .await;
    assert!(
        refused.error.message.contains("no agent on column review"),
        "{}",
        refused.error.message
    );
    assert!(
        refused.error.message.contains("update_task"),
        "{}",
        refused.error.message
    );
    assert_eq!(h.status(&task.id).await, TaskStatus::Failed);

    let _: Value = h
        .json(
            crate::common::patch_json(
                &format!("/v1/tasks/{}", task.id),
                json!({"agents": [
                    {"step": "develop", "model": "stub:develop-model"},
                    {"step": "review", "model": "stub:review-model"},
                ]}),
            ),
            StatusCode::OK,
        )
        .await;
    let retried: Value = h
        .json(
            post_json(&format!("/v1/tasks/{}/retry", task.id), json!({})),
            StatusCode::OK,
        )
        .await;
    assert_eq!(retried["status"], "ready");
}

/// A task that can start needs an agent on every column. Once its goal runs,
/// a create or an edit that leaves a column unstaffed is refused by name; a
/// task that reaches the scheduler unstaffed all the same — one a database
/// from before workflows carried — fails before it starts, naming the column,
/// and the retry takes it once the column is staffed.
#[tokio::test]
async fn a_runnable_task_with_an_unstaffed_column_fails_before_it_starts() {
    let h = harness().scheduler().await;
    let path = h.git_repo("steps-repo");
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
            workflow: Some("develop-review-land".into()),
        })
        .await
        .unwrap();
    // Written while the goal was planned, with its first column alone.
    let task = h
        .store
        .create_task(NewTask {
            goal_id: goal.id.clone(),
            repo_id: repo.id.clone(),
            title: "Build the feature".into(),
            description: "Commit the change.".into(),
            agents: vec![NewTaskAgent::new(
                "develop",
                Vec::<String>::new(),
                test_pin(),
            )],
            depends_on: vec![],
        })
        .await
        .unwrap();
    h.store
        .set_goal_status(&goal.id, GoalStatus::Active)
        .await
        .unwrap();

    // On the active goal, a create or an edit that leaves a column out is
    // refused by name before anything is written.
    let refused = h
        .error(
            post_json(
                &format!("/v1/goals/{}/tasks", goal.id),
                json!({"title": "Another", "description": "", "host": "local", "agents": [
                    {"step": "review", "model": "stub:test-model"}
                ]}),
            ),
            StatusCode::BAD_REQUEST,
        )
        .await;
    assert!(
        refused.error.message.contains("none staffs develop"),
        "{}",
        refused.error.message
    );
    let refused = h
        .error(
            crate::common::patch_json(
                &format!("/v1/tasks/{}", task.id),
                json!({"agents": [{"step": "develop", "model": "stub:test-model"}]}),
            ),
            StatusCode::BAD_REQUEST,
        )
        .await;
    assert!(
        refused.error.message.contains("none staffs review"),
        "{}",
        refused.error.message
    );

    // The scheduler finds the task runnable and unstaffed: it fails naming
    // the columns, and spends no launch on it.
    h.notify(&task.id);
    eventually(TIMEOUT, "the unstaffed task to fail", || async {
        h.status(&task.id).await == TaskStatus::Failed
    })
    .await;
    let failed: Value = h.get(&format!("/v1/tasks/{}", task.id)).await;
    assert!(
        failed["reason"]
            .as_str()
            .is_some_and(|r| r.contains("no agent on column review")),
        "{}",
        failed["reason"]
    );
    assert!(
        h.sessions_of(&task.id).await.is_empty(),
        "no agent was started"
    );

    // Staffed whole, the retry starts the task on its first column.
    let _: Value = h
        .json(
            crate::common::patch_json(
                &format!("/v1/tasks/{}", task.id),
                json!({"agents": [
                    {"step": "develop", "model": "stub:test-model"},
                    {"step": "review", "model": "stub:test-model"},
                ]}),
            ),
            StatusCode::OK,
        )
        .await;
    let _: Value = h
        .json(
            post_json(&format!("/v1/tasks/{}/retry", task.id), json!({})),
            StatusCode::OK,
        )
        .await;
    let develop = session_at(&h, &task, "develop").await;
    assert!(h.launcher.acp.is_running(&develop.id));
}

#[tokio::test]
async fn another_column_and_the_orchestrator_cannot_move_a_step() {
    let h = harness().await;
    let task = stepped(&h).await;
    h.store
        .transition_task(&task.id, TaskStatus::Ready, Actor::Daemon, None, None)
        .await
        .unwrap();
    h.store.start_first_step(&task.id).await.unwrap();
    let goal = h
        .store
        .get_goal(task.goal_id.as_deref().unwrap())
        .await
        .unwrap();
    let review = h
        .store
        .list_task_agents(&task.id)
        .await
        .unwrap()
        .into_iter()
        .find(|a| a.step == "review")
        .unwrap();
    let other = h.session(&goal, Some(&task), Seat::Agent, &review.id).await;
    let orchestrator = h.orchestrator_session(&goal).await;
    for session in [&other, &orchestrator] {
        for action in ["complete", "fail"] {
            h.error(
                as_session(
                    &format!("/v1/tasks/{}/step/{action}", task.id),
                    &session.id,
                    json!({"reason":"Move."}),
                ),
                StatusCode::FORBIDDEN,
            )
            .await;
        }
    }
    assert_eq!(
        h.store.get_task(&task.id).await.unwrap().step.as_deref(),
        Some("develop")
    );
}

#[tokio::test]
async fn only_the_current_column_is_nudged_and_idle_columns_raise_no_attention() {
    use ariadne_daemon::scheduler::QUIET_NUDGE_SECS;
    let h = harness().scheduler().await;
    let task = stepped(&h).await;
    let develop = session_at(&h, &task, "develop").await;
    sh(
        std::path::Path::new(develop.worktree_path.as_deref().unwrap()),
        "echo change > feature && git add feature && git -c user.name=Test -c user.email=test@test commit -qm 'feat: add change'",
    );
    call(&h, &task, &develop, "complete", "Review this change.").await;
    let review = session_at(&h, &task, "review").await;
    eventually(TIMEOUT, "both agents to finish their turns", || async {
        h.store.get_session(&develop.id).await.unwrap().status()
            == ariadne_core::SessionStatus::Idle
            && h.store.get_session(&review.id).await.unwrap().status()
                == ariadne_core::SessionStatus::Idle
    })
    .await;
    let develop_prompts = h.prompts_to(&develop).len();
    let review_prompts = h.prompts_to(&review).len();
    h.backdate(
        &["last_activity_at", "launched_at"],
        &develop,
        ariadne_daemon::scheduler::QUIET_RELAUNCH_SECS + 5,
    )
    .await;
    h.backdate(
        &["last_activity_at", "launched_at"],
        &review,
        QUIET_NUDGE_SECS + 5,
    )
    .await;
    h.flush_scheduler().await;
    eventually(TIMEOUT, "the review nudge", || async {
        h.prompts_to(&review).len() > review_prompts
    })
    .await;
    assert_eq!(h.prompts_to(&develop).len(), develop_prompts);
    assert!(
        h.store
            .get_session(&develop.id)
            .await
            .unwrap()
            .attention_reason()
            .is_none()
    );
    assert!(
        h.prompted(&review)
            .contains("Not a new request: continue \"Build the feature\" at Review.")
    );
    assert!(!ariadne_daemon::attention::work_is_active(&h.store, &develop).await);
    assert!(
        h.launcher.acp.is_running(&develop.id),
        "the agent of a column the task has left stays up"
    );
    let _: Value = h
        .json(
            post_json(
                &format!("/v1/tasks/{}/cancel", task.id),
                json!({"reason":"Stop the task."}),
            ),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the cancelled task agents to stop", || async {
        !h.launcher.acp.is_running(&develop.id) && !h.launcher.acp.is_running(&review.id)
    })
    .await;
}

#[tokio::test]
async fn a_step_briefing_survives_a_closed_prompt_channel() {
    let h = harness().scheduler().await;
    let task = stepped(&h).await;
    let develop = session_at(&h, &task, "develop").await;
    sh(
        std::path::Path::new(develop.worktree_path.as_deref().unwrap()),
        "echo change > feature && git add feature && git -c user.name=Test -c user.email=test@test commit -qm 'feat: add change'",
    );
    call(&h, &task, &develop, "complete", "The change is ready.").await;
    let review = session_at(&h, &task, "review").await;
    h.launcher.acp.close_prompt_channel_for_test(&develop.id);
    call(&h, &task, &review, "fail", "Repair this boundary.").await;
    h.flush_scheduler().await;
    let transition = h
        .store
        .list_task_transitions(&task.id)
        .await
        .unwrap()
        .pop()
        .unwrap();
    assert!(!h.store.step_briefed(&transition.id).await.unwrap());
    h.launcher.kill_session(&develop.id).await.unwrap();
    h.flush_scheduler().await;
    eventually(TIMEOUT, "the undelivered return briefing", || async {
        h.prompted(&develop).contains("Repair this boundary.")
    })
    .await;
    h.flush_scheduler().await;
    assert_eq!(
        h.prompts_to(&develop)
            .iter()
            .filter(|p| p.contains("Repair this boundary."))
            .count(),
        1
    );
}

/// A pass that read the task before its column completed sees the next
/// column's entry as the newest one. That entry's briefing is the next
/// column's agent's, and the agent that just left the column is handed
/// nothing for it: briefed there, it would take the next column's one
/// briefing with it.
#[tokio::test]
async fn a_pass_behind_a_completion_hands_the_next_entry_to_nobody() {
    let h = harness().scheduler().await;
    let task = stepped(&h).await;
    let develop = session_at(&h, &task, "develop").await;
    sh(
        std::path::Path::new(develop.worktree_path.as_deref().unwrap()),
        "echo change > feature && git add feature && git -c user.name=Test -c user.email=test@test commit -qm 'feat: add change'",
    );
    // The reviewer holds its first turn open, so whatever a pass hands it
    // waits in its queue until the move is whole.
    let release = h.dir.path().join("review-turn");
    let mut script = crate::common::acp::script();
    script["stored_sessions"] = json!(["uuid-1234", "stub-session"]);
    script["prompts"] = json!([{"wait_for": release.display().to_string(), "updates": []}]);
    h.agent.reprogram(script);
    call(&h, &task, &develop, "complete", "The change is ready.").await;
    let review = session_at(&h, &task, "review").await;
    eventually(TIMEOUT, "the reviewer inside its turn", || async {
        release.with_extension("reached").exists()
    })
    .await;

    h.entry_ahead_of_its_task(&task, "review", "land").await;
    h.notify(&task.id);
    h.flush_scheduler().await;
    h.task_row_on(&task, "land").await;
    std::fs::write(&release, "go").unwrap();
    h.notify(&task.id);
    h.flush_scheduler().await;

    let merge = session_at(&h, &task, "land").await;
    eventually(
        TIMEOUT,
        "the merge entry to reach the develop session",
        || async { h.prompted(&merge).contains("The column is done.") },
    )
    .await;
    assert_eq!(
        h.prompts_to(&review).len(),
        1,
        "{:?}",
        h.prompts_to(&review)
    );
}

pub(crate) async fn gated_task(h: &Harness, gate: &str) -> (Task, AgentSession) {
    let path = h.git_repo("gate-repo");
    let repo = h.repository(&path).await;
    h.store
        .create_workflow(ariadne_store::NewWorkflow {
            name: "gated".into(),
            document: format!(
                "name: gated\nsteps:\n  - id: build\n    title: Build\n    gate: {gate}\n"
            ),
        })
        .await
        .unwrap();
    let goal = h
        .store
        .create_goal(NewGoal {
            base_branch: None,
            workflow: Some("gated".into()),
            title: "Gate the result".into(),
            description: "Check the branch.".into(),
            issue_url: None,
            repository_id: repo.id.clone(),
            pin: test_pin(),
        })
        .await
        .unwrap();
    let agent = NewTaskAgent::new("build", Vec::<String>::new(), test_pin());
    let task = h
        .store
        .create_task(NewTask {
            goal_id: goal.id.clone(),
            repo_id: repo.id,
            title: "Gate".into(),
            description: "Do the work.".into(),
            agents: vec![agent],
            depends_on: vec![],
        })
        .await
        .unwrap();
    h.store
        .transition_task(&task.id, TaskStatus::Ready, Actor::Daemon, None, None)
        .await
        .unwrap();
    let task = h.store.start_first_step(&task.id).await.unwrap();
    let worktree = h.at("gate-worktree");
    h.launcher
        .git
        .add_worktree(&path, &worktree, &task.branch, "main")
        .await
        .unwrap();
    h.store
        .set_task_worktree(&task.id, Some(worktree.to_str().unwrap()))
        .await
        .unwrap();
    let agent = h.store.list_task_agents(&task.id).await.unwrap().remove(0);
    let session = h
        .store
        .create_session(ariadne_store::NewSession {
            goal_id: Some(goal.id),
            task_id: Some(task.id.clone()),
            seat: Some(Seat::Agent),
            task_agent_id: Some(agent.id),
            model: test_pin().model,
            effort: None,
            worktree_path: Some(worktree.to_str().unwrap().into()),
            pull_request_id: None,
        })
        .await
        .unwrap();
    (task, session)
}

#[tokio::test]
async fn a_task_with_its_work_on_the_base_passes_the_commit_gate_with_no_change() {
    let h = harness().await;
    let (task, session) = gated_task(&h, "committed").await;
    let uri = format!("/v1/tasks/{}/step/complete", task.id);
    let refused = h
        .error(
            as_session(&uri, &session.id, json!({"reason":"The work is on main."})),
            StatusCode::CONFLICT,
        )
        .await;
    assert_eq!(refused.error.code, "step_gate_failed");
    assert!(refused.error.message.contains("complete with `no_change`"));
    let finished: Value = h
        .json(
            as_session(
                &uri,
                &session.id,
                json!({"reason":"The work is on main.", "no_change": true}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(finished["status"], "finished");
}

#[tokio::test]
async fn no_change_is_refused_with_a_commit_past_the_base_or_a_dirty_worktree() {
    let h = harness().await;
    let (task, session) = gated_task(&h, "committed").await;
    let worktree = std::path::Path::new(session.worktree_path.as_deref().unwrap());
    let uri = format!("/v1/tasks/{}/step/complete", task.id);
    let no_change = json!({"reason":"Nothing to land.", "no_change": true});
    std::fs::write(worktree.join("uncommitted"), "x").unwrap();
    let dirty = h
        .error(
            as_session(&uri, &session.id, no_change.clone()),
            StatusCode::CONFLICT,
        )
        .await;
    assert_eq!(dirty.error.code, "step_gate_failed");
    assert!(
        dirty
            .error
            .message
            .contains("`no_change` needs a clean worktree")
    );
    sh(
        worktree,
        "git add uncommitted && git -c user.name=Test -c user.email=test@test commit -qm 'feat: add a file'",
    );
    let ahead = h
        .error(
            as_session(&uri, &session.id, no_change),
            StatusCode::CONFLICT,
        )
        .await;
    assert_eq!(ahead.error.code, "step_gate_failed");
    assert_eq!(
        h.store.get_task(&task.id).await.unwrap().status,
        TaskStatus::InProgress.as_str()
    );
}

#[tokio::test]
async fn the_request_gate_passes_with_no_change_and_no_request() {
    let h = harness().await;
    let (task, session) = gated_task(&h, "request-merged").await;
    let finished: Value = h
        .json(
            as_session(
                &format!("/v1/tasks/{}/step/complete", task.id),
                &session.id,
                json!({"reason":"The work is on main.", "no_change": true}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(finished["status"], "finished");
    assert!(finished["pr_url"].is_null());
}

#[tokio::test]
async fn the_push_gate_requires_the_current_tip_on_the_remote() {
    let h = harness().await;
    let (task, session) = gated_task(&h, "pushed").await;
    let repo = h.store.get_repository(&task.repo_id).await.unwrap();
    with_forge(&h, &repo).await;
    let uri = format!("/v1/tasks/{}/step/complete", task.id);
    let refused = h
        .error(
            as_session(&uri, &session.id, json!({"reason":"Pushed."})),
            StatusCode::CONFLICT,
        )
        .await;
    assert_eq!(refused.error.code, "step_gate_failed");
    sh(
        std::path::Path::new(session.worktree_path.as_deref().unwrap()),
        "git push -q origin HEAD",
    );
    assert_eq!(
        call(&h, &task, &session, "complete", "The tip is on the remote.").await["status"],
        "finished"
    );
}

#[tokio::test]
async fn a_merge_gate_requires_the_commit_on_the_fetched_remote_base() {
    let h = harness().await;
    let (task, session) = gated_task(&h, "merged").await;
    let repo = h.store.get_repository(&task.repo_id).await.unwrap();
    with_forge(&h, &repo).await;
    let worktree = std::path::Path::new(session.worktree_path.as_deref().unwrap());
    sh(
        worktree,
        "echo merged > feature && git add feature && git -c user.name=Test -c user.email=test@test commit -qm 'feat: merge guard'",
    );
    let sha = sh(worktree, "git rev-parse HEAD");
    sh(
        worktree,
        &format!("git push -q origin HEAD:{}", task.branch),
    );
    let uri = format!("/v1/tasks/{}/step/complete", task.id);
    let refused = h
        .error(
            as_session(
                &uri,
                &session.id,
                json!({"reason":"Landed.", "merge_commit":sha.trim()}),
            ),
            StatusCode::CONFLICT,
        )
        .await;
    assert_eq!(refused.error.code, "step_gate_failed");
    assert_eq!(
        refused.error.message,
        "push HEAD:main to origin and try again"
    );
    sh(worktree, "git push -q origin HEAD:main");
    let finished: Value = h
        .json(
            as_session(
                &uri,
                &session.id,
                json!({"reason":"Landed.", "merge_commit":sha.trim()}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(finished["status"], "finished");
}

#[tokio::test]
async fn a_merge_gate_uses_the_current_remote_base_when_fetch_fails() {
    let h = harness().await;
    let (task, session) = gated_task(&h, "merged").await;
    let repo = h.store.get_repository(&task.repo_id).await.unwrap();
    with_forge(&h, &repo).await;
    let path = std::path::Path::new(&repo.path);
    let worktree = std::path::Path::new(session.worktree_path.as_deref().unwrap());
    sh(
        worktree,
        "echo merged > feature && git add feature && git -c user.name=Test -c user.email=test@test commit -qm 'feat: merge guard'",
    );
    let sha = sh(worktree, "git rev-parse HEAD");
    sh(worktree, "git push -q origin HEAD:main");
    sh(path, "git fetch -q origin main");
    sh(path, "git remote set-url origin /no/such/remote");
    let finished: Value = h
        .json(
            as_session(
                &format!("/v1/tasks/{}/step/complete", task.id),
                &session.id,
                json!({"reason":"Landed.", "merge_commit":sha.trim()}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(finished["status"], "finished");
}

#[tokio::test]
async fn a_step_agent_opens_its_request_and_completion_reads_the_forge_now() {
    use crate::common::forge::{answer, check_states, opened_pull, stub_forge_cli};
    let url = "https://github.com/acme/widgets/pull/1";
    let forge = stub_forge_cli(json!([]));
    let h = harness().forge_cli(&forge).await;
    let (task, session) = gated_task(&h, "request-merged").await;
    let repo = h.store.get_repository(&task.repo_id).await.unwrap();
    with_forge(&h, &repo).await;
    sh(
        std::path::Path::new(session.worktree_path.as_deref().unwrap()),
        "git push -q origin HEAD",
    );
    let mut pull = opened_pull(url, &task.branch);
    forge.reprogram(json!([
        answer(&["auth", "status"], 0, ""),
        answer(&["pr", "create"], 0, url),
        answer(&["pr", "view"], 0, &pull.to_string()),
        check_states("github.com", &[(1, "SUCCESS")]),
    ]));
    let opened: Value = h
        .json(
            as_session(
                &format!("/v1/tasks/{}/pull-request", task.id),
                &session.id,
                json!({"title":"feat: add a change", "body":"Build the change."}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(opened["pr_url"], url);
    let refused = h
        .error(
            as_session(
                &format!("/v1/tasks/{}/step/complete", task.id),
                &session.id,
                json!({"reason":"Request ready."}),
            ),
            StatusCode::CONFLICT,
        )
        .await;
    assert_eq!(refused.error.code, "step_gate_failed");
    pull["state"] = json!("MERGED");
    forge.reprogram(json!([
        answer(&["pr", "view"], 0, &pull.to_string()),
        check_states("github.com", &[(1, "SUCCESS")]),
    ]));
    assert_eq!(
        call(&h, &task, &session, "complete", "The request merged.").await["status"],
        "finished"
    );
    assert_eq!(
        forge
            .invocations()
            .iter()
            .filter(|i| i.args.starts_with(&["pr".into(), "view".into()]))
            .count(),
        3
    );
}

/// Completing the request column with a reason alone — what `call` above
/// sends, and what the `pr-babysit` skill sends — still records the forge's
/// own merge commit rather than none: the diff route reads it once cleanup
/// has deleted the branch.
#[tokio::test]
async fn completing_the_request_column_without_a_merge_commit_records_the_forges() {
    use crate::common::forge::{answer, check_states, opened_pull, stub_forge_cli};
    let url = "https://github.com/acme/widgets/pull/1";
    let forge = stub_forge_cli(json!([]));
    let h = harness().forge_cli(&forge).await;
    let (task, session) = gated_task(&h, "request-merged").await;
    let repo = h.store.get_repository(&task.repo_id).await.unwrap();
    with_forge(&h, &repo).await;
    sh(
        std::path::Path::new(session.worktree_path.as_deref().unwrap()),
        "git push -q origin HEAD",
    );
    let mut pull = opened_pull(url, &task.branch);
    forge.reprogram(json!([
        answer(&["auth", "status"], 0, ""),
        answer(&["pr", "create"], 0, url),
        answer(&["pr", "view"], 0, &pull.to_string()),
        check_states("github.com", &[(1, "SUCCESS")]),
    ]));
    h.json::<Value>(
        as_session(
            &format!("/v1/tasks/{}/pull-request", task.id),
            &session.id,
            json!({"title":"feat: add a change", "body":"Build the change."}),
        ),
        StatusCode::OK,
    )
    .await;
    pull["state"] = json!("MERGED");
    pull["mergeCommit"] = json!({"oid": "merge-sha-123"});
    forge.reprogram(json!([
        answer(&["pr", "view"], 0, &pull.to_string()),
        check_states("github.com", &[(1, "SUCCESS")]),
    ]));

    let finished = call(&h, &task, &session, "complete", "The request merged.").await;
    assert_eq!(finished["status"], "finished");
    assert_eq!(finished["merge_commit"], "merge-sha-123");
}

/// A workflow may put its `merged` gate before another column, same as a
/// `request-merged` one can: `merge` with `gate: merged`, then `deploy` with
/// no gate of its own. Both columns' sessions are
/// made up front, with no scheduler running to spawn the second one: the
/// column-agent check `complete` makes only matches a session to its
/// agent's own column, not to a live process.
async fn merge_then_deploy(h: &Harness) -> (Task, AgentSession, AgentSession) {
    let path = h.git_repo("merge-deploy-repo");
    let repo = h.repository(&path).await;
    h.store
        .create_workflow(ariadne_store::NewWorkflow {
            name: "merge-then-deploy".into(),
            document:
                "name: merge-then-deploy\nsteps:\n  - id: merge\n    title: Merge\n    gate: merged\n  - id: deploy\n    title: Deploy\n"
                    .into(),
        })
        .await
        .unwrap();
    let goal = h
        .store
        .create_goal(NewGoal {
            base_branch: None,
            workflow: Some("merge-then-deploy".into()),
            title: "Ship it".into(),
            description: "Land the change.".into(),
            issue_url: None,
            repository_id: repo.id.clone(),
            pin: test_pin(),
        })
        .await
        .unwrap();
    let agents = ["merge", "deploy"]
        .map(|step| NewTaskAgent::new(step, Vec::<String>::new(), test_pin()))
        .to_vec();
    let task = h
        .store
        .create_task(NewTask {
            goal_id: goal.id.clone(),
            repo_id: repo.id,
            title: "Ship it".into(),
            description: "Do the work.".into(),
            agents,
            depends_on: vec![],
        })
        .await
        .unwrap();
    h.store
        .transition_task(&task.id, TaskStatus::Ready, Actor::Daemon, None, None)
        .await
        .unwrap();
    let task = h.store.start_first_step(&task.id).await.unwrap();
    let worktree = h.at("merge-deploy-worktree");
    h.launcher
        .git
        .add_worktree(&path, &worktree, &task.branch, "main")
        .await
        .unwrap();
    h.store
        .set_task_worktree(&task.id, Some(worktree.to_str().unwrap()))
        .await
        .unwrap();
    let agents = h.store.list_task_agents(&task.id).await.unwrap();
    let merge_agent = agents.iter().find(|a| a.step == "merge").unwrap().clone();
    let deploy_agent = agents.iter().find(|a| a.step == "deploy").unwrap().clone();
    let session_on = |agent_id: String| ariadne_store::NewSession {
        goal_id: Some(goal.id.clone()),
        task_id: Some(task.id.clone()),
        seat: Some(Seat::Agent),
        task_agent_id: Some(agent_id),
        model: test_pin().model,
        effort: None,
        worktree_path: Some(worktree.to_str().unwrap().into()),
        pull_request_id: None,
    };
    let merge = h
        .store
        .create_session(session_on(merge_agent.id))
        .await
        .unwrap();
    let deploy = h
        .store
        .create_session(session_on(deploy_agent.id))
        .await
        .unwrap();
    sh(
        &worktree,
        "echo change > feature && git add feature && git -c user.name=Test -c user.email=test@test commit -qm 'feat: add the feature'",
    );
    (task, merge, deploy)
}

/// Completing a `merged` gate before the last column still carries the
/// verified merge commit onward: the move to the column after it must not
/// drop it, since that later column has none of its own to give the task
/// when it finishes, and cleanup leaves no branch for the diff route to
/// read instead.
#[tokio::test]
async fn completing_a_merge_column_before_the_last_carries_its_merge_commit_onward() {
    let h = harness().await;
    let (task, merge, deploy) = merge_then_deploy(&h).await;
    let repo = h.store.get_repository(&task.repo_id).await.unwrap();
    sh(
        std::path::Path::new(&repo.path),
        &format!("git merge --ff-only {}", task.branch),
    );
    let sha = sh(std::path::Path::new(&repo.path), "git rev-parse HEAD");
    let sha = sha.trim();

    let moved: Value = h
        .json(
            as_session(
                &format!("/v1/tasks/{}/step/complete", task.id),
                &merge.id,
                json!({"reason": "The change is on the base.", "merge_commit": sha}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(moved["step"], "deploy");

    let finished: Value = h
        .json(
            as_session(
                &format!("/v1/tasks/{}/step/complete", task.id),
                &deploy.id,
                json!({"reason": "Deployment finished."}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(finished["status"], "finished");
    assert_eq!(finished["merge_commit"], sha);
}

#[tokio::test]
async fn any_column_can_fail_the_task_and_usage_and_facts_name_the_column() {
    let h = harness().scheduler().await;
    let task = stepped(&h).await;
    let develop = session_at(&h, &task, "develop").await;
    sh(
        std::path::Path::new(develop.worktree_path.as_deref().unwrap()),
        "echo change > feature && git add feature && git -c user.name=Test -c user.email=test@test commit -qm 'feat: add change'",
    );
    call(&h, &task, &develop, "complete", "Review this change.").await;
    let review = session_at(&h, &task, "review").await;
    h.store
        .upsert_session_usage(
            &review.id,
            "acp",
            ariadne_core::TokenUsage {
                input_tokens: 12,
                cached_input_tokens: 3,
                output_tokens: 4,
                ..ariadne_core::TokenUsage::default()
            },
        )
        .await
        .unwrap();
    let read: Value = h.get(&format!("/v1/tasks/{}", task.id)).await;
    let usage = read["usage"]["agents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["step"] == "review")
        .unwrap();
    assert_eq!(usage["usage"]["input_tokens"], 12);
    let goal: Value = h
        .get(&format!("/v1/goals/{}", task.goal_id.as_deref().unwrap()))
        .await;
    assert!(goal["usage"]["agents"].as_array().unwrap().contains(usage));
    let failed: Value = h
        .json(
            as_session(
                &format!("/v1/tasks/{}/transitions", task.id),
                &develop.id,
                json!({"to":"failed", "reason":"The task cannot proceed."}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(failed["reason"], "The task cannot proceed.");
    eventually(TIMEOUT, "all failed task agents to stop", || async {
        !h.launcher.acp.is_running(&develop.id) && !h.launcher.acp.is_running(&review.id)
    })
    .await;
}

#[tokio::test]
async fn openapi_describes_the_step_routes_and_workflow_fields() {
    let h = harness().await;
    let doc: Value = h.get("/api-docs/openapi.json").await;
    for (action, body) in [
        ("complete", "CompleteStepRequest"),
        ("fail", "FailStepRequest"),
    ] {
        let route = &doc["paths"][format!("/v1/tasks/{{id}}/step/{action}")]["post"];
        assert_eq!(
            route["requestBody"]["content"]["application/json"]["schema"]["$ref"],
            format!("#/components/schemas/{body}")
        );
        for code in ["200", "403", "409"] {
            assert!(route["responses"][code].is_object());
        }
    }
    for (schema, fields) in [
        ("GoalDto", vec!["workflow", "steps"]),
        ("WorkflowStepDto", vec!["ranks", "gates"]),
        ("CreateGoalRequest", vec!["workflow"]),
        ("RepositoryDto", vec!["default_workflow"]),
        ("CreateRepositoryRequest", vec!["default_workflow"]),
        ("UpdateRepositoryRequest", vec!["default_workflow"]),
        ("TaskDto", vec!["step"]),
        ("TaskAgentDto", vec!["step"]),
        ("AgentAssignment", vec!["step"]),
        ("UpdateTaskRequest", vec!["agents"]),
        ("TaskTransitionDto", vec!["from_step", "to_step"]),
        ("GoalUsageDto", vec!["agents"]),
        ("TaskUsageDto", vec!["agents"]),
        ("AgentUsageDto", vec!["step"]),
        ("CompleteStepRequest", vec!["reason", "merge_commit"]),
        ("FailStepRequest", vec!["reason"]),
    ] {
        for field in fields {
            assert!(
                doc["components"]["schemas"][schema]["properties"][field].is_object(),
                "{schema}.{field}"
            );
        }
    }
    assert!(
        doc["components"]["schemas"]["Seat"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("agent"))
    );
    assert!(
        doc["components"]["schemas"]["WorkflowStepDto"]["properties"]["rank"].is_null(),
        "capability bands replaced the single rank field"
    );
    let ranks = &doc["components"]["schemas"]["WorkflowStepDto"]["properties"]["ranks"];
    assert_eq!(ranks["type"], json!("array"), "{ranks}");
    assert_eq!(
        ranks["items"]["$ref"],
        json!("#/components/schemas/ModelRank"),
        "{ranks}"
    );
    assert!(
        doc["components"]["schemas"]["WorkflowStepDto"]["properties"]["gate"].is_null(),
        "the list of gates replaced the single gate field"
    );
    let gates = &doc["components"]["schemas"]["WorkflowStepDto"]["properties"]["gates"];
    assert_eq!(gates["type"], json!("array"), "{gates}");
    assert_eq!(
        gates["items"]["$ref"],
        json!("#/components/schemas/StepGate"),
        "{gates}"
    );
}

#[tokio::test]
async fn the_orchestrator_reads_the_workflow_and_agents_load_their_own_skills() {
    let h = harness().await;
    let task = stepped(&h).await;
    let agents = h
        .store
        .list_task_agents(&task.id)
        .await
        .unwrap()
        .into_iter()
        .map(|a| {
            let mut pin = test_pin();
            pin.model = a.model;
            NewTaskAgent::new(a.step, ["code-review"], pin)
        })
        .collect();
    h.store
        .update_task(
            &task.id,
            ariadne_store::TaskUpdate {
                agents: Some(agents),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let orchestrator = h
        .launcher
        .spawn_orchestrator(task.goal_id.as_deref().unwrap())
        .await
        .unwrap();
    let briefing = h
        .launch_file(&orchestrator.id)
        .unwrap()
        .initial_prompt
        .unwrap();
    assert!(briefing.contains("Workflow: develop-review-land"));
    for column in [
        "- develop [Develop]:",
        "- review [Review]:",
        "- land [Land]:",
    ] {
        assert!(briefing.lines().any(|line| line.starts_with(column)));
    }
    assert!(!briefing.contains("Landing:"));
    let _scheduler =
        ariadne_daemon::scheduler::start(h.store.clone(), h.launcher.clone(), false, h.timeouts);
    let develop = session_at(&h, &task, "develop").await;
    let launch = h.launch_file(&develop.id).unwrap();
    let skills = h.launcher.cfg.run_dir.join(&develop.id).join("skills");
    assert!(launch.system_prompt.contains("- code-review:"));
    assert!(!launch.system_prompt.contains("- coding:"));
    assert!(skills.join("code-review/SKILL.md").is_file());
    assert!(
        skills.join("coding/SKILL.md").is_file(),
        "the link carries every skill; only the index names the staffed ones"
    );
}

#[tokio::test]
async fn an_invalid_stored_gate_refuses_completion_without_moving_the_task() {
    use sqlx::Connection;

    let h = harness().scheduler().await;
    let task = stepped(&h).await;
    let develop = session_at(&h, &task, "develop").await;
    let mut db = sqlx::SqliteConnection::connect(&format!(
        "sqlite://{}",
        h.dir.path().join("test.db").display()
    ))
    .await
    .unwrap();
    sqlx::query(
        r#"UPDATE goal_steps SET gates = '["unknown"]' WHERE goal_id = ? AND id = 'develop'"#,
    )
    .bind(&task.goal_id)
    .execute(&mut db)
    .await
    .unwrap();
    let before = h.store.list_task_transitions(&task.id).await.unwrap().len();
    let refused = h
        .error(
            as_session(
                &format!("/v1/tasks/{}/step/complete", task.id),
                &develop.id,
                json!({"reason":"Ready."}),
            ),
            StatusCode::CONFLICT,
        )
        .await;
    assert_eq!(refused.error.code, "step_gate_failed");
    assert_eq!(
        h.store.get_task(&task.id).await.unwrap().step.as_deref(),
        Some("develop")
    );
    assert_eq!(
        h.store.list_task_transitions(&task.id).await.unwrap().len(),
        before
    );
}

#[tokio::test]
async fn invalid_stored_columns_return_goal_errors() {
    use sqlx::Connection;

    let h = harness().await;
    let task = stepped(&h).await;
    let mut db = sqlx::SqliteConnection::connect(&format!(
        "sqlite://{}",
        h.dir.path().join("test.db").display()
    ))
    .await
    .unwrap();
    for (skills, ranks, gate, field) in [
        ("{}", r#"["fast"]"#, r#"["committed"]"#, "skills"),
        ("[]", r#"["unknown"]"#, r#"["committed"]"#, "ranks"),
        ("[]", r#"["fast"]"#, r#"["unknown"]"#, "gate"),
    ] {
        sqlx::query("UPDATE goal_steps SET skills = ?, ranks = ?, gates = ? WHERE goal_id = ? AND id = 'develop'")
            .bind(skills).bind(ranks).bind(gate).bind(&task.goal_id).execute(&mut db).await.unwrap();
        let refused = h
            .error(
                crate::common::get(&format!("/v1/goals/{}", task.goal_id.as_deref().unwrap())),
                StatusCode::BAD_REQUEST,
            )
            .await;
        assert!(refused.error.message.contains(field));
    }
}

/// A daemon whose task agents wait on their turn for as long as no test
/// does: a kill before the turn stops is a kill the turn did not ask for.
async fn patient_harness() -> Harness {
    harness()
        .scheduler()
        .timeouts(Timeouts {
            turn_end_grace: TIMEOUT * 4,
            ..Timeouts::default()
        })
        .await
}

/// A one-column task whose agent sits in its briefing turn until the test
/// creates the returned file: the column is the first and the last, so its
/// agent can end the task with either step call.
async fn held_in_its_turn(h: &Harness) -> (Task, AgentSession, std::path::PathBuf) {
    held_turn(h, false).await
}

/// [`held_in_its_turn`], with an agent that ignores a cancel where
/// `ignores_cancel` says so: it stays up through its kill until the test
/// releases the turn.
async fn held_turn(h: &Harness, ignores_cancel: bool) -> (Task, AgentSession, std::path::PathBuf) {
    let release = h.at("release-turn");
    let mut script = acp::script();
    script["prompts"] = json!([{
        "wait_for": release.display().to_string(),
        "updates": [],
        "ignore_cancel": ignores_cancel,
    }]);
    h.agent.reprogram(script);
    let path = h.git_repo("single-repo");
    let repo = h.repository(&path).await;
    h.store
        .create_workflow(ariadne_store::NewWorkflow {
            name: "single".into(),
            document: "name: single\nsteps:\n  - id: build\n    title: Build\n".into(),
        })
        .await
        .unwrap();
    let goal = h
        .store
        .create_goal(NewGoal {
            base_branch: None,
            workflow: Some("single".into()),
            title: "End the task".into(),
            description: "Do the work.".into(),
            issue_url: None,
            repository_id: repo.id.clone(),
            pin: test_pin(),
        })
        .await
        .unwrap();
    let task = h
        .store
        .create_task(NewTask {
            goal_id: goal.id.clone(),
            repo_id: repo.id,
            title: "Build".into(),
            description: "Do the work.".into(),
            agents: vec![NewTaskAgent::new("build", Vec::<String>::new(), test_pin())],
            depends_on: vec![],
        })
        .await
        .unwrap();
    h.store
        .set_goal_status(&goal.id, GoalStatus::Active)
        .await
        .unwrap();
    h.notify(&task.id);
    let session = session_at(h, &task, "build").await;
    eventually(TIMEOUT, "the briefing turn to be held", || async {
        release.with_extension("reached").exists()
    })
    .await;
    (task, session, release)
}

/// Whether the daemon sent the agent a `session/cancel`: what a kill of a
/// running turn sends first.
fn cancelled(h: &Harness) -> bool {
    h.agent.methods().iter().any(|m| m == "session/cancel")
}

/// The agent the task's ending left standing, after a listen: running, its
/// turn not cancelled, and its session live.
async fn still_in_its_turn(h: &Harness, session: &AgentSession) {
    // A stop that never comes publishes nothing: only the agent still
    // standing after a listen proves the ending let it be.
    tokio::time::sleep(QUIET).await;
    assert!(h.launcher.acp.is_running(&session.id));
    assert!(!cancelled(h));
    assert!(h.session_status(session).await.is_live());
}

/// The agent gone and its session exited.
async fn killed(h: &Harness, session: &AgentSession) {
    eventually(TIMEOUT, "the agent to be killed", || async {
        !h.launcher.acp.is_running(&session.id)
            && h.session_status(session).await == SessionStatus::Exited
    })
    .await;
}

/// The `complete_step` that finishes a task returns inside the agent's
/// turn, and the agent is killed once that turn stops. The finished task's
/// worktree goes after the agent does.
#[tokio::test]
async fn a_finishing_step_call_lets_the_turn_end_before_the_kill() {
    let h = patient_harness().await;
    let (task, session, release) = held_in_its_turn(&h).await;
    let worktree = std::path::PathBuf::from(session.worktree_path.clone().unwrap());
    let finished = call(&h, &task, &session, "complete", "The work is done.").await;
    assert_eq!(finished["status"], "finished");
    still_in_its_turn(&h, &session).await;
    assert!(worktree.exists());
    std::fs::write(&release, "1").unwrap();
    killed(&h, &session).await;
    assert!(!cancelled(&h));
    eventually(TIMEOUT, "the worktree to be removed", || async {
        !worktree.exists()
    })
    .await;
}

/// The `fail_step` of the first column fails the task inside the agent's
/// turn, and the agent is killed once that turn stops. The failed task
/// keeps its worktree.
#[tokio::test]
async fn a_first_column_failure_lets_the_turn_end_before_the_kill() {
    let h = patient_harness().await;
    let (task, session, release) = held_in_its_turn(&h).await;
    let failed = call(&h, &task, &session, "fail", "The input is missing.").await;
    assert_eq!(failed["status"], "failed");
    still_in_its_turn(&h, &session).await;
    std::fs::write(&release, "1").unwrap();
    killed(&h, &session).await;
    assert!(!cancelled(&h));
    assert!(std::path::Path::new(session.worktree_path.as_deref().unwrap()).exists());
}

/// A turn that does not stop is killed once
/// [`Timeouts::turn_end_grace`] runs out.
#[tokio::test]
async fn a_turn_that_does_not_stop_is_killed_when_the_grace_runs_out() {
    let h = harness()
        .scheduler()
        .timeouts(Timeouts {
            turn_end_grace: crate::common::RUNS_OUT,
            ..Timeouts::default()
        })
        .await;
    let (task, session, _release) = held_in_its_turn(&h).await;
    let finished = call(&h, &task, &session, "complete", "The work is done.").await;
    assert_eq!(finished["status"], "finished");
    killed(&h, &session).await;
    eventually(TIMEOUT, "the turn to be cancelled", || async {
        cancelled(&h)
    })
    .await;
}

/// A finished task's worktree stays until its agent process exits: an agent
/// slow to honour its kill still runs in it.
#[tokio::test]
async fn a_finished_tasks_worktree_waits_for_its_agent_to_exit() {
    let h = harness()
        .scheduler()
        .timeouts(Timeouts {
            turn_end_grace: crate::common::RUNS_OUT,
            cancel_grace: TIMEOUT * 4,
            ..Timeouts::default()
        })
        .await;
    let (task, session, release) = held_turn(&h, true).await;
    let worktree = std::path::PathBuf::from(session.worktree_path.clone().unwrap());
    let finished = call(&h, &task, &session, "complete", "The work is done.").await;
    assert_eq!(finished["status"], "finished");
    killed(&h, &session).await;
    eventually(TIMEOUT, "the turn to be cancelled", || async {
        cancelled(&h)
    })
    .await;
    // A pass over the task while the agent still runs: its session reads
    // exited, and the worktree still waits on the process.
    h.notify(&task.id);
    h.flush_scheduler().await;
    tokio::time::sleep(QUIET).await;
    assert!(worktree.exists());
    std::fs::write(&release, "1").unwrap();
    eventually(TIMEOUT, "the worktree to be removed", || async {
        !worktree.exists()
    })
    .await;
}

/// A session whose turn already stopped is killed at once: the grace,
/// longer than the test waits, is not waited out.
#[tokio::test]
async fn an_agent_with_no_running_turn_is_killed_at_once() {
    let h = patient_harness().await;
    let task = stepped(&h).await;
    let develop = session_at(&h, &task, "develop").await;
    eventually(TIMEOUT, "the briefing turn to stop", || async {
        h.store
            .count_session_events(&develop.id, "stop")
            .await
            .unwrap()
            > 0
    })
    .await;
    let failed = call(&h, &task, &develop, "fail", "The input is missing.").await;
    assert_eq!(failed["status"], "failed");
    killed(&h, &develop).await;
}

/// A user's cancel of a task kills its agent mid-turn at once.
#[tokio::test]
async fn a_cancelled_task_kills_its_running_turn_at_once() {
    let h = patient_harness().await;
    let (task, session, _release) = held_in_its_turn(&h).await;
    let _: Value = h
        .json(
            post_json(&format!("/v1/tasks/{}/cancel", task.id), json!({})),
            StatusCode::OK,
        )
        .await;
    killed(&h, &session).await;
    eventually(TIMEOUT, "the turn to be cancelled", || async {
        cancelled(&h)
    })
    .await;
}

/// A user's cancel of a goal kills its task agent mid-turn at once.
#[tokio::test]
async fn a_cancelled_goal_kills_its_running_turn_at_once() {
    let h = patient_harness().await;
    let (task, session, _release) = held_in_its_turn(&h).await;
    let _: Value = h
        .json(
            post_json(
                &format!("/v1/goals/{}/cancel", task.goal_id.as_deref().unwrap()),
                json!({}),
            ),
            StatusCode::OK,
        )
        .await;
    killed(&h, &session).await;
    eventually(TIMEOUT, "the turn to be cancelled", || async {
        cancelled(&h)
    })
    .await;
}

/// A workflow whose `check` column runs in the session of `develop`, and
/// whose `land` column has an agent of its own (workflows). `check` repeats the
/// `coding` skill of `develop`, so its agent holds that skill once.
pub(crate) const SHARED_DOC: &str = "name: shared\nsteps:\n  - id: develop\n    title: Develop\n    description: Build it.\n    skills: [coding]\n    gate: committed\n  - id: check\n    title: Check\n    description: Check it.\n    skills: [coding, code-review]\n    session: develop\n    gate: merged\n  - id: land\n    title: Land\n    description: Land it.\n    skills: [merge]\n";

async fn shared_workflow(h: &Harness) {
    let _: Value = h
        .json(
            post_json(
                "/v1/workflows",
                json!({"name": "shared", "document": SHARED_DOC}),
            ),
            StatusCode::CREATED,
        )
        .await;
}

/// An active task on [`SHARED_DOC`], with agents on `develop` and `land`.
pub(crate) async fn shared_task(h: &Harness) -> Task {
    shared_workflow(h).await;
    let path = h.git_repo("shared-repo");
    let repo = h.repository(&path).await;
    let goal = h
        .store
        .create_goal(NewGoal {
            base_branch: None,
            title: "Run a shared column".into(),
            description: "Check the change in the session that built it.".into(),
            issue_url: None,
            repository_id: repo.id.clone(),
            pin: test_pin(),
            workflow: Some("shared".into()),
        })
        .await
        .unwrap();
    let agents = ["develop", "land"]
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
    if h.sched.is_some() {
        h.notify(&task.id);
    }
    task
}

/// A column with `session:` takes no agent: the create and update routes
/// refuse one and name the column. The agent of the named column holds its
/// own skills, then the shared column's, once each; explicit skills replace
/// its own column's alone. The column counts as staffed, so the active
/// goal takes the task.
#[tokio::test]
async fn a_column_with_a_session_takes_no_agent_and_its_skills_join_the_named_columns_agent() {
    let h = harness().await;
    shared_workflow(&h).await;
    let path = h.git_repo("shared-staffing");
    let repo = h.repository(&path).await;
    let goal: Value = h
        .json(
            post_json(
                "/v1/goals",
                json!({"title": "Ship it", "repository_id": repo.id,
                       "model": "stub:test-model", "workflow": "shared"}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let goal_id = goal["id"].as_str().unwrap();
    h.activate(&h.store.get_goal(goal_id).await.unwrap()).await;
    let tasks = format!("/v1/goals/{goal_id}/tasks");
    let staffing = |check: bool| {
        let mut agents = vec![
            json!({"step": "develop", "model": "stub:test-model"}),
            json!({"step": "land", "model": "stub:test-model"}),
        ];
        if check {
            agents.push(json!({"step": "check", "model": "stub:test-model"}));
        }
        agents
    };
    let refused = h
        .error(
            post_json(
                &tasks,
                json!({"title": "Do it", "host": "local", "agents": staffing(true)}),
            ),
            StatusCode::BAD_REQUEST,
        )
        .await;
    assert!(
        refused.error.message.contains("column check"),
        "{}",
        refused.error.message
    );

    let task: Value = h
        .json(
            post_json(
                &tasks,
                json!({"title": "Do it", "host": "local", "agents": staffing(false)}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let agents = task["agents"].as_array().unwrap();
    let steps: Vec<_> = agents.iter().map(|a| a["step"].as_str().unwrap()).collect();
    assert_eq!(steps, ["develop", "land"]);
    assert_eq!(agents[0]["skills"], json!(["coding", "code-review"]));
    assert_eq!(agents[1]["skills"], json!(["merge"]));

    let uri = format!("/v1/tasks/{}", task["id"].as_str().unwrap());
    let refused = h
        .error(
            crate::common::patch_json(&uri, json!({"agents": staffing(true)})),
            StatusCode::BAD_REQUEST,
        )
        .await;
    assert!(
        refused.error.message.contains("column check"),
        "{}",
        refused.error.message
    );
    let edited: Value = h
        .json(
            crate::common::patch_json(
                &uri,
                json!({"agents": [
                    {"step": "develop", "skills": ["research"], "model": "stub:test-model"},
                    {"step": "land", "model": "stub:test-model"},
                ]}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(
        edited["agents"][0]["skills"],
        json!(["research", "coding", "code-review"])
    );
}

/// The task enters the shared column in the session of the named column's
/// agent: no other session starts, the briefing names the column's skills,
/// that session's step calls work in both of its columns and its `merged`
/// gate holds, and each call from another column gets 403.
#[tokio::test]
async fn a_column_with_a_session_runs_in_the_session_of_the_named_columns_agent() {
    let h = harness().scheduler().await;
    let task = shared_task(&h).await;
    let develop = session_at(&h, &task, "develop").await;
    assert!(
        h.prompted(&develop).contains("\nSkills: coding\n"),
        "{}",
        h.prompted(&develop)
    );
    let worktree = std::path::Path::new(develop.worktree_path.as_deref().unwrap()).to_owned();
    sh(
        &worktree,
        "echo change > feature && git add feature && git -c user.name=Test -c user.email=test@test commit -qm 'feat: add the feature'",
    );
    assert_eq!(
        call(&h, &task, &develop, "complete", "The feature is committed.").await["step"],
        "check"
    );
    eventually(
        TIMEOUT,
        "the check briefing in the develop session",
        || async {
            h.prompted(&develop)
                .contains("\nSkills: coding, code-review\n")
        },
    )
    .await;
    assert!(h.prompted(&develop).contains("The feature is committed."));
    let sessions = h
        .store
        .list_sessions(SessionFilter {
            task_id: Some(task.id.clone()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(sessions.len(), 1, "{sessions:?}");
    let dto: SessionDto = h.get(&format!("/v1/sessions/{}", develop.id)).await;
    assert_eq!(dto.step.as_deref(), Some("develop"));

    // The `merged` gate of the shared column holds for its session.
    let refused = h
        .error(
            as_session(
                &format!("/v1/tasks/{}/step/complete", task.id),
                &develop.id,
                json!({"reason": "Checked."}),
            ),
            StatusCode::CONFLICT,
        )
        .await;
    assert_eq!(refused.error.code, "step_gate_failed");
    let repo = h.store.get_repository(&task.repo_id).await.unwrap();
    sh(
        std::path::Path::new(&repo.path),
        &format!("git merge --ff-only {}", task.branch),
    );
    let sha = sh(std::path::Path::new(&repo.path), "git rev-parse HEAD");
    let moved: Value = h
        .json(
            as_session(
                &format!("/v1/tasks/{}/step/complete", task.id),
                &develop.id,
                json!({"reason": "Checked and landed.", "merge_commit": sha.trim()}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(moved["step"], "land");

    let land = session_at(&h, &task, "land").await;
    assert_ne!(land.id, develop.id);
    h.error(
        as_session(
            &format!("/v1/tasks/{}/step/fail", task.id),
            &develop.id,
            json!({"reason": "Not my column."}),
        ),
        StatusCode::FORBIDDEN,
    )
    .await;
    // Back in the shared column, the land agent is the one refused.
    assert_eq!(
        call(&h, &task, &land, "fail", "Check it again.").await["step"],
        "check"
    );
    h.error(
        as_session(
            &format!("/v1/tasks/{}/step/fail", task.id),
            &land.id,
            json!({"reason": "Not my column."}),
        ),
        StatusCode::FORBIDDEN,
    )
    .await;
    eventually(TIMEOUT, "the return in the develop session", || async {
        h.prompted(&develop).contains("Check it again.")
    })
    .await;
    assert_eq!(
        call(&h, &task, &develop, "fail", "Rebuild it.").await["step"],
        "develop"
    );
}

/// A post to a column with `session:` reaches the session of the named
/// column's agent while the task is in that column.
#[tokio::test]
async fn a_post_to_a_column_with_a_session_reaches_the_shared_session() {
    let h = harness().scheduler().await;
    let (task, develop) = in_shared_column(&h).await;
    let goal = h
        .store
        .get_goal(task.goal_id.as_deref().unwrap())
        .await
        .unwrap();
    let orchestrator = h.orchestrator_session(&goal).await;
    let _: Value = h
        .json(
            as_session(
                &format!("/v1/tasks/{}/posts", task.id),
                &orchestrator.id,
                json!({"to": "check", "body": "Check the bound too."}),
            ),
            StatusCode::OK,
        )
        .await;
    eventually(TIMEOUT, "the post in the develop session", || async {
        h.prompted(&develop).contains("Check the bound too.")
    })
    .await;
}

/// The task of [`shared_task`] moved into its shared `check` column, with the
/// develop session briefed on it.
pub(crate) async fn in_shared_column(h: &Harness) -> (Task, AgentSession) {
    let task = shared_task(h).await;
    let develop = session_at(h, &task, "develop").await;
    let worktree = std::path::Path::new(develop.worktree_path.as_deref().unwrap()).to_owned();
    sh(
        &worktree,
        "echo change > feature && git add feature && git -c user.name=Test -c user.email=test@test commit -qm 'feat: add the feature'",
    );
    call(h, &task, &develop, "complete", "The feature is committed.").await;
    eventually(TIMEOUT, "the check briefing", || async {
        h.prompted(&develop)
            .contains("\nSkills: coding, code-review\n")
    })
    .await;
    (task, develop)
}

/// A model switch of the shared session, made in the shared column, moves
/// the pin of the named column's agent, briefs the new session on the shared
/// column, and the new session works both columns.
#[tokio::test]
async fn a_switch_of_the_shared_session_applies_in_each_of_its_columns() {
    let h = harness().second_agent().scheduler().await;
    let (task, develop) = in_shared_column(&h).await;
    eventually(TIMEOUT, "the check turn to end", || async {
        h.store.get_session(&develop.id).await.unwrap().status() == SessionStatus::Idle
    })
    .await;
    let switched: SessionDto = h
        .json(
            post_json(
                &format!("/v1/sessions/{}/switch", develop.id),
                json!({"model": "other:b"}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_ne!(switched.id, develop.id);
    assert_eq!(
        switched.task_agent_id.as_deref(),
        develop.task_agent_id.as_deref()
    );
    let first = h
        .launch_file(&switched.id)
        .and_then(|launch| launch.initial_prompt)
        .unwrap();
    assert!(
        first.starts_with("# Build the feature: Check (check)\n"),
        "{first}"
    );
    assert!(
        first.contains("Not a new request: continue \"Build the feature\" at Check."),
        "{first}"
    );
    let agent = h
        .store
        .get_task_agent(develop.task_agent_id.as_deref().unwrap())
        .await
        .unwrap();
    assert_eq!(agent.step, "develop");
    assert_eq!(agent.model, "other:b");
    let switched = h.store.get_session(&switched.id).await.unwrap();
    assert_eq!(
        call(&h, &task, &switched, "fail", "Rebuild it.").await["step"],
        "develop"
    );
    eventually(TIMEOUT, "the return in the switched session", || async {
        h.prompted(&switched).contains("Rebuild it.")
    })
    .await;
    assert_eq!(
        call(&h, &task, &switched, "complete", "Rebuilt.").await["step"],
        "check"
    );
}

/// A task of the shipped workflow with no goal, on `repo_id`.
async fn shipped_task(h: &Harness, repo_id: &str, skills: &[&str]) -> Value {
    let model = test_pin().model;
    h.json(
        post_json(
            "/v1/tasks",
            json!({
                "title": "Land it", "description": "Do the work.", "host": "local",
                "repo_id": repo_id, "workflow": "develop-review-land",
                "agents": [
                    {"step": "develop", "model": model, "skills": skills},
                    {"step": "review", "model": model},
                ],
            }),
        ),
        StatusCode::CREATED,
    )
    .await
}

async fn set_landing(h: &Harness, repo_id: &str, landing: &str) {
    let _: Value = h
        .json(
            crate::common::put_json(
                &format!("/v1/repositories/{repo_id}"),
                json!({"landing": landing}),
            ),
            StatusCode::OK,
        )
        .await;
}

/// The landing of a task is what its repository names at the creation. No
/// later change of the repository, edit or retry changes it
/// (goal-and-task-lifecycle, "Landing of a task").
#[tokio::test]
async fn a_task_keeps_the_landing_of_its_creation() {
    let h = harness().await;
    let repo = h.repository(&h.at("repo")).await;
    set_landing(&h, &repo.id, "pr").await;
    let task = shipped_task(&h, &repo.id, &[]).await;
    let id = task["id"].as_str().unwrap();
    assert_eq!(task["landing"], "pr");

    set_landing(&h, &repo.id, "merge").await;
    let uri = format!("/v1/tasks/{id}");
    let edited: Value = h
        .json(
            crate::common::patch_json(&uri, json!({"title": "Land it well"})),
            StatusCode::OK,
        )
        .await;
    assert_eq!(edited["landing"], "pr");
    for (status, actor) in [
        (TaskStatus::InProgress, Actor::Daemon),
        (TaskStatus::Failed, Actor::Daemon),
    ] {
        h.store
            .transition_task(id, status, actor, None, None)
            .await
            .unwrap();
    }
    let retried: Value = h
        .json(
            post_json(&format!("{uri}/retry"), json!({})),
            StatusCode::OK,
        )
        .await;
    assert_eq!(retried["landing"], "pr");

    // A task that is created now takes the new landing, and each row of the
    // list has its own.
    let later = shipped_task(&h, &repo.id, &[]).await;
    assert_eq!(later["landing"], "merge");
    let page: Value = h.get("/v1/tasks").await;
    let landing_of = |id: &Value| {
        let rows = page["tasks"].as_array().unwrap();
        rows.iter().find(|row| row["id"] == *id).unwrap()["landing"].clone()
    };
    assert_eq!(landing_of(&task["id"]), "pr");
    assert_eq!(landing_of(&later["id"]), "merge");

    // No request of a task names a landing.
    let doc: Value = h.get("/api-docs/openapi.json").await;
    for request in [
        "CreateTaskRequest",
        "CreateStandaloneTaskRequest",
        "UpdateTaskRequest",
    ] {
        let fields = &doc["components"]["schemas"][request]["properties"];
        assert!(fields.is_object(), "{request}");
        assert!(fields.get("landing").is_none(), "{request}: {fields}");
    }
}

/// The agent of a landing step holds the skill of the landing after the skills
/// of its steps, and not a second time where it has it (workflows, "Skill of a
/// landing step").
#[tokio::test]
async fn the_landing_adds_its_skill_one_time() {
    let h = harness().await;
    let repo = h.repository(&h.at("repo")).await;
    for (landing, skill) in [("merge", "merge"), ("pr", "pr-babysit")] {
        set_landing(&h, &repo.id, landing).await;
        let task = shipped_task(&h, &repo.id, &[]).await;
        assert_eq!(task["agents"][0]["skills"], json!(["coding", skill]));
        assert_eq!(task["agents"][1]["skills"], json!(["code-review"]));
        let named = shipped_task(&h, &repo.id, &[skill, "coding"]).await;
        assert_eq!(named["agents"][0]["skills"], json!([skill, "coding"]));
    }
}

/// A task with one commit in its worktree, on the `land` step of the shipped
/// workflow, and the session of its develop agent.
async fn on_the_landing_step(h: &Harness) -> (Task, AgentSession, PathBuf) {
    let path = h.git_repo("repo");
    let cast = h.active_cast().await;
    let worktree = h.at("land-worktree");
    h.launcher
        .git
        .add_worktree(&path, &worktree, &cast.task.branch, "main")
        .await
        .unwrap();
    h.store
        .set_task_worktree(&cast.task.id, Some(worktree.to_str().unwrap()))
        .await
        .unwrap();
    sh(
        &worktree,
        "echo change > feature && git add feature && git -c user.name=Test -c user.email=test@test commit -qm 'feat: add the feature'",
    );
    h.advance_to(&cast.task, "land").await;
    let session = h.agent_session(&cast, "land").await;
    (cast.task, session, path)
}

fn landed(task: &Task, session: &AgentSession, sha: &str) -> axum::http::Request<axum::body::Body> {
    as_session(
        &format!("/v1/tasks/{}/step/complete", task.id),
        &session.id,
        json!({"reason": "The change is on the base.", "merge_commit": sha}),
    )
}

/// A task whose landing is a squash merge passes its `landed` gate only with a
/// commit that is on its base (workflows, "The landed gate").
#[tokio::test]
async fn the_landed_gate_reads_the_base_of_a_merge_landing() {
    let h = harness().await;
    let (task, session, path) = on_the_landing_step(&h).await;
    assert_eq!(task.landing(), Landing::Merge);
    let sha = sh(&path, &format!("git rev-parse {}", task.branch));

    let refused = h
        .error(landed(&task, &session, &sha), StatusCode::CONFLICT)
        .await;
    assert_eq!(refused.error.code, "step_gate_failed");
    let held = h.store.get_task(&task.id).await.unwrap();
    assert_eq!(held.step.as_deref(), Some("land"));

    sh(&path, &format!("git merge -q --ff-only {}", task.branch));
    let finished: Value = h.json(landed(&task, &session, &sha), StatusCode::OK).await;
    assert_eq!(finished["status"], "finished");
    assert_eq!(finished["merge_commit"], sha.as_str());
}

/// A change of the user in the primary checkout blocks the fast-forward: the
/// gate refuses, so the task stays with its landing agent, and the change is as
/// it was. The same fast-forward and the same commit pass after the path is
/// clear (workflows, "Blocked fast-forward of a landing").
#[tokio::test]
async fn a_blocked_fast_forward_gives_the_work_back() {
    let h = harness().await;
    let (task, session, path) = on_the_landing_step(&h).await;
    let sha = sh(&path, &format!("git rev-parse {}", task.branch));
    let base = sh(&path, "git rev-parse main");
    std::fs::write(path.join("feature"), "mine").unwrap();

    let forward = format!("git merge -q --ff-only {}", task.branch);
    assert_eq!(
        sh(&path, &format!("{forward} 2> /dev/null || echo blocked")),
        "blocked"
    );
    let refused = h
        .error(landed(&task, &session, &sha), StatusCode::CONFLICT)
        .await;
    assert_eq!(refused.error.code, "step_gate_failed");
    let held = h.store.get_task(&task.id).await.unwrap();
    assert_eq!(held.status(), TaskStatus::InProgress);
    assert_eq!(held.step.as_deref(), Some("land"));
    assert_eq!(
        std::fs::read_to_string(path.join("feature")).unwrap(),
        "mine"
    );
    assert_eq!(sh(&path, "git rev-parse main"), base);

    std::fs::remove_file(path.join("feature")).unwrap();
    sh(&path, &forward);
    let finished: Value = h.json(landed(&task, &session, &sha), StatusCode::OK).await;
    assert_eq!(finished["status"], "finished");
    assert_eq!(sh(&path, "git rev-list --count main"), {
        let before: u32 = sh(&path, &format!("git rev-list --count {base}"))
            .parse()
            .unwrap();
        (before + 1).to_string()
    });
}

/// A workflow with an include between two steps, and the create of a task on
/// it with an agent on each of its steps.
const SHIP: &str = "name: ship
steps:
  - id: prepare
    title: Prepare
  - include: develop-review-land
  - id: close
    title: Close
";

async fn save_workflow(h: &Harness, name: &str, document: &str) {
    let _: Value = h
        .json(
            post_json("/v1/workflows", json!({"name": name, "document": document})),
            StatusCode::CREATED,
        )
        .await;
}

fn create_on(
    repo_id: &str,
    workflow: &str,
    steps: &[&str],
) -> axum::http::Request<axum::body::Body> {
    let agents: Vec<Value> = steps
        .iter()
        .map(|step| json!({"step": step, "model": "stub:test-model"}))
        .collect();
    post_json(
        "/v1/tasks",
        json!({"title": "Ship it", "repo_id": repo_id, "host": "local",
               "workflow": workflow, "agents": agents}),
    )
}

async fn steps_of(h: &Harness, id: &str) -> Vec<(String, Option<String>)> {
    let task: ariadne_api::tasks::TaskDto = h.get(&format!("/v1/tasks/{id}")).await;
    task.steps
        .into_iter()
        .map(|step| (step.id, step.session))
        .collect()
}

fn walked(steps: &[(&str, Option<&str>)]) -> Vec<(String, Option<String>)> {
    steps
        .iter()
        .map(|(id, session)| (id.to_string(), session.map(str::to_string)))
        .collect()
}

/// A task saves the steps of each include of its workflow as its own, and
/// walks them (workflows, "Expansion of an include").
#[tokio::test]
async fn an_include_is_copied_at_the_create() {
    let h = harness().scheduler().await;
    let repo = h.repository(&h.git_repo("ship-repo")).await;
    save_workflow(&h, "ship", SHIP).await;
    let on_ship = ["prepare", "develop", "review", "close"];
    let made: ariadne_api::tasks::TaskDto = h
        .json(create_on(&repo.id, "ship", &on_ship), StatusCode::CREATED)
        .await;
    assert_eq!(
        steps_of(&h, &made.id).await,
        walked(&[
            ("prepare", None),
            ("develop", None),
            ("review", None),
            ("land", Some("develop")),
            ("close", None),
        ])
    );
    let task = h.store.get_task(&made.id).await.unwrap();
    let prepare = session_at(&h, &task, "prepare").await;
    h.complete_step(&task, &prepare, "Prepared.").await;
    let develop = session_at(&h, &task, "develop").await;
    assert!(h.prompted(&develop).contains("Prepared."));
    // The failure target of an included step is the step above the include.
    h.fail_step(&task, &develop, "Prepare the limit too.").await;
    let back = h.store.get_task(&made.id).await.unwrap();
    assert_eq!(back.step.as_deref(), Some("prepare"));

    // An include in an included workflow, and one in a subflow.
    save_workflow(
        &h,
        "outer",
        "name: outer\nsteps:\n  - include: ship\n  - id: plan\n    subflow:\n      - include: develop-review-land\n",
    )
    .await;
    let on_outer = ["prepare", "develop", "review", "close", "plan"];
    let made: ariadne_api::tasks::TaskDto = h
        .json(create_on(&repo.id, "outer", &on_outer), StatusCode::CREATED)
        .await;
    let ids: Vec<String> = made.steps.iter().map(|step| step.id.clone()).collect();
    assert_eq!(
        ids,
        ["prepare", "develop", "review", "land", "close", "plan"]
    );
    let subflow: Vec<Value> = made.steps[5]
        .subflow
        .iter()
        .flatten()
        .map(|entry| serde_json::to_value(entry).unwrap()["id"].clone())
        .collect();
    assert_eq!(subflow, ["develop", "review", "land"]);

    // A stored document that a later release made wrong: the create names the
    // workflow and the include, and makes no task.
    let shipped = h
        .store
        .get_workflow("develop-review-land")
        .await
        .unwrap()
        .document_text()
        .to_string();
    h.stored_document(
        "develop-review-land",
        &format!("{shipped}\n  - id: prepare\n    title: Prepare\n"),
    )
    .await;
    let refused = h
        .error(
            create_on(&repo.id, "ship", &on_ship),
            StatusCode::BAD_REQUEST,
        )
        .await;
    for part in ["workflow ship", "develop-review-land", "prepare"] {
        assert!(refused.error.message.contains(part), "{refused:?}");
    }
    let steps = ["develop", "review", "prepare"];
    let _: Value = h
        .json(
            create_on(&repo.id, "develop-review-land", &steps),
            StatusCode::CREATED,
        )
        .await;
    h.stored_document("ship", "name: ship\nsteps:\n  - include: gone\n")
        .await;
    let refused = h
        .error(create_on(&repo.id, "ship", &[]), StatusCode::BAD_REQUEST)
        .await;
    for part in ["workflow ship", "gone"] {
        assert!(refused.error.message.contains(part), "{refused:?}");
    }
}

#[tokio::test]
async fn a_later_edit_of_an_include_changes_no_task() {
    let h = harness().await;
    let repo = h.repository(&h.git_repo("ship-repo")).await;
    save_workflow(
        &h,
        "finish",
        "name: finish\nsteps:\n  - id: land\n    title: Land\n",
    )
    .await;
    save_workflow(
        &h,
        "ship",
        "name: ship\nsteps:\n  - id: build\n    title: Build\n  - include: finish\n",
    )
    .await;
    let made: ariadne_api::tasks::TaskDto = h
        .json(
            create_on(&repo.id, "ship", &["build", "land"]),
            StatusCode::CREATED,
        )
        .await;
    let _: Value = h
        .json(
            crate::common::put_json(
                "/v1/workflows/finish",
                json!({"document": "name: finish\nsteps:\n  - id: close\n    title: Close\n"}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(
        steps_of(&h, &made.id).await,
        walked(&[("build", None), ("land", None)])
    );
    let later: ariadne_api::tasks::TaskDto = h
        .json(
            create_on(&repo.id, "ship", &["build", "close"]),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(
        steps_of(&h, &later.id).await,
        walked(&[("build", None), ("close", None)])
    );
}
