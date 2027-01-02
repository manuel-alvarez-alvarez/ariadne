use ariadne_api::stream::DomainEvent;
use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::common::{TIMEOUT, eventually_some, harness, post_json, put_json, sh, test_pin};
use crate::far_tasks::{forge_repository, pair, task};

#[tokio::test]
async fn omitted_and_blank_titles_use_description_text() {
    let h = harness().await;
    let repo = h.repository(&h.git_repo("repo")).await;
    let task: Value = h
        .json(
            post_json(
                "/v1/tasks",
                json!({
                    "host": "local", "description": "\n  ## > Plan the rollout\nAnother line",
                    "repo_id": repo.id, "agents": crate::common::staffed(&test_pin().model)
                }),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(task["title"], "Plan the rollout");
    assert_eq!(task["title_source"], "daemon");

    let title = "é".repeat(114);
    let task: Value = h
        .json(
            post_json(
                "/v1/tasks",
                json!({
                    "title": " \t", "host": "local", "description": format!("\n---\n- [ ] {title} second-word\nIgnored"),
                    "repo_id": repo.id, "agents": crate::common::staffed(&test_pin().model)
                }),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(task["title"], title);
    assert_eq!(task["title_source"], "daemon");

    let blank = json!({"repo_id": repo.id, "agents": crate::common::staffed(&test_pin().model),
                       "description": " \t"});
    let error = h
        .error(post_json("/v1/tasks", blank), StatusCode::BAD_REQUEST)
        .await;
    assert!(error.error.message.contains("description"));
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
                    "agents": crate::common::staffed(&p.model)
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
    let (session, briefing) = first_prompt(&p.far, id, "develop").await;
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
                "agents": crate::common::staffed(&test_pin().model)
            }),
        )
    };
    let original: ariadne_api::tasks::TaskDto = h.json(create(None), StatusCode::CREATED).await;
    let named: ariadne_api::tasks::TaskDto = h
        .json(create(Some("User's title")), StatusCode::CREATED)
        .await;
    let (owning, briefing) = first_prompt(&h, &original.id, "develop").await;
    assert_eq!(briefing.matches("`set_title`").count(), 1);
    let (other, briefing) = first_prompt(&h, &named.id, "develop").await;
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
    let error = h
        .error(title_request(&path, &owning, "Again"), StatusCode::CONFLICT)
        .await;
    assert!(error.error.message.contains("already set"));
}

/// The title of a subtask comes from its plan: its orchestrator sets it at the
/// create, and not with the route of the agent.
#[tokio::test]
async fn an_orchestrator_cannot_set_the_title_of_its_subtask() {
    let h = harness().await;
    let (parent, repo) = h.parent().await;
    let subtask = h.task_on(&parent, &repo, "Planned step", test_pin()).await;
    let orchestrator = h.orchestrator_session(&parent).await;
    let error = h
        .error(
            title_request(
                &format!("/v1/tasks/{}/title", subtask.id),
                &orchestrator.id,
                "Overwrite",
            ),
            StatusCode::FORBIDDEN,
        )
        .await;
    assert!(error.error.message.contains("only this task's live agent"));
}

#[tokio::test]
async fn openapi_exposes_optional_create_titles_and_the_agent_title_route() {
    let h = harness().await;
    let doc: Value = h.get("/api-docs/openapi.json").await;
    let schemas = &doc["components"]["schemas"];
    let required = |schema: &str| {
        let fields = schemas[schema]["required"].as_array().unwrap();
        fields.contains(&json!("title"))
    };
    assert!(!required("CreateStandaloneTaskRequest"));
    assert!(required("TaskDto"));
    let route = &doc["paths"]["/v1/tasks/{id}/title"]["put"];
    assert_eq!(
        route["requestBody"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/SetTitleRequest"
    );
    assert_eq!(
        route["responses"]["200"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/TaskDto"
    );
    assert_eq!(
        doc["components"]["schemas"]["SetTitleRequest"]["required"],
        json!(["title"])
    );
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
                    "agents": crate::common::staffed(&test_pin().model)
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
    let (replacement, briefing) = first_prompt(&h, &original.id, "develop").await;
    assert_ne!(replacement, failed.id);
    assert_eq!(briefing.matches("`set_title`").count(), 1, "{briefing}");
    let latest = task(&h, &original.id).await;
    assert_eq!(
        latest.title_session_id.as_deref(),
        Some(replacement.as_str())
    );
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
                    "agents": crate::common::staffed(&p.model)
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
    let (first, briefing) = first_prompt(&p.far, id, "develop").await;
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
