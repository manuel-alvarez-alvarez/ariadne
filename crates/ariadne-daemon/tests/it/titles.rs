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
                    "repository_ids": [repo.id], "model": test_pin().model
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
            json!({"repository_ids": [repo.id], "model": test_pin().model, "description": " \n"}),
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
    let stored = p.far.store.start_first_step(id).await.unwrap();
    let agent = p.far.store.list_task_agents(id).await.unwrap().remove(0);
    let session = p
        .far
        .launcher
        .start_step_agent(&stored, &agent)
        .await
        .unwrap();
    let mut source_events = p.local.bus.subscribe();
    let mut worker_events = p.far.bus.subscribe();
    let rename = title_request(
        &format!("/v1/tasks/{id}/title"),
        &session.id,
        "Build widgets",
    );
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
        assert_eq!(
            current.title_session_id.as_deref(),
            Some(session.id.as_str())
        );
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
            "description": "First draft", "repository_ids": [repo.id], "model": test_pin().model
        })),
        StatusCode::CREATED,
    ).await;
    let owning = h.launcher.spawn_orchestrator(&goal.id).await.unwrap();
    let briefing = h.launch_file(&owning.id).unwrap().initial_prompt.unwrap();
    assert!(briefing.starts_with("Ariadne made the title"));
    assert_eq!(briefing.matches("`set_title`").count(), 1);

    let named_goal = h.goal_on(&repo, test_pin()).await;
    let named = h.launcher.spawn_orchestrator(&named_goal.id).await.unwrap();
    let briefing = h.launch_file(&named.id).unwrap().initial_prompt.unwrap();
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
            document: "workflow naming\n  draft[Draft]\n  check[Check]\n".into(),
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
