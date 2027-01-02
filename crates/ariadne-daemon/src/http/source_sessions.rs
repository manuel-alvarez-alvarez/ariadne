//! Route source session aliases to their worker without local session copies.
use std::collections::{BTreeMap, BTreeSet};

use ariadne_api::events::AgentEventDto;
use ariadne_api::sessions::{SessionDto, SessionEntryDto, SessionPageDto};
use ariadne_store::SourceTaskReference;
use axum::extract::{FromRequestParts, Request};
use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use futures_util::{SinkExt, StreamExt, TryStreamExt};

use super::{
    AppState,
    error::{ApiError, ApiResult},
};

/// How many far tasks of one host the listing reads at once.
const LIST_READS: usize = 8;

/// The far tasks whose worker sessions a listing adds: those of its goal, of
/// its one task, or of a task with each subtask below it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FarScope<'a> {
    pub(crate) goal: Option<&'a str>,
    pub(crate) task: Option<&'a str>,
    pub(crate) tree: Option<&'a str>,
}

/// The worker rows of the far tasks of `scope`, under
/// their `far~` ids (hosts), and the hosts that did not answer. The hosts are
/// read at once. A host that fails a read, or does not finish all its reads
/// within `far_call`, loses its own rows and no other.
pub(super) async fn list(
    state: &AppState,
    scope: FarScope<'_>,
) -> ApiResult<(Vec<SessionEntryDto>, Vec<String>)> {
    let tasks = match (scope.task, scope.tree) {
        (Some(task), _) => Some(vec![task.to_string()]),
        (None, Some(tree)) => Some(state.store.tree_task_ids(tree).await?),
        (None, None) => None,
    };
    let references = match (scope.goal, tasks) {
        (goal, Some(tasks)) => {
            let mut references = Vec::new();
            for task in tasks {
                references.extend(state.store.source_task_reference(&task).await?);
            }
            references.retain(|reference: &SourceTaskReference| {
                goal.is_none_or(|goal| reference.goal_id == goal)
            });
            references
        }
        (Some(goal), None) => state.store.goal_source_task_references(goal).await?,
        (None, None) => Vec::new(),
    };
    let mut hosts: BTreeMap<String, Vec<SourceTaskReference>> = BTreeMap::new();
    for reference in references {
        hosts
            .entry(reference.host.clone())
            .or_default()
            .push(reference);
    }
    let deadline = state.hosts.timeouts().far_call;
    let reads = hosts.into_iter().map(|(host, references)| async move {
        let read = tokio::time::timeout(deadline, host_rows(state, &host, references)).await;
        let rows = match read {
            Ok(Ok(rows)) => Some(rows),
            Ok(Err(error)) => {
                tracing::warn!(host, %error, "cannot list the sessions of far tasks");
                None
            }
            Err(_) => {
                tracing::warn!(host, "the sessions of far tasks did not arrive in time");
                None
            }
        };
        (host, rows)
    });
    let mut rows = Vec::new();
    let mut unreachable = BTreeSet::new();
    for (host, read) in futures_util::future::join_all(reads).await {
        match read {
            Some(read) => rows.extend(read),
            None => {
                unreachable.insert(host);
            }
        }
    }
    Ok((rows, unreachable.into_iter().collect()))
}

/// The rows of every far task of one host, at most [`LIST_READS`] reads at
/// once. The first failed read ends the others.
async fn host_rows(
    state: &AppState,
    host: &str,
    references: Vec<SourceTaskReference>,
) -> Result<Vec<SessionEntryDto>, String> {
    let client =
        super::tasks::far_client(state, host).map_err(|_| format!("host {host} is not ready"))?;
    let tasks: Vec<Vec<SessionEntryDto>> = futures_util::stream::iter(references)
        .map(|reference| {
            let client = &client;
            async move {
                let entries = task_rows(client, &reference).await?;
                Ok::<_, ariadne_client::ClientError>(
                    entries
                        .into_iter()
                        .map(|mut entry| {
                            entry.id = format!("far~{}~{}", reference.id, entry.id);
                            entry.goal_id =
                                (!reference.goal_id.is_empty()).then(|| reference.goal_id.clone());
                            entry.task_id = Some(reference.id.clone());
                            entry.host = reference.host.clone();
                            entry.host_daemon_id = reference.worker_id.clone();
                            entry
                        })
                        .collect(),
                )
            }
        })
        .buffer_unordered(LIST_READS)
        .try_collect()
        .await
        .map_err(|error| error.to_string())?;
    Ok(tasks.into_iter().flatten().collect())
}

/// Every session of one far task on its worker, ended ones too: the
/// listing applies its own filters to them.
async fn task_rows(
    client: &ariadne_client::Client,
    reference: &SourceTaskReference,
) -> Result<Vec<SessionEntryDto>, ariadne_client::ClientError> {
    let mut rows = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let mut path = format!("/v1/sessions?task={}&all=true&limit=200", reference.id);
        if let Some(cursor) = &cursor {
            path.push_str("&cursor=");
            path.push_str(cursor);
        }
        let page: SessionPageDto = client.get_json(&path).await?;
        rows.extend(
            page.sessions
                .into_iter()
                .filter(|entry| entry.task_id.as_deref() == Some(&reference.id)),
        );
        match page.next_cursor {
            Some(next) => cursor = Some(next),
            None => return Ok(rows),
        }
    }
}

/// `GET /v1/events` of a far session (`far~TASK~SESSION`), or of a far task
/// with no session, read from the worker under the source scope (hosts).
/// The worker holds no source goal, so `goal` is checked here and not sent.
pub(super) async fn events(
    state: &AppState,
    headers: &axum::http::HeaderMap,
    reference: SourceTaskReference,
    worker_session: Option<&str>,
    query: ariadne_api::events::EventListQuery,
    page: ariadne_api::Page,
) -> ApiResult<Response> {
    let ctx = super::caller::task_ctx(&state.store, headers, &reference.id).await?;
    super::source_tasks::check_scope(&ctx, &reference)?;
    if query
        .task
        .as_deref()
        .is_some_and(|task| task != reference.id)
        || query
            .goal
            .as_deref()
            .is_some_and(|goal| goal != reference.goal_id)
    {
        return Ok(axum::Json(Vec::<AgentEventDto>::new()).into_response());
    }
    let client = super::tasks::far_client(state, &reference.host)?;
    let task: ariadne_api::tasks::TaskDto = client
        .get_json(&format!("/v1/tasks/{}", reference.id))
        .await
        .map_err(|e| super::tasks::far_error(&reference.host, e))?;
    if !super::source_tasks::runs_on_its_worker(&task, &reference) {
        return Err(ApiError::conflict(
            "host names a different worker; restore the original worker",
        ));
    }
    if let Some(session_id) = worker_session {
        let session: SessionDto = client
            .get_json(&format!("/v1/sessions/{session_id}"))
            .await
            .map_err(|e| super::tasks::far_error(&reference.host, e))?;
        if session.task_id.as_deref() != Some(&reference.id) {
            return Err(ApiError::forbidden(
                "session does not belong to the referenced task",
            ));
        }
    }
    let forwarded = {
        let mut pairs = url::form_urlencoded::Serializer::new(String::new());
        pairs.append_pair("task", &reference.id);
        if let Some(session_id) = worker_session {
            pairs.append_pair("session", session_id);
        }
        if let Some(after) = &page.after {
            pairs.append_pair("after", after);
        }
        if let Some(before) = &query.before {
            pairs.append_pair("before", before);
        }
        if let Some(limit) = page.limit {
            pairs.append_pair("limit", &limit.to_string());
        }
        if let Some(order) = query.order {
            pairs.append_pair(
                "order",
                match order {
                    ariadne_api::events::EventOrder::Asc => "asc",
                    ariadne_api::events::EventOrder::Desc => "desc",
                },
            );
        }
        pairs.finish()
    };
    let mut events: Vec<AgentEventDto> = client
        .get_json(&format!("/v1/events?{forwarded}"))
        .await
        .map_err(|e| super::tasks::far_error(&reference.host, e))?;
    for event in &mut events {
        if let Some(session) = &mut event.session_id {
            *session = format!("far~{}~{session}", reference.id);
        }
        event.task_id = Some(reference.id.clone());
    }
    Ok(axum::Json(events).into_response())
}

pub(super) async fn route(
    state: &AppState,
    request: Request,
    reference: SourceTaskReference,
    session_id: &str,
    suffix: &str,
) -> ApiResult<Response> {
    let ctx = super::caller::task_ctx(&state.store, request.headers(), &reference.id).await?;
    super::source_tasks::check_scope(&ctx, &reference)?;
    if request.method() != Method::GET
        && !matches!(
            ctx.actor,
            ariadne_core::Actor::User | ariadne_core::Actor::Orchestrator
        )
    {
        return Err(ApiError::forbidden(
            "only the source orchestrator or user may control remote sessions",
        ));
    }
    // The worker takes the forwarded call as the user's own.
    if suffix == "config" && ctx.actor != ariadne_core::Actor::User {
        return Err(ApiError::forbidden(
            "only the user may change a session's mode or config options",
        ));
    }
    if request.method() != Method::GET
        && !matches!(suffix, "kill" | "console/cancel")
        && !reference.goal_id.is_empty()
        && state.store.get_goal(&reference.goal_id).await?.status()
            == ariadne_core::GoalStatus::Cancelled
    {
        return Err(ApiError::conflict("the source goal is cancelled"));
    }
    let client = super::tasks::far_client(state, &reference.host)?;
    let session: SessionDto = client
        .get_json(&format!("/v1/sessions/{session_id}"))
        .await
        .map_err(|e| super::tasks::far_error(&reference.host, e))?;
    if session.task_id.as_deref() != Some(&reference.id) {
        return Err(ApiError::forbidden(
            "session does not belong to the referenced task",
        ));
    }
    let task: ariadne_api::tasks::TaskDto = client
        .get_json(&format!("/v1/tasks/{}", reference.id))
        .await
        .map_err(|e| super::tasks::far_error(&reference.host, e))?;
    if !super::source_tasks::runs_on_its_worker(&task, &reference) {
        return Err(ApiError::conflict(
            "host names a different worker; restore the original worker",
        ));
    }
    let mut target = format!("/v1/sessions/{session_id}");
    if !suffix.is_empty() {
        target.push('/');
        target.push_str(suffix);
    }
    if let Some(query) = request.uri().query() {
        target.push('?');
        target.push_str(query);
    }
    if suffix == "console/terminal" && ctx.actor != ariadne_core::Actor::User {
        target.push(if request.uri().query().is_some() {
            '&'
        } else {
            '?'
        });
        target.push_str(super::terminal::FOR_AGENT);
    }
    if matches!(suffix, "trajectory/stream") {
        let stream = client
            .stream(&target)
            .await
            .map_err(|e| super::tasks::far_error(&reference.host, e))?;
        let task_id = reference.id;
        let session_id = session_id.to_owned();
        let host = reference.host;
        let stream = futures_util::stream::unfold(
            (stream, task_id, session_id, host),
            |(mut stream, task, session, host)| async move {
                let frame = stream.next().await?;
                let frame = match frame {
                    Ok(frame) => frame,
                    Err(_) => return None,
                };
                let data = match serde_json::from_str::<serde_json::Value>(&frame.data) {
                    Ok(mut value) => {
                        rewrite(&mut value, &task, &session);
                        name_host(&mut value, &host);
                        value.to_string()
                    }
                    Err(_) => frame.data,
                };
                let mut event = axum::response::sse::Event::default()
                    .event(frame.event)
                    .data(data);
                if let Some(id) = frame.id {
                    event = event.id(id);
                }
                Some((
                    Ok::<_, std::convert::Infallible>(event),
                    (stream, task, session, host),
                ))
            },
        );
        return Ok(axum::response::Sse::new(stream).into_response());
    }
    if suffix == "console/terminal" {
        let endpoint = client.endpoint().to_string();
        let worker = tokio::time::timeout(
            crate::timeouts::Timeouts::default().far_call,
            open_terminal(&endpoint, &target),
        )
        .await
        .map_err(|_| {
            ApiError::new(
                StatusCode::BAD_GATEWAY,
                "host_unreachable",
                "worker terminal connection timed out",
            )
        })??;
        let (mut parts, _) = request.into_parts();
        let upgrade = axum::extract::ws::WebSocketUpgrade::from_request_parts(&mut parts, state)
            .await
            .map_err(|e| ApiError::bad_request(e.to_string()))?;
        return Ok(upgrade.on_upgrade(move |mut source| async move {
            let mut worker = worker;
            loop {
                tokio::select! {
                    message = source.recv() => {
                        let Some(Ok(message)) = message else { break };
                        let message = match message {
                            axum::extract::ws::Message::Text(v) => tokio_tungstenite::tungstenite::Message::Text(v.to_string().into()),
                            axum::extract::ws::Message::Binary(v) => tokio_tungstenite::tungstenite::Message::Binary(v),
                            axum::extract::ws::Message::Ping(v) => tokio_tungstenite::tungstenite::Message::Ping(v),
                            axum::extract::ws::Message::Pong(v) => tokio_tungstenite::tungstenite::Message::Pong(v),
                            axum::extract::ws::Message::Close(_) => break,
                        };
                        if worker.send(message).await.is_err() { break; }
                    }
                    message = worker.next() => {
                        let Some(Ok(message)) = message else { break };
                        let message = match message {
                            tokio_tungstenite::tungstenite::Message::Text(v) => axum::extract::ws::Message::Text(v.to_string().into()),
                            tokio_tungstenite::tungstenite::Message::Binary(v) => axum::extract::ws::Message::Binary(v),
                            tokio_tungstenite::tungstenite::Message::Ping(v) => axum::extract::ws::Message::Ping(v),
                            tokio_tungstenite::tungstenite::Message::Pong(v) => axum::extract::ws::Message::Pong(v),
                            tokio_tungstenite::tungstenite::Message::Close(_) => break,
                            _ => continue,
                        };
                        if source.send(message).await.is_err() { break; }
                    }
                }
            }
            let _ = worker.close(None).await;
            let _ = source.close().await;
        }));
    }
    let method = request.method().clone();
    let content_type = request
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let limit = match suffix {
        "console/input" => super::attachments::MAX_INPUT_BODY,
        _ => 2 * 1024 * 1024,
    };
    let bytes = axum::body::to_bytes(request.into_body(), limit)
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))?
        .to_vec();
    let response = client
        .forward(method, &target, content_type.as_deref(), bytes)
        .await
        .map_err(|e| super::tasks::far_error(&reference.host, e))?;
    let mut body = response.body;
    // A blob is the bytes of a block, whatever they are, and never JSON
    // that names the session.
    if (200..300).contains(&response.status)
        && !suffix.starts_with("trajectory/blobs/")
        && let Ok(mut value) = serde_json::from_slice::<serde_json::Value>(&body)
    {
        // A call's raw data is the agent's, as it sent it: it names no
        // session of this host, so it passes as it is.
        let raw = suffix
            .starts_with("trajectory/items/")
            .then(|| value.as_object_mut()?.remove("raw"))
            .flatten();
        rewrite(&mut value, &reference.id, session_id);
        if suffix == "trajectory" {
            name_host(&mut value, &reference.host);
        }
        // A session read or control answers the session: it runs on the
        // worker, which names itself `local`.
        if matches!(suffix, "" | "resume" | "kill")
            && let Some(object) = value.as_object_mut()
        {
            object.insert("host".into(), reference.host.clone().into());
        }
        if let (Some(raw), Some(object)) = (raw, value.as_object_mut()) {
            object.insert("raw".into(), raw);
        }
        body = serde_json::to_vec(&value).unwrap();
    }
    let mut answer = (StatusCode::from_u16(response.status).unwrap(), body).into_response();
    if let Some(content_type) = response.content_type {
        answer
            .headers_mut()
            .insert("content-type", content_type.parse().unwrap());
    }
    if suffix.starts_with("trajectory/blobs/") {
        super::trajectory::protect_blob(&mut answer);
    }
    Ok(answer)
}

/// Name `host` as the host of the session state that a trajectory snapshot
/// or a `session_patch` op carries: the worker names its own task `local`.
/// No other `host` key of a body is touched.
fn name_host(value: &mut serde_json::Value, host: &str) {
    let state = |state: Option<&mut serde_json::Value>| {
        if let Some(object) = state.and_then(serde_json::Value::as_object_mut) {
            object.insert("host".into(), host.into());
        }
    };
    state(value.get_mut("session"));
    for op in value
        .get_mut("ops")
        .and_then(serde_json::Value::as_array_mut)
        .into_iter()
        .flatten()
    {
        if op.get("op").and_then(serde_json::Value::as_str) == Some("session_patch") {
            state(op.get_mut("session"));
        }
    }
}

fn rewrite(value: &mut serde_json::Value, task: &str, session: &str) {
    match value {
        serde_json::Value::Object(object) => {
            for (key, value) in object {
                if key == "login" {
                    continue;
                }
                if key == "blob"
                    && let Some(url) = value.as_str().map(str::to_owned)
                {
                    // A blob URL of a trajectory names the session by its
                    // alias, so a client reads the bytes through this
                    // forwarder as well.
                    let prefix = format!("/v1/sessions/{session}/trajectory/blobs/");
                    if let Some(rest) = url.strip_prefix(&prefix) {
                        *value =
                            format!("/v1/sessions/far~{task}~{session}/trajectory/blobs/{rest}")
                                .into();
                    }
                } else if (key == "id" || key == "session_id") && value.as_str() == Some(session) {
                    *value = format!("far~{task}~{session}").into();
                } else if key == "switched_from"
                    && let Some(id) = value.as_str()
                {
                    *value = format!("far~{task}~{id}").into();
                } else {
                    rewrite(value, task, session);
                }
            }
        }
        serde_json::Value::Array(values) => {
            for value in values {
                rewrite(value, task, session);
            }
        }
        _ => {}
    }
}

trait Transport: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send {}
impl<T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send> Transport for T {}

async fn open_terminal(
    endpoint: &str,
    target: &str,
) -> ApiResult<tokio_tungstenite::WebSocketStream<Box<dyn Transport>>> {
    let failed = |e: String| ApiError::new(StatusCode::BAD_GATEWAY, "host_unreachable", e);
    let (stream, url): (Box<dyn Transport>, String) = if endpoint.starts_with('/') {
        (
            Box::new(
                tokio::net::UnixStream::connect(endpoint)
                    .await
                    .map_err(|e| failed(e.to_string()))?,
            ),
            format!("ws://localhost{target}"),
        )
    } else {
        let parsed = url::Url::parse(endpoint).map_err(|e| failed(e.to_string()))?;
        let host = parsed
            .host_str()
            .ok_or_else(|| failed("worker endpoint has no host".into()))?;
        let port = parsed
            .port_or_known_default()
            .ok_or_else(|| failed("worker endpoint has no port".into()))?;
        (
            Box::new(
                tokio::net::TcpStream::connect((host, port))
                    .await
                    .map_err(|e| failed(e.to_string()))?,
            ),
            format!("{}{target}", endpoint.replacen("http://", "ws://", 1)),
        )
    };
    tokio_tungstenite::client_async(url, stream)
        .await
        .map(|(stream, _)| stream)
        .map_err(|e| failed(e.to_string()))
}
