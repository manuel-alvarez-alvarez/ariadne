//! The CLI shows the cost beside the tokens (command-line-interface, "Cost
//! beside the tokens"), and its JSON carries the whole `usage` object.
use ariadne_api::sessions::{SessionDto, SessionEntryDto, SessionPageDto};
use ariadne_api::tasks::{AgentUsageDto, TaskDto, TaskPageDto, TaskRowDto, TaskUsageDto};
use ariadne_api::usage::TokenUsageDto;
use ariadne_core::TaskStatus;
use axum::{Json, Router, routing::get};
use serde_json::{Value, json};

const NOW: &str = "2026-01-01T00:00:00Z";
const TASK: &str = "01jt0a10000000000000000000";
const SESSION: &str = "01js0a10000000000000000000";

/// 100 tokens in, 5 out, and what they cost.
fn spend(cost_usd: Option<f64>, cost_estimated: bool) -> TokenUsageDto {
    TokenUsageDto {
        input_tokens: 100,
        cached_input_tokens: 0,
        cache_write_input_tokens: 7,
        output_tokens: 5,
        cost_usd,
        cost_estimated,
    }
}

fn agent_usage(usage: TokenUsageDto) -> AgentUsageDto {
    AgentUsageDto {
        step: None,
        agent_id: "01AGENT".into(),
        skills: Vec::new(),
        usage,
    }
}

fn task(total: TokenUsageDto) -> TaskDto {
    TaskDto {
        issue_url: None,
        title_source: None,
        title_session_id: None,
        workflow: None,
        steps: Vec::new(),
        execution_context: None,
        older_source_goal: None,
        parent_title: None,
        parent_id: None,
        parent_step: None,
        subtasks: Vec::new(),
        members: Vec::new(),
        tree_usage: Default::default(),
        step: None,
        operation: None,
        id: TASK.into(),
        repo_id: "01REPO".into(),
        title: "task".into(),
        description: String::new(),
        status: TaskStatus::InProgress,
        agents: Vec::new(),
        depends_on: Vec::new(),
        stacked_on: Vec::new(),
        branch: "branch".into(),
        base_branch: "main".into(),
        wait: None,
        landing: Default::default(),
        worktree_path: None,
        stalled: false,
        merge_commit: None,
        pr_url: None,
        reason: None,
        usage: TaskUsageDto {
            total,
            agents: vec![agent_usage(total)],
        },
        created_at: NOW.into(),
        updated_at: NOW.into(),
        host: "local".into(),
        host_daemon_id: String::new(),
        host_unreachable: false,
        host_pending: false,
    }
}

fn session(usage: TokenUsageDto) -> Value {
    json!({
        "id": SESSION, "task_id": null, "seat": "orchestrator",
        "task_agent_id": null, "step": null, "model": "stub:test-model", "effort": null,
        "internal_session_id": null, "worktree_path": null, "status": "running",
        "attention_reason": null, "attention_since": null, "last_activity_at": null,
        "usage": usage, "context_used": null, "context_size": null, "created_at": NOW,
        "ended_at": null, "switched_from": null, "pull_request_id": null,
        "host": "local", "host_daemon_id": ""
    })
}

/// Run `ariadne` with `args` against a daemon that holds one task and one
/// session, each of which spent `usage`.
async fn ariadne(task: TaskDto, usage: TokenUsageDto, args: &[&str]) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let session_dto: SessionDto = serde_json::from_value(session(usage)).unwrap();
    let entry: SessionEntryDto = serde_json::from_value(json!({
        "id": SESSION, "agent_id": "stub", "task_id": null,
        "seat": "orchestrator", "task_agent_id": null, "model": "stub:test-model",
        "effort": null, "internal_session_id": null, "working_directory": null,
        "status": "running", "attention_reason": null, "attention_since": null,
        "last_activity_at": null, "usage": usage, "context_used": null,
        "context_size": null, "created_at": NOW, "ended_at": null,
        "title": null, "pull_request_id": null, "host": "local", "host_daemon_id": ""
    }))
    .unwrap();
    let row = TaskRowDto::of(task.clone(), "");
    let app = Router::new()
        .route(
            "/v1/tasks",
            get(move || async move {
                Json(TaskPageDto {
                    total: 1,
                    tasks: vec![row],
                    daemon_id: String::new(),
                    next_cursor: None,
                })
            }),
        )
        .route(
            &format!("/v1/tasks/{TASK}"),
            get(move || async move { Json(task) }),
        )
        .route(
            "/v1/sessions",
            get(move || async move {
                Json(SessionPageDto {
                    sessions: vec![entry],
                    next_cursor: None,
                    total: 1,
                    unreachable_hosts: Vec::new(),
                })
            }),
        )
        .route(
            &format!("/v1/sessions/{SESSION}"),
            get(move || async move { Json(session_dto) }),
        );
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let output = tokio::process::Command::new(env!("CARGO_BIN_EXE_ariadne"))
        .args(["--endpoint", &endpoint, "--host", "local"])
        .args(args)
        .env("ARIADNE_TELEMETRY", "off")
        .env("NO_COLOR", "1")
        .output()
        .await
        .unwrap();
    server.abort();
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

/// The same spend on the task and the session.
async fn read(usage: TokenUsageDto, args: &[&str]) -> String {
    ariadne(task(usage), usage, args).await
}

/// The line of a table or a block that holds `part`.
fn line<'a>(stdout: &'a str, part: &str) -> &'a str {
    stdout
        .lines()
        .find(|line| line.contains(part))
        .unwrap_or_else(|| panic!("no line holds {part} in:\n{stdout}"))
}

#[tokio::test]
async fn each_list_shows_the_cost_beside_the_tokens() {
    for command in ["task", "session"] {
        let stdout = read(spend(Some(1.42), false), &[command, "ls"]).await;
        line(&stdout, "↑100 0.0% ↓5 $1.42");
        let stdout = read(spend(Some(1.42), true), &[command, "ls"]).await;
        line(&stdout, "↑100 0.0% ↓5 ~$1.42 est.");
    }
}

#[tokio::test]
async fn an_empty_cost_shows_no_figure_in_a_list_or_a_block() {
    for command in ["task", "session"] {
        let id = match command {
            "task" => TASK,
            _ => SESSION,
        };
        for args in [vec![command, "ls"], vec![command, "inspect", id]] {
            let stdout = read(spend(None, false), &args).await;
            assert!(!stdout.contains('$'), "{args:?}:\n{stdout}");
            assert!(!stdout.contains("cost"), "{args:?}:\n{stdout}");
        }
    }
}

#[tokio::test]
async fn each_block_shows_the_cost_of_the_total_and_of_each_part() {
    let total = spend(Some(3.0), true);
    let mut staffed = task(total);
    staffed.usage.agents = vec![agent_usage(spend(Some(2.0), true))];
    let stdout = ariadne(staffed, total, &["task", "inspect", TASK]).await;
    assert_eq!(
        line(&stdout, "cost ").split_whitespace().rev().nth(1),
        Some("~$3.00")
    );
    assert!(line(&stdout, "01AGENT").ends_with("↑100 ↓5 ~$2.00 est."));

    let stdout = read(spend(Some(0.5), false), &["session", "inspect", SESSION]).await;
    assert_eq!(
        line(&stdout, "cost ").split_whitespace().last(),
        Some("$0.50")
    );
}

#[tokio::test]
async fn a_task_with_subtasks_shows_the_total_of_the_tree() {
    let own = spend(Some(1.0), false);
    let mut parent = task(own);
    parent.tree_usage = TokenUsageDto {
        input_tokens: 300,
        output_tokens: 15,
        cost_usd: Some(4.0),
        ..own
    };
    // The daemon counts each fan-out step, also one with no subtask.
    parent.subtasks = serde_json::from_value(json!([
        {"step": "plan", "all": 0, "done": 0, "failed": 0}
    ]))
    .unwrap();
    let alone = ariadne(parent.clone(), own, &["task", "inspect", TASK]).await;
    assert!(!alone.contains("with subtasks"), "{alone}");

    parent.subtasks[0].all = 2;
    parent.subtasks[0].done = 1;
    let stdout = ariadne(parent, own, &["task", "inspect", TASK]).await;
    assert!(
        line(&stdout, "with subtasks").ends_with("↑300 0.0% ↓15 $4.00"),
        "{stdout}"
    );
    assert!(line(&stdout, "cost ").ends_with("$1.00"), "{stdout}");
}

#[tokio::test]
async fn the_json_of_each_command_carries_the_three_usage_fields() {
    let spent = spend(Some(1.42), true);
    let expected = json!({
        "input_tokens": 100, "cached_input_tokens": 0, "cache_write_input_tokens": 7,
        "output_tokens": 5, "cost_usd": 1.42, "cost_estimated": true
    });
    for (args, pointer) in [
        (vec!["task", "ls"], "/0/usage"),
        (vec!["task", "inspect", TASK], "/usage/total"),
        (vec!["session", "ls"], "/sessions/0/usage"),
        (vec!["session", "inspect", SESSION], "/usage"),
    ] {
        let mut args = args;
        args.extend(["--format", "json"]);
        let stdout = read(spent, &args).await;
        let json: Value = serde_json::from_str(&stdout).unwrap();
        assert_eq!(json.pointer(pointer), Some(&expected), "{args:?}: {stdout}");
    }
}
