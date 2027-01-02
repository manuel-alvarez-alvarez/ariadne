//! `task create` makes a task on a workflow (command-line-interface, "One model
//! for each step of a create" and "Step with no model in a create"), and with
//! `--parent` a subtask ("Subtask of task create", "Filters of the tree in task ls").
use std::sync::{Arc, Mutex};

use ariadne_api::tasks::{TaskDto, TaskRowDto};
use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};

const REPO: &str = "01JREPO0000000000000000000";
/// A repository whose default workflow is `specification`.
const SPECIFIED: &str = "01JSPEC0000000000000000000";
const GOAL: &str = "01jg0a10000000000000000000";
const PARENT: &str = "01jparent00000000000000000";
const SIBLING: &str = "01js1b1ng00000000000000000";
const CHILD: &str = "01jch1d0000000000000000000";

/// What the stub daemon was asked: `(method path, body or query)`.
type Seen = Arc<Mutex<Vec<(String, Value)>>>;

fn task() -> Value {
    json!({
        "id": "01JTASK0000000000000000000", "goal_id": null, "repo_id": REPO,
        "title": "t", "description": "", "status": "pending", "agents": [],
        "depends_on": [], "branch": "b", "worktree_path": null, "stalled": false,
        "merge_commit": null, "pr_url": null, "reason": null, "workflow": null,
        "steps": [], "usage": serde_json::to_value(ariadne_api::tasks::TaskUsageDto::default()).unwrap(), "created_at": "2026-01-01T00:00:00Z",
        "updated_at": "2026-01-01T00:00:00Z", "host": "local", "host_unreachable": false
    })
}

/// The task `id` of the stub daemon. `PARENT` waits for its two subtasks on
/// `plan`, and each other task is a subtask of it.
fn task_of(id: &str) -> Value {
    let mut task = task();
    task["id"] = id.into();
    task["status"] = "in_progress".into();
    if id == PARENT {
        task["title"] = "Ship the search".into();
        task["step"] = "plan".into();
        task["wait"] = "subtasks".into();
        task["subtasks"] = json!([{"step": "plan", "all": 2, "done": 1, "failed": 0}]);
        let step = |id: &str| {
            json!({"form": "agent", "id": id, "title": id, "description": "", "skills": [],
                   "ranks": [], "session": null, "gates": [], "subflow": null, "members": null})
        };
        let mut land = step("land");
        land["session"] = "develop".into();
        let mut plan = step("plan");
        plan["subflow"] = json!([step("develop"), step("review"), land]);
        task["steps"] = json!([plan]);
    } else {
        task["title"] = "Add the index".into();
        task["parent_id"] = PARENT.into();
        task["parent_step"] = "plan".into();
    }
    task
}

/// The catalog of the stub daemon: the two shipped workflows, one with a
/// parallel step, and one of a single step, `w`.
fn workflows() -> Value {
    let checks = "name: checks\nsteps:\n  - include: w\n  - id: checks\n    title: Checks\n    parallel:\n      - id: style\n        title: Style\n      - id: security\n        title: Security\n";
    let workflows: Vec<Value> = [
        ("checks", checks),
        (
            "develop-review-land",
            include_str!("../../ariadne-store/workflows/develop-review-land.yaml"),
        ),
        (
            "specification",
            include_str!("../../ariadne-store/workflows/specification.yaml"),
        ),
        ("w", "name: w\nsteps:\n  - id: build\n    title: Build\n"),
    ]
    .into_iter()
    .map(|(name, document)| {
        json!({"name": name, "description": null, "document": document, "builtin": false,
               "steps": [], "invalid": null, "created_at": "x", "updated_at": "x"})
    })
    .collect();
    json!(workflows)
}

/// The page of `GET /v1/tasks` under `query`: the subtasks of `PARENT` for
/// `parent`, the parent too for `tree`, and no task for each other query.
fn page(query: &Value) -> Value {
    let ids: &[&str] = match (query.get("tree"), query.get("parent")) {
        (Some(_), _) => &[CHILD, PARENT, SIBLING],
        (None, Some(_)) => &[CHILD, SIBLING],
        (None, None) => &[],
    };
    let tasks: Vec<TaskRowDto> = ids
        .iter()
        .map(|id| {
            let task: TaskDto = serde_json::from_value(task_of(id)).unwrap();
            TaskRowDto::of(task, "")
        })
        .collect();
    json!({"tasks": tasks, "next_cursor": null, "total": tasks.len()})
}

async fn daemon() -> (String, Seen, tokio::task::JoinHandle<()>) {
    let seen: Seen = Arc::default();
    let hosts = json!([{"name":"local","kind":"local","status":"ready","endpoint":"","error":null,
        "remote":null,"sync":{"state":"in_sync","error":null,"missing_repositories":[],"skipped_permissions":0}},
        {"name":"build","kind":"direct","status":"ready","endpoint":"http://127.0.0.1:1","error":null,
        "remote":null,"sync":{"state":"in_sync","error":null,"missing_repositories":[],"skipped_permissions":0}}]);
    let app = Router::new()
        .route(
            "/v1/tasks",
            post(
                |State(seen): State<Seen>, Json(body): Json<Value>| async move {
                    seen.lock().unwrap().push(("POST /v1/tasks".into(), body));
                    Json(task())
                },
            )
            .get(
                |State(seen): State<Seen>, Query(query): Query<Value>| async move {
                    let page = page(&query);
                    seen.lock().unwrap().push(("GET /v1/tasks".into(), query));
                    Json(page)
                },
            ),
        )
        .route(
            "/v1/tasks/{id}",
            get(|Path(id): Path<String>| async move { Json(task_of(&id)) }),
        )
        .route(
            &format!("/v1/goals/{GOAL}/tasks"),
            post(
                |State(seen): State<Seen>, Json(body): Json<Value>| async move {
                    seen.lock().unwrap().push(("POST goal tasks".into(), body));
                    Json(task())
                },
            ),
        )
        .route(
            "/v1/repositories",
            get(|| async {
                let repository = |id: &str, path: &str, workflow: &str| {
                    json!({"id": id, "path": path, "base_branch": "main",
                           "default_workflow": workflow, "description": null,
                           "permission_mode": "auto", "forge": null,
                           "created_at": "x", "updated_at": "x"})
                };
                Json(json!([
                    repository(REPO, "/work/api", "w"),
                    repository(SPECIFIED, "/work/specified", "specification"),
                ]))
            }),
        )
        .route("/v1/workflows", get(|| async { Json(workflows()) }))
        .route("/v1/hosts", get(move || async move { Json(hosts) }))
        .with_state(Arc::clone(&seen));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (endpoint, seen, server)
}

async fn ariadne(endpoint: &str, args: &[&str]) -> (Option<i32>, String, String) {
    let output = tokio::process::Command::new(env!("CARGO_BIN_EXE_ariadne"))
        .args(["--endpoint", endpoint])
        .args(args)
        .env("ARIADNE_TELEMETRY", "off")
        .env("NO_COLOR", "1")
        .output()
        .await
        .unwrap();
    (
        output.status.code(),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

fn body(seen: &Seen, key: &str) -> Value {
    seen.lock()
        .unwrap()
        .iter()
        .find(|(k, _)| k == key)
        .unwrap_or_else(|| panic!("no {key} was sent"))
        .1
        .clone()
}

/// The `(step, model)` of each agent that was sent.
fn staffing(sent: &Value) -> Vec<(&str, &str)> {
    sent["agents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|agent| {
            (
                agent["step"].as_str().unwrap(),
                agent["model"].as_str().unwrap(),
            )
        })
        .collect()
}

#[tokio::test]
async fn a_create_with_no_workflow_leaves_the_default_to_the_daemon() {
    let (endpoint, seen, server) = daemon().await;
    let (code, stdout, stderr) = ariadne(
        &endpoint,
        &[
            "task",
            "create",
            "--title",
            "Bump",
            "--repo",
            "/work/api",
            "--agent",
            "build:coding=claude-agent-acp:claude-opus-5@high",
        ],
    )
    .await;
    server.abort();
    assert_eq!(code, Some(0), "{stderr}");
    assert!(stdout.contains("01JTASK"), "{stdout}");
    let sent = body(&seen, "POST /v1/tasks");
    assert_eq!(sent["repo_id"], REPO);
    assert!(sent.get("workflow").is_none_or(Value::is_null), "{sent}");
    assert!(sent.get("host").is_none_or(Value::is_null), "{sent}");
    assert!(sent.get("issue_url").is_none(), "{sent}");
    assert_eq!(
        sent["agents"],
        json!([{"step": "build", "skills": ["coding"], "model": "claude-agent-acp:claude-opus-5", "effort": "high", "brief": null}])
    );
}

/// `--model` staffs each step and each member that takes an agent and has no
/// `--agent`: none for a step with a `session`, and none for a subflow.
#[tokio::test]
async fn a_model_flag_fills_the_steps_with_no_agent_flag() {
    let (endpoint, seen, server) = daemon().await;
    let (all, one) = ("codex-acp:o3", "claude-acp:opus");
    /// The flags of one create, and the step and the model of each agent it sends.
    type Case<'a> = (&'a [&'a str], &'a [(&'a str, &'a str)]);
    let cases: [Case; 4] = [
        (
            &["--repo", REPO, "--workflow", "specification"],
            &[
                ("specify", all),
                ("review-spec", all),
                ("plan", all),
                ("validate", all),
            ],
        ),
        (
            &[
                "--repo",
                SPECIFIED,
                "--agent",
                "review-spec=claude-acp:opus",
            ],
            &[
                ("review-spec", one),
                ("specify", all),
                ("plan", all),
                ("validate", all),
            ],
        ),
        (
            &["--repo", REPO, "--workflow", "checks"],
            &[("build", all), ("style", all), ("security", all)],
        ),
        (
            &["--parent", PARENT, "--title", "Add the index"],
            &[("develop", all), ("review", all)],
        ),
    ];
    for (args, expected) in cases {
        seen.lock().unwrap().clear();
        let mut line = vec!["task", "create", "-d", "Work", "--model", all];
        line.extend(["--effort", "high"]);
        line.extend(args);
        let (code, _, stderr) = ariadne(&endpoint, &line).await;
        assert_eq!(code, Some(0), "{line:?}: {stderr}");
        let sent = body(&seen, "POST /v1/tasks");
        assert_eq!(staffing(&sent), expected, "{line:?}");
        // The step gives the skills, and the effort goes with the model.
        for agent in sent["agents"].as_array().unwrap() {
            assert_eq!(agent["skills"], json!([]));
            let effort = match agent["model"] == all {
                true => json!("high"),
                false => Value::Null,
            };
            assert_eq!(agent["effort"], effort, "{line:?}: {agent}");
        }
    }
    server.abort();
}

#[tokio::test]
async fn a_missing_model_names_its_steps() {
    let (endpoint, seen, server) = daemon().await;
    let cases: [(&[&str], &str); 4] = [
        (
            &[
                "--repo",
                REPO,
                "--workflow",
                "specification",
                "--agent",
                "specify=codex-acp:o3",
                "--agent",
                "plan=codex-acp:o3",
            ],
            "no model for review-spec, validate —",
        ),
        (
            &["--repo", SPECIFIED],
            "no model for specify, review-spec, plan, validate —",
        ),
        (
            &["--repo", REPO, "--workflow", "checks"],
            "no model for build, style, security —",
        ),
        (
            &["--parent", PARENT, "--title", "x"],
            "no model for develop, review —",
        ),
    ];
    for (args, reason) in cases {
        let mut line = vec!["task", "create", "-d", "Work"];
        line.extend(args);
        let (code, _, stderr) = ariadne(&endpoint, &line).await;
        assert_eq!(code, Some(2), "{line:?}: {stderr}");
        assert!(stderr.contains(reason), "{line:?}: {stderr}");
    }
    server.abort();
    assert!(seen.lock().unwrap().is_empty(), "no create was sent");
}

#[tokio::test]
async fn a_workflow_staffs_each_column_and_a_host_goes_in_the_body() {
    let (endpoint, seen, server) = daemon().await;
    let (code, _, stderr) = ariadne(
        &endpoint,
        &[
            "--host",
            "build",
            "task",
            "create",
            "--title",
            "Fix",
            "--repo",
            REPO,
            "--workflow",
            "develop-review-land",
            "--agent",
            "develop=codex-acp:o3",
            "--agent",
            "review=codex-acp:o3",
        ],
    )
    .await;
    server.abort();
    assert_eq!(code, Some(0), "{stderr}");
    let sent = body(&seen, "POST /v1/tasks");
    assert_eq!(sent["workflow"], "develop-review-land");
    assert_eq!(sent["host"], "build");
    assert_eq!(sent["agents"][0]["step"], "develop");
    assert_eq!(sent["agents"][1]["step"], "review");
}

#[tokio::test]
async fn a_task_refuses_what_it_cannot_take() {
    let (endpoint, seen, server) = daemon().await;
    let cases: [(&[&str], Option<i32>, &str); 6] = [
        (&["--model", "codex-acp:o3"], Some(2), "needs --repo"),
        (
            &["--repo", REPO, "--depends-on", SIBLING],
            Some(2),
            "--depends-on needs --parent",
        ),
        (
            &["--repo", REPO, "--agent", "=codex-acp:o3"],
            Some(2),
            "no column",
        ),
        (
            &["--repo", REPO, "--model", "default"],
            Some(2),
            "`default` names no agent",
        ),
        (
            &["--repo", "/work/gone", "--model", "codex-acp:o3"],
            None,
            "/work/gone",
        ),
        (
            &[
                "--parent",
                PARENT,
                "--from-issue",
                "https://github.com/acme/widgets/issues/12",
            ],
            Some(2),
            "--from-issue",
        ),
    ];
    for (args, exit, reason) in cases {
        let mut line = vec!["task", "create", "--title", "x"];
        line.extend(args);
        let (code, _, stderr) = ariadne(&endpoint, &line).await;
        assert_ne!(code, Some(0), "{line:?}: {stderr}");
        assert!(exit.is_none() || code == exit, "{line:?}: {stderr}");
        assert!(stderr.contains(reason), "{line:?}: {stderr}");
    }
    server.abort();
    assert!(
        seen.lock().unwrap().is_empty(),
        "nothing reached the daemon"
    );
}

#[tokio::test]
async fn the_local_host_sends_no_host_in_the_body() {
    let (endpoint, seen, server) = daemon().await;
    let (code, _, stderr) = ariadne(
        &endpoint,
        &[
            "--host",
            "local",
            "task",
            "create",
            "--title",
            "x",
            "--repo",
            REPO,
            "--agent",
            "build=codex-acp:o3",
        ],
    )
    .await;
    server.abort();
    assert_eq!(code, Some(0), "{stderr}");
    let sent = body(&seen, "POST /v1/tasks");
    assert!(sent.get("host").is_none_or(Value::is_null), "{sent}");
}

#[tokio::test]
async fn a_goal_less_task_sends_its_base() {
    let (endpoint, seen, server) = daemon().await;
    let line = [
        "task",
        "create",
        "--title",
        "x",
        "--repo",
        REPO,
        "--agent",
        "build=codex-acp:o3",
    ];
    let mut named = line.to_vec();
    named.extend(["--base", "release/2.1"]);
    let (code, _, stderr) = ariadne(&endpoint, &named).await;
    assert_eq!(code, Some(0), "{stderr}");
    assert_eq!(body(&seen, "POST /v1/tasks")["base_branch"], "release/2.1");

    seen.lock().unwrap().clear();
    let (code, _, stderr) = ariadne(&endpoint, &line).await;
    server.abort();
    assert_eq!(code, Some(0), "{stderr}");
    let sent = body(&seen, "POST /v1/tasks");
    assert!(sent.get("base_branch").is_none(), "{sent}");
}

#[tokio::test]
async fn a_goal_task_takes_no_base_flag() {
    let (endpoint, seen, server) = daemon().await;
    let (code, _, stderr) = ariadne(
        &endpoint,
        &[
            "task",
            "create",
            GOAL,
            "--title",
            "x",
            "--agent",
            "develop=codex-acp:o3",
            "--base",
            "feature/search",
        ],
    )
    .await;
    server.abort();
    assert_eq!(code, Some(2), "{stderr}");
    assert!(
        stderr.contains("a task of a goal uses the base of its goal"),
        "{stderr}"
    );
    assert!(
        seen.lock().unwrap().is_empty(),
        "nothing reached the daemon"
    );
}

#[tokio::test]
async fn ls_refuses_a_goal_together_with_no_goal() {
    let (endpoint, seen, server) = daemon().await;
    let (code, _, stderr) = ariadne(&endpoint, &["task", "ls", "--goal", GOAL, "--no-goal"]).await;
    server.abort();
    assert_eq!(code, Some(2), "{stderr}");
    assert!(stderr.contains("--no-goal"), "{stderr}");
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_task_in_a_goal_is_created_as_before() {
    let (endpoint, seen, server) = daemon().await;
    let (code, _, stderr) = ariadne(
        &endpoint,
        &[
            "task",
            "create",
            GOAL,
            "--title",
            "x",
            "--agent",
            "develop=codex-acp:o3",
        ],
    )
    .await;
    server.abort();
    assert_eq!(code, Some(0), "{stderr}");
    assert_eq!(
        body(&seen, "POST goal tasks")["agents"][0]["step"],
        "develop"
    );
}

#[tokio::test]
async fn ls_no_goal_asks_for_the_goal_less_tasks() {
    let (endpoint, seen, server) = daemon().await;
    let (code, _, stderr) = ariadne(&endpoint, &["task", "ls", "--no-goal"]).await;
    server.abort();
    assert_eq!(code, Some(0), "{stderr}");
    assert_eq!(body(&seen, "GET /v1/tasks")["no_goal"], "true");
}

#[tokio::test]
async fn a_subtask_names_its_parent() {
    let (endpoint, seen, server) = daemon().await;
    let line = [
        "task",
        "create",
        "--parent",
        PARENT,
        "--title",
        "Add the index",
        "-d",
        "Index the titles",
        "--agent",
        "develop=codex-acp:o3",
        "--agent",
        "review=codex-acp:o3",
    ];
    let (code, stdout, stderr) = ariadne(&endpoint, &line).await;
    assert_eq!(code, Some(0), "{stderr}");
    assert!(stdout.contains("01JTASK"), "{stdout}");
    let sent = body(&seen, "POST /v1/tasks");
    assert_eq!(sent["parent_id"], PARENT);
    assert_eq!(sent["title"], "Add the index");
    assert_eq!(sent["description"], "Index the titles");
    assert_eq!(sent["agents"][0]["step"], "develop");
    assert_eq!(sent["agents"][1]["step"], "review");
    // The parent gives each of these, and the daemon refuses an unknown key.
    for key in [
        "repo_id",
        "base_branch",
        "parent_step",
        "depends_on",
        "goal_id",
    ] {
        assert!(sent.get(key).is_none(), "{key}: {sent}");
    }
    assert!(sent.get("workflow").is_none_or(Value::is_null), "{sent}");
    assert!(sent.get("host").is_none_or(Value::is_null), "{sent}");

    // A step, a dependency and a host go in the body beside the parent.
    seen.lock().unwrap().clear();
    let mut named = vec!["--host", "build"];
    named.extend(line);
    named.extend(["--parent-step", "plan", "--depends-on", SIBLING]);
    let (code, _, stderr) = ariadne(&endpoint, &named).await;
    assert_eq!(code, Some(0), "{stderr}");
    let sent = body(&seen, "POST /v1/tasks");
    assert_eq!(sent["parent_id"], PARENT);
    assert_eq!(sent["parent_step"], "plan");
    assert_eq!(sent["depends_on"], json!([SIBLING]));
    assert_eq!(sent["host"], "build");

    // `local` is a choice too: with no host, a subtask can go to a free one.
    seen.lock().unwrap().clear();
    let mut here = vec!["--host", "local"];
    here.extend(line);
    let (code, _, stderr) = ariadne(&endpoint, &here).await;
    server.abort();
    assert_eq!(code, Some(0), "{stderr}");
    assert_eq!(body(&seen, "POST /v1/tasks")["host"], "local");
}

#[tokio::test]
async fn a_subtask_refuses_what_its_parent_gives() {
    let (endpoint, seen, server) = daemon().await;
    let cases: [(&[&str], &str); 5] = [
        (
            &["--title", "x", "--repo", REPO],
            "--repo is not for a subtask",
        ),
        (
            &["--title", "x", "--workflow", "w"],
            "--workflow is not for a subtask",
        ),
        (
            &["--title", "x", "--base", "feature/search"],
            "--base is not for a subtask: a subtask starts from the branch of its parent",
        ),
        (&[], "a subtask needs --title"),
        (&["--title", " "], "a subtask needs --title"),
    ];
    for (args, reason) in cases {
        let mut line = vec![
            "task",
            "create",
            "--parent",
            PARENT,
            "--agent",
            "develop=codex-acp:o3",
        ];
        line.extend(args);
        let (code, _, stderr) = ariadne(&endpoint, &line).await;
        assert_eq!(code, Some(2), "{line:?}: {stderr}");
        assert!(stderr.contains(reason), "{line:?}: {stderr}");
    }
    // A goal has no subtask, and a step needs its parent.
    for line in [
        &["task", "create", GOAL, "--parent", PARENT, "--title", "x"][..],
        &["task", "create", "--parent-step", "plan", "--title", "x"][..],
    ] {
        let mut line = line.to_vec();
        line.extend(["--agent", "develop=codex-acp:o3"]);
        let (code, _, stderr) = ariadne(&endpoint, &line).await;
        assert_eq!(code, Some(2), "{line:?}: {stderr}");
        assert!(stderr.contains("--parent"), "{line:?}: {stderr}");
    }
    server.abort();
    assert!(
        seen.lock().unwrap().is_empty(),
        "nothing reached the daemon"
    );
}

#[tokio::test]
async fn ls_sends_each_filter_of_the_tree() {
    let (endpoint, seen, server) = daemon().await;
    let cases: [(&[&str], &str, &str); 3] = [
        (&["--tree", PARENT], "tree", PARENT),
        (&["--parent", PARENT], "parent", PARENT),
        (&["--top"], "top", "true"),
    ];
    for (args, key, value) in cases {
        seen.lock().unwrap().clear();
        let mut line = vec!["task", "ls"];
        line.extend(args);
        let (code, _, stderr) = ariadne(&endpoint, &line).await;
        assert_eq!(code, Some(0), "{line:?}: {stderr}");
        let query = body(&seen, "GET /v1/tasks");
        assert_eq!(query[key], value, "{line:?}: {query}");
        for other in ["tree", "parent", "top"] {
            assert!(
                other == key || query.get(other).is_none(),
                "{line:?}: {query}"
            );
        }
    }
    server.abort();
}

#[tokio::test]
async fn ls_refuses_top_together_with_parent() {
    let (endpoint, seen, server) = daemon().await;
    let (code, _, stderr) = ariadne(&endpoint, &["task", "ls", "--top", "--parent", PARENT]).await;
    server.abort();
    assert_eq!(code, Some(2), "{stderr}");
    assert!(stderr.contains("--top"), "{stderr}");
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_tree_lists_each_subtask_below_its_parent() {
    let (endpoint, _seen, server) = daemon().await;
    let line = ["task", "ls", "--tree", PARENT];
    let (code, stdout, stderr) = ariadne(&endpoint, &line).await;
    assert_eq!(code, Some(0), "{stderr}");
    let rows: Vec<&str> = stdout.lines().skip(1).collect();
    let ids: Vec<&str> = rows
        .iter()
        .filter_map(|row| row.split_whitespace().next())
        .collect();
    assert_eq!(ids, [PARENT, SIBLING, CHILD], "{stdout}");
    assert!(rows[0].contains(" Ship the search "), "{stdout}");
    assert!(rows[0].contains(" plan 1/2 "), "{stdout}");
    let title = rows[0].find("Ship the search").unwrap();
    for row in &rows[1..] {
        assert_eq!(row.find("Add the index"), Some(title + 2), "{stdout}");
    }

    // The JSON keeps the order of the list, the newest task first.
    let mut json = line.to_vec();
    json.extend(["--format", "json"]);
    let (code, stdout, stderr) = ariadne(&endpoint, &json).await;
    assert_eq!(code, Some(0), "{stderr}");
    let listed: Value = serde_json::from_str(&stdout).unwrap();
    let ids: Vec<&str> = listed
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|task| task["id"].as_str())
        .collect();
    assert_eq!(ids, [SIBLING, PARENT, CHILD], "{stdout}");
    assert_eq!(listed[0]["parent_id"], PARENT);
    assert_eq!(listed[2]["parent_id"], PARENT);

    // A list with the parent left out has no indent.
    let (code, stdout, stderr) = ariadne(&endpoint, &["task", "ls", "--parent", PARENT]).await;
    server.abort();
    assert_eq!(code, Some(0), "{stderr}");
    let header = stdout.lines().next().unwrap().find("TITLE").unwrap();
    for row in stdout.lines().skip(1) {
        assert_eq!(row.find("Add the index"), Some(header), "{stdout}");
    }
}

#[tokio::test]
async fn inspect_names_the_parent_and_the_subtasks() {
    let (endpoint, seen, server) = daemon().await;
    let (code, stdout, stderr) = ariadne(&endpoint, &["task", "inspect", CHILD]).await;
    assert_eq!(code, Some(0), "{stderr}");
    assert!(
        stdout.contains(&format!("{PARENT} · Ship the search\n")),
        "{stdout}"
    );
    assert!(
        seen.lock().unwrap().is_empty(),
        "a task with no subtask reads no list"
    );

    let (code, stdout, stderr) = ariadne(&endpoint, &["task", "inspect", PARENT]).await;
    server.abort();
    assert_eq!(code, Some(0), "{stderr}");
    assert!(stdout.contains("subtasks (1/2)\n"), "{stdout}");
    for id in [CHILD, SIBLING] {
        assert!(
            stdout.contains(&format!("{id} · Add the index · in_progress · -\n")),
            "{stdout}"
        );
    }
    assert_eq!(body(&seen, "GET /v1/tasks")["parent"], PARENT);
}

#[tokio::test]
async fn cancel_counts_the_tree_before_it_asks() {
    let (endpoint, seen, server) = daemon().await;
    // The test has no terminal, so the question is refused after the count.
    let (code, _, stderr) = ariadne(&endpoint, &["task", "cancel", PARENT]).await;
    server.abort();
    assert_eq!(code, Some(2), "{stderr}");
    assert!(stderr.contains("without --yes"), "{stderr}");
    assert_eq!(body(&seen, "GET /v1/tasks")["tree"], PARENT);
}
