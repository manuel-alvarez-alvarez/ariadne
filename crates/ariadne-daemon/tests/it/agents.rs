//! Integration tests for the agent-configuration endpoints.
//!
//! The contract is that every registry agent is listed, with no flags until
//! somebody sets some and its defaults readable beside the flags in force (so
//! a client resets by sending them back), and that an edit reaches the next
//! launch — spawn and resume alike — rather than only the sessions started
//! afterwards.

use crate::common;

use axum::http::StatusCode;

use ariadne_api::agents::AgentConfigDto;
use ariadne_api::tasks::TaskDto;
use ariadne_core::{SkillScope, TaskStatus};
use ariadne_store::{NewSkill, NewSubtask, NewTaskAgent, NewWorkflow, Task};

use common::acp::{script, stub_acp_agent};
use common::{Harness, STUB, TIMEOUT, eventually, get, harness, heard_from, put_json, test_pin};

/// Every agent the registry holds is listed, in registry order — the
/// installed agents in index order, then the configured ones — and one nobody
/// configured is launched with nothing of ours.
#[tokio::test]
async fn every_registry_agent_is_listed_with_its_flags_and_its_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    let h = harness()
        .installed(&agent, &["goose", "opencode", "opencode-v2"])
        .await;
    let configs: Vec<AgentConfigDto> = h.json(get("/v1/agents"), StatusCode::OK).await;
    assert_eq!(
        configs
            .iter()
            .map(|c| c.agent_id.as_str())
            .collect::<Vec<_>>(),
        ["goose", "opencode", "opencode-v2", STUB]
    );
    for config in &configs {
        assert!(config.extra_flags.is_empty(), "{}", config.agent_id);
        assert!(config.default_flags.is_empty(), "{}", config.agent_id);
    }
}

/// The flags are replaced whole, an empty list included, and the defaults
/// keep being served beside them: that is what a "restore defaults" button
/// sends.
#[tokio::test]
async fn flags_are_replaced_whole_and_the_defaults_stay_readable() {
    let dir = tempfile::tempdir().unwrap();
    let agent = stub_acp_agent(dir.path(), script());
    let h = harness()
        .installed(&agent, &["goose", "opencode", "opencode-v2"])
        .await;
    let updated: AgentConfigDto = h
        .json(
            put_json(
                "/v1/agents/goose",
                serde_json::json!({"extra_flags": ["--verbose"]}),
            ),
            StatusCode::OK,
        )
        .await;
    assert_eq!(updated.agent_id, "goose");
    assert_eq!(updated.extra_flags, ["--verbose"]);
    assert!(updated.default_flags.is_empty());

    let set: AgentConfigDto = h
        .json(
            put_json(
                "/v1/agents/opencode",
                serde_json::json!({"extra_flags": ["--quiet"]}),
            ),
            StatusCode::OK,
        )
        .await;
    // Restoring is the same call with the defaults the GET handed out.
    let restored: AgentConfigDto = h
        .json(
            put_json(
                "/v1/agents/opencode",
                serde_json::json!({"extra_flags": set.default_flags}),
            ),
            StatusCode::OK,
        )
        .await;
    assert!(restored.extra_flags.is_empty());

    let configs: Vec<AgentConfigDto> = h.json(get("/v1/agents"), StatusCode::OK).await;
    let goose = configs
        .iter()
        .find(|config| config.agent_id == "goose")
        .unwrap();
    assert_eq!(
        goose.extra_flags,
        ["--verbose"],
        "the edit survived the round trip"
    );
}

/// An agent the registry does not hold has nothing to configure: the
/// refusal names it and says where the agents are.
#[tokio::test]
async fn an_unknown_agent_is_refused_by_name() {
    let h = harness().await;
    let err = h
        .error(
            put_json("/v1/agents/emacs", serde_json::json!({"extra_flags": []})),
            StatusCode::BAD_REQUEST,
        )
        .await;
    assert_eq!(err.error.code, "invalid_request");
    assert!(err.error.message.contains("emacs"), "{}", err.error.message);
    assert!(
        err.error.message.contains("GET /v1/acp-agents"),
        "{}",
        err.error.message
    );
}

/// The point of the whole setting: what the config says is what the agent is
/// launched with, behind its registry command, on every launch of a column's
/// agent — the one that resumes its conversation included.
#[tokio::test]
async fn a_launch_takes_its_flags_from_the_agent_config() {
    let h = harness().discover_agents().await;
    let _: AgentConfigDto = h
        .json(
            put_json(
                &format!("/v1/agents/{STUB}"),
                serde_json::json!({"extra_flags": ["--first"]}),
            ),
            StatusCode::OK,
        )
        .await;
    let (cast, _) = h.resumable_agent().await;
    h.activate(&cast.parent).await;
    h.advance(&cast.task, TaskStatus::InProgress).await;
    let task = h.store.get_task(&cast.task.id).await.unwrap();

    let session = h
        .launcher
        .start_step_agent(&task, cast.develop())
        .await
        .unwrap();
    eventually(TIMEOUT, "the first launch", || async {
        h.agent.launches_for(&session.id).len() == 1
    })
    .await;
    assert_eq!(h.agent.launches_for(&session.id)[0], ["--first"]);

    // Edited over REST, the next launch of the same session picks it up.
    let _: AgentConfigDto = h
        .json(
            put_json(
                &format!("/v1/agents/{STUB}"),
                serde_json::json!({"extra_flags": ["--second", "--third"]}),
            ),
            StatusCode::OK,
        )
        .await;
    // Heard from before it goes down, so the relaunch resumes this session
    // rather than replacing one that died on arrival.
    eventually(TIMEOUT, "the agent to report", || async {
        heard_from(&h.store.get_session(&session.id).await.unwrap())
    })
    .await;
    h.launcher.kill_session(&session.id).await.unwrap();
    let relaunched = h
        .launcher
        .start_step_agent(&task, cast.develop())
        .await
        .unwrap();
    assert_eq!(
        relaunched.id, session.id,
        "the same session, launched again"
    );
    eventually(TIMEOUT, "the second launch", || async {
        h.agent.launches_for(&session.id).len() == 2
    })
    .await;
    assert_eq!(
        h.agent.launches_for(&session.id)[1],
        ["--second", "--third"],
        "the edited flags, and not the dropped one"
    );
}

/// The names of the skills that the one agent of a new task holds, staffed on
/// `named` below `parent`.
async fn skills_of_a_task(h: &Harness, parent: &Task, named: &[&str]) -> Vec<String> {
    let task = h
        .store
        .create_subtask(NewSubtask {
            parent_id: parent.id.clone(),
            parent_step: None,
            unplaced: false,
            title: "Specify".into(),
            description: "Write it.".into(),
            agents: vec![NewTaskAgent::new(
                "build",
                named
                    .iter()
                    .map(|name| name.to_string())
                    .collect::<Vec<_>>(),
                test_pin(),
            )],
            depends_on: vec![],
        })
        .await
        .unwrap();
    let task: TaskDto = h.get(&format!("/v1/tasks/{}", task.id)).await;
    task.agents[0].skills.clone()
}

/// A parent whose subtasks run the one column `build`, which names no skill.
async fn parent_of_one_column(h: &Harness) -> Task {
    h.store
        .create_workflow(NewWorkflow {
            name: "bare".into(),
            document: "name: bare\nsteps:\n  - id: build\n    title: Build\n".into(),
        })
        .await
        .unwrap();
    let repo = h.repository(&h.git_repo("repo")).await;
    h.parent_running(&repo, test_pin(), Some("bare")).await
}

/// The daemon adds the skill of the repository's tool after the skills of an
/// agent of the specification, once, and to no other agent
/// (specification-tools, "Skill of a specification tool"). The orchestrator
/// holds `orchestration`, so its session gets it too.
#[tokio::test]
async fn an_agent_of_the_specification_gets_the_skill_of_its_tool() {
    let h = harness().await;
    let parent = parent_of_one_column(&h).await;
    for (named, held) in [
        (
            &["spec-writing", "merge"][..],
            &["spec-writing", "merge", "openspec"][..],
        ),
        (&["openspec", "spec-writing"], &["openspec", "spec-writing"]),
        (&["coding", "merge"], &["coding", "merge"]),
        (&["code-review"], &["code-review"]),
    ] {
        assert_eq!(skills_of_a_task(&h, &parent, named).await, held);
    }

    let session = h.start_orchestrator(&parent).await.unwrap();
    let system = h.launch_file(&session.id).unwrap().system_prompt;
    let playbook = system.find("- orchestration: ").expect("the playbook");
    let tool = system.find("- openspec: ").expect("the skill of the tool");
    assert!(playbook < tool, "{system}");
}

/// An agent that judges or validates a specification gets the skill of the
/// repository's tool too, after the skills that its step names
/// (specification-tools, "Skill of a specification tool").
#[tokio::test]
async fn a_reviewer_of_a_specification_gets_the_skill_of_its_tool() {
    let h = harness().await;
    let parent = parent_of_one_column(&h).await;
    for (named, held) in [
        (&["spec-review"][..], &["spec-review", "openspec"][..]),
        (
            &["validation", "coding"],
            &["validation", "coding", "openspec"],
        ),
    ] {
        assert_eq!(skills_of_a_task(&h, &parent, named).await, held);
    }
}

/// The skills of each agent of a task on `specification` that names none, in
/// a repository on `openspec`: the skills of its step, then the skill of the
/// landing where its session works a landing step, then the skill of the tool
/// (specification-tools, "Skill of a specification tool"; planning-a-goal,
/// "Agents of the specification workflow"). The agent of `specify` works the
/// last `land`, so it alone holds the skill of the landing.
#[tokio::test]
async fn the_agent_of_specify_holds_its_three_skills_in_order() {
    use common::post_json;
    use serde_json::json;

    let h = harness().await;
    for (landing, landing_skill) in [("merge", "merge"), ("pr", "pr-babysit")] {
        let repo: serde_json::Value = h
            .json(
                post_json(
                    "/v1/repositories",
                    json!({"path": h.git_repo(&format!("by-{landing}")).display().to_string(),
                           "landing": landing}),
                ),
                StatusCode::CREATED,
            )
            .await;
        assert_eq!(repo["default_workflow"], "specification");
        assert_eq!(repo["specification"], "openspec");
        let agents: Vec<serde_json::Value> = ["specify", "review-spec", "plan", "validate"]
            .iter()
            .map(|step| json!({"step": step, "model": test_pin().model}))
            .collect();
        let task: TaskDto = h
            .json(
                post_json(
                    "/v1/tasks",
                    json!({"title": "Add host notes", "repo_id": repo["id"], "host": "local",
                           "workflow": "specification", "agents": agents}),
                ),
                StatusCode::CREATED,
            )
            .await;
        let held: Vec<(&str, Vec<&str>)> = task
            .agents
            .iter()
            .map(|agent| {
                (
                    agent.step.as_str(),
                    agent.skills.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        assert_eq!(
            held,
            [
                ("specify", vec!["spec-writing", landing_skill, "openspec"]),
                ("review-spec", vec!["spec-review", "openspec"]),
                ("plan", vec!["orchestration", "openspec"]),
                ("validate", vec!["validation", "openspec"]),
            ],
            "{landing}"
        );
    }
}

/// A second tool is its entry, which is the value of the option, and a skill
/// of the same name: the staffing reads the name from the repository and knows
/// no tool (specification-tools, "One entry for each tool").
#[tokio::test]
async fn a_second_tool_is_one_entry() {
    let h = harness().await;
    let parent = parent_of_one_column(&h).await;
    h.store
        .create_skill(NewSkill {
            name: "second-tool".into(),
            document: "---\nname: second-tool\ndescription: another tool\n---\n".into(),
            scope: Some(SkillScope::Specification),
        })
        .await
        .unwrap();
    h.set_specification_tool(&parent.repo_id, "second-tool")
        .await;

    assert_eq!(
        skills_of_a_task(&h, &parent, &["spec-writing"]).await,
        ["spec-writing", "second-tool"]
    );
}

/// The process of an agent that holds `openspec` has its telemetry off, and
/// that of an agent without the skill has no such variable
/// (specification-tools, "Telemetry of the pinned OpenSpec").
#[tokio::test]
async fn an_agent_with_openspec_sends_no_telemetry() {
    let h = harness().discover_agents().await;
    let (cast, _) = h.resumable_agent().await;
    let task = h.store.get_task(&cast.task.id).await.unwrap();
    h.activate(&cast.parent).await;
    h.advance(&cast.task, TaskStatus::InProgress).await;
    let develop = h
        .launcher
        .start_step_agent(&task, cast.develop())
        .await
        .unwrap();
    let orchestrator = h.start_orchestrator(&cast.parent).await.unwrap();
    for (session, expected) in [(&develop, None), (&orchestrator, Some("0".to_string()))] {
        eventually(TIMEOUT, "the launch", || async {
            !h.agent.openspec_telemetry_for(&session.id).is_empty()
        })
        .await;
        assert_eq!(h.agent.openspec_telemetry_for(&session.id)[0], expected);
    }
}
