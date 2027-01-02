//! Worker tasks retain source context without a worker task for its parent.
use crate::common::{
    TIMEOUT, as_session, eventually, eventually_some, get, harness, patch_json, post_json,
    put_json, test_pin, with_forge_enabled,
};
use ariadne_core::Landing;
use axum::http::StatusCode;
use serde_json::{Value, json};

const TASK: &str = "01arz3ndektsv4rrffq69g5fat";
const PARENT: &str = "01arz3ndektsv4rrffq69g5fav";

fn draft(repo: &str) -> Value {
    json!({"repo_id": repo, "title": "Remote work", "description": "Keep source context",
        "landing": "merge",
        "source_daemon_id": "source-daemon",
        "parent": {"id": PARENT, "title": "Source parent", "step": "plan"},
        "workflow": {"name": "saved-workflow", "steps": [
            {"id":"develop", "title":"Develop", "description":"Build", "skills":["coding"], "ranks":[], "gate":null}]},
        "agents": [{"step":"develop", "model":test_pin().model}]})
}

#[tokio::test]
async fn a_remote_task_keeps_the_session_key_of_its_columns() {
    let h = harness().await;
    let repo = h.repository(&h.at("repo")).await;
    let mut body = draft(&repo.id);
    body["workflow"]["steps"] = json!([
        {"id":"develop", "title":"Develop", "description":"Build", "skills":["coding"], "ranks":[], "session":null, "gate":null},
        {"id":"check", "title":"Check", "description":"Check", "skills":["coding"], "ranks":[], "session":"develop", "gate":null}]);
    // A column with `session:` takes no agent (workflows, "No agent for a
    // session column").
    body["agents"] = json!([{"step":"develop", "model":test_pin().model}]);
    let task: Value = h
        .json(
            put_json(&format!("/v1/remote-tasks/{TASK}"), body),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(task["steps"][1]["session"], "develop", "{task}");
    let stored = h
        .store
        .task_steps(&h.store.get_task(TASK).await.unwrap())
        .await
        .unwrap();
    assert_eq!(stored[0].session, None);
    assert_eq!(stored[1].session.as_deref(), Some("develop"));
}

/// A source of the release before sends one `gate` for each column, and its
/// stored request has the same form after the upgrade. A repeat of it is the
/// same request.
#[tokio::test]
async fn a_repeat_of_a_request_of_the_release_before_answers_the_same_task() {
    use sqlx::Connection;
    let h = harness().await;
    let repo = h.repository(&h.at("repo")).await;
    let path = format!("/v1/remote-tasks/{TASK}");
    let mut body = draft(&repo.id);
    body["workflow"]["steps"][0]["gate"] = json!("committed");
    let created: Value = h
        .json(put_json(&path, body.clone()), StatusCode::CREATED)
        .await;
    assert_eq!(created["steps"][0]["gates"], json!(["committed"]));

    let options = sqlx::sqlite::SqliteConnectOptions::new().filename(h.at("test.db"));
    let mut db = sqlx::SqliteConnection::connect_with(&options)
        .await
        .unwrap();
    let stored: String =
        sqlx::query_scalar("SELECT request FROM remote_task_contexts WHERE task_id = ?")
            .bind(TASK)
            .fetch_one(&mut db)
            .await
            .unwrap();
    let mut before: Value = serde_json::from_str(&stored).unwrap();
    let step = before["workflow"]["steps"][0].as_object_mut().unwrap();
    for field in ["form", "gates", "subflow", "members"] {
        step.remove(field).unwrap();
    }
    step.insert("gate".into(), json!("committed"));
    sqlx::query("UPDATE remote_task_contexts SET request = ? WHERE task_id = ?")
        .bind(before.to_string())
        .bind(TASK)
        .execute(&mut db)
        .await
        .unwrap();

    let repeated: Value = h.json(put_json(&path, body.clone()), StatusCode::OK).await;
    assert_eq!(repeated["id"], created["id"]);
    body["workflow"]["steps"][0]["gate"] = json!("merged");
    h.error(put_json(&path, body), StatusCode::CONFLICT).await;
}

#[tokio::test]
async fn a_remote_draft_has_context_without_a_worker_task_for_its_parent() {
    let h = harness().await;
    let repo = h.repository(&h.at("repo")).await;
    let protocol: Value = h.get("/v1/remote-tasks/protocol").await;
    assert_eq!(protocol["protocol"], "remote-tasks-v1");
    let path = format!("/v1/remote-tasks/{TASK}");
    let task: Value = h
        .json(put_json(&path, draft(&repo.id)), StatusCode::CREATED)
        .await;
    assert_eq!(task["id"], TASK);
    assert_eq!(task["parent_id"], PARENT);
    assert_eq!(
        task["execution_context"]["source_parent"]["title"],
        "Source parent"
    );
    assert_eq!(
        task["execution_context"]["execution_owner"],
        protocol["daemon_id"]
    );
    assert_eq!(task["execution_context"]["authorized"], false);
    let repeated: Value = h
        .json(put_json(&path, draft(&repo.id)), StatusCode::OK)
        .await;
    assert_eq!(task, repeated);
    h.json::<Value>(get(&format!("/v1/tasks/{PARENT}")), StatusCode::NOT_FOUND)
        .await;
    let reopened = ariadne_store::Store::open(h.at("test.db")).await.unwrap();
    assert_eq!(reopened.daemon_id().await.unwrap(), protocol["daemon_id"]);
    assert!(
        reopened
            .remote_task_context(TASK)
            .await
            .unwrap()
            .unwrap()
            .authorized_revision
            .is_none()
    );
    let read: Value = h.get(&format!("/v1/tasks/{TASK}")).await;
    assert_eq!(read["execution_context"]["authorized"], false);
}

/// The worker has no task for the parent, so the title that the draft named is
/// the one a reader of this host gets (http-api-event-stream-and-usage, "Title
/// of the parent of a remote task").
#[tokio::test]
async fn a_worker_answers_the_title_of_the_parent_of_a_task() {
    let h = harness().await;
    let repo = h.repository(&h.at("theirs")).await;
    let path = format!("/v1/remote-tasks/{TASK}");
    let made: Value = h
        .json(put_json(&path, draft(&repo.id)), StatusCode::CREATED)
        .await;
    assert_eq!(made["parent_title"], "Source parent");
    let read: Value = h.get(&format!("/v1/tasks/{TASK}")).await;
    assert_eq!(read["parent_title"], "Source parent");

    let mut alone = draft(&repo.id);
    alone["parent"] = Value::Null;
    let other = "01arz3ndektsv4rrffq69g5fa1";
    let made: Value = h
        .json(
            put_json(&format!("/v1/remote-tasks/{other}"), alone),
            StatusCode::CREATED,
        )
        .await;
    assert!(made["parent_title"].is_null(), "{made}");

    // A client reads the parent that is here by its id.
    let cast = h.cast().await;
    let here: Value = h.get(&format!("/v1/tasks/{}", cast.task.id)).await;
    assert_eq!(here["parent_id"], cast.parent.id.as_str());
    assert!(here["parent_title"].is_null(), "{here}");
}

/// What a source of the release before reads from the report of a far task.
#[derive(serde::Deserialize)]
struct OlderReport {
    goal_id: Option<String>,
    status: String,
    step: Option<String>,
    reason: Option<String>,
    branch: String,
    pr_url: Option<String>,
    merge_commit: Option<String>,
    execution_context: OlderContext,
}

#[derive(serde::Deserialize)]
struct OlderContext {
    source_goal: Option<OlderGoal>,
}

#[derive(serde::Deserialize)]
struct OlderGoal {
    daemon_id: String,
    goal_id: String,
    title: String,
    description: String,
}

/// A far task of a source of the release before runs on after the update of
/// this worker. That source checks the goal it named on each report
/// (http-api-event-stream-and-usage, "Report of a far task between two
/// releases").
#[tokio::test]
async fn an_older_source_reads_a_new_report() {
    use sqlx::Connection;
    const MERGED: &str = "9fceb02d0ae598e95dc970b74767f19372d61af8";

    let h = harness().await;
    let repo = h.repository(&h.at("repo")).await;
    let path = format!("/v1/remote-tasks/{TASK}");
    let mut body = draft(&repo.id);
    body.as_object_mut().unwrap().remove("parent");
    h.json::<Value>(put_json(&path, body), StatusCode::CREATED)
        .await;

    // The request that the release before stored for this copy.
    let options = sqlx::sqlite::SqliteConnectOptions::new().filename(h.at("test.db"));
    let mut db = sqlx::SqliteConnection::connect_with(&options)
        .await
        .unwrap();
    let stored: String =
        sqlx::query_scalar("SELECT request FROM remote_task_contexts WHERE task_id = ?")
            .bind(TASK)
            .fetch_one(&mut db)
            .await
            .unwrap();
    let mut before: Value = serde_json::from_str(&stored).unwrap();
    let fields = before.as_object_mut().unwrap();
    for field in ["landing", "source_daemon_id"] {
        fields.remove(field).unwrap();
    }
    fields.insert(
        "source_goal".into(),
        json!({"daemon_id": "source-daemon", "goal_id": PARENT, "title": "Source goal",
               "description": "Source instructions"}),
    );
    sqlx::query("UPDATE remote_task_contexts SET request = ? WHERE task_id = ?")
        .bind(before.to_string())
        .bind(TASK)
        .execute(&mut db)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE tasks SET status = 'failed', step = 'develop',
                          pr_url = 'https://github.com/acme/widgets/pull/1', merge_commit = ?
         WHERE id = ?",
    )
    .bind(MERGED)
    .bind(TASK)
    .execute(&mut db)
    .await
    .unwrap();
    // An end that says why, which is what a report gives as its reason.
    sqlx::query(
        "INSERT INTO task_transitions (id, task_id, from_status, to_status, actor, reason, created_at)
         VALUES ('zz', ?, 'in_progress', 'failed', 'agent', 'It did not build.', '2027-01-01T00:00:00Z')",
    )
    .bind(TASK)
    .execute(&mut db)
    .await
    .unwrap();

    let report: OlderReport = h.get(&format!("/v1/tasks/{TASK}")).await;
    assert_eq!(report.goal_id.as_deref(), Some(PARENT));
    assert_eq!(report.status, "failed");
    assert_eq!(report.step.as_deref(), Some("develop"));
    assert_eq!(report.reason.as_deref(), Some("It did not build."));
    assert!(!report.branch.is_empty());
    assert_eq!(
        report.pr_url.as_deref(),
        Some("https://github.com/acme/widgets/pull/1")
    );
    assert_eq!(report.merge_commit.as_deref(), Some(MERGED));
    let named = report.execution_context.source_goal.unwrap();
    assert_eq!(
        (named.daemon_id.as_str(), named.goal_id.as_str()),
        ("source-daemon", PARENT)
    );
    assert_eq!(
        (named.title.as_str(), named.description.as_str()),
        ("Source goal", "Source instructions")
    );
}

#[tokio::test]
async fn authorization_starts_one_saved_workflow_without_a_source_connection() {
    let h = harness().scheduler().await;
    let repo = h.repository(&h.git_repo("repo")).await;
    with_forge_enabled(&h, &repo, false).await;
    let path = format!("/v1/remote-tasks/{TASK}");
    h.json::<Value>(put_json(&path, draft(&repo.id)), StatusCode::CREATED)
        .await;
    h.flush_scheduler().await;
    let blocked: Value = h.get(&format!("/v1/tasks/{TASK}")).await;
    assert_eq!(blocked["status"], "pending");
    assert!(blocked["worktree_path"].is_null());
    let auth = format!("{path}/authorize");
    h.json::<Value>(post_json(&auth, json!({"revision":1})), StatusCode::OK)
        .await;
    h.json::<Value>(post_json(&auth, json!({"revision":1})), StatusCode::OK)
        .await;
    let running = eventually_some(TIMEOUT, "remote agent session", async || {
        let task: Value = h.get(&format!("/v1/tasks/{TASK}")).await;
        assert_ne!(task["status"], "failed", "{task}");
        task["agents"][0]["session_id"]
            .as_str()
            .map(|_| task.clone())
    })
    .await;
    assert_eq!(running["step"], "develop");
    let session = running["agents"][0]["session_id"].as_str().unwrap();
    let observed: Value = h.get(&format!("/v1/sessions/{session}")).await;
    assert_eq!(observed["task_id"], TASK);
    h.store
        .upsert_session_usage(
            session,
            "remote-transcript",
            ariadne_core::TokenUsage {
                input_tokens: 12,
                cached_input_tokens: 3,
                output_tokens: 4,
                ..ariadne_core::TokenUsage::default()
            },
        )
        .await
        .unwrap();
    let cost: Value = h.get(&format!("/v1/tasks/{TASK}")).await;
    assert_eq!(cost["usage"]["total"]["input_tokens"], 12);
    let (status, diff) = h.send(get(&format!("/v1/tasks/{TASK}/diff"))).await;
    assert_eq!(status, StatusCode::OK);
    assert!(diff.is_empty());
    h.json::<Value>(
        as_session(
            &format!("/v1/tasks/{TASK}/step/complete"),
            session,
            json!({"reason":"The saved column is complete."}),
        ),
        StatusCode::OK,
    )
    .await;
    let ended: Value = h.get(&format!("/v1/tasks/{TASK}")).await;
    assert_eq!(ended["status"], "finished");
    let history: Vec<Value> = h.get(&format!("/v1/tasks/{TASK}/transitions")).await;
    assert_eq!(
        history
            .iter()
            .filter(|t| t["to_status"] == "in_progress")
            .count(),
        1
    );
}

#[tokio::test]
async fn draft_edits_invalidate_old_authorization_and_cancellation_is_final() {
    let h = harness().await;
    let repo = h.repository(&h.at("repo")).await;
    let path = format!("/v1/remote-tasks/{TASK}");
    h.json::<Value>(put_json(&path, draft(&repo.id)), StatusCode::CREATED)
        .await;
    h.json::<Value>(
        patch_json(
            &format!("/v1/tasks/{TASK}"),
            json!({"title":"Updated draft"}),
        ),
        StatusCode::OK,
    )
    .await;
    h.json::<Value>(
        post_json(&format!("{path}/authorize"), json!({"revision":1})),
        StatusCode::CONFLICT,
    )
    .await;
    h.json::<Value>(
        post_json(
            &format!("/v1/tasks/{TASK}/transitions"),
            json!({"to":"cancelled"}),
        ),
        StatusCode::OK,
    )
    .await;
    h.json::<Value>(
        post_json(&format!("{path}/authorize"), json!({"revision":2})),
        StatusCode::CONFLICT,
    )
    .await;
}

#[tokio::test]
async fn simultaneous_creation_and_authorization_keep_one_task_and_one_start() {
    let h = harness().await;
    let repo = h.repository(&h.at("repo")).await;
    let path = format!("/v1/remote-tasks/{TASK}");
    let (first, second) = tokio::join!(
        h.send(put_json(&path, draft(&repo.id))),
        h.send(put_json(&path, draft(&repo.id)))
    );
    let mut statuses = [first.0.as_u16(), second.0.as_u16()];
    statuses.sort();
    assert_eq!(statuses, [200, 201]);
    let auth = format!("{path}/authorize");
    let (first, second) = tokio::join!(
        h.send(post_json(&auth, json!({"revision":1}))),
        h.send(post_json(&auth, json!({"revision":1})))
    );
    assert_eq!(first.0, StatusCode::OK);
    assert_eq!(second.0, StatusCode::OK);
    let history: Vec<Value> = h.get(&format!("/v1/tasks/{TASK}/transitions")).await;
    assert_eq!(history.len(), 1);
    assert_eq!(
        h.store.list_tasks(Default::default()).await.unwrap().len(),
        1
    );
    let mut conflicting = draft(&repo.id);
    conflicting["title"] = json!("Another task");
    h.json::<Value>(put_json(&path, conflicting), StatusCode::CONFLICT)
        .await;
}

#[tokio::test]
async fn an_incomplete_draft_can_be_staffed_and_authorized_after_restart() {
    let h = harness().await;
    let repo = h.repository(&h.at("repo")).await;
    let mut body = draft(&repo.id);
    body["agents"] = json!([]);
    let path = format!("/v1/remote-tasks/{TASK}");
    h.json::<Value>(put_json(&path, body.clone()), StatusCode::CREATED)
        .await;
    h.json::<Value>(
        post_json(&format!("{path}/authorize"), json!({"revision":1})),
        StatusCode::BAD_REQUEST,
    )
    .await;
    h.json::<Value>(
        patch_json(
            &format!("/v1/tasks/{TASK}"),
            json!({"agents":draft(&repo.id)["agents"]}),
        ),
        StatusCode::OK,
    )
    .await;
    let repeated: Value = h.json(put_json(&path, body), StatusCode::OK).await;
    assert_eq!(repeated["agents"].as_array().unwrap().len(), 1);
    assert_eq!(repeated["execution_context"]["revision"], 2);
    let reopened = ariadne_store::Store::open(h.at("test.db")).await.unwrap();
    assert_eq!(
        reopened
            .authorize_remote_task(TASK, 2, None)
            .await
            .unwrap()
            .status,
        "ready"
    );
    let again = ariadne_store::Store::open(h.at("test.db")).await.unwrap();
    assert_eq!(
        again
            .remote_task_context(TASK)
            .await
            .unwrap()
            .unwrap()
            .authorized_revision,
        Some(2)
    );
}

#[tokio::test]
async fn saved_columns_keep_their_gates_and_a_failed_task_can_retry() {
    saved_columns(false).await;
}

#[tokio::test]
async fn parentless_remote_columns_keep_their_gates_and_can_retry() {
    saved_columns(true).await;
}

async fn saved_columns(parentless: bool) {
    let h = harness().scheduler().await;
    let repo = h.repository(&h.git_repo("repo")).await;
    with_forge_enabled(&h, &repo, false).await;
    let mut body = draft(&repo.id);
    if parentless {
        body["parent"] = Value::Null;
    }

    body["workflow"]["steps"][0]["gate"] = json!("committed");
    body["workflow"]["steps"].as_array_mut().unwrap().push(json!({
        "id":"inspect", "title":"Inspect", "description":"Inspect the saved change", "skills":["code-review"], "ranks":[], "gate":null}));
    body["agents"]
        .as_array_mut()
        .unwrap()
        .push(json!({"step":"inspect", "model":test_pin().model}));
    let path = format!("/v1/remote-tasks/{TASK}");
    h.json::<Value>(put_json(&path, body), StatusCode::CREATED)
        .await;
    h.json::<Value>(
        post_json(&format!("{path}/authorize"), json!({"revision":1})),
        StatusCode::OK,
    )
    .await;
    let running = eventually_some(TIMEOUT, "first saved column", async || {
        let task: Value = h.get(&format!("/v1/tasks/{TASK}")).await;
        (task["agents"][0]["session_id"].is_string() && task["worktree_path"].is_string())
            .then_some(task)
    })
    .await;
    let session = running["agents"][0]["session_id"].as_str().unwrap();
    let complete = format!("/v1/tasks/{TASK}/step/complete");
    h.json::<Value>(
        as_session(
            &complete,
            session,
            json!({"reason":"Check the commit gate."}),
        ),
        StatusCode::CONFLICT,
    )
    .await;
    let worktree = std::path::Path::new(running["worktree_path"].as_str().unwrap());
    crate::common::sh(worktree, "echo change > remote.txt");
    crate::common::sh(worktree, "git add remote.txt");
    crate::common::sh(
        worktree,
        "git -c user.name=Test -c user.email=test@test commit -m 'feat(core): add the remote change'",
    );
    h.json::<Value>(
        as_session(
            &complete,
            session,
            json!({"reason":"The change is committed."}),
        ),
        StatusCode::OK,
    )
    .await;
    let inspect = eventually_some(TIMEOUT, "second saved column", async || {
        let task: Value = h.get(&format!("/v1/tasks/{TASK}")).await;
        task["agents"][1]["session_id"]
            .as_str()
            .map(|_| task.clone())
    })
    .await;
    assert_eq!(inspect["step"], "inspect");
    h.json::<Value>(
        as_session(
            &format!("/v1/tasks/{TASK}/step/fail"),
            inspect["agents"][1]["session_id"].as_str().unwrap(),
            json!({"reason":"Revise the change."}),
        ),
        StatusCode::OK,
    )
    .await;
    let returned: Value = h.get(&format!("/v1/tasks/{TASK}")).await;
    assert_eq!(returned["step"], "develop");
    h.json::<Value>(
        as_session(
            &format!("/v1/tasks/{TASK}/transitions"),
            session,
            json!({"to":"failed", "reason":"A retry is required."}),
        ),
        StatusCode::OK,
    )
    .await;
    h.json::<Value>(
        post_json(&format!("/v1/tasks/{TASK}/retry"), json!({})),
        StatusCode::OK,
    )
    .await;
    let retried: Value = h.get(&format!("/v1/tasks/{TASK}")).await;
    assert!(
        retried["execution_context"]["authorized"]
            .as_bool()
            .unwrap()
    );
}

#[tokio::test]
async fn the_remote_protocol_and_context_are_in_the_published_schema() {
    let h = harness().await;
    let doc: Value = h.get("/api-docs/openapi.json").await;
    assert!(doc["paths"]["/v1/remote-tasks/protocol"]["get"].is_object());
    assert!(doc["paths"]["/v1/remote-tasks/{id}"]["put"].is_object());
    assert!(doc["paths"]["/v1/remote-tasks/{id}/authorize"]["post"].is_object());
    assert!(doc["components"]["schemas"]["TaskDto"]["properties"]["execution_context"].is_object());
    let snapshot: Value =
        serde_json::from_str(include_str!("../../../../ui/openapi.json")).unwrap();
    for path in [
        "/v1/remote-tasks/protocol",
        "/v1/remote-tasks/{id}",
        "/v1/remote-tasks/{id}/authorize",
        "/v1/remote-tasks/{id}/dependency-failure",
        "/v1/remote-tasks/{id}/retry-dependency",
    ] {
        assert_eq!(doc["paths"][path], snapshot["paths"][path]);
    }
    for name in [
        "TaskDto",
        "CreateRemoteTaskRequest",
        "RemoteTaskParent",
        "AuthorizeRemoteTaskRequest",
        "RemoteTaskProtocol",
        "FailRemoteDependencyRequest",
        "RetryRemoteDependencyRequest",
        "TaskExecutionContext",
        "TaskWorkflowContext",
    ] {
        assert_eq!(
            doc["components"]["schemas"][name],
            snapshot["components"]["schemas"][name]
        );
    }
}

#[tokio::test]
async fn source_dependency_controls_are_audited_repeatable_and_fenced_by_draft_revision() {
    let h = harness().await;
    let repo = h.repository(&h.at("repo")).await;
    let path = format!("/v1/remote-tasks/{TASK}");
    h.json::<Value>(put_json(&path, draft(&repo.id)), StatusCode::CREATED)
        .await;
    let failure =
        json!({"revision":1,"operation_id":"dependency-attempt-1","reason":"dependency failed"});
    let failed: Value = h
        .json(
            post_json(&format!("{path}/dependency-failure"), failure.clone()),
            StatusCode::OK,
        )
        .await;
    assert_eq!(failed["status"], "failed");
    assert_eq!(failed["reason"], "dependency failed");
    assert_eq!(failed["execution_context"]["revision"], 2);
    h.json::<Value>(
        post_json(&format!("{path}/dependency-failure"), failure.clone()),
        StatusCode::OK,
    )
    .await;
    let history: Vec<Value> = h.get(&format!("/v1/tasks/{TASK}/transitions")).await;
    assert_eq!(history.len(), 1);
    h.json::<Value>(
        post_json(&format!("{path}/authorize"), json!({"revision":1})),
        StatusCode::CONFLICT,
    )
    .await;
    let retry = json!({"revision":2,"operation_id":"dependency-attempt-1"});
    let pending: Value = h
        .json(
            post_json(&format!("{path}/retry-dependency"), retry.clone()),
            StatusCode::OK,
        )
        .await;
    assert_eq!(pending["status"], "pending");
    assert_eq!(pending["execution_context"]["revision"], 3);
    assert_eq!(pending["execution_context"]["authorized"], false);
    h.json::<Value>(
        post_json(&format!("{path}/retry-dependency"), retry.clone()),
        StatusCode::OK,
    )
    .await;
    h.json::<Value>(
        post_json(
            &format!("{path}/dependency-failure"),
            json!({"revision":1,"operation_id":"stale-operation","reason":"stale"}),
        ),
        StatusCode::CONFLICT,
    )
    .await;
    h.json::<Value>(
        post_json(&format!("{path}/authorize"), json!({"revision":3})),
        StatusCode::OK,
    )
    .await;
    h.json::<Value>(
        post_json(&format!("{path}/dependency-failure"), failure),
        StatusCode::OK,
    )
    .await;
    h.json::<Value>(
        post_json(&format!("{path}/retry-dependency"), retry),
        StatusCode::OK,
    )
    .await;
    h.json::<Value>(
        post_json(
            &format!("{path}/dependency-failure"),
            json!({"revision":3,"operation_id":"after-authorization","reason":"late"}),
        ),
        StatusCode::CONFLICT,
    )
    .await;
    let history: Vec<Value> = h.get(&format!("/v1/tasks/{TASK}/transitions")).await;
    assert_eq!(history.len(), 3);
    assert_eq!(history[1]["from_status"], "failed");
    assert_eq!(history[1]["to_status"], "pending");
}

#[tokio::test]
async fn dependency_controls_keep_agent_restrictions_and_generic_user_permissions() {
    let h = harness().await;
    let repo = h.repository(&h.at("repo")).await;
    let path = format!("/v1/remote-tasks/{TASK}");
    h.json::<Value>(put_json(&path, draft(&repo.id)), StatusCode::CREATED)
        .await;
    let failure = json!({"revision":1,"operation_id":"failure","reason":"dependency failed"});
    h.json::<Value>(
        as_session(
            &format!("{path}/dependency-failure"),
            "agent-session",
            failure.clone(),
        ),
        StatusCode::FORBIDDEN,
    )
    .await;
    h.json::<Value>(
        post_json(
            &format!("/v1/tasks/{TASK}/transitions"),
            json!({"to":"failed"}),
        ),
        StatusCode::CONFLICT,
    )
    .await;
    h.json::<Value>(
        post_json(&format!("{path}/dependency-failure"), failure),
        StatusCode::OK,
    )
    .await;
    h.json::<Value>(
        post_json(&format!("/v1/tasks/{TASK}/retry"), json!({})),
        StatusCode::CONFLICT,
    )
    .await;
    h.json::<Value>(
        as_session(
            &format!("{path}/retry-dependency"),
            "agent-session",
            json!({"revision":2,"operation_id":"failure"}),
        ),
        StatusCode::FORBIDDEN,
    )
    .await;
}

#[tokio::test]
async fn failure_racing_authorization_admits_exactly_one_draft_outcome() {
    let h = harness().await;
    let repo = h.repository(&h.at("repo")).await;
    let path = format!("/v1/remote-tasks/{TASK}");
    h.json::<Value>(put_json(&path, draft(&repo.id)), StatusCode::CREATED)
        .await;
    let (failure, authorization) = tokio::join!(
        h.send(post_json(
            &format!("{path}/dependency-failure"),
            json!({"revision":1,"operation_id":"failure","reason":"dependency failed"})
        )),
        h.send(post_json(
            &format!("{path}/authorize"),
            json!({"revision":1})
        ))
    );
    let mut statuses = [failure.0.as_u16(), authorization.0.as_u16()];
    statuses.sort();
    assert_eq!(statuses, [200, 409]);
    let history: Vec<Value> = h.get(&format!("/v1/tasks/{TASK}/transitions")).await;
    assert_eq!(history.len(), 1);
}

#[tokio::test]
async fn old_dependency_operation_replays_cannot_reset_a_newer_failure() {
    let h = harness().await;
    let repo = h.repository(&h.at("repo")).await;
    let path = format!("/v1/remote-tasks/{TASK}");
    h.json::<Value>(put_json(&path, draft(&repo.id)), StatusCode::CREATED)
        .await;
    let first = json!({"revision":1,"operation_id":"first","reason":"first dependency failed"});
    let retry = json!({"revision":2,"operation_id":"first"});
    h.json::<Value>(
        post_json(&format!("{path}/dependency-failure"), first.clone()),
        StatusCode::OK,
    )
    .await;
    h.json::<Value>(
        post_json(&format!("{path}/retry-dependency"), retry.clone()),
        StatusCode::OK,
    )
    .await;
    h.json::<Value>(
        post_json(
            &format!("{path}/dependency-failure"),
            json!({"revision":3,"operation_id":"second","reason":"second dependency failed"}),
        ),
        StatusCode::OK,
    )
    .await;
    h.json::<Value>(
        post_json(&format!("{path}/dependency-failure"), first),
        StatusCode::OK,
    )
    .await;
    let replayed: Value = h
        .json(
            post_json(&format!("{path}/retry-dependency"), retry),
            StatusCode::OK,
        )
        .await;
    assert_eq!(replayed["status"], "failed");
    assert_eq!(replayed["reason"], "second dependency failed");
    assert_eq!(replayed["execution_context"]["revision"], 4);
    let history: Vec<Value> = h.get(&format!("/v1/tasks/{TASK}/transitions")).await;
    assert_eq!(history.len(), 3);
}

#[tokio::test]
async fn a_dependency_retry_remains_blocked_without_new_source_authorization() {
    let h = harness().scheduler().await;
    let repo = h.repository(&h.git_repo("repo")).await;
    with_forge_enabled(&h, &repo, false).await;
    let path = format!("/v1/remote-tasks/{TASK}");
    h.json::<Value>(put_json(&path, draft(&repo.id)), StatusCode::CREATED)
        .await;
    h.json::<Value>(
        post_json(
            &format!("{path}/dependency-failure"),
            json!({"revision":1,"operation_id":"failure","reason":"dependency failed"}),
        ),
        StatusCode::OK,
    )
    .await;
    h.json::<Value>(
        post_json(
            &format!("{path}/retry-dependency"),
            json!({"revision":2,"operation_id":"failure"}),
        ),
        StatusCode::OK,
    )
    .await;
    h.flush_scheduler().await;
    let task: Value = h.get(&format!("/v1/tasks/{TASK}")).await;
    assert_eq!(task["status"], "pending");
    assert_eq!(task["execution_context"]["authorized"], false);
    assert!(task["worktree_path"].is_null());
    assert!(task["agents"][0]["session_id"].is_null());
}

#[tokio::test]
async fn a_remote_task_without_a_workflow_finishes_or_fails_at_its_agent_call() {
    for operation in ["complete", "fail"] {
        let h = harness().scheduler().await;
        let repo = h.repository(&h.git_repo("repo")).await;
        with_forge_enabled(&h, &repo, false).await;
        let body = json!({"repo_id":repo.id,"title":"Independent work",
            "landing":"merge",
            "source_daemon_id":"source-daemon", "workflow":{"name":"","steps":[]},
            "agents":[{"model":test_pin().model}]});
        let path = format!("/v1/remote-tasks/{TASK}");
        let draft: Value = h.json(put_json(&path, body), StatusCode::CREATED).await;
        assert!(draft["parent_id"].is_null());
        assert!(draft["execution_context"]["source_parent"].is_null());
        assert!(draft["workflow"].is_null());
        h.json::<Value>(
            post_json(&format!("{path}/authorize"), json!({"revision":1})),
            StatusCode::OK,
        )
        .await;
        let session = eventually_some(TIMEOUT, "independent worker session", async || {
            let t: Value = h.get(&format!("/v1/tasks/{TASK}")).await;
            t["agents"][0]["session_id"].as_str().map(str::to_owned)
        })
        .await;
        let ended: Value = h
            .json(
                as_session(
                    &format!("/v1/tasks/{TASK}/step/{operation}"),
                    &session,
                    json!({"reason":"Work ended"}),
                ),
                StatusCode::OK,
            )
            .await;
        assert_eq!(
            ended["status"],
            if operation == "complete" {
                "finished"
            } else {
                "failed"
            }
        );
        assert!(ended["step"].is_null());
    }
}

#[tokio::test]
async fn the_protocol_lists_named_base_support() {
    let h = harness().await;
    let protocol: Value = h.get("/v1/remote-tasks/protocol").await;
    assert!(
        protocol["capabilities"]
            .as_array()
            .unwrap()
            .contains(&json!("named-base-v1")),
        "{protocol}"
    );
}

#[tokio::test]
async fn a_worker_makes_no_base_branch() {
    let h = harness().await;
    let checkout = h.git_repo("repo");
    let repo = h.repository(&checkout).await;
    let mut body = draft(&repo.id);
    body["base_branch"] = json!("release/2.1");
    let task: Value = h
        .json(
            put_json(&format!("/v1/remote-tasks/{TASK}"), body),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(task["base_branch"], "release/2.1");
    assert_eq!(
        crate::common::sh(&checkout, "git branch --list release/2.1"),
        ""
    );
}

const BASE: &str = "release/2.1";

async fn start_named_draft(h: &crate::common::Harness, body: Value) {
    h.json::<Value>(
        put_json(&format!("/v1/remote-tasks/{TASK}"), body),
        StatusCode::CREATED,
    )
    .await;
    h.json::<Value>(
        post_json(
            &format!("/v1/remote-tasks/{TASK}/authorize"),
            json!({"revision":1}),
        ),
        StatusCode::OK,
    )
    .await;
}

async fn running_draft(h: &crate::common::Harness) -> Value {
    eventually_some(TIMEOUT, "worker session", || async {
        let task: Value = h.get(&format!("/v1/tasks/{TASK}")).await;
        assert_ne!(task["status"], "failed", "{task}");
        (task["worktree_path"].is_string() && task["agents"][0]["session_id"].is_string())
            .then_some(task)
    })
    .await
}

#[tokio::test]
async fn a_worker_runs_a_task_on_the_named_base() {
    use crate::common::forge::stub_forge_cli;
    use crate::common::{sh, with_forge};
    use std::path::Path;

    let forge = stub_forge_cli(crate::workflow_pull_request::script(
        "OPEN",
        "unused",
        &[],
        &[],
    ));
    let h = harness().scheduler().forge_cli(&forge).await;
    let checkout = h.git_repo("repo");
    let repo = h.repository(&checkout).await;
    with_forge(&h, &repo).await;
    sh(&checkout, "git remote rename origin upstream");
    sh(&checkout, "git push upstream next:release/2.1");
    sh(
        &checkout,
        "git update-ref -d refs/remotes/upstream/release/2.1",
    );
    h.store
        .set_forge_integration(ariadne_store::SetForgeIntegration {
            repository_id: repo.id.clone(),
            kind: ariadne_core::ForgeKind::Github,
            host: "github.com".into(),
            owner: "acme".into(),
            name: "widgets".into(),
            remote: "upstream".into(),
            enabled: true,
            login: Some("me".into()),
            webhook_enabled: true,
            poll_interval_minutes: None,
        })
        .await
        .unwrap();
    // The local branch is deliberately behind the copy on the forge.
    sh(&checkout, "git branch release/2.1 main");
    let mut body = draft(&repo.id);
    body["base_branch"] = json!(BASE);
    body["workflow"]["steps"][0]["gate"] = json!("committed");
    start_named_draft(&h, body).await;

    let running = running_draft(&h).await;
    assert_eq!(running["base_branch"], BASE);
    let worktree = Path::new(running["worktree_path"].as_str().unwrap());
    assert_eq!(
        sh(worktree, "git rev-parse HEAD"),
        sh(&checkout, "git rev-parse next")
    );
    let session = running["agents"][0]["session_id"].as_str().unwrap();
    h.error(
        as_session(
            &format!("/v1/tasks/{TASK}/step/complete"),
            session,
            json!({"reason":"Complete"}),
        ),
        StatusCode::CONFLICT,
    )
    .await;

    sh(
        worktree,
        "echo work > work.txt && git add work.txt && git -c user.email=t@t -c user.name=t commit -qm work",
    );
    let (status, diff) = h.send(get(&format!("/v1/tasks/{TASK}/diff"))).await;
    assert_eq!(status, StatusCode::OK);
    let diff = String::from_utf8(diff).unwrap();
    assert!(diff.contains("+++ b/work.txt"), "{diff}");
    assert_eq!(diff.matches("+++ b/").count(), 1, "{diff}");

    let branch = running["branch"].as_str().unwrap();
    sh(worktree, "git push upstream HEAD");
    forge.reprogram(crate::workflow_pull_request::script(
        "OPEN",
        branch,
        &[],
        &[],
    ));
    h.json::<Value>(
        as_session(
            &format!("/v1/tasks/{TASK}/pull-request"),
            session,
            json!({"title":"Build widgets","body":"Task change"}),
        ),
        StatusCode::OK,
    )
    .await;
    let create = forge
        .invocations()
        .into_iter()
        .find(|call| call.args.starts_with(&["pr".into(), "create".into()]))
        .unwrap();
    let base = create.args.iter().position(|arg| arg == "--base").unwrap();
    assert_eq!(create.args[base + 1], BASE);

    h.json::<Value>(
        as_session(
            &format!("/v1/tasks/{TASK}/step/complete"),
            session,
            json!({"reason":"Complete"}),
        ),
        StatusCode::OK,
    )
    .await;
}

#[tokio::test]
async fn a_parentless_remote_task_compares_with_the_fetched_base() {
    use crate::common::sh;

    let h = harness().scheduler().await;
    let checkout = h.git_repo("repo");
    let repo = h.repository(&checkout).await;
    let origin = h.forge_origin("acme/widgets");
    sh(
        &checkout,
        &format!("git remote add origin '{}'", origin.display()),
    );
    sh(&checkout, "git push origin next:release/2.1");
    sh(
        &checkout,
        "git update-ref -d refs/remotes/origin/release/2.1",
    );
    let mut body = draft(&repo.id);
    body["parent"] = Value::Null;
    body["base_branch"] = json!(BASE);
    body["workflow"]["steps"][0]["gate"] = json!("committed");
    start_named_draft(&h, body).await;
    let running = running_draft(&h).await;
    let worktree = std::path::Path::new(running["worktree_path"].as_str().unwrap());
    assert_eq!(
        sh(worktree, "git rev-parse HEAD"),
        sh(&checkout, "git rev-parse next")
    );
    assert_eq!(sh(&checkout, "git branch --list release/2.1"), "");
    let (status, diff) = h.send(get(&format!("/v1/tasks/{TASK}/diff"))).await;
    assert_eq!(status, StatusCode::OK);
    assert!(diff.is_empty(), "{}", String::from_utf8_lossy(&diff));
    h.json::<Value>(
        as_session(
            &format!("/v1/tasks/{TASK}/step/complete"),
            running["agents"][0]["session_id"].as_str().unwrap(),
            json!({"reason":"Already on the base","no_change":true}),
        ),
        StatusCode::OK,
    )
    .await;
}

#[tokio::test]
async fn a_base_that_the_remote_lacks_fails_the_start_on_a_worker() {
    let h = harness().scheduler().await;
    let checkout = h.git_repo("repo");
    let repo = h.repository(&checkout).await;
    with_forge_enabled(&h, &repo, false).await;
    crate::common::sh(&checkout, "git branch release/2.1 next");
    crate::common::sh(&checkout, "git push origin release/2.1");
    crate::common::sh(
        &checkout,
        &format!(
            "git --git-dir='{}' branch -D release/2.1",
            h.at("remote.git").display()
        ),
    );
    let mut body = draft(&repo.id);
    body["base_branch"] = json!(BASE);
    start_named_draft(&h, body).await;
    let task = eventually_some(TIMEOUT, "worker start fails", || async {
        crate::agent_starts::full_pass(&h).await;
        let task: Value = h.get(&format!("/v1/tasks/{TASK}")).await;
        (task["status"] == "failed").then_some(task)
    })
    .await;
    assert!(task["reason"].as_str().unwrap().contains(BASE), "{task}");
    assert!(task["worktree_path"].is_null(), "{task}");
    assert_eq!(
        crate::common::sh(
            &checkout,
            &format!("git branch --list {}", task["branch"].as_str().unwrap())
        ),
        ""
    );
}

#[tokio::test]
async fn a_draft_of_an_older_source_uses_the_repository_base() {
    use crate::common::sh;

    let h = harness().scheduler().await;
    let checkout = h.git_repo("repo");
    let repo = h.repository(&checkout).await;
    let origin = h.forge_origin("acme/widgets");
    sh(
        &checkout,
        &format!("git remote add origin '{}'", origin.display()),
    );
    sh(&checkout, "git push origin next:main");
    sh(&checkout, "git update-ref -d refs/remotes/origin/main");
    // Make the checkout's main diverge so a comparison against it would
    // show the remote base commit as part of the task.
    sh(
        &checkout,
        "git -c user.email=t@t -c user.name=t commit --allow-empty -qm local",
    );
    let mut body = draft(&repo.id);
    body["parent"] = Value::Null;
    body["source_daemon_id"] = json!("older-source");
    body["workflow"]["steps"][0]["gate"] = json!("committed");
    start_named_draft(&h, body).await;
    let running = running_draft(&h).await;
    assert_eq!(running["base_branch"], "main");
    let worktree = std::path::Path::new(running["worktree_path"].as_str().unwrap());
    assert_eq!(
        sh(worktree, "git rev-parse HEAD"),
        sh(&checkout, "git rev-parse next")
    );
    let (status, diff) = h.send(get(&format!("/v1/tasks/{TASK}/diff"))).await;
    assert_eq!(status, StatusCode::OK);
    assert!(diff.is_empty(), "{}", String::from_utf8_lossy(&diff));
    h.json::<Value>(
        as_session(
            &format!("/v1/tasks/{TASK}/step/complete"),
            running["agents"][0]["session_id"].as_str().unwrap(),
            json!({"reason":"Already on the base","no_change":true}),
        ),
        StatusCode::OK,
    )
    .await;
}

#[tokio::test]
async fn a_draft_carries_the_named_base() {
    use crate::far_tasks::{forge_repository, named_parent, pair_setup, task, task_body};

    let p = pair_setup(false).await;
    let repo = forge_repository(&p.local, "mine", "acme/widgets").await;
    forge_repository(&p.far, "theirs", "acme/widgets").await;
    let parent = named_parent(&p.local, &repo).await;
    let planned: ariadne_api::tasks::TaskDto = p
        .local
        .json(
            post_json(
                "/v1/tasks",
                task_body(&parent, "Subtask", &p.model, json!({"host":"far"})),
            ),
            StatusCode::CREATED,
        )
        .await;
    let alone: ariadne_api::tasks::TaskDto = p
        .local
        .json(
            post_json(
                "/v1/tasks",
                json!({
                    "repo_id":repo.id, "title":"Standalone", "base_branch":"next",
                    "host":"far", "agents": crate::common::staffed(&p.model),
                }),
            ),
            StatusCode::CREATED,
        )
        .await;
    for id in [planned.id, alone.id] {
        assert_eq!(task(&p.far, &id).await.base_branch, "next");
        let context = p.far.store.remote_task_context(&id).await.unwrap().unwrap();
        let request: Value = serde_json::from_str(&context.request).unwrap();
        assert_eq!(request["base_branch"], "next");
    }
}

#[tokio::test]
async fn a_draft_with_no_named_base_has_no_such_field() {
    use crate::far_tasks::{forge_repository, pair_setup, without_named_base_support};

    let p = pair_setup(false).await;
    without_named_base_support(&p).await;
    let repo = forge_repository(&p.local, "mine", "acme/widgets").await;
    forge_repository(&p.far, "theirs", "acme/widgets").await;
    p.front.refuse.lock().unwrap().push("create remote task");
    let task: ariadne_api::tasks::TaskDto = p.local.json(
        post_json("/v1/tasks", json!({
            "repo_id":repo.id, "title":"Standalone", "host":"far", "agents": crate::common::staffed(&p.model),
        })),
        StatusCode::CREATED,
    ).await;
    let reference = p
        .local
        .store
        .source_task_reference(&task.id)
        .await
        .unwrap()
        .unwrap();
    let request: Value = serde_json::from_str(reference.request.as_deref().unwrap()).unwrap();
    assert!(request.get("base_branch").is_none(), "{request}");
}

#[tokio::test]
async fn a_create_on_a_host_without_named_base_support_is_refused() {
    use crate::far_tasks::{
        forge_repository, named_parent, pair_setup, task_body, without_named_base_support,
    };

    let p = pair_setup(false).await;
    without_named_base_support(&p).await;
    let repo = forge_repository(&p.local, "mine", "acme/widgets").await;
    forge_repository(&p.far, "theirs", "acme/widgets").await;
    let parent = named_parent(&p.local, &repo).await;
    let requests = [
        post_json(
            "/v1/tasks",
            task_body(&parent, "Subtask", &p.model, json!({"host":"far"})),
        ),
        post_json(
            "/v1/tasks",
            json!({
                "repo_id":repo.id, "title":"Standalone", "base_branch":"next",
                "host":"far", "agents": crate::common::staffed(&p.model),
            }),
        ),
    ];
    for request in requests {
        let error = p.local.error(request, StatusCode::CONFLICT).await;
        assert_eq!(
            error.error.message,
            "upgrade Ariadne on host far: named-base-v1 is required"
        );
    }
    assert!(
        p.local
            .store
            .source_task_references("far")
            .await
            .unwrap()
            .is_empty()
    );
    assert!(!p.front.seen.lock().unwrap().contains(&"create remote task"));
}

#[tokio::test]
async fn a_projection_always_has_a_base() {
    use crate::far_tasks::{forge_repository, pair_setup, task};

    let p = pair_setup(false).await;
    let repo = forge_repository(&p.local, "mine", "acme/widgets").await;
    forge_repository(&p.far, "theirs", "acme/widgets").await;
    for (named, expected) in [(Some("next"), "next"), (None, "main")] {
        if named.is_some() {
            p.front.refuse.lock().unwrap().push("create remote task");
        }
        let created: ariadne_api::tasks::TaskDto = p
            .local
            .json(
                post_json(
                    "/v1/tasks",
                    json!({
                        "repo_id":repo.id, "title":"Standalone", "base_branch":named,
                        "host":"far", "agents": crate::common::staffed(&p.model),
                    }),
                ),
                StatusCode::CREATED,
            )
            .await;
        assert_eq!(created.base_branch, expected);
        let reference = p
            .local
            .store
            .source_task_reference(&created.id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(reference.base_branch.as_deref(), named);
        if named.is_none() {
            let mut older_answer: Value = serde_json::from_str(&reference.cache).unwrap();
            older_answer.as_object_mut().unwrap().remove("base_branch");
            p.local
                .store
                .cache_source_task(&created.id, &reference.worker_id, &older_answer, true)
                .await
                .unwrap();
        }
        assert_eq!(task(&p.local, &created.id).await.base_branch, expected);
    }
}

/// The draft of a far task names the skill of the tool after the other skills
/// of an agent of the specification, and adds nothing to another agent
/// (specification-tools, "Skill of the tool on a worker host"). The worker
/// staffs the same skills.
#[tokio::test]
async fn a_draft_names_the_skill_of_the_tool() {
    use crate::far_tasks::{forge_repository, pair_setup, task};

    let p = pair_setup(false).await;
    let repo = forge_repository(&p.local, "mine", "acme/widgets").await;
    forge_repository(&p.far, "theirs", "acme/widgets").await;
    p.local
        .store
        .create_workflow(ariadne_store::NewWorkflow {
            name: "specified".into(),
            document: "name: specified\nsteps:\n  - id: specify\n    title: Specify\n    description: Write it.\n    skills: [spec-writing]\n  - id: build\n    title: Build\n    description: Build it.\n    skills: [coding]\n"
                .into(),
        })
        .await
        .unwrap();
    let made: ariadne_api::tasks::TaskDto = p
        .local
        .json(
            post_json(
                "/v1/tasks",
                json!({
                    "repo_id":repo.id, "title":"Specified", "host":"far", "workflow":"specified",
                    "agents":[{"step":"specify","model":p.model},{"step":"build","model":p.model}],
                }),
            ),
            StatusCode::CREATED,
        )
        .await;
    let context = p.far.store.remote_task_context(&made.id).await.unwrap();
    let request: Value = serde_json::from_str(&context.unwrap().request).unwrap();
    assert_eq!(
        request["agents"][0]["skills"],
        json!(["spec-writing", "openspec"])
    );
    assert_eq!(request["agents"][1]["skills"], json!([]));
    let far = task(&p.far, &made.id).await;
    assert_eq!(far.agents[0].skills, ["spec-writing", "openspec"]);
    assert_eq!(far.agents[1].skills, ["coding"]);
}

/// The draft of a far task carries the landing that its repository names at
/// the source. The worker fixes it on the task, whatever its own repository
/// says, and gives the landing step its skill (hosts, "Content of a worker
/// draft").
#[tokio::test]
async fn a_far_task_lands_as_its_draft_says() {
    use crate::far_tasks::{forge_repository, pair_setup, task};

    let p = pair_setup(false).await;
    let repo = forge_repository(&p.local, "mine", "acme/widgets").await;
    forge_repository(&p.far, "theirs", "acme/widgets").await;
    p.local.land_by_request(&repo.id).await;
    let made: ariadne_api::tasks::TaskDto = p
        .local
        .json(
            post_json(
                "/v1/tasks",
                json!({
                    "repo_id":repo.id, "title":"Land it there", "host":"far",
                    "workflow":"develop-review-land",
                    "agents":[{"step":"develop","model":p.model},{"step":"review","model":p.model}],
                }),
            ),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(made.landing, Landing::Pr);
    let context = p.far.store.remote_task_context(&made.id).await.unwrap();
    let request: Value = serde_json::from_str(&context.unwrap().request).unwrap();
    assert_eq!(request["landing"], "pr");
    assert_eq!(request["workflow"]["steps"][2]["gates"], json!(["landed"]));
    let far = task(&p.far, &made.id).await;
    assert_eq!(far.landing, Landing::Pr);
    assert_eq!(far.agents[0].skills, ["coding", "pr-babysit"]);

    // The worker reads the gate: on the landing step it waits for a request.
    let row = p.far.store.get_task(&made.id).await.unwrap();
    let steps = p.far.store.task_steps(&row).await.unwrap();
    assert!(row.keeps_request(&steps[2]));
}

/// A create that names a host checks the catalog of that host, for a task and
/// for a subtask. A refusal makes no task (hosts, "Host check before a far
/// task").
#[tokio::test]
async fn a_create_checks_the_named_host() {
    let t = crate::far_subtasks::tree().await;
    crate::subtasks::workflow(&t.p.local, "solo", crate::subtasks::SOLO).await;
    let agent = |extra: Value| {
        let mut agent = json!({"step": "build", "model": t.p.model});
        for (key, value) in extra.as_object().unwrap() {
            agent[key] = value.clone();
        }
        agent
    };
    let create = |agent: Value, subtask: bool| {
        let mut body = json!({"title": "Checked", "host": "far", "agents": [agent]});
        if subtask {
            body["parent_id"] = json!(t.parent.id);
        } else {
            body["workflow"] = json!("solo");
            body["repo_id"] = json!(t.repo.id);
        }
        post_json("/v1/tasks", body)
    };
    let cases = [
        (json!({"skills": ["juggling"]}), vec!["juggling", "far"]),
        (json!({"effort": "warp"}), vec!["warp", "far", &t.p.model]),
        (json!({"model": "stub:absent"}), vec!["stub:absent", "far"]),
    ];
    for subtask in [false, true] {
        for (extra, words) in &cases {
            let refused =
                t.p.local
                    .error(
                        create(agent(extra.clone()), subtask),
                        StatusCode::BAD_REQUEST,
                    )
                    .await;
            for word in words {
                assert!(refused.error.message.contains(word), "{refused:?}");
            }
        }
    }
    let mut unknown = json!({"title": "Nowhere", "host": "crate", "parent_id": t.parent.id,
                             "agents": [{"step": "build", "model": t.p.model}]});
    t.p.local
        .error(
            post_json("/v1/tasks", unknown.clone()),
            StatusCode::BAD_REQUEST,
        )
        .await;
    unknown["host"] = json!("dead");
    let down =
        t.p.local
            .error(post_json("/v1/tasks", unknown), StatusCode::CONFLICT)
            .await;
    assert!(down.error.message.contains("dead"), "{down:?}");
    assert!(t.p.far.tasks("/v1/tasks").await.is_empty());
    assert_eq!(t.p.local.tasks("/v1/tasks").await.len(), 1, "the parent");

    // A skill that only the host has is enough, for each of the two.
    let _: Value =
        t.p.far
            .json(
                post_json(
                    "/v1/skills",
                    json!({"name": "juggling",
                           "document": "---\nname: juggling\ndescription: Keeps three balls in the air.\n---\n\nThrow.\n"}),
                ),
                StatusCode::CREATED,
            )
            .await;
    for subtask in [false, true] {
        let juggles = agent(json!({"skills": ["juggling"]}));
        let made: Value =
            t.p.local
                .json(create(juggles, subtask), StatusCode::CREATED)
                .await;
        let id = made["id"].as_str().unwrap();
        let copy = crate::far_tasks::task(&t.p.far, id).await;
        assert!(copy.agents[0].skills.contains(&"juggling".to_string()));
    }
}

/// The draft of a create names its worker. Another one behind the endpoint
/// refuses it, or has its copy revoked where it takes it (hosts, "Create draft
/// at another worker", "Create draft that another worker took").
#[tokio::test]
async fn a_create_at_another_worker_is_refused() {
    use crate::far_tasks::{forge_repository, pair};
    use ariadne_core::TaskStatus;

    let p = pair().await;
    let repo = forge_repository(&p.local, "mine", "acme/widgets").await;
    forge_repository(&p.far, "theirs", "acme/widgets").await;
    let mut protocol: Value = p.far.get("/v1/remote-tasks/protocol").await;
    protocol["daemon_id"] = json!("worker-a");
    *p.front.protocol_override.lock().unwrap() = Some(protocol);
    let create = || {
        post_json(
            "/v1/tasks",
            json!({"repo_id": repo.id, "title": "Standalone", "host": "far",
                   "agents": crate::common::staffed(&p.model)}),
        )
    };

    let refused = p.local.error(create(), StatusCode::CONFLICT).await;
    for words in ["host far", "worker-a"] {
        assert!(refused.error.message.contains(words), "{refused:?}");
    }
    assert!(p.far.tasks("/v1/tasks").await.is_empty());
    assert!(p.local.tasks("/v1/tasks").await.is_empty());

    // A worker that does not check the name takes it.
    p.front
        .unnamed_worker
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let refused = p.local.error(create(), StatusCode::CONFLICT).await;
    assert!(refused.error.message.contains("worker-a"), "{refused:?}");
    assert!(p.local.tasks("/v1/tasks").await.is_empty());
    *p.front.protocol_override.lock().unwrap() = None;
    crate::common::eventually(TIMEOUT, "the copy to be revoked", async || {
        let copies = p.far.tasks("/v1/tasks").await;
        copies.len() == 1 && copies[0].status == TaskStatus::Cancelled
    })
    .await;
}

/// A worker of the release before reports neither the parent nor the landing
/// of a task: the source keeps what it has (http-api-event-stream-and-usage,
/// "Report of a far task between two releases").
#[tokio::test]
async fn an_old_report_keeps_the_parent_and_the_landing() {
    let t = crate::far_subtasks::tree().await;
    let made = t.far_subtask("Write the index").await;
    let store = &t.p.local.store;
    let reference = store
        .source_task_reference(&made.id)
        .await
        .unwrap()
        .unwrap();
    let mut old: Value = serde_json::from_str(&reference.cache).unwrap();
    for field in ["parent_id", "parent_step", "landing"] {
        old.as_object_mut().unwrap().remove(field);
    }
    old["title"] = json!("Write the whole index");
    store
        .cache_source_task(&made.id, &reference.worker_id, &old, true)
        .await
        .unwrap();
    let shown = crate::far_tasks::task(&t.p.local, &made.id).await;
    assert_eq!(shown.title, "Write the whole index");
    assert_eq!(shown.parent_id.as_deref(), Some(t.parent.id.as_str()));
    assert_eq!(shown.parent_step.as_deref(), Some("plan"));
    assert_eq!(shown.landing, Landing::Merge);
}

/// A far task carries the members of its parallel step in its draft, and the
/// source shows the state of each one from the report of the worker (hosts,
/// "Steps of a far task", "Progress of a far task").
#[tokio::test]
async fn a_far_parallel_step_reports_its_members() {
    use crate::far_tasks::{forge_repository, pair, task};
    use ariadne_core::{Actor, MemberStatus, TaskStatus};

    let p = pair().await;
    let repo = forge_repository(&p.local, "mine", "acme/widgets").await;
    forge_repository(&p.far, "theirs", "acme/widgets").await;
    let _: Value = p
        .local
        .json(
            post_json(
                "/v1/workflows",
                json!({"name":"checks", "document":crate::parallel_steps::CHECKS}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let agents: Vec<Value> = ["develop", "review-code", "review-security", "land"]
        .iter()
        .map(|step| json!({"step":step, "model":p.model}))
        .collect();
    let made: ariadne_api::tasks::TaskDto = p
        .local
        .json(
            post_json(
                "/v1/tasks",
                json!({"repo_id":repo.id, "title":"Check it there", "host":"far",
                       "workflow":"checks", "agents":agents}),
            ),
            StatusCode::CREATED,
        )
        .await;
    let far = task(&p.far, &made.id).await;
    assert_eq!(
        serde_json::to_value(&far.steps).unwrap(),
        serde_json::to_value(&made.steps).unwrap()
    );
    let members = far.steps[1].members.as_ref().expect("the members");
    assert_eq!(members[0].skills, ["code-review"]);

    eventually(TIMEOUT, "worker authorization", async || {
        task(&p.far, &made.id).await.status == TaskStatus::Ready
    })
    .await;
    p.far.store.start_first_step(&made.id).await.unwrap();
    p.far
        .store
        .move_step(&made.id, "check", Actor::Agent, "Ready.", None)
        .await
        .unwrap();
    let shown = async |want: [(MemberStatus, Option<&str>); 2]| {
        eventually(TIMEOUT, "the members on the source", async || {
            let read = task(&p.local, &made.id).await;
            let states: Vec<_> = read
                .members
                .iter()
                .map(|member| (member.status, member.report.as_deref()))
                .collect();
            read.step.as_deref() == Some("check") && states == want
        })
        .await;
    };
    shown([(MemberStatus::Running, None), (MemberStatus::Running, None)]).await;
    let end = async |member: &str, report: &str| {
        p.far
            .store
            .end_member(&made.id, "check", member, MemberStatus::Completed, report)
            .await
            .unwrap()
    };
    end("review-security", "No finding").await;
    shown([
        (MemberStatus::Running, None),
        (MemberStatus::Completed, Some("No finding")),
    ])
    .await;
    end("review-code", "Two nits").await;
    eventually(TIMEOUT, "the next step on the source", async || {
        let read = task(&p.local, &made.id).await;
        read.step.as_deref() == Some("land") && read.members.is_empty()
    })
    .await;
}
