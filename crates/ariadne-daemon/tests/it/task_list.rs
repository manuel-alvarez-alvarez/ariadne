//! `GET /v1/tasks` reads the parts of all its tasks in groups
//! (http-api-event-stream-and-usage).
//!
//! The list holds tasks of each kind that reads a different part, so that a
//! part read for one task and given to another shows, and so that the query
//! count covers each grouped read.

use std::sync::atomic::{AtomicUsize, Ordering};

use axum::http::StatusCode;
use serde_json::{Value, json};
use tracing::Instrument;
use tracing_subscriber::layer::{Context, SubscriberExt};
use tracing_subscriber::registry::LookupSpan;

use ariadne_api::tasks::{TaskDto, TaskRowDto};
use ariadne_core::id::new_id;
use ariadne_core::workflow::PrOperation;
use ariadne_core::{Actor, GoalStatus, Seat, TaskStatus, TokenUsage};
use ariadne_store::{
    Goal, NewTask, NewTaskAgent, Repository, SourceTaskReference, StartPrOperation, Task,
};

use crate::common::{Harness, get, harness, put_json, test_pin};

/// The tasks of one [`fill`].
struct Filled {
    /// Staffed with named skills, a brief, a live session and an ended one.
    staffed: Task,
    /// Started on `staffed` before `staffed` finished.
    stacked: Task,
    cancelled: Task,
    standalone: Task,
    /// No goal and no workflow: one agent, on a model at an effort.
    plain: Task,
    reviewing: ariadne_store::PrOperationOwner,
    /// A task another host runs, known here by the worker's last answer.
    far: String,
    unplaced: Task,
    waiting: Task,
    /// A task this daemon runs for another one.
    remote: String,
}

fn staffing(step: &str, skills: &[&str]) -> NewTaskAgent {
    NewTaskAgent::new(step, skills.iter().copied(), test_pin())
}

fn new_task(goal: &Goal, repo: &Repository, title: &str, depends_on: Vec<String>) -> NewTask {
    NewTask {
        goal_id: goal.id.clone(),
        repo_id: repo.id.clone(),
        title: title.into(),
        description: "do things".into(),
        agents: vec![staffing("develop", &["coding"])],
        depends_on,
    }
}

/// Add one task of each kind to `goal`. `number` names the request of the
/// review, which is one for each call.
async fn fill(h: &Harness, goal: &Goal, repo: &Repository, number: i64) -> Filled {
    let mut new = new_task(goal, repo, "staffed", vec![]);
    new.agents = vec![
        staffing("develop", &["research", "coding"]),
        staffing("review", &["code-review"]),
    ];
    new.agents[0].brief = Some("go".into());
    let staffed = h.store.create_task(new).await.unwrap();
    let agents = h.store.list_task_agents(&staffed.id).await.unwrap();
    let ended = h
        .session(goal, Some(&staffed), Seat::Agent, &agents[0].id)
        .await;
    h.store
        .set_session_status(&ended.id, ariadne_core::SessionStatus::Exited)
        .await
        .unwrap();
    let live = h
        .session(goal, Some(&staffed), Seat::Agent, &agents[0].id)
        .await;
    for (session, input_tokens) in [(&ended, 100), (&live, 20)] {
        h.store
            .upsert_session_usage(
                &session.id,
                "/transcript.jsonl",
                TokenUsage {
                    input_tokens,
                    cached_input_tokens: 5,
                    output_tokens: 1,
                    ..TokenUsage::default()
                },
            )
            .await
            .unwrap();
    }

    let stacked = h
        .store
        .create_task(new_task(goal, repo, "stacked", vec![staffed.id.clone()]))
        .await
        .unwrap();
    for to in [TaskStatus::Ready, TaskStatus::InProgress] {
        h.store
            .transition_task(&stacked.id, to, Actor::Daemon, None, None)
            .await
            .unwrap();
    }

    let cancelled = h
        .store
        .create_task(new_task(goal, repo, "cancelled", vec![]))
        .await
        .unwrap();
    h.store
        .transition_task(
            &cancelled.id,
            TaskStatus::Cancelled,
            Actor::User,
            Some("not wanted"),
            None,
        )
        .await
        .unwrap();

    let standalone = h
        .store
        .create_standalone_task(ariadne_store::NewStandaloneTask {
            repo_id: repo.id.clone(),
            title: "standalone".into(),
            description: "do things".into(),
            workflow: Some(goal.workflow.clone()),
            agents: vec![
                staffing("develop", &["coding"]),
                staffing("review", &["code-review"]),
            ],
            base_branch: None,
            issue_url: None,
        })
        .await
        .unwrap();

    let mut agent = staffing("", &[]);
    agent.pin.effort = Some("high".into());
    let plain = h
        .store
        .create_standalone_task(ariadne_store::NewStandaloneTask {
            repo_id: repo.id.clone(),
            title: "plain".into(),
            description: "do things".into(),
            workflow: None,
            agents: vec![agent],
            base_branch: None,
            issue_url: None,
        })
        .await
        .unwrap();

    let (reviewing, _) = h
        .store
        .start_pr_operation(StartPrOperation {
            operation: PrOperation::Review,
            repository_id: repo.id.clone(),
            number,
            url: format!("https://github.com/acme/widgets/pull/{number}"),
            title: "Add widgets".into(),
            pin: test_pin(),
            skills: Vec::new(),
        })
        .await
        .unwrap();

    let far = new_id();
    let at = chrono::Utc::now().to_rfc3339();
    let cache = json!({
        "id": far, "goal_id": goal.id, "repo_id": "far-repo", "title": "far",
        "description": "d", "status": "in_progress", "branch": "far-branch",
        "worktree_path": null, "step": "develop", "stalled": false, "host": "local",
        "agents": [{"id": "far-agent", "model": test_pin().model, "effort": null,
                    "skills": ["coding"], "session_id": "far-session", "brief": null,
                    "step": "develop"}],
        "depends_on": [], "merge_commit": null, "pr_url": null,
        "usage": {"total": {"input_tokens": 3, "cached_input_tokens": 0, "output_tokens": 0},
                  "agents": []},
        "reason": null, "created_at": at, "updated_at": at,
    });
    h.store
        .reserve_source_task(
            SourceTaskReference {
                id: far.clone(),
                goal_id: goal.id.clone(),
                repo_id: repo.id.clone(),
                base_branch: None,
                landing: "merge".into(),
                host: "far".into(),
                worker_id: "worker".into(),
                request: Some("{}".into()),
                cache: cache.to_string(),
                stale: 1,
                cancel_requested: 0,
                retry_requested: 0,
                dependency_failure: None,
                failure_operation_id: None,
                failure_revision: None,
                authorization_revision: None,
                progress_id: None,
                progress_at: None,
                created_at: at.clone(),
                updated_at: at,
                move_id: String::new(),
                start_step: None,
                moving: None,
                move_plan: None,
                move_waits: 0,
                ..Default::default()
            },
            std::slice::from_ref(&staffed.id),
        )
        .await
        .unwrap();

    let unplaced = h
        .store
        .create_unplaced_task(new_task(goal, repo, "unplaced", vec![]))
        .await
        .unwrap();

    let waiting = h
        .store
        .create_task(new_task(goal, repo, "waiting", vec![]))
        .await
        .unwrap();
    h.store
        .set_task_wait(&waiting.id, Some("no host is free"))
        .await
        .unwrap();

    let remote = new_id();
    let draft = json!({
        "repo_id": repo.id, "title": "remote", "description": "d", "landing": "merge",
        "source_goal": {"daemon_id": "source-daemon", "goal_id": new_id(),
                        "title": "Source goal", "description": "Source instructions"},
        "workflow": {"name": "saved-workflow", "steps": [
            {"id": "develop", "title": "Develop", "description": "Build",
             "skills": ["coding"], "ranks": [], "gate": null}]},
        "agents": [{"step": "develop", "model": test_pin().model}],
    });
    let (status, body) = h
        .send(put_json(&format!("/v1/remote-tasks/{remote}"), draft))
        .await;
    assert!(status.is_success(), "{}", String::from_utf8_lossy(&body));

    Filled {
        staffed,
        stacked,
        cancelled,
        standalone,
        plain,
        reviewing,
        far,
        unplaced,
        waiting,
        remote,
    }
}

fn row<'a>(rows: &'a [Value], id: &str) -> &'a Value {
    rows.iter()
        .find(|row| row["id"] == id)
        .unwrap_or_else(|| panic!("no row of task {id}"))
}

/// The fields of `row` that the list keeps.
fn fields(row: &Value) -> Vec<&str> {
    row.as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect()
}

#[tokio::test]
async fn each_row_of_the_list_holds_the_parts_of_its_own_task() {
    let h = harness().await;
    let (goal, repo) = h.goal().await;
    let first = fill(&h, &goal, &repo, 1).await;
    let second = fill(&h, &goal, &repo, 2).await;

    let page: Value = h.get("/v1/tasks").await;
    let rows = page["tasks"].as_array().unwrap();
    let daemon_id = h.store.daemon_id().await.unwrap();
    assert_eq!(page["daemon_id"], daemon_id);

    for row in rows {
        let alone: TaskDto = h
            .get(&format!("/v1/tasks/{}", row["id"].as_str().unwrap()))
            .await;
        let short = serde_json::to_value(TaskRowDto::of(alone, &daemon_id)).unwrap();
        assert_eq!(row, &short);
    }

    for filled in [&first, &second] {
        let staffed = row(rows, &filled.staffed.id);
        assert_eq!(staffed["running"], true);
        assert_eq!(
            staffed["usage"],
            json!({"input_tokens": 120, "cached_input_tokens": 10, "cache_write_input_tokens": 0,
                   "output_tokens": 2, "cost_usd": null, "cost_estimated": false})
        );

        let stacked = row(rows, &filled.stacked.id);
        assert_eq!(stacked["depends_on"], json!([filled.staffed.id]));
        assert_eq!(stacked["stacked_on"], json!([filled.staffed.id]));

        let cancelled = row(rows, &filled.cancelled.id);
        assert_eq!(cancelled["reason"], "not wanted");

        let standalone = row(rows, &filled.standalone.id);
        assert_eq!(standalone["steps"][0]["id"], "develop");
        // Only a task with no workflow names what its one agent runs on.
        assert!(standalone.get("agent").is_none());
        assert!(staffed.get("agent").is_none());
        assert_eq!(
            row(rows, &filled.plain.id)["agent"],
            json!({"model": "stub:test-model", "effort": "high"})
        );

        let reviewing = row(rows, &filled.reviewing.task.id);
        assert_eq!(
            reviewing["pr_url"],
            format!(
                "https://github.com/acme/widgets/pull/{}",
                if filled.far == first.far { 1 } else { 2 }
            )
        );

        let far = row(rows, &filled.far);
        assert_eq!(far["host"], "far");
        assert_eq!(far["host_daemon_id"], "worker");
        assert_eq!(far["host_unreachable"], true);
        assert_eq!(far["running"], true);
        assert_eq!(far["depends_on"], json!([filled.staffed.id]));

        assert_eq!(row(rows, &filled.unplaced.id)["host_pending"], true);
        assert_eq!(row(rows, &filled.waiting.id)["reason"], "no host is free");

        let remote = row(rows, &filled.remote);
        assert_eq!(
            remote["execution_context"]["source_goal"]["title"],
            "Source goal"
        );
        assert_eq!(
            remote["steps"],
            json!([{"id": "develop", "title": "Develop", "form": "agent"}])
        );
    }
}

#[tokio::test]
async fn each_task_row_reports_its_newest_activity_even_from_an_ended_session() {
    let h = harness().await;
    let (goal, repo) = h.goal().await;
    let task = h
        .store
        .create_task(new_task(&goal, &repo, "worked", vec![]))
        .await
        .unwrap();
    let untouched = h
        .store
        .create_task(new_task(&goal, &repo, "untouched", vec![]))
        .await
        .unwrap();
    let agent = &h.store.list_task_agents(&task.id).await.unwrap()[0];
    let ended = h.session(&goal, Some(&task), Seat::Agent, &agent.id).await;
    let live = h.session(&goal, Some(&task), Seat::Agent, &agent.id).await;
    h.store
        .set_session_status(&ended.id, ariadne_core::SessionStatus::Exited)
        .await
        .unwrap();
    // The live row sorts first as text, but 10:04 UTC is the latest instant.
    let latest = "2026-03-01T10:04:00Z";
    for (id, at) in [(&live.id, "2026-03-01T11:02:00+01:00"), (&ended.id, latest)] {
        sqlx::query("UPDATE agent_sessions SET last_activity_at = ? WHERE id = ?")
            .bind(at)
            .bind(id)
            .execute(&h.db)
            .await
            .unwrap();
    }
    h.session(
        &goal,
        Some(&untouched),
        Seat::Agent,
        &h.store.list_task_agents(&untouched.id).await.unwrap()[0].id,
    )
    .await;

    let page: Value = h.get("/v1/tasks").await;
    let rows = page["tasks"].as_array().unwrap();
    assert_eq!(row(rows, &task.id)["last_activity_at"], latest);
    assert!(row(rows, &untouched.id).get("last_activity_at").is_none());
}

/// A page of 200 rows stays small because a row is short: it holds no field
/// that only the task itself shows, and none that says nothing.
#[tokio::test]
async fn a_row_holds_only_what_a_list_shows() {
    let h = harness().await;
    let (goal, repo) = h.goal().await;
    let filled = fill(&h, &goal, &repo, 1).await;

    let page: Value = h.get("/v1/tasks").await;
    let rows = page["tasks"].as_array().unwrap();

    let mut plain = vec![
        "id",
        "goal_id",
        "title",
        "status",
        "branch",
        "landing",
        "usage",
        "created_at",
        "updated_at",
    ];
    plain.sort();
    let mut waiting = fields(row(rows, &filled.waiting.id));
    waiting.retain(|field| *field != "reason");
    waiting.sort();
    assert_eq!(waiting, plain);
    for row in rows {
        for field in ["description", "agents", "worktree_path", "repo_id"] {
            assert!(row.get(field).is_none(), "{field} in {row}");
        }
    }
}

#[tokio::test]
async fn the_row_of_a_review_or_babysit_task_names_its_operation() {
    let h = harness().await;
    let (goal, repo) = h.goal().await;
    let filled = fill(&h, &goal, &repo, 1).await;
    let (babysitting, _) = h
        .store
        .start_pr_operation(StartPrOperation {
            operation: PrOperation::Babysit,
            repository_id: repo.id.clone(),
            number: 1,
            url: "https://github.com/acme/widgets/pull/1".into(),
            title: "Add widgets".into(),
            pin: test_pin(),
            skills: Vec::new(),
        })
        .await
        .unwrap();

    let page: Value = h.get("/v1/tasks").await;
    let rows = page["tasks"].as_array().unwrap();

    let operations = [
        (&filled.reviewing.task.id, "review"),
        (&babysitting.task.id, "babysit"),
    ];
    for (id, operation) in operations {
        assert_eq!(row(rows, id)["operation"], operation);
    }
    for other in rows {
        if operations.iter().all(|(id, _)| other["id"] != **id) {
            assert!(other.get("operation").is_none(), "{other}");
        }
    }
}

/// The largest row of a task with no workflow, on a model id as long as the
/// ones that agents offer, still leaves a full page below 100 KB.
#[tokio::test]
async fn a_full_page_of_tasks_with_no_workflow_stays_below_100_kb() {
    let h = harness().await;
    let (_, repo) = h.goal().await;
    for number in 0..200 {
        let mut agent = staffing("", &["coding"]);
        agent.pin.model = "claude-agent-acp:claude-sonnet-5".into();
        agent.pin.effort = Some("medium".into());
        h.store
            .create_standalone_task(ariadne_store::NewStandaloneTask {
                repo_id: repo.id.clone(),
                title: format!("Bump the dependencies of crate {number}"),
                description: "do things".into(),
                workflow: None,
                agents: vec![agent],
                base_branch: None,
                issue_url: None,
            })
            .await
            .unwrap();
    }

    let (status, body) = h.send(get("/v1/tasks?limit=200")).await;

    assert_eq!(status, StatusCode::OK);
    let page: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(ids(&page).len(), 200);
    assert_eq!(page["tasks"][0]["agent"]["effort"], "medium");
    assert!(body.len() < 100_000, "{} bytes", body.len());
}

/// The statements run inside the span `list_read`. sqlx logs one event for
/// each statement, and its connection thread runs it in the caller's span.
static STATEMENTS: AtomicUsize = AtomicUsize::new(0);

struct CountStatements;

impl<S> tracing_subscriber::Layer<S> for CountStatements
where
    S: tracing::Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_event(&self, event: &tracing::Event<'_>, context: Context<'_, S>) {
        let counted = event.metadata().target() == "sqlx::query"
            && context
                .event_scope(event)
                .is_some_and(|mut scope| scope.any(|span| span.name() == "list_read"));
        if counted {
            STATEMENTS.fetch_add(1, Ordering::SeqCst);
        }
    }
}

async fn statements_of_one_list_read(h: &Harness) -> (usize, usize) {
    let before = STATEMENTS.load(Ordering::SeqCst);
    let page: Value = h
        .get("/v1/tasks")
        .instrument(tracing::info_span!("list_read"))
        .await;
    (ids(&page).len(), STATEMENTS.load(Ordering::SeqCst) - before)
}

#[tokio::test]
async fn the_list_runs_as_many_queries_for_many_tasks_as_for_few() {
    // The statements run on the threads of the database connections, which
    // only a global subscriber reaches.
    tracing::subscriber::set_global_default(tracing_subscriber::registry().with(CountStatements))
        .unwrap();
    let h = harness().await;
    let (goal, repo) = h.goal().await;
    fill(&h, &goal, &repo, 1).await;
    // The first read of a new database also writes the daemon's identity.
    let _: Value = h.get("/v1/tasks").await;

    let (few, of_few) = statements_of_one_list_read(&h).await;
    for number in 2..6 {
        fill(&h, &goal, &repo, number).await;
    }
    let (many, of_many) = statements_of_one_list_read(&h).await;

    assert_eq!(many, 5 * few);
    assert!(of_few > 0, "no statement was counted");
    assert_eq!(of_many, of_few, "{few} tasks, then {many}");
}

fn ids(page: &Value) -> Vec<String> {
    page["tasks"]
        .as_array()
        .expect("a page holds its tasks")
        .iter()
        .map(|row| row["id"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn a_page_holds_50_tasks_by_default_and_200_at_most() {
    let h = harness().await;
    let (goal, repo) = h.goal().await;
    let mut made = Vec::new();
    for number in 0..201 {
        let new = new_task(&goal, &repo, &format!("task {number}"), vec![]);
        made.push(h.store.create_task(new).await.unwrap().id);
    }

    let default: Value = h.get("/v1/tasks").await;
    assert_eq!(ids(&default).len(), 50);

    let first: Value = h.get("/v1/tasks?limit=500").await;
    assert_eq!(ids(&first).len(), 200);
    assert_eq!(first["total"], 201);

    let cursor = first["next_cursor"].as_str().expect("one task is left");
    let last: Value = h.get(&format!("/v1/tasks?limit=500&cursor={cursor}")).await;
    assert_eq!(last["next_cursor"], Value::Null);
    assert_eq!(last["total"], 201);

    made.sort();
    made.reverse();
    let read = [ids(&first), ids(&last)].concat();
    assert_eq!(read, made, "each task is on one page, newest first");
}

#[tokio::test]
async fn an_unreadable_cursor_of_the_task_list_is_refused() {
    let h = harness().await;

    let error = h
        .error(
            get("/v1/tasks?cursor=not-a-cursor"),
            StatusCode::BAD_REQUEST,
        )
        .await;

    assert_eq!(error.error.code, "invalid_cursor");
}

/// `live` answers what the active view of the goals board shows: each task of
/// a goal that is planning or active, an ended one too, and each task with no
/// goal that is neither finished nor cancelled. The rest is on no page.
#[tokio::test]
async fn the_live_tasks_are_those_of_live_goals_and_the_unended_ones_with_no_goal() {
    let h = harness().await;
    let (live, repo) = h.goal().await;
    let ended = h.goal_on(&repo, test_pin()).await;
    let of_live = h
        .store
        .create_task(new_task(&live, &repo, "of a live goal", vec![]))
        .await
        .unwrap();
    let cancelled_of_live = h
        .store
        .create_task(new_task(&live, &repo, "cancelled in a live goal", vec![]))
        .await
        .unwrap();
    h.store
        .create_task(new_task(&ended, &repo, "of an ended goal", vec![]))
        .await
        .unwrap();
    let mut alone = Vec::new();
    for title in ["alone", "alone and cancelled"] {
        let steps = vec![
            staffing("develop", &["coding"]),
            staffing("review", &["code-review"]),
        ];
        let task = h
            .store
            .create_standalone_task(ariadne_store::NewStandaloneTask {
                repo_id: repo.id.clone(),
                title: title.into(),
                description: "do".into(),
                workflow: Some(live.workflow.clone()),
                agents: steps,
                base_branch: None,
                issue_url: None,
            })
            .await
            .unwrap();
        alone.push(task.id);
    }
    for id in [&cancelled_of_live.id, &alone[1]] {
        h.store
            .transition_task(id, TaskStatus::Cancelled, Actor::User, None, None)
            .await
            .unwrap();
    }
    h.store
        .set_goal_status(&ended.id, GoalStatus::Cancelled)
        .await
        .unwrap();

    let page: Value = h.get("/v1/tasks?live=true&limit=200").await;

    let mut expected = vec![of_live.id, cancelled_of_live.id, alone[0].clone()];
    expected.sort();
    expected.reverse();
    assert_eq!(ids(&page), expected);
    assert_eq!(page["total"], 3);
    assert_eq!(page["next_cursor"], Value::Null);
    let all: Value = h.get("/v1/tasks?limit=200").await;
    assert_eq!(all["total"], 5);
}

fn sorted(mut ids: Vec<String>) -> Vec<String> {
    ids.sort();
    ids
}

/// `top`, `parent` and `tree` narrow the list at the daemon, and a parent row
/// counts the subtasks of its fan-out step (http-api-event-stream-and-usage,
/// "Filters of the tree in the task list", "Tree filter", "Count of the
/// subtasks in a read").
#[tokio::test]
async fn the_tree_filters_narrow_the_list() {
    use crate::subtasks::{APPROVED_FAN, fanned, subtask, task_on};

    let h = harness().scheduler().await;
    let (task, plan) = fanned(&h).await;
    let first = subtask(&h, &task, &plan, "Write the store").await;
    let second = subtask(&h, &task, &plan, "Write the route").await;
    let other = task_on(&h, "approved-fan", APPROVED_FAN, &["plan", "validate"]).await;

    let listed = async |uri: &str| -> Vec<String> {
        let page: Value = h.get(uri).await;
        sorted(ids(&page))
    };
    assert_eq!(
        listed("/v1/tasks?top=true").await,
        sorted(vec![task.id.clone(), other.id.clone()])
    );
    assert_eq!(
        listed(&format!("/v1/tasks?parent={}", task.id)).await,
        sorted(vec![first.id.clone(), second.id.clone()])
    );
    assert_eq!(
        listed(&format!("/v1/tasks?tree={}", task.id)).await,
        sorted(vec![task.id.clone(), first.id.clone(), second.id.clone()])
    );
    assert_eq!(
        listed(&format!("/v1/tasks?tree={}", first.id)).await,
        vec![first.id.clone()]
    );

    let page: Value = h.get(&format!("/v1/tasks?tree={}", task.id)).await;
    let rows = page["tasks"].as_array().unwrap();
    let parent = row(rows, &task.id);
    assert_eq!(parent["parent_id"], Value::Null);
    assert_eq!(
        parent["subtasks"],
        json!([{"step": "plan", "all": 2, "done": 0, "failed": 0}])
    );
    let child = row(rows, &first.id);
    assert_eq!(child["parent_id"], task.id);
    assert_eq!(child["parent_step"], "plan");
}

/// `live` keeps a whole tree while its top task is open, an ended subtask
/// too, and drops the whole tree when the top task ends
/// (http-api-event-stream-and-usage, "Live trees filter").
#[tokio::test]
async fn a_live_list_keeps_a_whole_tree() {
    use crate::subtasks::{fanned, finish, on_step, subtask};
    use crate::workflow_steps::session_at;

    let h = harness().scheduler().await;
    let (task, plan) = fanned(&h).await;
    let item = subtask(&h, &task, &plan, "Write the store").await;
    h.complete_step(&task, &plan, "One subtask is planned.")
        .await;
    finish(&h, &item).await;
    on_step(&h, &task, "validate").await;
    assert_eq!(h.status(&item.id).await, TaskStatus::Finished);

    let live: Value = h.get("/v1/tasks?live=true").await;
    assert_eq!(
        sorted(ids(&live)),
        sorted(vec![task.id.clone(), item.id.clone()])
    );

    let validate = session_at(&h, &task, "validate").await;
    h.complete_step(&task, &validate, "The work is valid.")
        .await;
    assert_eq!(h.status(&task.id).await, TaskStatus::Finished);
    let live: Value = h.get("/v1/tasks?live=true").await;
    assert_eq!(ids(&live), Vec::<String>::new());
}
