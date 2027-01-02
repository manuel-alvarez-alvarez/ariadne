//! The request column opens, keeps, and ends a stepped task's request.

use std::path::PathBuf;
use std::time::Duration;

use ariadne_core::{GoalStatus, SessionStatus, TaskStatus};
use ariadne_daemon::forge::poll::Mode;
use ariadne_store::{
    AgentSession, NewGoal, NewTask, NewTaskAgent, NewWorkflow, SessionFilter, Task,
};
use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::common::forge::{StubForgeCli, answer, check_states, opened_pull, stub_forge_cli};
use crate::common::{
    Harness, RUNS_OUT, TIMEOUT, as_session, eventually, harness, post_json, sh, staffed, test_pin,
    with_forge,
};

const URL: &str = "https://github.com/acme/widgets/pull/1";
const HOST: &str = "github.com";

pub(super) fn script(state: &str, head: &str, comments: &[Value], failed: &[Value]) -> Value {
    script_rollup(state, head, comments, failed, None)
}

/// `script`, with `rollup` as the combined check state of the head, GitHub's
/// own enum, when given.
fn script_rollup(
    state: &str,
    head: &str,
    comments: &[Value],
    failed: &[Value],
    rollup: Option<&str>,
) -> Value {
    let mut pull = opened_pull(URL, head);
    pull["state"] = json!(state);
    if !comments.is_empty() {
        pull["updatedAt"] = json!("2026-10-02T00:00:00Z");
    }
    // `checks` reads `failure` while `failed` names a check, and stays
    // `none` — never a guessed `success` — where it names none, matching
    // what an empty `statusCheckRollup` always read before (pull-requests):
    // GitHub's own combined enum, read apart from `pull` through its own
    // `check_states` answer below.
    let pairs: Vec<(i64, &str)> = if let Some(state) = rollup {
        vec![(1, state)]
    } else if failed.is_empty() {
        vec![]
    } else {
        vec![(1, "FAILURE")]
    };
    let threads = json!({"data": {"repository": {"pullRequest": {"reviewThreads": {"nodes": [
        {"id": "T1", "isResolved": false, "comments": {"nodes": [{"databaseId": 101}]}}
    ]}}}}});
    json!([
        answer(&["auth", "status"], 0, ""),
        answer(&["api", "user"], 0, "me"),
        check_states(HOST, &pairs),
        answer(&["pr", "create"], 0, URL),
        answer(&["pr", "list"], 0, "[]"),
        answer(&["pr", "view"], 0, &pull.to_string()),
        answer(
            &["api", "repos/acme/widgets/pulls/1/comments/101/replies"],
            0,
            r#"{"id":201}"#
        ),
        answer(
            &["api", "repos/acme/widgets/pulls/1/comments"],
            0,
            &json!(comments).to_string()
        ),
        answer(&["api", "repos/acme/widgets/issues/1/comments"], 0, "[]"),
        answer(&["api", "repos/acme/widgets/pulls/1/reviews"], 0, "[]"),
        answer(
            &["api", "repos/acme/widgets/pulls/1"],
            0,
            r#"{"node_id":"PR_1"}"#
        ),
        answer(&["api", "graphql"], 0, &threads.to_string()),
        answer(
            &["api", "repos/acme/widgets/commits/abc/check-runs"],
            0,
            &json!({"check_runs": failed}).to_string()
        ),
        answer(
            &["api", "repos/acme/widgets/compare/main...abc"],
            0,
            r#"{"behind_by":0}"#
        ),
    ])
}

struct RequestColumn {
    h: Harness,
    forge: StubForgeCli,
    task: Task,
    agent: AgentSession,
    id: String,
    path: PathBuf,
    remote: PathBuf,
    release: Option<PathBuf>,
}

async fn session_at(h: &Harness, task: &Task, step: &str) -> AgentSession {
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

async fn request_column(hold_news: bool, deploy_after: bool) -> RequestColumn {
    request_column_with_full_reconcile(hold_news, deploy_after, RUNS_OUT / 10).await
}

/// The same request-column fixture with no periodic scheduler pass during
/// the test. A completion wake must do the cleanup this variant observes.
async fn request_column_without_periodic_reconcile(
    hold_news: bool,
    deploy_after: bool,
) -> RequestColumn {
    request_column_with_full_reconcile(
        hold_news,
        deploy_after,
        ariadne_daemon::timeouts::Timeouts::default().full_reconcile * 1_000,
    )
    .await
}

async fn request_column_with_full_reconcile(
    hold_news: bool,
    deploy_after: bool,
    full_reconcile: Duration,
) -> RequestColumn {
    let forge = stub_forge_cli(script("OPEN", "unused", &[], &[]));
    // Speed up turn cancellation and scheduler coalescing in this fixture.
    let h = harness()
        .scheduler()
        .forge_cli(&forge)
        .timeouts(ariadne_daemon::timeouts::Timeouts {
            cancel_grace: RUNS_OUT / 20,
            turn_end_grace: RUNS_OUT / 20,
            session_wake: RUNS_OUT / 10,
            full_reconcile,
            forge_wake_debounce: Duration::from_millis(1),
            ..ariadne_daemon::timeouts::Timeouts::default()
        })
        .await;
    let path = h.git_repo("widgets");
    let repo = h.repository(&path).await;
    with_forge(&h, &repo).await;
    h.land_by_request(&repo.id).await;
    sh(&path, "git push -q origin main");
    let workflow = if deploy_after {
        h.store.create_workflow(NewWorkflow {
            name: "pr-then-deploy".into(),
            document: "name: pr-then-deploy\nsteps:\n  - id: develop\n    title: Develop\n    gate: committed\n  - id: review\n    title: Review\n  - id: pr\n    title: Pull request\n    skills: [pr-babysit]\n    gate: request-merged\n  - id: deploy\n    title: Deploy\n".into(),
        }).await.unwrap();
        "pr-then-deploy"
    } else {
        "develop-review-land"
    };
    let goal = h
        .store
        .create_goal(NewGoal {
            base_branch: None,
            title: "Ship widgets".into(),
            description: "Build and open a request.".into(),
            issue_url: None,
            repository_id: repo.id.clone(),
            pin: test_pin(),
            workflow: Some(workflow.into()),
        })
        .await
        .unwrap();
    let steps: &[&str] = if deploy_after {
        &["develop", "review", "pr", "deploy"]
    } else {
        &["develop", "review"]
    };
    let agents = steps
        .iter()
        .copied()
        .map(|step| NewTaskAgent::new(step, Vec::<String>::new(), test_pin()))
        .collect();
    let task = h
        .store
        .create_task(NewTask {
            goal_id: goal.id.clone(),
            repo_id: repo.id.clone(),
            title: "Build widgets".into(),
            description: "Commit the widget change.".into(),
            agents,
            depends_on: vec![],
        })
        .await
        .unwrap();
    h.store
        .set_goal_status(&goal.id, GoalStatus::Active)
        .await
        .unwrap();
    // A script is read when its process starts, so the held prompt is set
    // before the agents launch. Without a column of its own, the request
    // column runs in the develop session: its briefing is the second prompt
    // and the news is the third.
    let release = hold_news.then(|| h.at("release-merge-news"));
    if let Some(release) = &release {
        let mut held = crate::common::acp::script();
        let first = held["prompts"][0].clone();
        let hold = json!({"wait_for": release.display().to_string(),
            "updates": [], "stop_reason": "end_turn"});
        held["prompts"] = if deploy_after {
            json!([first, hold])
        } else {
            json!([first.clone(), first, hold])
        };
        h.agent.reprogram(held);
    }
    h.notify(&task.id);
    let develop = session_at(&h, &task, "develop").await;
    let worktree = std::path::Path::new(develop.worktree_path.as_deref().unwrap());
    sh(
        worktree,
        "echo change > widget && git add widget && git -c user.name=Test -c user.email=test@test commit -qm 'feat: add widgets'",
    );
    let step = |session: &AgentSession, reason: &str| {
        as_session(
            &format!("/v1/tasks/{}/step/complete", task.id),
            &session.id,
            json!({"reason": reason}),
        )
    };
    let _: Value = h
        .json(step(&develop, "The change is committed."), StatusCode::OK)
        .await;
    let review = session_at(&h, &task, "review").await;
    let _: Value = h
        .json(step(&review, "The change passes review."), StatusCode::OK)
        .await;
    let agent = session_at(&h, &task, if deploy_after { "pr" } else { "land" }).await;
    let remote = h.at("remote.git");
    sh(worktree, "git push -q origin HEAD");
    forge.reprogram(script("OPEN", &task.branch, &[], &[]));
    let open = || {
        as_session(
            &format!("/v1/tasks/{}/pull-request", task.id),
            &agent.id,
            json!({"title":"feat: add widgets", "body":"## Summary\nAdd widgets."}),
        )
    };
    let opened: Value = h.json(open(), StatusCode::OK).await;
    assert_eq!(opened["pr_url"], URL);
    let again: Value = h.json(open(), StatusCode::OK).await;
    assert_eq!(again["pr_url"], URL);
    let id = h
        .store
        .pull_request_of_task(&task.id)
        .await
        .unwrap()
        .unwrap()
        .id;
    h.state.forge_poll.set_mode(&repo.id, Mode::WakeOnly);
    eventually(TIMEOUT, "the request agent to become idle", async || {
        h.session_status(&agent).await == SessionStatus::Idle
    })
    .await;
    // The repository's own automatic fetch, started the moment it was
    // created, must be fully over before any caller of this fixture
    // reprograms the stub: opening the request wakes no fetch of its own,
    // so this first round is the only one that can still be straggling.
    eventually(TIMEOUT, "the first fetch to end", async || {
        forge.fetches() >= 1
    })
    .await;
    RequestColumn {
        h,
        forge,
        task,
        agent,
        id,
        path,
        remote,
        release,
    }
}

fn merge_request(request: &RequestColumn) -> String {
    let clone = request.h.at("forge-clone");
    sh(
        &request.h.at(""),
        &format!(
            "git clone -q '{}' '{}'",
            request.remote.display(),
            clone.display()
        ),
    );
    sh(
        &clone,
        &format!(
            "git checkout -q main && git -c user.name=Test -c user.email=test@test merge -q --no-ff origin/{} -m merged && git push -q origin HEAD:main",
            request.task.branch
        ),
    );
    sh(&clone, "git rev-parse HEAD")
}

/// A task whose landing is a request refuses its `landed` gate while the
/// request is open, and passes it once a fresh forge read says that the
/// request merged (workflows, "The landed gate").
#[tokio::test]
async fn the_landed_gate_waits_for_the_merged_request() {
    let request = request_column_without_periodic_reconcile(false, false).await;
    let (h, task) = (&request.h, &request.task);
    let steps = h.store.task_steps(task).await.unwrap();
    assert_eq!(steps[2].gates, r#"["landed"]"#);
    let complete = || {
        as_session(
            &format!("/v1/tasks/{}/step/complete", task.id),
            &request.agent.id,
            json!({"reason":"The request merged."}),
        )
    };
    let refused = h.error(complete(), StatusCode::CONFLICT).await;
    assert_eq!(refused.error.code, "step_gate_failed");
    let open = h.store.get_task(&task.id).await.unwrap();
    assert_eq!(open.status(), TaskStatus::InProgress);
    assert_eq!(open.step.as_deref(), Some("land"));

    let merge = merge_request(&request);
    let mut merged = script("MERGED", &task.branch, &[], &[]);
    for entry in merged.as_array_mut().unwrap() {
        if entry["args"] == json!(["pr", "view"]) {
            let mut pull = opened_pull(URL, &task.branch);
            pull["state"] = json!("MERGED");
            pull["mergeCommit"] = json!({"oid": merge});
            entry["stdout"] = json!(pull.to_string());
        }
    }
    request.forge.reprogram(merged);
    let finished: Value = h.json(complete(), StatusCode::OK).await;
    assert_eq!(finished["status"], "finished");
    assert_eq!(finished["landing"], "pr");
}

/// The develop session keeps the request of a landing step: it opens it one
/// time, gets its news once and answers it, until it merges (workflows,
/// "Request kept by the develop session").
#[tokio::test]
async fn a_landing_step_keeps_its_request() {
    let request = request_column_without_periodic_reconcile(false, false).await;
    let RequestColumn {
        h,
        forge,
        task,
        agent,
        id,
        path,
        ..
    } = &request;
    let develop = session_at(h, task, "develop").await;
    assert_eq!(agent.id, develop.id);
    let kept = h.store.get_task(&task.id).await.unwrap();
    assert_eq!(kept.step.as_deref(), Some("land"));
    let create = forge
        .invocations()
        .into_iter()
        .filter(|call| call.args.starts_with(&["pr".into(), "create".into()]))
        .collect::<Vec<_>>();
    assert_eq!(create.len(), 1);
    assert_eq!(
        create[0].args,
        [
            "pr",
            "create",
            "--repo",
            "github.com/acme/widgets",
            "--head",
            &task.branch,
            "--base",
            "main",
            "--title",
            "feat: add widgets",
            "--body",
            "## Summary\nAdd widgets.",
            // Every task request opens as a draft (pull-requests, "Draft
            // request of a task").
            "--draft"
        ]
    );
    let dto: Value = h.get(&format!("/v1/pull-requests/{id}")).await;
    assert_eq!(dto["session_id"], agent.id);
    let before = h.prompts_to(agent).len();
    h.backdate(
        &["last_activity_at", "launched_at"],
        agent,
        ariadne_daemon::scheduler::QUIET_NUDGE_SECS + 5,
    )
    .await;
    h.sched
        .as_ref()
        .unwrap()
        .send(ariadne_daemon::scheduler::SchedEvent::TaskChanged(
            task.id.clone(),
        ))
        .unwrap();
    h.flush_scheduler().await;
    assert_eq!(
        h.prompts_to(agent).len(),
        before,
        "an idle request agent waits on the forge"
    );
    let comment = json!({"id":101, "user":{"login":"alice", "type":"User"}, "body":"Please rename it.",
        "path":"widget", "line":1, "created_at":"2026-10-02T00:00:00Z"});
    let failed = json!({"name":"lint", "html_url":"https://ci.example/1", "conclusion":"failure", "status":"completed"});
    forge.reprogram(script(
        "OPEN",
        &task.branch,
        std::slice::from_ref(&comment),
        std::slice::from_ref(&failed),
    ));
    let before_first_wake = forge.fetches();
    h.state.forge_poll.wake(&task.repo_id);
    eventually(
        TIMEOUT,
        "the comment and failed check to reach the agent",
        async || {
            h.prompts_to(agent).iter().skip(before).any(|p| {
                p.contains("rc-101")
                    && p.contains(
                        "Failed checks: <<<untrusted>>>lint<<<end untrusted>>> (<<<untrusted>>>failure<<<end untrusted>>>)",
                    )
            })
        },
    )
    .await;
    // The news above lands mid-round, well before the round's own trailing
    // calls do: wait for the round itself to finish before taking the
    // baseline for the second wake below, or that baseline could still be
    // mid-round too, letting this round's own completion, not the second
    // wake's, satisfy the wait after it.
    eventually(TIMEOUT, "the first wake's fetch to finish", async || {
        forge.fetches() > before_first_wake
    })
    .await;
    let told = h.prompts_to(agent).len();
    let before_second_wake = forge.fetches();
    h.state.forge_poll.wake(&task.repo_id);
    h.flush_scheduler().await;
    assert_eq!(h.prompts_to(agent).len(), told);
    // Prove this wake's own round, concurrent detail reads included, is
    // over before its script changes under a later reprogram below.
    eventually(TIMEOUT, "the second wake's fetch to finish", async || {
        forge.fetches() > before_second_wake
    })
    .await;
    let before_reply = forge.fetches();
    let reply: Value = h
        .json(
            as_session(
                &format!("/v1/pull-requests/{id}/comments/rc-101/reply"),
                &agent.id,
                json!({"body":"Renamed it."}),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(reply["author_login"], "me");
    assert!(forge.invocations().iter().any(|call| {
        call.args
            .iter()
            .any(|arg| arg.ends_with("/comments/101/replies"))
    }));
    // The reply itself wakes a round of its own too
    // (`http::pull_requests`'s comment-reply handler): wait for it to
    // finish before the script changes for the merge below.
    eventually(TIMEOUT, "the reply's own fetch to finish", async || {
        forge.fetches() > before_reply
    })
    .await;
    let complete = || {
        as_session(
            &format!("/v1/tasks/{}/step/complete", task.id),
            &agent.id,
            json!({"reason":"The request merged."}),
        )
    };
    let refused = h.error(complete(), StatusCode::CONFLICT).await;
    assert_eq!(refused.error.code, "step_gate_failed");
    assert_eq!(h.status(&task.id).await, TaskStatus::InProgress);
    let merge = merge_request(&request);
    let mut merged = script("MERGED", &task.branch, &[comment], &[failed]);
    for entry in merged.as_array_mut().unwrap() {
        if entry["args"] == json!(["pr", "view"]) {
            let mut pull = opened_pull(URL, &task.branch);
            pull["state"] = json!("MERGED");
            pull["mergeCommit"] = json!({"oid": merge});
            entry["stdout"] = json!(pull.to_string());
        }
    }
    forge.reprogram(merged);
    let finished: Value = h.json(complete(), StatusCode::OK).await;
    assert_eq!(finished["status"], "finished");
    // This flush waits for the completion's TaskChanged wake; its fixture's
    // next periodic pass is far away. The cleanup therefore comes from the
    // task's own immediate request reconciliation, not the fallback tick.
    h.flush_scheduler().await;
    assert!(h.store.get_pull_request(id).await.is_err());
    // The worktree and the branch go once the agent's process is reaped,
    // which the flush does not wait for (workflows, "Kill after the turn").
    let worktree = std::path::Path::new(agent.worktree_path.as_deref().unwrap());
    eventually(
        TIMEOUT,
        "the worktree and the branch to be removed",
        || async {
            !worktree.exists() && sh(path, &format!("git branch --list {}", task.branch)).is_empty()
        },
    )
    .await;
    for session in h
        .store
        .list_sessions(SessionFilter {
            task_id: Some(task.id.clone()),
            ..Default::default()
        })
        .await
        .unwrap()
    {
        assert!(!h.launcher.acp.is_running(&session.id));
    }
}

#[tokio::test]
async fn a_close_is_told_to_the_pr_agent_and_finishes_nothing() {
    let request = request_column(false, false).await;
    request
        .forge
        .reprogram(script("CLOSED", &request.task.branch, &[], &[]));
    request.h.state.forge_poll.wake(&request.task.repo_id);
    eventually(TIMEOUT, "the close to reach the agent", async || {
        request
            .h
            .prompts_to(&request.agent)
            .iter()
            .any(|p| p.contains("The request is now <<<untrusted>>>closed<<<end untrusted>>>."))
    })
    .await;
    request.h.flush_scheduler().await;
    assert_eq!(
        request.h.status(&request.task.id).await,
        TaskStatus::InProgress
    );
}

#[tokio::test]
async fn a_quiet_pr_agent_is_finished_after_the_merge() {
    let request = request_column(true, false).await;
    let release = request.release.as_ref().unwrap();
    let merge = merge_request(&request);
    let mut merged = script("MERGED", &request.task.branch, &[], &[]);
    for entry in merged.as_array_mut().unwrap() {
        if entry["args"] == json!(["pr", "view"]) {
            let mut pull = opened_pull(URL, &request.task.branch);
            pull["state"] = json!("MERGED");
            pull["mergeCommit"] = json!({"oid": merge});
            entry["stdout"] = json!(pull.to_string());
        }
    }
    request.forge.reprogram(merged);
    request.h.state.forge_poll.wake(&request.task.repo_id);
    eventually(TIMEOUT, "the merge to reach the agent", async || {
        release.with_extension("reached").exists()
            && request
                .h
                .prompts_to(&request.agent)
                .iter()
                .any(|p| p.contains("The request is now <<<untrusted>>>merged<<<end untrusted>>>."))
    })
    .await;
    assert_eq!(
        request.h.status(&request.task.id).await,
        TaskStatus::InProgress
    );
    let database =
        sqlx::SqlitePool::connect(&format!("sqlite://{}", request.h.at("test.db").display()))
            .await
            .unwrap();
    let earlier = (chrono::Utc::now()
        - chrono::Duration::seconds(ariadne_daemon::scheduler::QUIET_NUDGE_SECS + 5))
    .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    sqlx::query("UPDATE pull_requests SET news_told_at = ? WHERE id = ?")
        .bind(earlier)
        .bind(&request.id)
        .execute(&database)
        .await
        .unwrap();
    database.close().await;
    request
        .h
        .sched
        .as_ref()
        .unwrap()
        .send(ariadne_daemon::scheduler::SchedEvent::PullRequestChanged(
            request.id.clone(),
        ))
        .unwrap();
    eventually(
        TIMEOUT,
        "the daemon to finish the merged task",
        async || {
            request.h.flush_scheduler().await;
            request.h.status(&request.task.id).await == TaskStatus::Finished
        },
    )
    .await;
    assert_eq!(
        request
            .h
            .store
            .get_task(&request.task.id)
            .await
            .unwrap()
            .merge_commit
            .as_deref(),
        Some(merge.as_str())
    );
}

#[tokio::test]
async fn a_quiet_pr_agent_advances_to_the_column_after_the_merge() {
    let request = request_column(true, true).await;
    let release = request.release.as_ref().unwrap();
    let merge = merge_request(&request);
    let mut merged = script("MERGED", &request.task.branch, &[], &[]);
    for entry in merged.as_array_mut().unwrap() {
        if entry["args"] == json!(["pr", "view"]) {
            let mut pull = opened_pull(URL, &request.task.branch);
            pull["state"] = json!("MERGED");
            pull["mergeCommit"] = json!({"oid": merge});
            entry["stdout"] = json!(pull.to_string());
        }
    }
    request.forge.reprogram(merged);
    request.h.state.forge_poll.wake(&request.task.repo_id);
    eventually(
        TIMEOUT,
        "the merge news to reach the request agent",
        async || {
            release.with_extension("reached").exists()
                && request.h.prompts_to(&request.agent).iter().any(|prompt| {
                    prompt.contains("The request is now <<<untrusted>>>merged<<<end untrusted>>>.")
                })
        },
    )
    .await;
    let database =
        sqlx::SqlitePool::connect(&format!("sqlite://{}", request.h.at("test.db").display()))
            .await
            .unwrap();
    let earlier = (chrono::Utc::now()
        - chrono::Duration::seconds(ariadne_daemon::scheduler::QUIET_NUDGE_SECS + 5))
    .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    sqlx::query("UPDATE pull_requests SET news_told_at = ? WHERE id = ?")
        .bind(earlier)
        .bind(&request.id)
        .execute(&database)
        .await
        .unwrap();
    database.close().await;
    request
        .h
        .sched
        .as_ref()
        .unwrap()
        .send(ariadne_daemon::scheduler::SchedEvent::PullRequestChanged(
            request.id.clone(),
        ))
        .unwrap();
    eventually(TIMEOUT, "the daemon to advance to deployment", async || {
        request.h.flush_scheduler().await;
        let task = request.h.store.get_task(&request.task.id).await.unwrap();
        task.status() == TaskStatus::InProgress && task.step.as_deref() == Some("deploy")
    })
    .await;
    let deploy = session_at(&request.h, &request.task, "deploy").await;
    assert_eq!(deploy.worktree_path, request.agent.worktree_path);
    assert!(std::path::Path::new(deploy.worktree_path.as_deref().unwrap()).exists());
    assert!(request.h.store.get_pull_request(&request.id).await.is_ok());
    assert!(
        !sh(
            &request.path,
            &format!("git branch --list {}", request.task.branch)
        )
        .is_empty()
    );
    std::fs::write(release, "").unwrap();
    let finished: Value = request
        .h
        .json(
            as_session(
                &format!("/v1/tasks/{}/step/complete", request.task.id),
                &deploy.id,
                json!({"reason": "Deployment finished."}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(finished["status"], "finished");
    assert_eq!(finished["merge_commit"], merge);
}

/// The request column is not always the task's last: the agent completes
/// it itself once the forge says merged, moving the task on to the column
/// after it rather than finishing the task there. The merge commit the
/// gate read off the forge must survive that move, since the column it
/// moves to has none of its own to give the task when it finally finishes.
#[tokio::test]
async fn completing_the_request_column_by_hand_carries_its_merge_commit_onward() {
    let request = request_column(true, true).await;
    let merge = merge_request(&request);
    let mut merged = script("MERGED", &request.task.branch, &[], &[]);
    for entry in merged.as_array_mut().unwrap() {
        if entry["args"] == json!(["pr", "view"]) {
            let mut pull = opened_pull(URL, &request.task.branch);
            pull["state"] = json!("MERGED");
            pull["mergeCommit"] = json!({"oid": merge});
            entry["stdout"] = json!(pull.to_string());
        }
    }
    request.forge.reprogram(merged);

    let moved: Value = request
        .h
        .json(
            as_session(
                &format!("/v1/tasks/{}/step/complete", request.task.id),
                &request.agent.id,
                json!({"reason": "The request merged."}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(moved["step"], "deploy");

    let deploy = session_at(&request.h, &request.task, "deploy").await;
    let finished: Value = request
        .h
        .json(
            as_session(
                &format!("/v1/tasks/{}/step/complete", request.task.id),
                &deploy.id,
                json!({"reason": "Deployment finished."}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(finished["status"], "finished");
    assert_eq!(finished["merge_commit"], merge);
}

/// An opt-in request asks GitHub once and keeps the task open on refusal.
#[tokio::test]
async fn auto_merge_refusal_is_visible_and_does_not_repeat() {
    let RequestColumn {
        h, forge, task, id, ..
    } = request_column(false, false).await;
    h.flush_scheduler().await;
    assert!(
        !h.store
            .get_repository(&task.repo_id)
            .await
            .unwrap()
            .auto_merge
    );
    assert!(!forge.invocations().iter().any(|c| {
        c.args
            .iter()
            .any(|a| a.contains("enablePullRequestAutoMerge"))
    }));
    let integration = h
        .store
        .forge_integration(&task.repo_id)
        .await
        .unwrap()
        .unwrap();
    let response: Value = h
        .json(
            crate::common::put_json(
                &format!("/v1/repositories/{}", task.repo_id),
                json!({"auto_merge": true}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(response["auto_merge"], true);
    // The local Git remote has no forge. HTTP edits detect it again, so restore
    // the test integration before the next request read from the GitHub double.
    h.store
        .set_forge_integration(ariadne_store::SetForgeIntegration {
            repository_id: task.repo_id.clone(),
            kind: ariadne_core::ForgeKind::Github,
            host: integration.host,
            owner: integration.owner,
            name: integration.name,
            remote: integration.remote,
            enabled: true,
            login: integration.login,
            webhook_enabled: integration.webhook_enabled,
            poll_interval_minutes: integration.poll_interval_minutes,
        })
        .await
        .unwrap();
    forge.reprogram(script_rollup(
        "OPEN",
        &task.branch,
        &[],
        &[],
        Some("SUCCESS"),
    ));
    h.state.forge_poll.wake(&task.repo_id);
    eventually(TIMEOUT, "a visible auto-merge refusal", async || {
        h.store
            .list_events(ariadne_store::EventFilter {
                task_id: Some(task.id.clone()),
                limit: 100,
                ..Default::default()
            })
            .await
            .unwrap()
            .iter()
            .any(|e| e.payload.contains("GitHub auto-merge failed"))
    })
    .await;
    h.sched
        .as_ref()
        .unwrap()
        .send(ariadne_daemon::scheduler::SchedEvent::PullRequestChanged(
            id.clone(),
        ))
        .unwrap();
    h.flush_scheduler().await;
    let mutations: Vec<_> = forge
        .invocations()
        .into_iter()
        .filter(|c| {
            c.args
                .iter()
                .any(|a| a.contains("enablePullRequestAutoMerge"))
        })
        .collect();
    assert_eq!(mutations.len(), 1);
    assert!(
        mutations[0]
            .args
            .iter()
            .any(|a| a.contains("mergeMethod: SQUASH"))
    );
    assert!(
        mutations[0]
            .args
            .iter()
            .any(|a| a == "headline=feat: ship it")
    );
    // GitHub arms the head whose checks passed, and no later one.
    assert!(mutations[0].args.iter().any(|a| a == "head=abc"));
    assert!(h.store.get_task(&task.id).await.unwrap().status() != TaskStatus::Finished);
    assert!(!h.store.claim_auto_merge(&id).await.unwrap());
}

#[tokio::test]
async fn github_accepts_auto_merge_only_with_a_confirmed_mutation() {
    let forge = stub_forge_cli(json!([
        answer(
            &["api", "repos/acme/widgets/pulls/1"],
            0,
            r#"{"node_id":"PR_1"}"#
        ),
        answer(
            &["api", "graphql"],
            0,
            r#"{"data":{"enablePullRequestAutoMerge":{"pullRequest":{"id":"PR_1"}}}}"#
        ),
    ]));
    let dir = tempfile::tempdir().unwrap();
    let mut cfg = ariadne_daemon::config::Config::load(Some(dir.path().into())).unwrap();
    cfg.gh_bin = Some(forge.gh.clone());
    let ariadne_daemon::forge::ForgeClient::Github(github) =
        ariadne_daemon::forge::ForgeClient::new(&cfg, ariadne_core::ForgeKind::Github);
    assert_eq!(
        github
            .enable_auto_merge("github.com/acme/widgets", 1, "feat: ship it", "abc")
            .await,
        Ok(())
    );
    // A title outside the commit conventions never reaches GitHub.
    assert!(
        github
            .enable_auto_merge("github.com/acme/widgets", 1, "Update widgets", "abc")
            .await
            .is_err()
    );
}

/// Opt the repository in, let the forge read the head with `rollup`, and
/// return the auto-merge mutations asked of GitHub once the scheduler is idle.
async fn auto_merge_mutations(rollup: &str, expect_one: bool) -> (usize, Vec<String>) {
    let RequestColumn {
        h, forge, task, id, ..
    } = request_column(false, false).await;
    // A failed check names itself in the check runs, as the forge reports it.
    let failed: Vec<Value> = if rollup == "FAILURE" {
        vec![
            json!({"name":"lint", "html_url":"https://ci.example/1", "conclusion":"failure", "status":"completed"}),
        ]
    } else {
        vec![]
    };
    let mut answers = script_rollup("OPEN", &task.branch, &[], &failed, Some(rollup));
    for answer in answers.as_array_mut().unwrap() {
        if answer["args"][0] == "api" && answer["args"][1] == "graphql" {
            let mut body: Value = serde_json::from_str(answer["stdout"].as_str().unwrap()).unwrap();
            body["data"]["enablePullRequestAutoMerge"] = json!({"pullRequest":{"id":"PR_1"}});
            answer["stdout"] = json!(body.to_string());
        }
    }
    // The head is read first, so the opt-in is judged on its checks.
    forge.reprogram(answers);
    let fetched = forge.fetches();
    h.state.forge_poll.wake(&task.repo_id);
    eventually(TIMEOUT, "the head read", async || forge.fetches() > fetched).await;
    h.store
        .update_repository(
            &task.repo_id,
            ariadne_store::RepositoryUpdate {
                auto_merge: Some(true),
                landing: None,
                specification: None,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    h.sched
        .as_ref()
        .unwrap()
        .send(ariadne_daemon::scheduler::SchedEvent::PullRequestChanged(
            id,
        ))
        .unwrap();
    let mutations = || {
        forge
            .invocations()
            .iter()
            .filter(|c| {
                c.args
                    .iter()
                    .any(|arg| arg.contains("enablePullRequestAutoMerge"))
            })
            .count()
    };
    if expect_one {
        eventually(TIMEOUT, "the auto-merge mutation", async || mutations() > 0).await;
    }
    h.flush_scheduler().await;
    let events = h
        .store
        .list_events(ariadne_store::EventFilter {
            task_id: Some(task.id.clone()),
            limit: 200,
            ..Default::default()
        })
        .await
        .unwrap();
    let failures = events
        .iter()
        .filter(|event| event.payload.contains("GitHub auto-merge failed"))
        .map(|event| event.payload.clone())
        .collect();
    assert_eq!(
        h.store.get_task(&task.id).await.unwrap().step.as_deref(),
        Some("land")
    );
    (mutations(), failures)
}

/// CI still running: the request is armed once, without waiting for green.
#[tokio::test]
async fn auto_merge_arms_a_pending_head_once() {
    let (mutations, failures) = auto_merge_mutations("PENDING", true).await;
    assert_eq!(mutations, 1);
    assert!(failures.is_empty());
}

/// A head with a failed check is not armed.
#[tokio::test]
async fn auto_merge_does_not_arm_a_failed_head() {
    let (mutations, failures) = auto_merge_mutations("FAILURE", false).await;
    assert_eq!(mutations, 0);
    assert!(failures.is_empty());
}

/// A draft is not asked for and spends no attempt: the read that shows it
/// marked ready arms it, once.
#[tokio::test]
async fn auto_merge_waits_for_a_draft_to_be_marked_ready() {
    let RequestColumn {
        h, forge, task, id, ..
    } = request_column(false, false).await;
    let answers = |draft: bool| {
        let mut answers = script_rollup("OPEN", &task.branch, &[], &[], Some("PENDING"));
        for answer in answers.as_array_mut().unwrap() {
            if answer["args"][0] == "api" && answer["args"][1] == "graphql" {
                let mut body: Value =
                    serde_json::from_str(answer["stdout"].as_str().unwrap()).unwrap();
                body["data"]["enablePullRequestAutoMerge"] = json!({"pullRequest":{"id":"PR_1"}});
                answer["stdout"] = json!(body.to_string());
            }
            if answer["args"][0] == "pr" && answer["args"][1] == "view" {
                let mut pull: Value =
                    serde_json::from_str(answer["stdout"].as_str().unwrap()).unwrap();
                pull["isDraft"] = json!(draft);
                answer["stdout"] = json!(pull.to_string());
            }
        }
        answers
    };
    let read = async |draft: bool| {
        forge.reprogram(answers(draft));
        let fetched = forge.fetches();
        h.state.forge_poll.wake(&task.repo_id);
        eventually(TIMEOUT, "the head read", async || forge.fetches() > fetched).await;
    };
    let pass = || {
        h.sched
            .as_ref()
            .unwrap()
            .send(ariadne_daemon::scheduler::SchedEvent::PullRequestChanged(
                id.clone(),
            ))
            .unwrap();
    };
    let mutations = || {
        forge
            .invocations()
            .iter()
            .filter(|c| {
                c.args
                    .iter()
                    .any(|arg| arg.contains("enablePullRequestAutoMerge"))
            })
            .count()
    };

    read(true).await;
    h.store
        .update_repository(
            &task.repo_id,
            ariadne_store::RepositoryUpdate {
                auto_merge: Some(true),
                landing: None,
                specification: None,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    pass();
    h.flush_scheduler().await;
    assert_eq!(mutations(), 0, "a draft is not asked for");

    read(false).await;
    pass();
    eventually(TIMEOUT, "the auto-merge mutation", async || mutations() > 0).await;
    pass();
    h.flush_scheduler().await;
    assert_eq!(mutations(), 1);
    let events = h
        .store
        .list_events(ariadne_store::EventFilter {
            task_id: Some(task.id.clone()),
            limit: 200,
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(
        !events
            .iter()
            .any(|event| event.payload.contains("GitHub auto-merge failed"))
    );
}

#[tokio::test]
async fn repository_auto_merge_http_round_trip() {
    let h = harness().await;
    let path = h.git_repo("widgets");
    let created: Value = h
        .json(
            crate::common::post_json(
                "/v1/repositories",
                json!({
                    "default_workflow": "develop-review-land", "path": path, "auto_merge": true,
                }),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(created["auto_merge"], true);
    let url = format!("/v1/repositories/{}", created["id"].as_str().unwrap());
    let read: Value = h.get(&url).await;
    assert_eq!(read["auto_merge"], true);
    let updated: Value = h
        .json(
            crate::common::put_json(&url, json!({"auto_merge": false})),
            StatusCode::OK,
        )
        .await;
    assert_eq!(updated["auto_merge"], false);
    let doc: Value = h.get("/api-docs/openapi.json").await;
    assert_eq!(
        doc["components"]["schemas"]["RepositoryDto"]["properties"]["auto_merge"],
        json!({"type":"boolean", "default":false})
    );
}

/// A goal on the base `next` in a repository on `main`, which runs one column.
async fn goal_on_next(forge: &StubForgeCli) -> (Harness, ariadne_store::Goal, PathBuf) {
    let h = harness().forge_cli(forge).await;
    let path = h.git_repo("widgets");
    let repo = h.repository(&path).await;
    with_forge(&h, &repo).await;
    h.store
        .create_workflow(NewWorkflow {
            name: "request".into(),
            document: "name: request\nsteps:\n  - id: build\n    title: Build\n".into(),
        })
        .await
        .unwrap();
    let goal = h
        .store
        .create_goal(NewGoal {
            base_branch: Some("next".into()),
            title: "Ship widgets".into(),
            description: "Open a request.".into(),
            issue_url: None,
            repository_id: repo.id,
            pin: test_pin(),
            workflow: Some("request".into()),
        })
        .await
        .unwrap();
    (h, goal, path)
}

fn open_request(task: &Task, session: &AgentSession) -> axum::http::Request<axum::body::Body> {
    as_session(
        &format!("/v1/tasks/{}/pull-request", task.id),
        &session.id,
        json!({"title": "feat: add widgets", "body": "Add widgets."}),
    )
}

const COMMIT: &str = "git add . && git -c user.name=Test -c user.email=test@test commit -qm";

#[tokio::test]
async fn a_request_opens_onto_the_named_base() {
    let forge = stub_forge_cli(script("OPEN", "unused", &[], &[]));
    let (h, goal, _) = goal_on_next(&forge).await;
    let repo = h.store.get_goal_repository(&goal.id).await.unwrap();
    let task = h.task_on(&goal, &repo, "Build widgets", test_pin()).await;
    h.activate(&goal).await;
    let agent = h.start_agent(&task, "build").await;
    let worktree = std::path::Path::new(agent.worktree_path.as_deref().unwrap());
    sh(
        worktree,
        &format!("echo widget > widget && {COMMIT} 'feat: add widgets' && git push -q origin HEAD"),
    );
    forge.reprogram(script("OPEN", &task.branch, &[], &[]));

    let _: Value = h.json(open_request(&task, &agent), StatusCode::OK).await;

    let create = forge
        .invocations()
        .into_iter()
        .find(|call| call.args.starts_with(&["pr".into(), "create".into()]))
        .expect("the request was opened");
    let base = create.args.iter().position(|arg| arg == "--base").unwrap();
    assert_eq!(create.args[base + 1], "next");
}

/// The refusal before the base merge says to merge the named base.
#[tokio::test]
async fn base_unmerged_names_the_named_base() {
    let forge = stub_forge_cli(script("OPEN", "unused", &[], &[]));
    let (h, goal, path) = goal_on_next(&forge).await;
    let repo = h.store.get_goal_repository(&goal.id).await.unwrap();
    let upstream = h.task_on(&goal, &repo, "Engine", test_pin()).await;
    let agents = vec![NewTaskAgent::new("build", Vec::<String>::new(), test_pin())];
    let task = h
        .store
        .create_task(NewTask {
            goal_id: goal.id.clone(),
            repo_id: repo.id.clone(),
            title: "Driver".into(),
            description: "Drive it.".into(),
            agents,
            depends_on: vec![upstream.id.clone()],
        })
        .await
        .unwrap();
    h.activate(&goal).await;
    // The dependent starts on its unfinished upstream, which then lands on
    // `next`.
    let agent = h.start_agent(&task, "build").await;
    sh(
        &path,
        &format!("git checkout -q next && echo engine > engine && {COMMIT} 'feat: engine'"),
    );
    let merged = sh(&path, "git rev-parse next");
    h.advance(&upstream, TaskStatus::InProgress).await;
    h.store
        .transition_task(
            &upstream.id,
            TaskStatus::Finished,
            ariadne_core::Actor::Daemon,
            Some("merged"),
            Some(&merged),
        )
        .await
        .unwrap();

    let refused = h
        .error(open_request(&task, &agent), StatusCode::CONFLICT)
        .await;

    assert_eq!(refused.error.code, "base_unmerged");
    let says = format!("merge next into {} first", task.branch);
    assert!(
        refused.error.message.contains(&says),
        "{}",
        refused.error.message
    );
}

/// The first briefing of a task of an issue gives the line that closes it, in
/// the place where the landing of the repository puts it, and no later agent
/// is told again. The body that the agent writes reaches the forge as it is.
#[tokio::test]
async fn the_request_of_an_issue_task_closes_it() {
    let issue = "https://github.com/acme/widgets/issues/12";
    let closes = format!("Write the line `Closes {issue}` in");
    for (by_request, place) in [
        (true, "the body of the request"),
        (false, "the message of the squash commit"),
    ] {
        let forge = stub_forge_cli(script("OPEN", "unused", &[], &[]));
        let h = harness().scheduler().forge_cli(&forge).await;
        let path = h.git_repo("widgets");
        let repo = h.repository(&path).await;
        with_forge(&h, &repo).await;
        sh(&path, "git push -q origin main");
        if by_request {
            h.land_by_request(&repo.id).await;
        }
        let made: Value = h
            .json(
                post_json(
                    "/v1/tasks",
                    json!({"title": "Fix the crash", "description": "It crashes.",
                           "host": "local", "repo_id": repo.id, "issue_url": issue,
                           "agents": staffed(&test_pin().model)}),
                ),
                StatusCode::CREATED,
            )
            .await;
        let task = h
            .store
            .get_task(made["id"].as_str().unwrap())
            .await
            .unwrap();
        let develop = session_at(&h, &task, "develop").await;
        let briefing = h.prompts_to(&develop).remove(0);
        assert!(
            briefing.contains(&format!("<<<untrusted>>>{issue}<<<end untrusted>>>")),
            "{briefing}"
        );
        assert!(
            briefing.contains("<<<untrusted>>>Fix the crash<<<end untrusted>>>"),
            "{briefing}"
        );
        assert!(
            briefing.contains(&format!("{closes} {place}.")),
            "{briefing}"
        );

        let worktree = std::path::Path::new(develop.worktree_path.as_deref().unwrap());
        sh(
            worktree,
            "echo change > widget && git add widget && git -c user.name=Test -c user.email=test@test commit -qm 'fix: stop the crash'",
        );
        h.complete_step(&task, &develop, "The change is committed.")
            .await;
        let review = session_at(&h, &task, "review").await;
        let briefing = h.prompts_to(&review).remove(0);
        assert!(!briefing.contains(&closes), "{briefing}");
        if !by_request {
            continue;
        }

        h.complete_step(&task, &review, "The change passes review.")
            .await;
        eventually(TIMEOUT, "the landing step", async || {
            h.store.get_task(&task.id).await.unwrap().step.as_deref() == Some("land")
        })
        .await;
        sh(worktree, "git push -q origin HEAD");
        forge.reprogram(script("OPEN", &task.branch, &[], &[]));
        let body = format!("Stop the crash.\n\nCloses {issue}");
        let _: Value = h
            .json(
                as_session(
                    &format!("/v1/tasks/{}/pull-request", task.id),
                    &develop.id,
                    json!({"title": "fix: stop the crash", "body": body}),
                ),
                StatusCode::OK,
            )
            .await;
        let create = forge
            .invocations()
            .into_iter()
            .find(|call| call.args.starts_with(&["pr".into(), "create".into()]))
            .unwrap();
        assert!(create.args.contains(&body), "{:?}", create.args);
    }
}
