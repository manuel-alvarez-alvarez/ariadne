//! Attach/logs helpers: resolve an Ariadne id to a session's console.
//!
//! The id is a session, task or goal id — a task or goal one resolves to the
//! session of the wanted seat (the current column's agent for tasks, the
//! orchestrator for goals). With no live session for it, attach revives the most recent
//! matching session (`POST /v1/sessions/{id}/resume`) and attaches to the
//! fresh agent that resumes the same conversation. An agent that attach
//! itself revived goes with its console: when the console closes with no
//! turn running, attach ends the session again ([`end_revived`]).

use std::future::Future;

use anyhow::{Result, bail};

use ariadne_api::sessions::{SessionDto, SessionEntryDto, SessionPageDto, SessionPageQuery};
use ariadne_api::tasks::TaskDto;
use ariadne_api::trajectory::TrajectoryQuery;
use ariadne_client::{Client, ClientError};
use ariadne_core::models::agent_of;
use ariadne_core::{MemberStatus, Seat};

use crate::commands::query_path;
use crate::output::{note, style, view};

/// A hint about what this command is doing on the caller's behalf — reviving
/// a session, attaching to one — never the payload itself, so it is dimmed
/// the way every other line that is context rather than content is.
fn hint(message: &str) -> String {
    style::paint(view().color, style::META, message)
}

/// The sessions of the id that its console can be, the best one first, plus
/// the seat they are of: task first (default agent), then goal (default
/// orchestrator).
///
/// With no sessions on either side the id itself decides the wording — a task
/// without sessions used to be reported as a missing *orchestrator* session,
/// and an id naming nothing at all got the same message as a real task.
async fn candidates(
    client: &Client,
    id: &str,
    seat: Option<Seat>,
) -> Result<(Vec<SessionEntryDto>, Seat)> {
    for (query, default) in [("task", Seat::Agent), ("goal", Seat::Orchestrator)] {
        let page: SessionPageDto = client
            .get_json(&query_path(
                "/v1/sessions",
                &SessionPageQuery {
                    all: Some(true),
                    task: (query == "task").then(|| id.to_string()),
                    goal: (query == "goal").then(|| id.to_string()),
                    ..SessionPageQuery::default()
                },
            )?)
            .await?;
        let mut sessions = page.sessions;
        if sessions.is_empty() {
            continue;
        }
        let wanted = seat.unwrap_or(default);
        // The agents of the columns a task has left keep their sessions, live
        // or not. A task's console is its current column's, so the listing is
        // narrowed to the agents of that column before a session is picked
        // from it. The agent of a fan-out step sits in another seat, so the
        // id of the agent decides, and not the seat.
        let agents = match query == "task" && wanted == Seat::Agent {
            true => current_agents(client, id).await?,
            false => Vec::new(),
        };
        if agents.is_empty() {
            sessions.retain(|s| s.seat == Some(wanted));
        } else {
            let place = |s: &SessionEntryDto| {
                let agent = s.task_agent_id.as_deref()?;
                agents.iter().position(|a| a == agent)
            };
            sessions.retain(|s| place(s).is_some());
            // The member that asks comes first, then the others in the order
            // of their list.
            sessions.sort_by_key(|s| {
                let asks = s.status.is_some_and(|status| status.is_live())
                    && s.attention_reason.is_some_and(|reason| reason.is_prompt());
                (!asks, place(s))
            });
        }
        return Ok((sessions, wanted));
    }
    for (kind, default) in [("tasks", Seat::Agent), ("goals", Seat::Orchestrator)] {
        if found::<serde_json::Value>(client, &format!("/v1/{kind}/{id}"))
            .await?
            .is_some()
        {
            return Ok((vec![], seat.unwrap_or(default)));
        }
    }
    bail!("no such task, goal or session: {id}")
}

/// The agents of the column a task is in, which are the ones its console can
/// belong to: one, or the members of a parallel step that run, in their
/// order. None while the task has not entered a column, or where the column
/// has no agent yet.
async fn current_agents(client: &Client, task_id: &str) -> Result<Vec<String>> {
    let Some(task) = found::<TaskDto>(client, &format!("/v1/tasks/{task_id}")).await? else {
        return Ok(Vec::new());
    };
    let Some(step) = task.step.as_deref() else {
        return Ok(Vec::new());
    };
    let steps = task_steps(client, &task).await;
    let owners: Vec<&str> = match task.members.is_empty() {
        true => vec![session_owner(&steps, step)],
        false => task
            .members
            .iter()
            .filter(|m| m.status == MemberStatus::Running)
            .map(|m| m.id.as_str())
            .collect(),
    };
    Ok(owners
        .into_iter()
        .filter_map(|owner| task.agents.iter().find(|a| a.step == owner))
        .map(|a| a.id.clone())
        .collect())
}

/// What a GET on `path` answers with, or nothing at all when it 404s.
async fn found<T: serde::de::DeserializeOwned>(client: &Client, path: &str) -> Result<Option<T>> {
    match client.get_json::<T>(path).await {
        Ok(value) => Ok(Some(value)),
        Err(ClientError::Api { status, .. }) if status == http::StatusCode::NOT_FOUND => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Find the live session for a task or goal seat. Its persisted status is
/// the liveness check: the daemon's runtime owns the agent, and the liveness
/// sweep keeps the row honest.
pub(crate) async fn resolve_live(
    client: &Client,
    id: &str,
    seat: Option<Seat>,
) -> Result<SessionDto> {
    let (sessions, wanted) = candidates(client, id, seat).await?;
    let session = sessions
        .into_iter()
        .find(|s| s.status.is_some_and(|status| status.is_live()))
        .ok_or_else(|| {
            anyhow::anyhow!(
                "no live {} session found for {id} (is the agent running?)",
                wanted.as_str()
            )
        })?;
    client
        .get_json(&format!("/v1/sessions/{}", session.id))
        .await
        .map_err(Into::into)
}

/// No live session: revive the most recent resumable session of the wanted
/// seat.
async fn revive(client: &Client, id: &str, seat: Option<Seat>) -> Result<SessionDto> {
    let (sessions, wanted) = candidates(client, id, seat).await?;
    let target = sessions
        .into_iter()
        .find(|s| s.internal_session_id.is_some())
        .ok_or_else(|| {
            anyhow::anyhow!(
                "no {} session (live or finished) found for {id} that can be resumed",
                wanted.as_str()
            )
        })?;
    note(&hint(&format!(
        "no live session for {id} — reviving session {} ({})",
        target.id, target.agent_id
    )));
    client
        .post_empty(&format!("/v1/sessions/{}/resume", target.id))
        .await
        .map_err(Into::into)
}

/// The console that attach opens on a session: the real terminal or piped
/// console in production, and a stand-in in tests so `attach_any` can be
/// driven end-to-end without taking the test runner's terminal.
trait Console {
    fn open(&self, client: &Client, session_id: &str) -> impl Future<Output = Result<()>>;
}

struct LiveConsole;

impl Console for LiveConsole {
    async fn open(&self, client: &Client, session_id: &str) -> Result<()> {
        crate::commands::console::attach(client, session_id).await
    }
}

/// Attach to one specific session: its console when it is live, else revive
/// it first.
async fn attach_session(
    client: &Client,
    session: SessionDto,
    console: &impl Console,
) -> Result<()> {
    if session.status.is_live() {
        return attach_to(client, &session, console).await;
    }
    let session: SessionDto = {
        note(&hint(&format!(
            "session {} has ended — reviving it ({})",
            session.id,
            agent_of(&session.model)
        )));
        client
            .post_empty(&format!("/v1/sessions/{}/resume", session.id))
            .await?
    };
    attach_to_revived(client, &session, console).await
}

/// The columns of the task's workflow: those it ran with, else its goal's,
/// else its own. Empty where the goal cannot be read.
async fn task_steps(client: &Client, t: &TaskDto) -> Vec<ariadne_api::workflows::WorkflowStepDto> {
    match (&t.execution_context, &t.goal_id) {
        (Some(context), _) => context.workflow.steps.clone(),
        (None, Some(goal_id)) => client
            .get_json::<ariadne_api::goals::GoalDto>(&format!("/v1/goals/{goal_id}"))
            .await
            .map(|g| g.steps)
            .unwrap_or_default(),
        (None, None) => t.steps.clone(),
    }
}

/// The column whose agent runs `step`: the column itself, or, where the
/// workflow has it run in an earlier column's session, that column's owner.
pub(crate) fn session_owner<'a>(
    steps: &'a [ariadne_api::workflows::WorkflowStepDto],
    step: &'a str,
) -> &'a str {
    let mut current = step;
    for _ in 0..=steps.len() {
        match steps
            .iter()
            .find(|s| s.id == current)
            .and_then(|s| s.session.as_deref())
        {
            Some(next) => current = next,
            None => break,
        }
    }
    current
}

/// The session of one named workflow column, or of one member of a parallel
/// step, of a stepped task, whether or not it is the current one — unlike [`resolve_live`], `--step` reaches a
/// column idle between its turns, which carries a session but no live one.
pub(crate) async fn resolve_step(client: &Client, task_id: &str, step: &str) -> Result<SessionDto> {
    let t: TaskDto = client.get_json(&format!("/v1/tasks/{task_id}")).await?;
    let steps = task_steps(client, &t).await;
    let owner = session_owner(&steps, step);
    let agent = t
        .agents
        .iter()
        .find(|a| a.step == owner)
        .ok_or_else(|| anyhow::anyhow!("task {task_id} staffs no agent on column {step}"))?;
    let session_id = agent.session_id.as_deref().ok_or_else(|| {
        anyhow::anyhow!("no session recorded yet for column {step} of task {task_id}")
    })?;
    client
        .get_json(&format!("/v1/sessions/{session_id}"))
        .await
        .map_err(Into::into)
}

/// `task attach --step <id>`: the console of the named column's agent.
pub(crate) async fn attach_step(client: &Client, task_id: &str, step: &str) -> Result<()> {
    let session = resolve_step(client, task_id, step).await?;
    attach_to(client, &session, &LiveConsole).await
}

/// Attach to a task or goal id: the live session of the wanted seat, or the
/// most recent resumable session of that seat revived.
pub(crate) async fn attach(client: &Client, id: &str, seat: Option<Seat>) -> Result<()> {
    attach_seat(client, id, seat, &LiveConsole).await
}

async fn attach_seat(
    client: &Client,
    id: &str,
    seat: Option<Seat>,
    console: &impl Console,
) -> Result<()> {
    match resolve_live(client, id, seat).await {
        Ok(session) => attach_to(client, &session, console).await,
        Err(_) => {
            let session = revive(client, id, seat).await?;
            attach_to_revived(client, &session, console).await
        }
    }
}

/// `ariadne attach <id>`: session, task or goal id.
pub(crate) async fn attach_any(client: &Client, id: &str, seat: Option<Seat>) -> Result<()> {
    attach_any_on(client, id, seat, &LiveConsole).await
}

async fn attach_any_on(
    client: &Client,
    id: &str,
    seat: Option<Seat>,
    console: &impl Console,
) -> Result<()> {
    // Which of the three it is decides everything below, so a short id that
    // names one of each is refused here rather than resolved to whichever
    // list happens to be probed first.
    let id = &crate::commands::resolve::attachable(client, id).await?;
    if let Some(session) = found::<SessionDto>(client, &format!("/v1/sessions/{id}")).await? {
        if seat.is_some() {
            bail!(
                "--seat does not apply to a session id: {id} is already the {} session of that agent \
                 (pass the task or goal id to pick a seat)",
                session.seat.map_or("-", |seat| seat.as_str())
            );
        }
        return attach_session(client, session, console).await;
    }
    attach_seat(client, id, seat, console).await
}

async fn attach_to(client: &Client, session: &SessionDto, console: &impl Console) -> Result<()> {
    note(&hint(&format!(
        "attaching to the console ({} / {})",
        session.seat.map_or("-", |seat| seat.as_str()),
        agent_of(&session.model)
    )));
    console.open(client, &session.id).await
}

/// Termination signals that close a revived console before it returns on its
/// own: SIGHUP (a closed terminal window) and SIGTERM on Unix, or the
/// console-close event on Windows.
///
/// Installed before the console starts and held until [`end_revived`] finishes
/// so neither the first signal nor a repeated one kills the process before the
/// daemon receives the kill request.
struct CloseSignal {
    #[cfg(unix)]
    sighup: Option<tokio::signal::unix::Signal>,
    #[cfg(unix)]
    sigterm: Option<tokio::signal::unix::Signal>,
    #[cfg(windows)]
    ctrl_close: Option<tokio::signal::windows::CtrlClose>,
}

impl CloseSignal {
    fn install() -> Self {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{SignalKind, signal};
            Self {
                sighup: signal(SignalKind::hangup()).ok(),
                sigterm: signal(SignalKind::terminate()).ok(),
            }
        }
        #[cfg(windows)]
        {
            Self {
                ctrl_close: tokio::signal::windows::ctrl_close().ok(),
            }
        }
        #[cfg(not(any(unix, windows)))]
        {
            Self {}
        }
    }

    async fn recv(&mut self) {
        #[cfg(unix)]
        {
            match (&mut self.sighup, &mut self.sigterm) {
                (Some(hup), Some(term)) => {
                    tokio::select! {
                        _ = hup.recv() => {}
                        _ = term.recv() => {}
                    }
                }
                (Some(hup), None) => {
                    let _ = hup.recv().await;
                }
                (None, Some(term)) => {
                    let _ = term.recv().await;
                }
                (None, None) => std::future::pending::<()>().await,
            }
        }
        #[cfg(windows)]
        {
            match &mut self.ctrl_close {
                Some(close) => {
                    let _ = close.recv().await;
                }
                None => std::future::pending::<()>().await,
            }
        }
        #[cfg(not(any(unix, windows)))]
        {
            std::future::pending::<()>().await
        }
    }
}

/// Attach to a session this command revived, and end it again when the
/// console closes. The console's own outcome is what the command answers
/// with: a session that could not be ended is a hint, never the error.
async fn attach_to_revived(
    client: &Client,
    session: &SessionDto,
    console: &impl Console,
) -> Result<()> {
    let mut close = CloseSignal::install();
    attach_to_revived_with(
        client,
        session,
        attach_to(client, session, console),
        close.recv(),
    )
    .await
}

async fn attach_to_revived_with<F, C>(
    client: &Client,
    session: &SessionDto,
    console: F,
    close: C,
) -> Result<()>
where
    F: Future<Output = Result<()>>,
    C: Future<Output = ()>,
{
    let outcome = tokio::select! {
        outcome = console => outcome,
        () = close => Ok(()),
    };
    let said = match end_revived(client, &session.id).await {
        Ok(Some(Left::Ended)) => format!(
            "session {} was revived for this console, so it has ended with it — \
             attach again to revive it",
            session.id
        ),
        Ok(Some(Left::AtWork)) => format!(
            "session {} was revived for this console and still runs a turn — it keeps running \
             (end it with: ariadne session kill {})",
            session.id, session.id
        ),
        Ok(None) => return outcome,
        Err(e) => format!(
            "session {} was revived for this console and could not be ended: {e} \
             (end it with: ariadne session kill {})",
            session.id, session.id
        ),
    };
    note(&hint(&said));
    outcome
}

/// How [`end_revived`] left a session that was still live.
#[derive(Debug, PartialEq, Eq)]
enum Left {
    /// Nothing was running in it, so its agent was killed.
    Ended,
    /// A turn runs, or a message waits behind one: the work was asked for
    /// through the console, and closing the console does not cancel it.
    AtWork,
}

/// End a session that attach revived, once its console has closed: the agent
/// was started for the console alone, so nothing else ends it, and it would
/// stay listed as running for as long as its process lives. `None` when the
/// session has already ended by itself.
async fn end_revived(client: &Client, session_id: &str) -> Result<Option<Left>> {
    let query = TrajectoryQuery {
        limit: Some(1),
        ..Default::default()
    };
    let state = client.trajectory(session_id, &query).await?.session;
    if !state.status.is_live() {
        return Ok(None);
    }
    if state.running_turn_id.is_some() || !state.queued.is_empty() {
        return Ok(Some(Left::AtWork));
    }
    let _: SessionDto = client
        .post_empty(&format!("/v1/sessions/{session_id}/kill"))
        .await?;
    Ok(Some(Left::Ended))
}

#[cfg(test)]
mod tests {
    use super::*;

    use ariadne_core::SessionStatus;

    use crate::commands::fixtures;
    use crate::commands::fixtures::session;

    /// A column that runs in an earlier column's session resolves to that
    /// column's agent, and a column with no `session` stays itself.
    #[test]
    fn a_shared_column_resolves_to_its_session_owner() {
        let column = |id: &str, session: Option<&str>| ariadne_api::workflows::WorkflowStepDto {
            id: id.into(),
            title: id.into(),
            description: String::new(),
            skills: Vec::new(),
            ranks: Vec::new(),
            session: session.map(Into::into),
            ..Default::default()
        };
        let steps = [
            column("develop", None),
            column("review", None),
            column("merge", Some("develop")),
        ];
        assert_eq!(session_owner(&steps, "merge"), "develop");
        assert_eq!(session_owner(&steps, "review"), "review");
        assert_eq!(session_owner(&steps, "unknown"), "unknown");
    }

    fn entry(id: &str, agent_id: &str) -> SessionEntryDto {
        SessionEntryDto {
            id: id.into(),
            agent_id: agent_id.into(),
            title: Some("Continue this work".into()),
            goal_id: Some("01GOAL".into()),
            task_id: None,
            seat: Some(Seat::Orchestrator),
            task_agent_id: None,
            step: None,
            model: Some("codex-acp:model".into()),
            effort: None,
            internal_session_id: Some(id.into()),
            working_directory: Some("/work/api".into()),
            status: Some(SessionStatus::Starting),
            attention_reason: None,
            attention_since: None,
            last_activity_at: Some("2026-09-12T12:00:00Z".into()),
            usage: Some(Default::default()),
            context_used: None,
            context_size: None,
            created_at: Some("2026-09-12T12:00:00Z".into()),
            ended_at: None,
            pull_request_id: None,
            host: "local".into(),
            host_daemon_id: String::new(),
        }
    }

    /// A task's console is its current column's: with the sessions of two
    /// columns live, the one listed first by its latest activity being the
    /// column the task has left, attach and logs pick the current column's,
    /// and so does the revive of a task with no live session.
    #[tokio::test]
    async fn resolve_live_and_revive_pick_the_current_columns_session() {
        use std::sync::{Arc, Mutex};

        use axum::extract::{Path, State};
        use axum::routing::{get, post};
        use axum::{Json, Router};

        #[derive(Clone)]
        struct Api {
            live: bool,
            resumed: Arc<Mutex<Vec<String>>>,
        }

        async fn task() -> Json<TaskDto> {
            Json(TaskDto {
                issue_url: None,
                step: Some("review".into()),
                agents: vec![
                    fixtures::agent("01A", "develop", &["coding"]),
                    fixtures::agent("01B", "review", &["code-review"]),
                ],
                ..fixtures::task("01TASK", "01GOAL")
            })
        }

        fn column_session(id: &str, agent: &str, live: bool) -> SessionEntryDto {
            let mut entry = entry(id, "codex-acp");
            entry.goal_id = Some("01GOAL".into());
            entry.task_id = Some("01TASK".into());
            entry.seat = Some(Seat::Agent);
            entry.task_agent_id = Some(agent.into());
            entry.status = Some(if live {
                SessionStatus::Idle
            } else {
                SessionStatus::Exited
            });
            entry.model = Some("codex-acp:model".into());
            entry
        }

        async fn listed(State(api): State<Api>) -> Json<SessionPageDto> {
            // The develop column's session reported last, so it is listed
            // first; the task is in its review column all the same.
            Json(SessionPageDto {
                sessions: vec![
                    column_session("01DEVELOP", "01A", api.live),
                    column_session("01REVIEW", "01B", api.live),
                ],
                next_cursor: None,
                total: 2,
                unreachable_hosts: Vec::new(),
            })
        }

        async fn one_session(Path(id): Path<String>) -> Json<SessionDto> {
            Json(session(&id, "01GOAL", Some("01TASK")))
        }

        async fn resume(State(api): State<Api>, Path(id): Path<String>) -> Json<SessionDto> {
            api.resumed.lock().unwrap().push(id.clone());
            Json(session(&id, "01GOAL", Some("01TASK")))
        }

        for live in [true, false] {
            let api = Api {
                live,
                resumed: Arc::new(Mutex::new(Vec::new())),
            };
            let app = Router::new()
                .route("/v1/tasks/01TASK", get(task))
                .route("/v1/sessions", get(listed))
                .route("/v1/sessions/{id}", get(one_session))
                .route("/v1/sessions/{id}/resume", post(resume))
                .with_state(api.clone());
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
            let client = Client::tcp(format!("http://{address}"));

            if live {
                let found = resolve_live(&client, "01TASK", None).await.unwrap();
                assert_eq!(
                    found.id, "01REVIEW",
                    "the current column, not the latest row"
                );
            } else {
                resolve_live(&client, "01TASK", None)
                    .await
                    .expect_err("nothing live");
                let revived = revive(&client, "01TASK", None).await.unwrap();
                assert_eq!(revived.id, "01REVIEW");
                assert_eq!(*api.resumed.lock().unwrap(), ["01REVIEW"]);
            }
            server.abort();
        }
    }

    /// `--step` finds the agent staffed on the named column and resolves its
    /// session, whether or not that column is the task's current one.
    #[tokio::test]
    async fn resolve_step_finds_the_named_columns_session() {
        use axum::extract::Path;
        use axum::routing::get;
        use axum::{Json, Router};

        async fn task() -> Json<TaskDto> {
            Json(TaskDto {
                issue_url: None,
                step: Some("review".into()),
                agents: vec![
                    ariadne_api::tasks::TaskAgentDto {
                        session_id: Some("01DEVELOP".into()),
                        ..fixtures::agent("01A", "develop", &["coding"])
                    },
                    ariadne_api::tasks::TaskAgentDto {
                        session_id: Some("01REVIEW".into()),
                        ..fixtures::agent("01B", "review", &["code-review"])
                    },
                ],
                ..fixtures::task("01TASK", "01GOAL")
            })
        }

        async fn one_session(Path(id): Path<String>) -> Json<SessionDto> {
            Json(session(&id, "01GOAL", Some("01TASK")))
        }

        let app = Router::new()
            .route("/v1/tasks/01TASK", get(task))
            .route("/v1/sessions/{id}", get(one_session));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        let client = Client::tcp(format!("http://{address}"));
        let found = resolve_step(&client, "01TASK", "develop").await.unwrap();
        assert_eq!(
            found.id, "01DEVELOP",
            "the idle column, not the current one"
        );

        let err = resolve_step(&client, "01TASK", "merge")
            .await
            .expect_err("no agent on that column");
        server.abort();
        assert!(err.to_string().contains("merge"), "{err}");
    }

    #[tokio::test]
    async fn revival_uses_the_newest_resumable_session() {
        use axum::extract::{Path, State};
        use axum::routing::{get, post};
        use axum::{Json, Router};

        #[derive(Clone)]
        struct Api(std::sync::Arc<std::sync::Mutex<Option<String>>>);

        fn ended(id: &str) -> SessionEntryDto {
            let mut entry = entry(id, "codex-acp");
            entry.status = Some(SessionStatus::Exited);
            entry.seat = Some(Seat::Agent);
            entry.model = Some("codex-acp:model".into());
            entry
        }

        async fn listed() -> Json<SessionPageDto> {
            Json(SessionPageDto {
                sessions: vec![ended("newest"), ended("oldest")],
                next_cursor: None,
                total: 2,
                unreachable_hosts: Vec::new(),
            })
        }

        async fn resumed(State(api): State<Api>, Path(id): Path<String>) -> Json<SessionDto> {
            *api.0.lock().unwrap() = Some(id.clone());
            Json(SessionDto {
                status: SessionStatus::Running,
                ..session(&id, "01GOAL", Some("01TASK"))
            })
        }

        let resumed_id = std::sync::Arc::new(std::sync::Mutex::new(None));
        let app = Router::new()
            .route("/v1/sessions", get(listed))
            .route("/v1/sessions/{id}/resume", post(resumed))
            .with_state(Api(resumed_id.clone()));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        let resumed = revive(&Client::tcp(format!("http://{address}")), "01TASK", None)
            .await
            .unwrap();
        server.abort();

        assert_eq!(resumed.id, "newest");
        assert_eq!(resumed_id.lock().unwrap().as_deref(), Some("newest"));
    }

    /// A session that attach revived ends with its console: killed when no
    /// turn runs, left alone while a turn runs or a message waits behind
    /// one, and not touched when it has already ended by itself.
    #[tokio::test]
    async fn a_revived_session_ends_with_its_console_unless_it_is_at_work() {
        use std::sync::{Arc, Mutex};

        use axum::extract::{Path, State};
        use axum::routing::{get, post};
        use axum::{Json, Router};
        use serde_json::{Value, json};

        #[derive(Clone)]
        struct Api {
            killed: Arc<Mutex<Vec<String>>>,
        }

        /// The session id is the state the daemon answers with.
        async fn trajectory(Path(id): Path<String>) -> Json<Value> {
            let (status, turn, queued) = match id.as_str() {
                "idle" => ("running", Value::Null, json!([])),
                "turn" => ("running", json!("t1"), json!([])),
                "queued" => ("idle", Value::Null, json!([{"id": "q1", "text": "next"}])),
                _ => ("exited", Value::Null, json!([])),
            };
            Json(json!({
                "rev": 1,
                "session": {
                    "status": status, "attention_reason": null, "running_turn_id": turn,
                    "title": null, "mode": null, "config_options": [], "queued": queued,
                    "context": null,
                    "usage": {"input_tokens": 0, "cached_input_tokens": 0, "output_tokens": 0},
                    "cost": null, "commands": []
                },
                "turns": [], "has_older": false, "subagents": [], "plans": []
            }))
        }

        async fn kill(State(api): State<Api>, Path(id): Path<String>) -> Json<SessionDto> {
            api.killed.lock().unwrap().push(id.clone());
            Json(session(&id, "01GOAL", None))
        }

        let api = Api {
            killed: Arc::new(Mutex::new(Vec::new())),
        };
        let app = Router::new()
            .route("/v1/sessions/{id}/trajectory", get(trajectory))
            .route("/v1/sessions/{id}/kill", post(kill))
            .with_state(api.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let client = Client::tcp(format!("http://{address}"));

        for (id, left) in [
            ("idle", Some(Left::Ended)),
            ("turn", Some(Left::AtWork)),
            ("queued", Some(Left::AtWork)),
            ("exited", None),
        ] {
            assert_eq!(end_revived(&client, id).await.unwrap(), left, "{id}");
        }
        assert_eq!(*api.killed.lock().unwrap(), ["idle"]);
        server.abort();
    }

    /// `attach_any` revives and kills an ended session id, a task id with no
    /// live session, and a goal id with no live session, and never kills a
    /// session that was already live before the attach.
    #[tokio::test]
    async fn attach_any_ends_a_revived_session_and_leaves_a_live_one() {
        use std::sync::{Arc, Mutex};

        use axum::extract::{Path, Query, State};
        use axum::http::StatusCode;
        use axum::routing::{get, post};
        use axum::{Json, Router};
        use serde_json::{Value, json};

        const ENDED_SESSION: &str = "01m00000000000000000000001";
        const LIVE_SESSION: &str = "01m00000000000000000000002";
        const ENDED_TASK: &str = "01m00000000000000000000003";
        const ENDED_TASK_SESSION: &str = "01m00000000000000000000013";
        const ENDED_GOAL: &str = "01m00000000000000000000004";
        const ENDED_GOAL_SESSION: &str = "01m00000000000000000000014";
        const LIVE_TASK: &str = "01m00000000000000000000005";
        const LIVE_TASK_SESSION: &str = "01m00000000000000000000015";

        #[derive(Clone, Default)]
        struct Api {
            resumed: Arc<Mutex<Vec<String>>>,
            killed: Arc<Mutex<Vec<String>>>,
        }

        #[derive(Clone, Default)]
        struct ClosingConsole {
            opened: Arc<Mutex<Vec<String>>>,
        }

        impl Console for ClosingConsole {
            async fn open(&self, _client: &Client, session_id: &str) -> Result<()> {
                self.opened.lock().unwrap().push(session_id.to_string());
                Ok(())
            }
        }

        fn seat_entry(id: &str, seat: Seat, status: SessionStatus) -> SessionEntryDto {
            let mut row = entry(id, "codex-acp");
            row.seat = Some(seat);
            row.status = Some(status);
            row
        }

        async fn one_session(Path(id): Path<String>) -> Result<Json<SessionDto>, StatusCode> {
            let (status, task) = match id.as_str() {
                ENDED_SESSION => (SessionStatus::Exited, None),
                LIVE_SESSION => (SessionStatus::Running, None),
                LIVE_TASK_SESSION => (SessionStatus::Running, Some(LIVE_TASK)),
                _ => return Err(StatusCode::NOT_FOUND),
            };
            Ok(Json(SessionDto {
                status,
                ..session(&id, ENDED_GOAL, task)
            }))
        }

        async fn listed(Query(query): Query<SessionPageQuery>) -> Json<SessionPageDto> {
            let sessions = match (query.task.as_deref(), query.goal.as_deref()) {
                (Some(ENDED_TASK), _) => {
                    vec![seat_entry(
                        ENDED_TASK_SESSION,
                        Seat::Agent,
                        SessionStatus::Exited,
                    )]
                }
                (Some(LIVE_TASK), _) => {
                    vec![seat_entry(
                        LIVE_TASK_SESSION,
                        Seat::Agent,
                        SessionStatus::Running,
                    )]
                }
                (_, Some(ENDED_GOAL)) => vec![seat_entry(
                    ENDED_GOAL_SESSION,
                    Seat::Orchestrator,
                    SessionStatus::Exited,
                )],
                _ => Vec::new(),
            };
            Json(SessionPageDto {
                total: sessions.len(),
                sessions,
                next_cursor: None,
                unreachable_hosts: Vec::new(),
            })
        }

        async fn no_task() -> StatusCode {
            StatusCode::NOT_FOUND
        }

        async fn resume(State(api): State<Api>, Path(id): Path<String>) -> Json<SessionDto> {
            api.resumed.lock().unwrap().push(id.clone());
            Json(SessionDto {
                status: SessionStatus::Running,
                ..session(&id, ENDED_GOAL, None)
            })
        }

        async fn trajectory() -> Json<Value> {
            Json(json!({
                "rev": 1,
                "session": {
                    "status": "running", "attention_reason": null, "running_turn_id": null,
                    "title": null, "mode": null, "config_options": [], "queued": [],
                    "context": null,
                    "usage": {"input_tokens": 0, "cached_input_tokens": 0, "output_tokens": 0},
                    "cost": null, "commands": []
                },
                "turns": [], "has_older": false, "subagents": [], "plans": []
            }))
        }

        async fn kill(State(api): State<Api>, Path(id): Path<String>) -> Json<SessionDto> {
            api.killed.lock().unwrap().push(id.clone());
            Json(session(&id, ENDED_GOAL, None))
        }

        let api = Api::default();
        let app = Router::new()
            .route("/v1/sessions", get(listed))
            .route("/v1/sessions/{id}", get(one_session))
            .route("/v1/sessions/{id}/resume", post(resume))
            .route("/v1/sessions/{id}/trajectory", get(trajectory))
            .route("/v1/sessions/{id}/kill", post(kill))
            .route("/v1/tasks/{id}", get(no_task))
            .with_state(api.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let client = Client::tcp(format!("http://{address}"));
        let console = ClosingConsole::default();

        for target in [
            ENDED_SESSION,
            ENDED_TASK,
            ENDED_GOAL,
            LIVE_SESSION,
            LIVE_TASK,
        ] {
            attach_any_on(&client, target, None, &console)
                .await
                .unwrap();
        }
        server.abort();

        assert_eq!(
            *console.opened.lock().unwrap(),
            [
                ENDED_SESSION,
                ENDED_TASK_SESSION,
                ENDED_GOAL_SESSION,
                LIVE_SESSION,
                LIVE_TASK_SESSION,
            ]
        );
        assert_eq!(
            *api.resumed.lock().unwrap(),
            [ENDED_SESSION, ENDED_TASK_SESSION, ENDED_GOAL_SESSION]
        );
        assert_eq!(
            *api.killed.lock().unwrap(),
            [ENDED_SESSION, ENDED_TASK_SESSION, ENDED_GOAL_SESSION]
        );
    }

    /// A close signal while a revived console is still open drops the console
    /// and still kills the session.
    #[tokio::test]
    async fn a_close_signal_cancels_the_revived_console_and_kills_the_session() {
        use std::sync::{Arc, Mutex};

        use axum::extract::{Path, State};
        use axum::routing::{get, post};
        use axum::{Json, Router};
        use serde_json::{Value, json};

        #[derive(Clone, Default)]
        struct Api {
            killed: Arc<Mutex<Vec<String>>>,
        }

        async fn trajectory() -> Json<Value> {
            Json(json!({
                "rev": 1,
                "session": {
                    "status": "running", "attention_reason": null, "running_turn_id": null,
                    "title": null, "mode": null, "config_options": [], "queued": [],
                    "context": null,
                    "usage": {"input_tokens": 0, "cached_input_tokens": 0, "output_tokens": 0},
                    "cost": null, "commands": []
                },
                "turns": [], "has_older": false, "subagents": [], "plans": []
            }))
        }

        async fn kill(State(api): State<Api>, Path(id): Path<String>) -> Json<SessionDto> {
            api.killed.lock().unwrap().push(id.clone());
            Json(session(&id, "01GOAL", None))
        }

        let api = Api::default();
        let app = Router::new()
            .route("/v1/sessions/{id}/trajectory", get(trajectory))
            .route("/v1/sessions/{id}/kill", post(kill))
            .with_state(api.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let client = Client::tcp(format!("http://{address}"));
        let revived = session("01REVIVED", "01GOAL", None);

        attach_to_revived_with(
            &client,
            &revived,
            std::future::pending::<Result<()>>(),
            std::future::ready(()),
        )
        .await
        .unwrap();
        server.abort();

        assert_eq!(*api.killed.lock().unwrap(), ["01REVIVED"]);
    }
}
