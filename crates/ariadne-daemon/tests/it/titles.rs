use ariadne_api::stream::DomainEvent;
use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::common::{TIMEOUT, eventually_some, harness, post_json, put_json, sh, test_pin};
use crate::far_tasks::{forge_repository, pair, task};

#[tokio::test]
async fn omitted_and_blank_titles_use_description_text() {
    let h = harness().await;
    let repo = h.repository(&h.git_repo("repo")).await;
    let goal: Value = h
        .json(
            post_json(
                "/v1/goals",
                json!({
                    "description": "\n  ## > Plan the rollout\nAnother line",
                    "repository_id": repo.id, "model": test_pin().model
                }),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(goal["title"], "Plan the rollout");
    assert_eq!(goal["title_source"], "daemon");

    let title = "é".repeat(114);
    let task: Value = h
        .json(
            post_json(
                "/v1/tasks",
                json!({
                    "title": " \t", "host": "local", "description": format!("\n---\n- [ ] {title} second-word\nIgnored"),
                    "repo_id": repo.id, "agents": [{"model": test_pin().model}]
                }),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(task["title"], title);
    assert_eq!(task["title_source"], "daemon");

    for (path, body) in [
        (
            "/v1/goals",
            json!({"repository_id": repo.id, "model": test_pin().model, "description": " \n"}),
        ),
        (
            "/v1/tasks",
            json!({"repo_id": repo.id, "agents": [{"model": test_pin().model}], "description": " \t"}),
        ),
    ] {
        let error = h
            .error(post_json(path, body), StatusCode::BAD_REQUEST)
            .await;
        assert!(error.error.message.contains("description"));
    }
}

#[tokio::test]
async fn a_worker_agent_title_reaches_both_daemons_without_changing_the_branch() {
    let p = pair().await;
    let repo = forge_repository(&p.local, "mine", "acme/widgets").await;
    let theirs = forge_repository(&p.far, "theirs", "acme/widgets").await;
    let original: Value = p
        .local
        .json(
            post_json(
                "/v1/tasks",
                json!({
                    "repo_id": repo.id, "description": "## Temporary title", "host": "far",
                    "agents": [{"model": p.model}]
                }),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(original["title"], "Temporary title");
    let id = original["id"].as_str().unwrap();
    let branch = original["branch"].as_str().unwrap();
    sh(
        std::path::Path::new(&theirs.path),
        &format!("git remote set-url origin {}", theirs.path),
    );
    p.far
        .json::<Value>(
            post_json(
                &format!("/v1/remote-tasks/{id}/authorize"),
                json!({"revision": 1}),
            ),
            StatusCode::OK,
        )
        .await;
    let _worker_scheduler = start_scheduler(&p.far);
    let (session, briefing) = first_prompt(&p.far, id, "").await;
    assert_eq!(briefing.matches("`set_title`").count(), 1);
    let mut source_events = p.local.bus.subscribe();
    let mut worker_events = p.far.bus.subscribe();
    let rename = title_request(&format!("/v1/tasks/{id}/title"), &session, "Build widgets");
    let renamed: Value = p.far.json(rename, StatusCode::OK).await;
    assert_eq!(renamed["title"], "Build widgets");
    assert_eq!(renamed["branch"], branch);

    for (daemon, events) in [(&p.local, &mut source_events), (&p.far, &mut worker_events)] {
        tokio::time::timeout(TIMEOUT, async {
            loop {
                if let DomainEvent::TaskUpdated(update) = events.recv().await.unwrap().event
                    && update.task.id == id
                    && update.task.title == "Build widgets"
                {
                    assert_eq!(update.task.branch, branch);
                    break;
                }
            }
        })
        .await
        .unwrap();
        let current = task(daemon, id).await;
        assert_eq!(current.title, "Build widgets");
        assert_eq!(current.branch, branch);
        assert_eq!(current.title_session_id.as_deref(), Some(session.as_str()));
    }
}

fn title_request(path: &str, session: &str, title: &str) -> axum::extract::Request {
    let mut req = put_json(path, json!({"title": title}));
    req.headers_mut()
        .insert(ariadne_api::SESSION_HEADER, session.parse().unwrap());
    req
}

#[tokio::test]
async fn only_the_owning_orchestrator_can_replace_a_provisional_goal_title_once() {
    let h = harness().await;
    let repo = h.repository(&h.git_repo("repo")).await;
    let goal: ariadne_api::goals::GoalDto = h.json(
        post_json("/v1/goals", json!({
            "description": "First draft", "repository_id": repo.id, "model": test_pin().model
        })),
        StatusCode::CREATED,
    ).await;
    let owning = h.launcher.spawn_orchestrator(&goal.id).await.unwrap();
    let briefing = orchestrator_first_prompt(&h, &owning).await;
    assert!(briefing.contains("Ariadne made the title"));
    assert_eq!(briefing.matches("`set_title`").count(), 1);

    let named_goal = h.goal_on(&repo, test_pin()).await;
    let named = h.launcher.spawn_orchestrator(&named_goal.id).await.unwrap();
    let briefing = orchestrator_first_prompt(&h, &named).await;
    assert!(!briefing.contains("`set_title`"));

    let path = format!("/v1/goals/{}/title", goal.id);
    let error = h
        .error(
            title_request(&path, &named.id, "Wrong goal"),
            StatusCode::FORBIDDEN,
        )
        .await;
    assert!(error.error.message.contains("this goal's"));

    let named_path = format!("/v1/goals/{}/title", named_goal.id);
    let error = h
        .error(
            title_request(&named_path, &named.id, "Overwrite"),
            StatusCode::CONFLICT,
        )
        .await;
    assert!(error.error.message.contains("user or an issue"));
    let goal_task = h
        .task_on(&named_goal, &repo, "Planned step", test_pin())
        .await;
    let error = h
        .error(
            title_request(
                &format!("/v1/tasks/{}/title", goal_task.id),
                &named.id,
                "Overwrite",
            ),
            StatusCode::FORBIDDEN,
        )
        .await;
    assert!(error.error.message.contains("task of a goal"));

    let mut stream = h.bus.subscribe();
    let updated: Value = h
        .json(
            title_request(&path, &owning.id, "Plan the release"),
            StatusCode::OK,
        )
        .await;
    assert_eq!(updated["title"], "Plan the release");
    assert_eq!(updated["title_source"], "agent");
    tokio::time::timeout(TIMEOUT, async {
        while let Ok(event) = stream.recv().await {
            if let DomainEvent::GoalUpdated(goal) = event.event
                && goal.id == owning.goal_id.as_deref().unwrap()
                && goal.title == "Plan the release"
            {
                return;
            }
        }
        panic!("goal update stream closed");
    })
    .await
    .unwrap();

    let error = h
        .error(
            title_request(&path, &owning.id, "Again"),
            StatusCode::CONFLICT,
        )
        .await;
    assert!(error.error.message.contains("already set"));
    let saved: Value = h.get(&format!("/v1/goals/{}", goal.id)).await;
    assert_eq!(saved["title"], "Plan the release");
}

#[tokio::test]
async fn only_the_first_agent_of_a_provisional_task_is_told_to_name_it() {
    let h = harness().scheduler().await;
    let repo = h.repository(&h.git_repo("repo")).await;
    h.store
        .create_workflow(ariadne_store::NewWorkflow {
            name: "naming".into(),
            document: "name: naming\nsteps:\n  - id: draft\n    title: Draft\n  - id: check\n    title: Check\n".into(),
        })
        .await
        .unwrap();
    let created: Value = h.json(
        post_json("/v1/tasks", json!({
            "description": "Work to do", "repo_id": repo.id, "host": "local", "workflow": "naming",
            "agents": [{"step": "draft", "model": test_pin().model}, {"step": "check", "model": test_pin().model}]
        })),
        StatusCode::CREATED,
    ).await;
    let id = created["id"].as_str().unwrap();
    let first = first_prompt(&h, id, "draft").await;
    assert!(first.1.contains("Ariadne made the title"), "{}", first.1);
    assert_eq!(first.1.matches("`set_title`").count(), 1);
    h.json::<Value>(
        crate::common::as_session(
            &format!("/v1/tasks/{id}/step/complete"),
            &first.0,
            json!({"reason":"Draft ready."}),
        ),
        StatusCode::OK,
    )
    .await;
    let (_, second) = first_prompt(&h, id, "check").await;
    assert!(!second.contains("`set_title`"));
}

async fn first_prompt(h: &crate::common::Harness, id: &str, column: &str) -> (String, String) {
    eventually_some(TIMEOUT, "the agent's first prompt", || async {
        let session = task(h, id)
            .await
            .agents
            .into_iter()
            .find(|agent| agent.step == column)?
            .session_id?;
        let row = h.store.get_session(&session).await.unwrap();
        h.prompts_to(&row)
            .into_iter()
            .next()
            .map(|text| (session, text))
    })
    .await
}

#[tokio::test]
async fn a_standalone_agent_can_only_replace_its_own_daemon_title() {
    let h = harness().scheduler().await;
    let repo = h.repository(&h.git_repo("repo")).await;
    let create = |title| {
        post_json(
            "/v1/tasks",
            json!({
                "title": title, "description": "Work to do", "repo_id": repo.id, "host": "local",
                "agents": [{"model": test_pin().model}]
            }),
        )
    };
    let original: ariadne_api::tasks::TaskDto = h.json(create(None), StatusCode::CREATED).await;
    let named: ariadne_api::tasks::TaskDto = h
        .json(create(Some("User's title")), StatusCode::CREATED)
        .await;
    let (owning, briefing) = first_prompt(&h, &original.id, "").await;
    assert_eq!(briefing.matches("`set_title`").count(), 1);
    let (other, briefing) = first_prompt(&h, &named.id, "").await;
    assert!(!briefing.contains("`set_title`"));

    let path = format!("/v1/tasks/{}/title", original.id);
    let error = h
        .error(
            title_request(&path, &other, "Wrong task"),
            StatusCode::FORBIDDEN,
        )
        .await;
    assert!(error.error.message.contains("this task's"));
    let error = h
        .error(
            title_request(
                &format!("/v1/tasks/{}/title", named.id),
                &other,
                "Overwrite",
            ),
            StatusCode::CONFLICT,
        )
        .await;
    assert!(error.error.message.contains("user or an issue"));
    let error = h
        .error(title_request(&path, &owning, "  "), StatusCode::BAD_REQUEST)
        .await;
    assert!(error.error.message.contains("nonblank title"));
    let renamed: ariadne_api::tasks::TaskDto = h
        .json(
            title_request(&path, &owning, "Finish the work"),
            StatusCode::OK,
        )
        .await;
    assert_eq!(renamed.title, "Finish the work");
    assert_eq!(renamed.branch, original.branch);
}

#[tokio::test]
async fn openapi_exposes_optional_create_titles_and_the_agent_title_routes() {
    let h = harness().await;
    let doc: Value = h.get("/api-docs/openapi.json").await;
    for (resource, creation, response) in [
        ("goals", "CreateGoalRequest", "GoalDto"),
        ("tasks", "CreateStandaloneTaskRequest", "TaskDto"),
    ] {
        let schemas = &doc["components"]["schemas"];
        assert!(
            !schemas[creation]["required"]
                .as_array()
                .unwrap()
                .contains(&json!("title"))
        );
        assert!(
            schemas[response]["required"]
                .as_array()
                .unwrap()
                .contains(&json!("title"))
        );
        let route = &doc["paths"][format!("/v1/{resource}/{{id}}/title")]["put"];
        assert_eq!(
            route["requestBody"]["content"]["application/json"]["schema"]["$ref"],
            "#/components/schemas/SetTitleRequest"
        );
        assert_eq!(
            route["responses"]["200"]["content"]["application/json"]["schema"]["$ref"],
            format!("#/components/schemas/{response}")
        );
    }
    assert_eq!(
        doc["components"]["schemas"]["SetTitleRequest"]["required"],
        json!(["title"])
    );
}

#[tokio::test]
async fn the_first_orchestrator_to_get_a_turn_is_told_to_name_the_goal() {
    let h = harness().await;
    let repo = h.repository(&h.git_repo("repo")).await;
    let goal: ariadne_api::goals::GoalDto = h
        .json(
            post_json("/v1/goals", json!({
                "description": "First draft", "repository_id": repo.id, "model": test_pin().model
            })),
            StatusCode::CREATED,
        )
        .await;
    let mut broken = crate::common::acp::script();
    broken["protocol_version"] = json!(2);
    h.agent.reprogram(broken);
    let failed = h.launcher.spawn_orchestrator(&goal.id).await.unwrap();
    wait_for_launch_without_a_turn(&h, &failed).await;

    h.agent.reprogram(crate::common::acp::script());
    let replacement = h.launcher.spawn_orchestrator(&goal.id).await.unwrap();
    let briefing = orchestrator_first_prompt(&h, &replacement).await;
    assert_eq!(briefing.matches("`set_title`").count(), 1, "{briefing}");

    h.launcher.kill_session(&replacement.id).await.unwrap();
    crate::common::eventually(TIMEOUT, "the briefed orchestrator to exit", || async {
        !h.agent_is_running(&replacement)
    })
    .await;
    let later = h.launcher.spawn_orchestrator(&goal.id).await.unwrap();
    let briefing = orchestrator_first_prompt(&h, &later).await;
    assert!(!briefing.contains("`set_title`"), "{briefing}");
}

#[tokio::test]
async fn the_first_task_agent_to_get_a_briefing_is_told_to_name_the_task() {
    let h = harness().await;
    let repo = h.repository(&h.git_repo("repo")).await;
    let original: ariadne_api::tasks::TaskDto = h
        .json(
            post_json(
                "/v1/tasks",
                json!({
                    "description": "Work to do", "repo_id": repo.id, "host": "local",
                    "agents": [{"model": test_pin().model}]
                }),
            ),
            StatusCode::CREATED,
        )
        .await;
    let mut broken = crate::common::acp::script();
    broken["protocol_version"] = json!(2);
    h.agent.reprogram(broken);
    let stored = h.store.start_first_step(&original.id).await.unwrap();
    let agent = h
        .store
        .list_task_agents(&original.id)
        .await
        .unwrap()
        .remove(0);
    let failed = h.launcher.start_step_agent(&stored, &agent).await.unwrap();
    wait_for_launch_without_a_turn(&h, &failed).await;

    h.agent.reprogram(crate::common::acp::script());
    let _scheduler = start_scheduler(&h);
    let (replacement, briefing) = first_prompt(&h, &original.id, "").await;
    assert_ne!(replacement, failed.id);
    assert_eq!(briefing.matches("`set_title`").count(), 1, "{briefing}");
    let latest = task(&h, &original.id).await;
    assert_eq!(
        latest.title_session_id.as_deref(),
        Some(replacement.as_str())
    );
}

async fn orchestrator_first_prompt(
    h: &crate::common::Harness,
    session: &ariadne_store::AgentSession,
) -> String {
    eventually_some(TIMEOUT, "the orchestrator's first turn", || async {
        h.prompts_to(session).into_iter().next()
    })
    .await
}

async fn wait_for_launch_without_a_turn(
    h: &crate::common::Harness,
    session: &ariadne_store::AgentSession,
) {
    crate::common::eventually(TIMEOUT, "the failed launch to exit", || async {
        !h.agent_is_running(session) && !h.session_status(session).await.is_live()
    })
    .await;
    assert!(h.prompts_to(session).is_empty());
}

fn start_scheduler(
    h: &crate::common::Harness,
) -> tokio::sync::mpsc::UnboundedSender<ariadne_daemon::scheduler::SchedEvent> {
    ariadne_daemon::scheduler::start(h.store.clone(), h.launcher.clone(), false, h.timeouts)
}

#[tokio::test]
async fn moving_a_briefed_task_home_preserves_its_naming_session() {
    let p = pair().await;
    p.local.state.agent_registry.seed_default_stub().await;
    let mine = forge_repository(&p.local, "mine", "acme/widgets").await;
    let theirs = forge_repository(&p.far, "theirs", "acme/widgets").await;
    let original: ariadne_api::tasks::TaskDto = p
        .local
        .json(
            post_json(
                "/v1/tasks",
                json!({
                    "description": "Work to do", "repo_id": mine.id, "host": "far",
                    "agents": [{"model": p.model}]
                }),
            ),
            StatusCode::CREATED,
        )
        .await;
    for repo in [&mine, &theirs] {
        sh(
            std::path::Path::new(&repo.path),
            &format!("git remote set-url origin {}", repo.path),
        );
    }
    let id = &original.id;
    p.far
        .json::<Value>(
            post_json(
                &format!("/v1/remote-tasks/{id}/authorize"),
                json!({"revision": 1}),
            ),
            StatusCode::OK,
        )
        .await;
    let _worker_scheduler = start_scheduler(&p.far);
    let (first, briefing) = first_prompt(&p.far, id, "").await;
    assert_eq!(briefing.matches("`set_title`").count(), 1, "{briefing}");
    p.far
        .json::<Value>(
            crate::common::as_session(
                &format!("/v1/tasks/{id}/step/fail"),
                &first,
                json!({"reason": "The worker agent could not finish."}),
            ),
            StatusCode::OK,
        )
        .await;
    crate::common::eventually(
        TIMEOUT,
        "the source to see the failed task and its naming session",
        || async {
            let copy = task(&p.local, id).await;
            copy.status == ariadne_core::TaskStatus::Failed
                && copy.agents.iter().all(|agent| agent.session_id.is_none())
                && copy.title_session_id.as_deref() == Some(first.as_str())
        },
    )
    .await;
    let moved: ariadne_api::tasks::TaskDto = p
        .local
        .json(
            post_json(&format!("/v1/tasks/{id}/move"), json!({"host": "local"})),
            StatusCode::OK,
        )
        .await;
    assert_eq!(moved.title_session_id.as_deref(), Some(first.as_str()));
    assert_eq!(moved.title_source.as_deref(), Some("daemon"));

    let _source_scheduler = start_scheduler(&p.local);
    let stub = crate::common::acp::stub_at(p._stub_dir.path());
    let briefing = eventually_some(
        TIMEOUT,
        "the first local briefing after the move",
        || async {
            let copy = task(&p.local, id).await;
            let session = copy.agents.first()?.session_id.as_deref()?;
            assert_ne!(session, first);
            stub.prompts_for(session).into_iter().next()
        },
    )
    .await;
    assert!(!briefing.contains("`set_title`"), "{briefing}");
    assert_eq!(
        task(&p.local, id).await.title_session_id.as_deref(),
        Some(first.as_str())
    );
}
