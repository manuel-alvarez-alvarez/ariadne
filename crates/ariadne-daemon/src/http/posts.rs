//! Text from one agent put straight into the session of another
//! (posts-to-a-session).
//!
//! A post is a prompt in a live session and nothing else: it writes no row,
//! answers no pending permission or question, and clears no attention.
//!
//! A post crosses to a worker-protocol task on another host (hosts, "Remote
//! task protocol"). The source orchestrator's post goes to the worker's
//! `POST /v1/remote-tasks/{id}/posts`, and the worker applies the rules of a
//! local post. A worker agent's post to `orchestrator` goes out as a
//! `source_post` frame on the event stream that the source holds open on the
//! worker ([`crate::source_posts`]). No daemon holds a post for later.

use axum::extract::{Path, State};
use axum::http::HeaderMap;

use ariadne_api::messages::{
    PostArrival, PostReceiptDto, PostToSessionRequest, PostWait, RemotePostRequest, SourcePostDto,
};
use ariadne_core::{Actor, Seat};
use ariadne_store::{AgentSession, SessionFilter, SourceTaskReference, Store, StoreError, Task};

use super::AppState;
use super::caller::{call_ctx, ensure_task_scope, task_ctx};
use super::error::{ApiError, ApiResult, Json};
use crate::agents::prompts;

/// Put the body into the live session of the orchestrator or of the agent
/// of one column, on one task of this host or a worker-protocol task on
/// another.
///
/// Each refusal is a bad request with the sentence the caller reads.
#[utoipa::path(post, path = "/v1/tasks/{id}/posts", tag = "tasks",
    request_body = PostToSessionRequest,
    params(("id" = String, Path, description = "task id")),
    responses((status = 200, body = PostReceiptDto), (status = 400), (status = 403)))]
pub(super) async fn post_to_session(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<PostToSessionRequest>,
) -> ApiResult<Json<PostReceiptDto>> {
    let ctx = call_ctx(&state.store, &headers).await?;
    let Some(sender) = &ctx.session else {
        return Err(ApiError::bad_request(
            "a post is from an agent session, and this call has none",
        ));
    };
    if !matches!(sender.seat(), Some(Seat::Orchestrator | Seat::Agent)) {
        return Err(ApiError::bad_request(
            "only the orchestrator and the agent of a column post to a session",
        ));
    }
    let body = req.body.trim();
    if body.is_empty() {
        return Err(ApiError::bad_request("a post needs a body"));
    }
    let task = state.store.get_task(&id).await?;
    if sender.goal_id.as_deref() != task.goal_id.as_deref() {
        return Err(ApiError::bad_request(format!(
            "task {id} is a task of another tree, so you cannot post to it"
        )));
    }
    match (&sender.task_id, &task.goal_id) {
        // A task with no goal posts inside its tree: the task with no parent
        // above it, and each task below that one.
        (Some(own), None) => {
            if state.store.top_task_id(own).await? != state.store.top_task_id(&id).await? {
                return Err(ApiError::bad_request(format!(
                    "task {id} is a task of another tree, so you cannot post to it"
                )));
            }
        }
        _ => ensure_task_scope(&ctx, &id)
            .map_err(|_| ApiError::bad_request(format!("task {id} is not your own task")))?,
    }
    if let Some(reference) = state.store.source_task_reference(&id).await? {
        let orchestrates =
            task_ctx(&state.store, &headers, &id).await?.actor == Actor::Orchestrator;
        return to_worker(&state, orchestrates, &reference, req.to.trim(), body).await;
    }
    if task.is_far() {
        return Err(ApiError::bad_request(format!(
            "task {id} is a legacy mirror of a task on host {}, and a post does not cross to a mirror.",
            task.host.as_deref().unwrap_or_default()
        )));
    }
    let receipt = deliver(&state, &task, Sender::Session(sender), req.to.trim(), body).await?;
    Ok(Json(receipt))
}

/// Put a post of the source orchestrator into the live session of the agent
/// of one column of a worker-protocol task on this worker. The worker applies
/// the rules of a local post.
#[utoipa::path(post, path = "/v1/remote-tasks/{id}/posts", tag = "tasks",
    request_body = RemotePostRequest,
    params(("id" = String, Path, description = "task id")),
    responses((status = 200, body = PostReceiptDto), (status = 400), (status = 403)))]
pub(super) async fn post_from_source(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<RemotePostRequest>,
) -> ApiResult<Json<PostReceiptDto>> {
    super::remote_tasks::source_only(&headers)?;
    let body = req.body.trim();
    if body.is_empty() {
        return Err(ApiError::bad_request("a post needs a body"));
    }
    let task = state.store.get_task(&id).await?;
    let Some(context) = state.store.remote_task_context(&id).await? else {
        return Err(ApiError::bad_request(format!(
            "task {id} is no worker-protocol task of a source, so a source cannot post to it"
        )));
    };
    if context.source_daemon_id != req.source_daemon_id {
        return Err(ApiError::bad_request(format!(
            "task {id} is the task of another source, so you cannot post to it"
        )));
    }
    let receipt = deliver(
        &state,
        &task,
        Sender::Source(req.dropped.as_deref()),
        req.to.trim(),
        body,
    )
    .await?;
    Ok(Json(receipt))
}

/// Who sends a post: a session of this daemon, or the source orchestrator
/// of a worker-protocol task.
#[derive(Clone, Copy)]
enum Sender<'a> {
    Session(&'a AgentSession),
    /// With the reason when it tells of a dropped post.
    Source(Option<&'a str>),
}

impl Sender<'_> {
    fn is(&self, session: &AgentSession) -> bool {
        matches!(self, Sender::Session(sender) if sender.id == session.id)
    }
}

/// Where the address `orchestrator` reaches for a task of this daemon.
enum Orchestrator {
    /// A live orchestrator session of the goal.
    Local(Box<AgentSession>),
    /// The source orchestrator of a worker-protocol task, by the daemon ID
    /// of the source.
    Source(String),
}

/// The local rules of a post (posts-to-a-session), for a task that runs on this
/// daemon.
async fn deliver(
    state: &AppState,
    task: &Task,
    sender: Sender<'_>,
    to: &str,
    body: &str,
) -> ApiResult<PostReceiptDto> {
    let id = &task.id;
    let agents = state.store.list_task_agents(id).await?;
    let source = state.store.remote_task_context(id).await?;
    // The addresses that work now: the orchestrator and the agent of the
    // current column, each with a live session that is not the sender's own.
    let orchestrator = match (&source, sender) {
        // The orchestrator of a subtask is the agent of its fan-out step, in
        // its parent. A task with no parent and no goal has none.
        _ if task.is_subtask() => match step_orchestrator(&state.store, task).await? {
            Some(agent) => live_session(
                state,
                SessionFilter {
                    task_id: task.parent_id.clone(),
                    live_only: true,
                    ..Default::default()
                },
                |s| s.task_agent_id.as_deref() == Some(agent.as_str()) && !sender.is(s),
            )
            .await?
            .map(|session| Orchestrator::Local(Box::new(session))),
            None => None,
        },
        // The orchestrator of a linked subtask is the agent of the fan-out
        // step of its parent, on the source.
        (Some(context), Sender::Session(_)) if context.parent().is_some() => state
            .source_posts
            .is_open(&context.source_daemon_id)
            .then(|| Orchestrator::Source(context.source_daemon_id.clone())),
        _ if task.goal_id.is_none() => None,
        (_, Sender::Source(_)) => None,
        (Some(context), _) => state
            .source_posts
            .is_open(&context.source_daemon_id)
            .then(|| Orchestrator::Source(context.source_daemon_id.clone())),
        (None, _) => live_session(
            state,
            SessionFilter {
                goal_id: task.goal_id.clone(),
                live_only: true,
                ..Default::default()
            },
            |s| s.seat() == Some(Seat::Orchestrator) && !sender.is(s),
        )
        .await?
        .map(|session| Orchestrator::Local(Box::new(session))),
    };
    // A column with `session:` is worked by the agent of the column it names,
    // and a post to it reaches that agent's session (workflows).
    let steps = state.store.task_steps(task).await?;
    let current_column = task.step.clone().unwrap_or_default();
    let current_agents = state.store.current_agents(task).await?;
    // A parallel step has one address for each member that runs, and each
    // other step has its own id.
    let address_of = |agent: &ariadne_store::TaskAgent| {
        let parallel = steps
            .iter()
            .any(|step| step.id == current_column && step.is_parallel());
        match parallel {
            true => agent.step.clone(),
            false => current_column.clone(),
        }
    };
    // A task that waits for the user gives its agent no work.
    let mut current = Vec::new();
    for agent in current_agents.iter().filter(|_| !task.waits_for_approval()) {
        let session = live_session(
            state,
            SessionFilter {
                task_id: Some(id.clone()),
                live_only: true,
                ..Default::default()
            },
            // A session that ends with its turn reads no post.
            |s| {
                s.task_agent_id.as_deref() == Some(agent.id.as_str())
                    && !sender.is(s)
                    && !state.launcher.acp.is_kill_held(&s.id)
            },
        )
        .await?;
        if let Some(session) = session {
            current.push((address_of(agent), session));
        }
    }
    let working = working_addresses(
        orchestrator.is_some(),
        current.iter().map(|(address, _)| address.as_str()),
    );
    // The column a session speaks for: the current column where its agent
    // works it, else the column of its agent.
    let column_of = |session: &AgentSession| {
        let agent = session
            .task_agent_id
            .as_ref()
            .and_then(|agent_id| agents.iter().find(|a| &a.id == agent_id))
            .ok_or_else(|| ApiError::bad_request("your session is staffed on no column"))?;
        Ok::<_, ApiError>(
            match current_agents.iter().any(|current| current.id == agent.id) {
                true => address_of(agent),
                false => agent.step.clone(),
            },
        )
    };
    let recipient = if to.eq_ignore_ascii_case("orchestrator") {
        let Sender::Session(session) = sender else {
            return Err(ApiError::bad_request(format!(
                "you cannot post to your own session. {working}"
            )));
        };
        // A worker-protocol task names its source goal as its origin too:
        // only a linked goal without a source context is a legacy mirror.
        if source.is_none()
            && (task.origin_task_id.is_some()
                || state.store.task_goal(task).await?.origin_goal_id.is_some())
        {
            return Err(ApiError::bad_request(format!(
                "task {id} is a legacy mirror of a task on another host, and a post does not reach its orchestrator."
            )));
        }
        match (orchestrator, &source) {
            (Some(Orchestrator::Local(session)), _) => *session,
            (Some(Orchestrator::Source(daemon_id)), _) => {
                let post = SourcePostDto {
                    id: ariadne_core::id::new_id(),
                    task_id: id.clone(),
                    column: column_of(session)?,
                    body: body.to_string(),
                };
                if !state.source_posts.send(&daemon_id, post) {
                    return Err(ApiError::bad_request(format!(
                        "the source of task {id} has no open event stream here, so the post cannot reach the orchestrator. {working}"
                    )));
                }
                return Ok(PostReceiptDto::unknown(
                    "The post went to the orchestrator on the source host, which does not say when it arrives. Do not post it again.",
                ));
            }
            (None, Some(_)) => {
                return Err(ApiError::bad_request(format!(
                    "the source of task {id} has no open event stream here, so the post cannot reach the orchestrator. {working}"
                )));
            }
            (None, None) => {
                return Err(ApiError::bad_request(format!(
                    "the orchestrator has no live session. {working}"
                )));
            }
        }
    } else {
        let column = steps
            .iter()
            .chain(steps.iter().flat_map(|step| &step.members))
            .find(|s| s.id.eq_ignore_ascii_case(to))
            .map_or(to, |s| s.id.as_str());
        let owner = ariadne_store::agent_column(&steps, column);
        let Some(agent) = agents.iter().find(|a| a.step.eq_ignore_ascii_case(owner)) else {
            return Err(ApiError::bad_request(format!(
                "task {id} staffs no column {to}. {working}"
            )));
        };
        if !current_agents.iter().any(|current| current.id == agent.id) {
            return Err(ApiError::bad_request(format!(
                "the {column} column is not the current column of task {id}. {working}"
            )));
        }
        if let Sender::Session(session) = sender
            && session.task_agent_id.as_deref() == Some(agent.id.as_str())
        {
            return Err(ApiError::bad_request(format!(
                "you cannot post to your own session. {working}"
            )));
        }
        current
            .into_iter()
            .map(|(_, session)| session)
            .find(|session| session.task_agent_id.as_deref() == Some(agent.id.as_str()))
            .ok_or_else(|| {
                ApiError::bad_request(format!("the {column} agent has no live session. {working}"))
            })?
    };
    // Read before the post is queued: a post to a recipient between turns
    // starts its next turn at once.
    let receipt = receipt(state, &recipient).await;
    let (from, answer) = match sender {
        Sender::Source(Some(reason)) => {
            let text = prompts::dropped_post_notice(reason, body);
            state
                .launcher
                .acp
                .send_post(&recipient.id, text)
                .map_err(|_| {
                    ApiError::bad_request("the recipient has no live session to take the notice")
                })?;
            return Ok(receipt);
        }
        Sender::Source(None) => (
            "your orchestrator".to_string(),
            "to `orchestrator`".to_string(),
        ),
        // The orchestrator of a goal, and the agent of the fan-out step that
        // the task belongs to. On each other task, that agent is the agent of
        // its column.
        Sender::Session(session)
            if session.seat() == Some(Seat::Orchestrator)
                && (!session.orchestrates_task() || session.task_id == task.parent_id) =>
        {
            (
                "your orchestrator".to_string(),
                "to `orchestrator`".to_string(),
            )
        }
        // A sender of another task of the tree speaks for its own task, so
        // the answer goes back to that task.
        Sender::Session(session) => match session.task_id.as_deref().filter(|own| own != id) {
            Some(own) => {
                let own_task = state.store.get_task(own).await?;
                let agent = state
                    .store
                    .list_task_agents(own)
                    .await?
                    .into_iter()
                    .find(|agent| Some(&agent.id) == session.task_agent_id.as_ref())
                    .ok_or_else(|| ApiError::bad_request("your session is staffed on no column"))?;
                agent_sender(&agent.step, own, &prompts::task_title(&own_task))
            }
            None => {
                let column = column_of(session)?;
                agent_sender(&column, id, &prompts::task_title(task))
            }
        },
    };
    let text = prompts::post_briefing(&from, body, &answer);
    state
        .launcher
        .acp
        .send_post(&recipient.id, text)
        .map_err(|_| ApiError::bad_request("the recipient has no live session to take the post"))?;
    Ok(receipt)
}

/// When a post to `recipient` arrives: an open question or a pending
/// permission holds its turn open until someone answers, a turn under way or
/// owed, such as the startup prompt, holds the post until it ends, and a
/// recipient between turns takes it now.
async fn receipt(state: &AppState, recipient: &AgentSession) -> PostReceiptDto {
    let acp = &state.launcher.acp;
    let (arrives, waits_on, note) = if !acp.open_questions(&recipient.id).await.is_empty() {
        (
            PostArrival::AfterTurn,
            Some(PostWait::Question),
            "The recipient waits for the user to answer its own question in the console. \
             The post arrives once, after that answer and the end of the turn. \
             Do not post it again.",
        )
    } else if acp.permission_pending(&recipient.id) {
        (
            PostArrival::AfterTurn,
            Some(PostWait::Permission),
            "The recipient waits for an answer to a permission request. \
             The post arrives once, after that answer and the end of the turn. \
             Do not post it again.",
        )
    } else if acp.owes_turn(&recipient.id).await.unwrap_or(false) {
        (
            PostArrival::AfterTurn,
            None,
            "The recipient is in a turn. The post arrives once, when that turn ends. \
             Do not post it again.",
        )
    } else {
        (
            PostArrival::Now,
            None,
            "The recipient is between turns. The post is its next turn now.",
        )
    };
    PostReceiptDto {
        arrives,
        waits_on,
        note: note.to_string(),
    }
}

/// Send the post of the source orchestrator to the worker of `reference`.
/// The source refuses it while the host is not `ready`. The worker applies
/// the local rules, and its refusal returns with its sentence.
async fn to_worker(
    state: &AppState,
    orchestrates: bool,
    reference: &SourceTaskReference,
    to: &str,
    body: &str,
) -> ApiResult<Json<PostReceiptDto>> {
    let id = &reference.id;
    let host = &reference.host;
    if !orchestrates {
        return Err(ApiError::bad_request(format!(
            "task {id} runs on host {host}, and only the orchestrator posts to it"
        )));
    }
    if to.eq_ignore_ascii_case("orchestrator") {
        return Err(ApiError::bad_request(format!(
            "you cannot post to your own session. Say a column of task {id}"
        )));
    }
    let ready = state
        .hosts
        .list()
        .into_iter()
        .find(|h| &h.name == host)
        .map(|h| (crate::hosts::ready_endpoint(&h).is_some(), h.status));
    match ready {
        Some((true, _)) => {}
        Some((false, status)) => {
            return Err(ApiError::bad_request(format!(
                "host {host} is {}, not `ready`, so the post cannot reach task {id}",
                format!("{status:?}").to_lowercase()
            )));
        }
        None => {
            return Err(ApiError::bad_request(format!(
                "host {host} of task {id} is unknown, so the post cannot reach it"
            )));
        }
    }
    let client = super::tasks::far_client(state, host)?;
    let request = RemotePostRequest {
        source_daemon_id: state.store.daemon_id().await?,
        to: to.to_string(),
        body: body.to_string(),
        dropped: None,
    };
    let receipt = match client
        .request::<PostReceiptDto, _>(
            axum::http::Method::POST,
            &format!("/v1/remote-tasks/{id}/posts"),
            Some(&request),
        )
        .await
    {
        Ok(receipt) => receipt,
        // A worker of an older build queues the post and answers no body.
        Err(ariadne_client::ClientError::Decode(_)) => PostReceiptDto::unknown(format!(
            "Host {host} queued the post and does not say when it arrives. Do not post it again."
        )),
        Err(error) => return Err(super::tasks::far_error(host, error)),
    };
    Ok(Json(receipt))
}

/// The sender and the answer address of a post from the agent of `column`
/// on the task `id` titled `title`.
pub(crate) fn agent_sender(column: &str, id: &str, title: &str) -> (String, String) {
    (
        format!(r#"the {column} agent of task {id} "{title}""#),
        format!("to `{column}` and task `{id}`"),
    )
}

/// The id of the agent of the fan-out step that subtask `task` belongs to, in
/// its parent (goal-and-task-lifecycle, "Orchestrator of a subtask").
pub(crate) async fn step_orchestrator(
    store: &Store,
    task: &Task,
) -> Result<Option<String>, StoreError> {
    let (Some(parent), Some(step)) = (&task.parent_id, &task.parent_step) else {
        return Ok(None);
    };
    let parent = store.get_task(parent).await?;
    let steps = store.task_steps(&parent).await?;
    let column = ariadne_store::agent_column(&steps, step);
    Ok(store
        .list_task_agents(&parent.id)
        .await?
        .into_iter()
        .find(|agent| agent.step == column)
        .map(|agent| agent.id))
}

/// The sentence that names each address that works now, or says none does.
fn working_addresses<'a>(orchestrator: bool, columns: impl Iterator<Item = &'a str>) -> String {
    let mut addresses = Vec::new();
    if orchestrator {
        addresses.push("`orchestrator`".to_string());
    }
    addresses.extend(columns.map(|column| format!("`{column}`")));
    match addresses.is_empty() {
        true => "No address works now: no other session of the task is live.".to_string(),
        false => format!("Say {}.", addresses.join(" or ")),
    }
}

async fn live_session(
    state: &AppState,
    filter: SessionFilter,
    pick: impl Fn(&AgentSession) -> bool,
) -> ApiResult<Option<AgentSession>> {
    Ok(state
        .store
        .list_sessions(filter)
        .await?
        .into_iter()
        .find(pick))
}
