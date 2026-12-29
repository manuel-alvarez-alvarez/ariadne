//! `GET /v1/tasks` reads the parts of all its tasks in groups (012).
//!
//! The list holds tasks of each kind that reads a different part, so that a
//! part read for one task and given to another shows, and so that the query
//! count covers each grouped read.

use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{Value, json};
use tracing::Instrument;
use tracing_subscriber::layer::{Context, SubscriberExt};
use tracing_subscriber::registry::LookupSpan;

use ariadne_core::id::new_id;
use ariadne_core::workflow::PrOperation;
use ariadne_core::{Actor, Seat, TaskStatus, TokenUsage};
use ariadne_store::{
    Goal, NewTask, NewTaskAgent, Repository, SourceTaskReference, StartPrOperation, Task,
};

use crate::common::{Harness, harness, put_json, test_pin};

/// The tasks of one [`fill`].
struct Filled {
    /// Staffed with named skills, a brief, a live session and an ended one.
    staffed: Task,
    /// Started on `staffed` before `staffed` finished.
    stacked: Task,
    cancelled: Task,
    standalone: Task,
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
        .create_standalone_task(
            &repo.id,
            "standalone",
            "do things",
            Some(&goal.workflow),
            vec![
                staffing("develop", &["coding"]),
                staffing("review", &["code-review"]),
            ],
        )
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
        "repo_id": repo.id, "title": "remote", "description": "d",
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

#[tokio::test]
async fn each_row_of_the_list_holds_the_parts_of_its_own_task() {
    let h = harness().await;
    let (goal, repo) = h.goal().await;
    let first = fill(&h, &goal, &repo, 1).await;
    let second = fill(&h, &goal, &repo, 2).await;

    let rows: Vec<Value> = h.get("/v1/tasks").await;

    // A task another host runs answers its own read from that host.
    for row in rows
        .iter()
        .filter(|row| row["id"] != first.far.as_str() && row["id"] != second.far.as_str())
    {
        let alone: Value = h
            .get(&format!("/v1/tasks/{}", row["id"].as_str().unwrap()))
            .await;
        assert_eq!(row, &alone);
    }

    for filled in [&first, &second] {
        let staffed = row(&rows, &filled.staffed.id);
        // The workflow adds `merge` to the skills of its last column.
        assert_eq!(
            staffed["agents"][0]["skills"],
            json!(["research", "coding", "merge"])
        );
        assert_eq!(staffed["agents"][1]["skills"], json!(["code-review"]));
        let sessions = h
            .store
            .list_sessions(ariadne_store::SessionFilter {
                task_id: Some(filled.staffed.id.clone()),
                live_only: true,
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(staffed["agents"][0]["session_id"], sessions[0].id.as_str());
        assert_eq!(staffed["agents"][1]["session_id"], Value::Null);
        assert_eq!(staffed["usage"]["total"]["input_tokens"], 120);
        assert_eq!(
            staffed["usage"]["agents"][0]["skills"],
            json!(["research", "coding", "merge"])
        );

        let stacked = row(&rows, &filled.stacked.id);
        assert_eq!(stacked["depends_on"], json!([filled.staffed.id]));
        assert_eq!(stacked["stacked_on"], json!([filled.staffed.id]));

        let cancelled = row(&rows, &filled.cancelled.id);
        assert_eq!(cancelled["reason"], "not wanted");

        let standalone = row(&rows, &filled.standalone.id);
        assert_eq!(standalone["workflow"], goal.workflow.as_str());
        assert_eq!(standalone["steps"][0]["id"], "develop");

        let reviewing = row(&rows, &filled.reviewing.task.id);
        assert_eq!(reviewing["operation"], "review");
        assert_eq!(
            reviewing["pr_url"],
            format!(
                "https://github.com/acme/widgets/pull/{}",
                if filled.far == first.far { 1 } else { 2 }
            )
        );

        let far = row(&rows, &filled.far);
        assert_eq!(far["host"], "far");
        assert_eq!(far["host_unreachable"], true);
        assert_eq!(far["depends_on"], json!([filled.staffed.id]));
        assert_eq!(
            far["agents"][0]["session_id"],
            format!("far~{}~far-session", filled.far)
        );

        assert_eq!(row(&rows, &filled.unplaced.id)["host_pending"], true);
        assert_eq!(staffed["host_pending"], false);
        assert_eq!(row(&rows, &filled.waiting.id)["reason"], "no host is free");

        let remote = row(&rows, &filled.remote);
        assert_eq!(
            remote["execution_context"]["source_goal"]["title"],
            "Source goal"
        );
        assert_eq!(remote["workflow"], "saved-workflow");
        assert_eq!(remote["steps"][0]["title"], "Develop");
    }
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
    let rows: Vec<Value> = h
        .get("/v1/tasks")
        .instrument(tracing::info_span!("list_read"))
        .await;
    (rows.len(), STATEMENTS.load(Ordering::SeqCst) - before)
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
    let _: Vec<Value> = h.get("/v1/tasks").await;

    let (few, of_few) = statements_of_one_list_read(&h).await;
    for number in 2..6 {
        fill(&h, &goal, &repo, number).await;
    }
    let (many, of_many) = statements_of_one_list_read(&h).await;

    assert_eq!(many, 5 * few);
    assert!(of_few > 0, "no statement was counted");
    assert_eq!(of_many, of_few, "{few} tasks, then {many}");
}
