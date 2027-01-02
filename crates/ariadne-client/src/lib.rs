//! REST client for the Ariadne daemon: its unix socket (the default,
//! docker-style) or TCP where the daemon exposes one. Used by the CLI and the
//! MCP server.

use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::time::Duration;

use bytes::Bytes;
use http::{Method, Request, Response, StatusCode, header};
use http_body_util::{BodyExt, Full};
use hyper::body::Incoming;
use hyper_util::client::legacy::Client as HyperClient;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use hyperlocal::{UnixClientExt, UnixConnector, Uri as UnixUri};
use serde::Serialize;
use serde::de::DeserializeOwned;

use ariadne_api::agents::{AcpAgentDto, AgentConfigDto, UpdateAgentConfigRequest};
use ariadne_api::doctor::DaemonReportDto;
use ariadne_api::error::ErrorBody;
use ariadne_api::models::{ModelDto, SetModelRankRequest};
use ariadne_api::permissions::{
    AiPermissionsStatusDto, LearnedPermissionDto, LearnedPermissionScope,
    LearnedPermissionsResponse, TestAiPermissionRequest, TestAiPermissionResponse,
    UpdateAiPermissionsRequest, UpdateLearnedPermissionRequest,
};
use ariadne_api::skills::SkillDto;
use ariadne_api::tasks::TaskListQuery;
use ariadne_api::trajectory::{
    ToolCallDetailDto, TrajectoryItemQuery, TrajectoryQuery, TrajectorySnapshotDto,
    TrajectoryStepsDto, TrajectoryStepsQuery, TrajectoryStreamQuery,
};
use ariadne_api::{HealthResponse, VersionResponse};

pub mod endpoint;
pub mod sse;

pub use sse::{SseEvent, SseParser};

/// Environment variable pointing at the daemon endpoint. Either a filesystem
/// path (unix socket) or an `http://host:port` URL (TCP).
const ENDPOINT_ENV: &str = "ARIADNE_ENDPOINT";

/// What [`ENDPOINT_ENV`] used to be called, still honoured after it: the name
/// says socket, but an `http://` endpoint was always allowed in it, and it is
/// what every agent session is spawned with.
const LEGACY_ENDPOINT_ENV: &str = "ARIADNE_SOCKET";

const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// The endpoint a caller named, ahead of any home: the flag, then
/// [`ENDPOINT_ENV`], then the older [`LEGACY_ENDPOINT_ENV`]. Set-to-empty
/// means unset at every step, so an empty variable falls through to the next
/// name rather than shadowing it.
///
/// `env` is how a name is looked up, which is what makes the order testable
/// without a process environment to mutate underneath other tests.
fn explicit_endpoint(flag: Option<&str>, env: impl Fn(&str) -> Option<String>) -> Option<String> {
    flag.map(str::to_owned)
        .or_else(|| env(ENDPOINT_ENV))
        .or_else(|| env(LEGACY_ENDPOINT_ENV))
        .filter(|v| !v.is_empty())
}

/// Everything that can go wrong talking to the daemon.
///
/// `Display` is the diagnostic spelling — transport detail included — and is
/// what logs and the MCP server surface; anything a person reads at a terminal
/// goes through [`ClientError::human`].
#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("cannot reach the ariadne daemon at {endpoint}: {source}")]
    Unreachable {
        endpoint: String,
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    #[error("daemon returned {status}: {code}: {message}")]
    Api {
        status: StatusCode,
        code: String,
        message: String,
        /// Structured detail of the refusal, where the code carries more
        /// than a sentence — `workflow_invalid`'s `line`, for one.
        details: Option<Box<serde_json::Value>>,
    },
    #[error("failed to decode daemon response: {0}")]
    Decode(#[from] serde_json::Error),
    #[error("request timed out after {}s", REQUEST_TIMEOUT.as_secs())]
    Timeout,
}

impl ClientError {
    /// One line for a human: no transport plumbing, no repetition of the
    /// envelope the daemon already spelled out in prose. The advice, if there
    /// is any, is [`ClientError::hint`].
    pub fn human(&self) -> String {
        match self {
            // The hyper source ("client error (Connect)") says nothing a user
            // can act on; the endpoint does.
            Self::Unreachable { endpoint, .. } => {
                format!("cannot reach the ariadne daemon at {endpoint}")
            }
            // The daemon's message is already the human sentence; status and
            // code are the machine-readable half, kept for `--format json`.
            Self::Api {
                status, message, ..
            } if message.trim().is_empty() => {
                format!("daemon returned {status}")
            }
            Self::Api { message, .. } => message.clone(),
            other => other.to_string(),
        }
    }

    /// What to do about it, when there is a single obvious answer.
    ///
    /// `ariadne daemon start` starts the daemon of an ariadne *home*, on that
    /// home's unix socket — so it is the way out of a socket that answers
    /// nothing, and no help at all when the endpoint is a `http://host:port`
    /// somebody else is meant to be listening on.
    pub fn hint(&self) -> Option<String> {
        match self {
            Self::Unreachable { endpoint, .. } if is_url(endpoint) => Some(format!(
                "is a daemon listening at {endpoint}? \
                 ariadne daemon start only starts a local one, on a socket"
            )),
            Self::Unreachable { .. } => Some("is it running? try: ariadne daemon start".into()),
            // The model (the-ai-permission-mode): the daemon's message already
            // says what is wrong, and this is the one thing to do about it — on
            // `permissions ai test` and on
            // `repo add|update --permission-mode ai` alike, since both refuse
            // the same way.
            Self::Api { code, .. } if code == "ai_disabled" => {
                Some("run ariadne permissions ai enable".into())
            }
            _ => None,
        }
    }

    /// Stable slug for machine-readable output: the daemon's own code when it
    /// sent one, else the transport failure that stopped us reaching it.
    pub fn code(&self) -> &str {
        match self {
            Self::Unreachable { .. } => "daemon_unreachable",
            Self::Api { code, .. } => code,
            Self::Decode(_) => "invalid_response",
            Self::Timeout => "timeout",
        }
    }

    /// Structured detail of the refusal, where the code carries more than a
    /// sentence — `workflow_invalid`'s `line`, for one.
    pub fn details(&self) -> Option<&serde_json::Value> {
        match self {
            Self::Api { details, .. } => details.as_deref(),
            _ => None,
        }
    }
}

/// Whether an endpoint is a TCP base URL rather than a unix socket path —
/// which is what decides the transport, and what a daemon that will not
/// answer can be advised about.
fn is_url(endpoint: &str) -> bool {
    endpoint.starts_with("http://") || endpoint.starts_with("https://")
}

#[derive(Clone)]
enum Transport {
    Unix {
        client: HyperClient<UnixConnector, Full<Bytes>>,
        socket: PathBuf,
    },
    Tcp {
        client: HyperClient<HttpConnector, Full<Bytes>>,
        base: String,
    },
}

/// An answer relayed by [`Client::forward`].
pub struct ForwardedResponse {
    pub status: u16,
    pub content_type: Option<String>,
    pub body: Vec<u8>,
}

/// REST client for `ariadned`. A clone shares the connections of its
/// original, so one client serves every call to one daemon.
#[derive(Clone)]
pub struct Client {
    transport: Transport,
    endpoint: String,
    /// When set, sent as `X-Ariadne-Session` so the daemon can derive the
    /// caller's seat/task scope (agent-originated calls).
    session_id: Option<String>,
    /// How long one request waits for its answer's headers.
    request_timeout: Duration,
}

impl Client {
    /// Connect over a unix socket.
    pub fn unix(socket: impl AsRef<Path>) -> Self {
        let socket = socket.as_ref().to_path_buf();
        Self {
            endpoint: socket.display().to_string(),
            transport: Transport::Unix {
                client: HyperClient::unix(),
                socket,
            },
            session_id: None,
            request_timeout: REQUEST_TIMEOUT,
        }
    }

    /// Connect over TCP; `base` is e.g. `http://127.0.0.1:7676`.
    pub fn tcp(base: impl Into<String>) -> Self {
        let base = base.into().trim_end_matches('/').to_string();
        Self {
            endpoint: base.clone(),
            transport: Transport::Tcp {
                client: HyperClient::builder(TokioExecutor::new()).build_http(),
                base,
            },
            session_id: None,
            request_timeout: REQUEST_TIMEOUT,
        }
    }

    /// Wait `timeout` for the headers of each answer, in place of the
    /// default 30 seconds.
    pub fn with_request_timeout(mut self, timeout: Duration) -> Self {
        self.request_timeout = timeout;
        self
    }

    /// Attach an agent-session identity to every request.
    pub fn with_session(mut self, session_id: impl Into<String>) -> Self {
        self.session_id = Some(session_id.into());
        self
    }

    /// The socket `ariadned` listens on for a given home, resolved exactly as
    /// the daemon resolves it (see [`endpoint`]).
    pub fn socket_path(home_override: Option<PathBuf>) -> PathBuf {
        match endpoint::home(home_override) {
            Some(home) => endpoint::socket_path(&home),
            // No home directory at all: same lenient relative fallback the CLI
            // has always used, so we still name something.
            None => endpoint::default_socket_path(Path::new(".ariadne")),
        }
    }

    /// Resolve the daemon endpoint: an explicit endpoint (`--endpoint`, else
    /// `ARIADNE_ENDPOINT`, else the older `ARIADNE_SOCKET`) wins, otherwise
    /// the socket of the resolved home (`--home` > `ARIADNE_HOME` >
    /// `~/.ariadne`, honouring that home's `config.toml`).
    pub fn resolve(endpoint_override: Option<&str>, home_override: Option<PathBuf>) -> Self {
        let explicit = explicit_endpoint(endpoint_override, |name| {
            std::env::var(name).ok().filter(|v| !v.is_empty())
        });
        Self::from_parts(explicit, || Self::socket_path(home_override))
    }

    /// Build a client from the ambient environment (`ARIADNE_ENDPOINT` or
    /// `ARIADNE_SOCKET`, `ARIADNE_HOME`), with no command-line overrides.
    pub fn from_env() -> Self {
        Self::resolve(None, None)
    }

    /// Client for the daemon of a home, deliberately deaf to endpoint
    /// overrides: `ariadned` is only ever told a home, so whoever starts one
    /// must address the socket that home resolves to.
    pub fn for_home(home_override: Option<PathBuf>) -> Self {
        Self::unix(Self::socket_path(home_override))
    }

    fn from_parts(explicit: Option<String>, socket: impl FnOnce() -> PathBuf) -> Self {
        match explicit {
            Some(v) if is_url(&v) => Self::tcp(v),
            Some(v) => Self::unix(v),
            None => Self::unix(socket()),
        }
    }

    /// The endpoint this client targets (socket path or base URL).
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    // ---- typed endpoints -------------------------------------------------

    pub async fn health(&self) -> Result<HealthResponse, ClientError> {
        self.request(Method::GET, "/v1/health", None::<&()>).await
    }

    pub async fn version(&self) -> Result<VersionResponse, ClientError> {
        self.request(Method::GET, "/v1/version", None::<&()>).await
    }

    /// What the daemon's own environment looks like: the binaries on its
    /// PATH and the state of the directories it works in. The daemon spawns
    /// the sessions, so this — not the caller's shell — decides whether an
    /// agent can be launched.
    pub async fn daemon_report(&self) -> Result<DaemonReportDto, ClientError> {
        self.get_json("/v1/doctor").await
    }

    /// How each registry agent is launched: its flags as they stand.
    pub async fn list_agent_configs(&self) -> Result<Vec<AgentConfigDto>, ClientError> {
        self.get_json("/v1/agents").await
    }

    /// Replace one registry agent's flags, whole; sending its `default_flags`
    /// back is how it is restored to the default.
    pub async fn update_agent_config(
        &self,
        agent_id: &str,
        extra_flags: Vec<String>,
    ) -> Result<AgentConfigDto, ClientError> {
        self.put_json(
            &format!("/v1/agents/{agent_id}"),
            &UpdateAgentConfigRequest { extra_flags },
        )
        .await
    }

    /// Every installed and configured agent, then the rest of the index.
    pub async fn list_acp_agents(&self) -> Result<Vec<AcpAgentDto>, ClientError> {
        self.get_json("/v1/acp-agents").await
    }

    /// Start the install of an agent of the index (agent-install).
    pub async fn install_agent(&self, id: &str) -> Result<AcpAgentDto, ClientError> {
        self.post_empty(&format!("/v1/acp-agents/{id}/install"))
            .await
    }

    /// Start the upgrade of an installed agent to the version of the index.
    pub async fn upgrade_agent(&self, id: &str) -> Result<AcpAgentDto, ClientError> {
        self.post_empty(&format!("/v1/acp-agents/{id}/upgrade"))
            .await
    }

    /// Remove an installed agent and its files.
    pub async fn uninstall_agent(&self, id: &str) -> Result<AcpAgentDto, ClientError> {
        self.request(
            Method::DELETE,
            &format!("/v1/acp-agents/{id}/install"),
            None::<&()>,
        )
        .await
    }

    /// Download the index, probe every agent again and return the new list.
    pub async fn refresh_acp_agents(&self) -> Result<Vec<AcpAgentDto>, ClientError> {
        self.post_empty("/v1/acp-agents/refresh").await
    }

    /// Put a built-in skill back on the document Ariadne ships.
    pub async fn reset_skill(&self, skill: &str) -> Result<SkillDto, ClientError> {
        self.post_empty(&format!("/v1/skills/{skill}/document/reset"))
            .await
    }

    /// Every task the filters of `query` leave, oldest first, read page by
    /// page. A task that two pages hold, because it moved between the reads,
    /// is given once. `T` reads a `TaskRowDto`, or a part of one.
    pub async fn all_tasks<T: DeserializeOwned>(
        &self,
        query: &TaskListQuery,
    ) -> Result<Vec<T>, ClientError> {
        #[derive(serde::Deserialize)]
        struct Page {
            tasks: Vec<serde_json::Value>,
            next_cursor: Option<String>,
        }
        let mut query = TaskListQuery {
            limit: Some(200),
            cursor: None,
            ..query.clone()
        };
        let mut tasks = BTreeMap::new();
        loop {
            let page: Page = self.get_json(&with_query("/v1/tasks", &query)).await?;
            for task in page.tasks {
                let id = task["id"].as_str().unwrap_or_default().to_owned();
                tasks.insert(id, task);
            }
            query.cursor = page.next_cursor;
            if query.cursor.is_none() {
                break;
            }
        }
        tasks
            .into_values()
            .map(|task| serde_json::from_value(task).map_err(ClientError::from))
            .collect()
    }

    /// The AI permission settings, and whether the model can answer now
    /// (the-ai-permission-mode).
    pub async fn ai_permissions_status(&self) -> Result<AiPermissionsStatusDto, ClientError> {
        self.get_json("/v1/permissions/ai").await
    }

    /// Change the AI permission settings. An absent field of `req` leaves the
    /// daemon's own value alone.
    pub async fn update_ai_permissions(
        &self,
        req: &UpdateAiPermissionsRequest,
    ) -> Result<AiPermissionsStatusDto, ClientError> {
        self.put_json("/v1/permissions/ai", req).await
    }

    pub async fn list_learned_permissions(
        &self,
        repository: Option<&str>,
    ) -> Result<LearnedPermissionsResponse, ClientError> {
        let path = repository.map_or_else(
            || "/v1/permissions/learned".to_string(),
            |id| format!("/v1/permissions/learned?repository={id}"),
        );
        self.get_json(&path).await
    }

    pub async fn get_learned_permission(
        &self,
        id: &str,
    ) -> Result<LearnedPermissionDto, ClientError> {
        self.get_json(&format!("/v1/permissions/learned/{id}"))
            .await
    }

    /// Widen a row to every repository, or narrow it back to its own.
    pub async fn update_learned_permission(
        &self,
        id: &str,
        scope: LearnedPermissionScope,
    ) -> Result<LearnedPermissionDto, ClientError> {
        self.put_json(
            &format!("/v1/permissions/learned/{id}"),
            &UpdateLearnedPermissionRequest { scope },
        )
        .await
    }

    pub async fn delete_learned_permission(&self, id: &str) -> Result<(), ClientError> {
        self.send_no_content::<()>(
            Method::DELETE,
            &format!("/v1/permissions/learned/{id}"),
            None,
        )
        .await
    }

    /// Score one request with the AI permission model without changing permission state.
    pub async fn test_ai_permission(
        &self,
        req: &TestAiPermissionRequest,
    ) -> Result<TestAiPermissionResponse, ClientError> {
        self.post_json("/v1/permissions/ai/test", req).await
    }

    /// Set or clear a catalog entry's user rank. `None` clears it.
    pub async fn set_model_rank(
        &self,
        id: &str,
        rank: Option<ariadne_core::models::ModelRank>,
    ) -> Result<ModelDto, ClientError> {
        self.put_json(
            "/v1/models/rank",
            &SetModelRankRequest {
                id: id.to_string(),
                rank,
            },
        )
        .await
    }

    /// A session's trajectory: its newest turns, or with `before` a page of
    /// the whole turns older than one (trajectory, "Snapshot route", "Page of
    /// older turns", "Subagent query of the trajectory").
    pub async fn trajectory(
        &self,
        session_id: &str,
        query: &TrajectoryQuery,
    ) -> Result<TrajectorySnapshotDto, ClientError> {
        self.get_json(&with_query(
            &format!("/v1/sessions/{session_id}/trajectory"),
            query,
        ))
        .await
    }

    /// One page of the steps of a turn, oldest first (trajectory, "Page of a
    /// turn's steps").
    pub async fn trajectory_steps(
        &self,
        session_id: &str,
        turn_id: &str,
        query: &TrajectoryStepsQuery,
    ) -> Result<TrajectoryStepsDto, ClientError> {
        self.get_json(&with_query(
            &format!("/v1/sessions/{session_id}/trajectory/turns/{turn_id}/steps"),
            query,
        ))
        .await
    }

    /// The typed detail of one tool call step, with its raw input and raw
    /// output where `query` asks for them (trajectory).
    pub async fn trajectory_item(
        &self,
        session_id: &str,
        item_id: &str,
        query: &TrajectoryItemQuery,
    ) -> Result<ToolCallDetailDto, ClientError> {
        self.get_json(&with_query(
            &format!("/v1/sessions/{session_id}/trajectory/items/{item_id}"),
            query,
        ))
        .await
    }

    /// Follow a session's trajectory: one `snapshot` frame, then an `update`
    /// frame for each revision, or a `resync` for a follower that fell
    /// behind (trajectory, "Frames of the trajectory stream", "Resync of a
    /// subscriber that falls behind").
    pub async fn trajectory_stream(
        &self,
        session_id: &str,
        query: &TrajectoryStreamQuery,
    ) -> Result<SseStream, ClientError> {
        self.stream(&with_query(
            &format!("/v1/sessions/{session_id}/trajectory/stream"),
            query,
        ))
        .await
    }

    // ---- generic verbs ---------------------------------------------------

    pub async fn get_json<T: DeserializeOwned>(&self, path: &str) -> Result<T, ClientError> {
        self.request(Method::GET, path, None::<&()>).await
    }

    pub async fn post_json<T: DeserializeOwned, B: Serialize>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<T, ClientError> {
        self.request(Method::POST, path, Some(body)).await
    }

    pub async fn post_empty<T: DeserializeOwned>(&self, path: &str) -> Result<T, ClientError> {
        self.request(Method::POST, path, None::<&()>).await
    }

    /// Post an opaque payload through this client's configured transport.
    ///
    /// OTLP uses protobuf rather than JSON, but must reach the same Unix
    /// socket or TCP endpoint as the rest of the caller's daemon requests.
    pub async fn post_bytes(
        &self,
        path: &str,
        content_type: &str,
        body: Vec<u8>,
    ) -> Result<(), ClientError> {
        let builder = Request::builder()
            .method(Method::POST)
            .header(header::CONTENT_TYPE, content_type);
        let response = self.send(builder, path, Bytes::from(body)).await?;
        let status = response.status();
        let bytes = self.collect(response).await?;
        if status.is_success() {
            Ok(())
        } else {
            Err(self.api_error(status, bytes))
        }
    }

    /// GET a JSON document with `If-None-Match: etag`. `None` is a `304`: the
    /// document is the one the caller holds. Else the document and its
    /// `ETag`.
    pub async fn get_json_if_none_match<T: DeserializeOwned>(
        &self,
        path: &str,
        etag: Option<&str>,
    ) -> Result<Option<(T, Option<String>)>, ClientError> {
        let mut builder = Request::builder().method(Method::GET);
        if let Some(etag) = etag {
            builder = builder.header(header::IF_NONE_MATCH, etag);
        }
        if let Some(session) = &self.session_id {
            builder = builder.header(ariadne_api::SESSION_HEADER, session);
        }
        let response = self.send(builder, path, Bytes::new()).await?;
        let status = response.status();
        let tag = response
            .headers()
            .get(header::ETAG)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string);
        let bytes = self.collect(response).await?;
        if status == StatusCode::NOT_MODIFIED {
            return Ok(None);
        }
        if !status.is_success() {
            return Err(self.api_error(status, bytes));
        }
        Ok(Some((serde_json::from_slice(&bytes)?, tag)))
    }

    pub async fn put_json<T: DeserializeOwned, B: Serialize>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<T, ClientError> {
        self.request(Method::PUT, path, Some(body)).await
    }

    pub async fn patch_json<T: DeserializeOwned, B: Serialize>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<T, ClientError> {
        self.request(Method::PATCH, path, Some(body)).await
    }

    /// GET a plain-text endpoint (e.g. task diffs) without JSON decoding.
    pub async fn get_text(&self, path: &str) -> Result<String, ClientError> {
        let bytes = self.request_raw(Method::GET, path, None::<&()>).await?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// Send a request and hand back the answer as it came, whatever its
    /// status: a daemon that relays another daemon's reply keeps its status,
    /// content type and body. Only an unreachable daemon is an error.
    pub async fn forward(
        &self,
        method: Method,
        path: &str,
        content_type: Option<&str>,
        body: Vec<u8>,
    ) -> Result<ForwardedResponse, ClientError> {
        let mut builder = Request::builder().method(method);
        if let Some(content_type) = content_type {
            builder = builder.header(header::CONTENT_TYPE, content_type);
        }
        let response = self.send(builder, path, Bytes::from(body)).await?;
        let status = response.status().as_u16();
        let content_type = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string);
        let body = self.collect(response).await?.to_vec();
        Ok(ForwardedResponse {
            status,
            content_type,
            body,
        })
    }

    /// Send a request whose successful answer carries no body a caller
    /// reads — a `204`, or a `200` with nothing in it. The body is never
    /// decoded, so a malformed one on a genuinely JSON-returning endpoint
    /// stays [`ClientError::Decode`] from [`Client::request`], never this.
    pub async fn send_no_content<B: Serialize>(
        &self,
        method: Method,
        path: &str,
        body: Option<&B>,
    ) -> Result<(), ClientError> {
        self.request_raw(method, path, body).await?;
        Ok(())
    }

    // ---- plumbing --------------------------------------------------------

    /// Send a request and decode the JSON response. `path` must start with `/`.
    pub async fn request<T: DeserializeOwned, B: Serialize>(
        &self,
        method: Method,
        path: &str,
        body: Option<&B>,
    ) -> Result<T, ClientError> {
        let bytes = self.request_raw(method, path, body).await?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    /// Follow a server-sent-event endpoint: [`SseStream`] hands out the
    /// frames the daemon writes, for as long as it keeps the connection open.
    ///
    /// The response is awaited under the usual timeout — headers are the
    /// daemon's to send promptly — and the body is then read without one: an
    /// idle stream is a stream with nothing to say, not a stalled request, and
    /// the daemon's own keep-alive is what proves it is still there.
    ///
    /// Nothing is sent for `Last-Event-ID`. None of the daemon's streams
    /// replays: each one opens with a snapshot of the state it follows, which
    /// is the resync, and it documents the header as ignored.
    ///
    /// Cancelling is dropping: the caller stops awaiting [`SseStream::next`]
    /// — on Ctrl-C, say — and the connection goes with the stream.
    pub async fn stream(&self, path: &str) -> Result<SseStream, ClientError> {
        let mut builder = Request::builder()
            .method(Method::GET)
            .header(header::ACCEPT, "text/event-stream");
        if let Some(session) = &self.session_id {
            builder = builder.header(ariadne_api::SESSION_HEADER, session);
        }
        let response = self.send(builder, path, Bytes::new()).await?;
        let status = response.status();
        if !status.is_success() {
            return Err(self.api_error(status, self.collect(response).await?));
        }
        Ok(SseStream {
            body: response.into_body(),
            parser: sse::SseParser::new(),
            ready: VecDeque::new(),
            endpoint: self.endpoint.clone(),
        })
    }

    /// Send a request; return the raw success body, mapping non-2xx onto the
    /// uniform error envelope.
    async fn request_raw<B: Serialize>(
        &self,
        method: Method,
        path: &str,
        body: Option<&B>,
    ) -> Result<Bytes, ClientError> {
        let payload = match body {
            Some(b) => Bytes::from(serde_json::to_vec(b)?),
            None => Bytes::new(),
        };

        let mut builder = Request::builder().method(method);
        if body.is_some() {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
        }
        if let Some(session) = &self.session_id {
            builder = builder.header(ariadne_api::SESSION_HEADER, session);
        }

        let response = self.send(builder, path, payload).await?;
        let status = response.status();
        let bytes = self.collect(response).await?;

        match status.is_success() {
            true => Ok(bytes),
            false => Err(self.api_error(status, bytes)),
        }
    }

    /// One request at the uri this client's transport spells, awaited under
    /// the request timeout.
    async fn send(
        &self,
        builder: http::request::Builder,
        path: &str,
        payload: Bytes,
    ) -> Result<Response<Incoming>, ClientError> {
        let builder = builder.header(header::ACCEPT_ENCODING, "gzip");
        match &self.transport {
            Transport::Unix { client, socket } => {
                let uri: http::Uri = UnixUri::new(socket, path).into();
                self.awaiting(client.request(request(builder, uri, payload)))
                    .await
            }
            Transport::Tcp { client, base } => {
                let uri: http::Uri = format!("{base}{path}").parse().expect("valid TCP uri");
                self.awaiting(client.request(request(builder, uri, payload)))
                    .await
            }
        }
    }

    /// A whole response body, however many frames it arrived in.
    /// A `gzip` body is decoded (daemon-link, "Decoding of a gzip answer").
    async fn collect(&self, response: Response<Incoming>) -> Result<Bytes, ClientError> {
        let gzip = response
            .headers()
            .get(header::CONTENT_ENCODING)
            .is_some_and(|value| value.as_bytes().eq_ignore_ascii_case(b"gzip"));
        let bytes = response
            .into_body()
            .collect()
            .await
            .map_err(|e| self.unreachable(e))?
            .to_bytes();
        if !gzip {
            return Ok(bytes);
        }
        let mut decoded = Vec::new();
        std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(&bytes[..]), &mut decoded)
            .map_err(|e| self.unreachable(e))?;
        Ok(Bytes::from(decoded))
    }

    /// A failed response as an error: the uniform envelope where the daemon
    /// sent one, the raw text where it did not.
    fn api_error(&self, status: StatusCode, bytes: Bytes) -> ClientError {
        match serde_json::from_slice::<ErrorBody>(&bytes) {
            Ok(body) => ClientError::Api {
                status,
                code: body.error.code,
                message: body.error.message,
                details: body.error.details,
            },
            Err(_) => ClientError::Api {
                status,
                code: "unknown_error".into(),
                message: String::from_utf8_lossy(&bytes).into_owned(),
                details: None,
            },
        }
    }

    /// Wait out one in-flight request, mapping both ways it can fail — the
    /// wait running out and the transport refusing — onto errors that name
    /// this client's endpoint.
    async fn awaiting<T, E>(
        &self,
        call: impl Future<Output = Result<T, E>>,
    ) -> Result<T, ClientError>
    where
        E: std::error::Error + Send + Sync + 'static,
    {
        tokio::time::timeout(self.request_timeout, call)
            .await
            .map_err(|_| ClientError::Timeout)?
            .map_err(|e| self.unreachable(e))
    }

    fn unreachable(&self, source: impl std::error::Error + Send + Sync + 'static) -> ClientError {
        ClientError::Unreachable {
            endpoint: self.endpoint.clone(),
            source: Box::new(source),
        }
    }

    #[cfg(test)]
    fn is_tcp(&self) -> bool {
        matches!(self.transport, Transport::Tcp { .. })
    }
}

/// A server-sent-event response being read, frame by frame.
///
/// Opened by [`Client::stream`] and the same over either transport: what
/// differs between a unix socket and a TCP port is behind `Incoming`, not in
/// the framing. Dropping it closes the connection, which is how a follow mode
/// stops.
pub struct SseStream {
    body: Incoming,
    parser: sse::SseParser,
    /// Frames one body chunk completed, waiting to be handed out.
    ready: VecDeque<SseEvent>,
    /// For the error a broken connection is reported as.
    endpoint: String,
}

impl SseStream {
    /// The next frame, or `None` once the daemon has closed the stream.
    ///
    /// Cancel-safe in the one way a follow mode needs: a `next` dropped
    /// unfinished — by a `select!` on Ctrl-C — loses at most the chunk in
    /// flight, and the stream is being dropped with it.
    pub async fn next(&mut self) -> Option<Result<SseEvent, ClientError>> {
        loop {
            if let Some(event) = self.ready.pop_front() {
                return Some(Ok(event));
            }
            match self.body.frame().await? {
                Ok(frame) => {
                    // Trailers carry no events; only data frames are wire.
                    if let Some(chunk) = frame.data_ref() {
                        let mut out = Vec::new();
                        self.parser.push(chunk, &mut out);
                        self.ready.extend(out);
                    }
                }
                Err(e) => {
                    return Some(Err(ClientError::Unreachable {
                        endpoint: self.endpoint.clone(),
                        source: Box::new(e),
                    }));
                }
            }
        }
    }
}

/// The same request either transport sends, at the uri that transport spells.
fn request(
    builder: http::request::Builder,
    uri: http::Uri,
    payload: Bytes,
) -> Request<Full<Bytes>> {
    builder
        .uri(uri)
        .body(Full::new(payload))
        .expect("valid request")
}

/// `path` with the fields `query` gives, URL-encoded. A field that is
/// `None` is left out, and a query with none leaves `path` as it is.
fn with_query(path: &str, query: &impl Serialize) -> String {
    // The trajectory queries hold strings and numbers alone, which always
    // encode.
    let query = serde_urlencoded::to_string(query).unwrap_or_default();
    if query.is_empty() {
        path.to_string()
    } else {
        format!("{path}?{query}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A trajectory route takes the fields of its query that are given, and
    /// leaves out the rest.
    #[tokio::test]
    async fn a_trajectory_page_sends_its_route_and_the_given_query() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            let mut buffer = [0; 1024];
            while !request.windows(4).any(|window| window == b"\r\n\r\n") {
                let read = socket.read(&mut buffer).await.unwrap();
                request.extend_from_slice(&buffer[..read]);
            }
            let body = r#"{"steps": [], "earlier_steps": 7}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            String::from_utf8(request).unwrap()
        });
        let client = Client::tcp(format!("http://{address}"));

        let page = client
            .trajectory_steps(
                "s1",
                "t1",
                &TrajectoryStepsQuery {
                    before: Some("c 9".into()),
                    limit: Some(200),
                    subagent: None,
                },
            )
            .await
            .unwrap();

        assert_eq!(page.earlier_steps, 7);
        let request = server.await.unwrap();
        assert!(
            request.starts_with(
                "GET /v1/sessions/s1/trajectory/turns/t1/steps?before=c+9&limit=200 HTTP/1.1\r\n"
            ),
            "{request}"
        );
    }

    /// The detail route of a step asks for the raw input and output only
    /// where the query says so, and reads the typed detail back.
    #[tokio::test]
    async fn a_step_detail_sends_its_route_and_reads_the_typed_detail() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            let mut buffer = [0; 1024];
            while !request.windows(4).any(|window| window == b"\r\n\r\n") {
                let read = socket.read(&mut buffer).await.unwrap();
                request.extend_from_slice(&buffer[..read]);
            }
            let body = r#"{"id": "c1", "tool_call_id": "call", "title": "Run", "kind": "execute",
                "status": "completed", "detail_rev": 3,
                "detail": {"type": "command", "command": "ls", "cwd": null, "output": "a",
                           "exit_code": 0, "truncated": false},
                "raw": {"input": {"command": "ls"}, "output": null}}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            String::from_utf8(request).unwrap()
        });
        let client = Client::tcp(format!("http://{address}"));

        let detail = client
            .trajectory_item("s1", "c1", &TrajectoryItemQuery { raw: true })
            .await
            .unwrap();

        assert_eq!(detail.detail_rev, 3);
        assert!(matches!(
            detail.detail,
            ariadne_api::trajectory::ToolDetailDto::Command(_)
        ));
        assert!(detail.raw.is_some());
        let request = server.await.unwrap();
        assert!(
            request.starts_with("GET /v1/sessions/s1/trajectory/items/c1?raw=true HTTP/1.1\r\n"),
            "{request}"
        );
    }

    #[test]
    fn a_query_with_no_field_given_leaves_the_path_as_it_is() {
        assert_eq!(
            with_query("/v1/sessions/s1/trajectory", &TrajectoryQuery::default()),
            "/v1/sessions/s1/trajectory"
        );
    }

    fn socket() -> PathBuf {
        PathBuf::from("/scratch/home/ariadne.sock")
    }

    #[test]
    fn explicit_http_endpoint_uses_tcp() {
        let client = Client::from_parts(Some("http://127.0.0.1:7676".into()), socket);
        assert!(client.is_tcp());
        assert_eq!(client.endpoint(), "http://127.0.0.1:7676");
    }

    #[test]
    fn explicit_path_endpoint_beats_the_home_socket() {
        let client = Client::from_parts(Some("/override/ariadne.sock".into()), socket);
        assert!(!client.is_tcp());
        assert_eq!(client.endpoint(), "/override/ariadne.sock");
    }

    #[test]
    fn without_an_override_the_home_socket_is_used() {
        let client = Client::from_parts(None, socket);
        assert!(!client.is_tcp());
        assert_eq!(client.endpoint(), "/scratch/home/ariadne.sock");
    }

    #[test]
    fn socket_path_honours_the_homes_config() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("config.toml"),
            "socket_path = \"/scratch/custom.sock\"\n",
        )
        .unwrap();
        assert_eq!(
            Client::socket_path(Some(dir.path().to_path_buf())),
            PathBuf::from("/scratch/custom.sock")
        );
    }

    /// `ariadne daemon start` used to poll whatever `--endpoint` /
    /// `ARIADNE_ENDPOINT` named while spawning a daemon on the home's socket —
    /// reporting "already running" for a stranger's daemon, or timing out on
    /// its own.
    #[test]
    fn starting_a_daemon_is_deaf_to_endpoint_overrides() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("config.toml"),
            "socket_path = \"/scratch/custom.sock\"\n",
        )
        .unwrap();
        let home = Some(dir.path().to_path_buf());

        // Commands addressing a running daemon honour the override...
        let addressed = Client::resolve(Some("/tmp/other.sock"), home.clone());
        assert_eq!(addressed.endpoint(), "/tmp/other.sock");
        // ...but the daemon being started only ever hears about its home.
        let started = Client::for_home(home);
        assert_eq!(started.endpoint(), "/scratch/custom.sock");
    }

    /// `ARIADNE_ENDPOINT` is the documented name; `ARIADNE_SOCKET` is what
    /// every agent session is still spawned with, so it is read after it and
    /// never instead of it. The flag beats both.
    #[test]
    fn the_endpoint_is_the_flag_then_the_new_name_then_the_old_one() {
        /// One environment, as a lookup over the pairs it holds.
        fn look_up(set: &[(&str, &str)], name: &str) -> Option<String> {
            set.iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| (*value).to_string())
        }
        let endpoint = |flag: Option<&str>, set: &[(&str, &str)]| {
            explicit_endpoint(flag, |name| look_up(set, name))
        };
        let both = [
            (ENDPOINT_ENV, "/tmp/new.sock"),
            (LEGACY_ENDPOINT_ENV, "/tmp/old.sock"),
        ];
        assert_eq!(
            endpoint(Some("/tmp/flag.sock"), &both).as_deref(),
            Some("/tmp/flag.sock")
        );
        assert_eq!(endpoint(None, &both).as_deref(), Some("/tmp/new.sock"));
        assert_eq!(
            endpoint(None, &[(LEGACY_ENDPOINT_ENV, "/tmp/old.sock")]).as_deref(),
            Some("/tmp/old.sock"),
            "an environment that only has the old name is still honoured"
        );
        assert_eq!(endpoint(None, &[]), None);
        assert_eq!(
            endpoint(None, &[(ENDPOINT_ENV, "")]),
            None,
            "and set-to-empty names no endpoint at all"
        );
    }

    /// The transport source is a dead end for a user ("client error
    /// (Connect)"): the human line names the endpoint and the way out.
    #[test]
    fn an_unreachable_daemon_reads_as_one_actionable_line() {
        let err = ClientError::Unreachable {
            endpoint: "/tmp/x.sock".into(),
            source: "client error (Connect)".into(),
        };
        assert_eq!(
            err.human(),
            "cannot reach the ariadne daemon at /tmp/x.sock"
        );
        assert_eq!(
            err.hint().as_deref(),
            Some("is it running? try: ariadne daemon start")
        );
        assert_eq!(err.code(), "daemon_unreachable");
    }

    /// `ariadne daemon start` starts a daemon on a home's socket and nothing
    /// else, so a TCP endpoint is told what it can actually check.
    #[test]
    fn a_tcp_endpoint_is_not_told_to_start_a_local_daemon() {
        let err = ClientError::Unreachable {
            endpoint: "http://127.0.0.1:1".into(),
            source: "client error (Connect)".into(),
        };
        let hint = err.hint().expect("a hint");
        assert!(hint.contains("http://127.0.0.1:1"), "{hint}");
        assert!(!hint.starts_with("is it running?"), "{hint}");
    }

    /// Status, code and message otherwise say the same thing three times.
    #[test]
    fn an_api_error_reads_as_the_daemons_message_alone() {
        let err = ClientError::Api {
            status: StatusCode::NOT_FOUND,
            code: "not_found".into(),
            message: "task not found: badid123".into(),
            details: None,
        };
        assert_eq!(err.human(), "task not found: badid123");
        assert!(err.hint().is_none());
        assert_eq!(err.code(), "not_found");
    }

    /// The two AI permission model refusals (the-ai-permission-mode) each carry
    /// the one command that answers them, on
    /// `permissions ai enable|refresh|set` and on
    /// `repo add|update --permission-mode ai` alike, since both send the same
    /// code.
    #[test]
    fn an_ai_refusal_carries_the_command_that_answers_it() {
        let disabled = ClientError::Api {
            status: StatusCode::CONFLICT,
            code: "ai_disabled".into(),
            message: "the `ai` permission mode needs the AI permission model".into(),
            details: None,
        };
        assert_eq!(
            disabled.hint().as_deref(),
            Some("run ariadne permissions ai enable")
        );
    }

    /// Only the fields a caller actually set reach the wire, and a cleared
    /// selection reaches it as `null`.
    #[test]
    fn an_ai_permissions_update_sends_only_the_fields_that_were_set() {
        let sent = |req| serde_json::to_value::<UpdateAiPermissionsRequest>(req).unwrap();
        assert_eq!(
            sent(UpdateAiPermissionsRequest {
                enabled: Some(true),
                ..Default::default()
            }),
            serde_json::json!({"enabled": true})
        );
        assert_eq!(
            sent(UpdateAiPermissionsRequest {
                allow_threshold: Some(0.2),
                deny_threshold: Some(0.8),
                ..Default::default()
            }),
            serde_json::json!({"allow_threshold": 0.2, "deny_threshold": 0.8})
        );
        assert_eq!(
            sent(UpdateAiPermissionsRequest {
                gateway: Some(Some("omlx".into())),
                model: Some(None),
                ..Default::default()
            }),
            serde_json::json!({"gateway": "omlx", "model": null})
        );
        assert_eq!(
            sent(UpdateAiPermissionsRequest::default()),
            serde_json::json!({})
        );
    }

    /// A body with nothing in it still has to say something.
    #[test]
    fn an_api_error_without_a_message_falls_back_to_the_status() {
        let err = ClientError::Api {
            status: StatusCode::BAD_GATEWAY,
            code: "unknown_error".into(),
            message: String::new(),
            details: None,
        };
        assert_eq!(err.human(), "daemon returned 502 Bad Gateway");
    }

    #[test]
    fn socket_path_defaults_within_the_home() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            Client::socket_path(Some(dir.path().to_path_buf())),
            dir.path().join("ariadne.sock")
        );
    }

    /// A TCP daemon stub that answers every request the same way, so a test
    /// can see what the client makes of one wire answer without a real
    /// `ariadned`.
    async fn stub_daemon(
        status: &'static str,
        body: &'static str,
    ) -> (Client, tokio::task::JoinHandle<()>) {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let endpoint = format!("http://{}", listener.local_addr().expect("addr"));
        let handle = tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let mut buf = [0u8; 1024];
                let _ = socket.read(&mut buf).await;
                let response = format!(
                    "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(response.as_bytes()).await;
            }
        });
        (Client::tcp(endpoint), handle)
    }

    /// A list of several pages is read to its last one, with the filters on
    /// each read, and a task that two pages hold is given once.
    #[tokio::test]
    async fn every_page_of_the_task_list_is_read() {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = Client::tcp(format!("http://{}", listener.local_addr().unwrap()));
        let server = tokio::spawn(async move {
            let mut paths = Vec::new();
            for body in [
                r#"{"tasks":[{"id":"03"},{"id":"02"}],"next_cursor":"more","total":3}"#,
                r#"{"tasks":[{"id":"02"},{"id":"01"}],"next_cursor":null,"total":3}"#,
            ] {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut buffer = [0u8; 1024];
                let read = socket.read(&mut buffer).await.unwrap();
                let request = String::from_utf8_lossy(&buffer[..read]).into_owned();
                paths.push(request.split(' ').nth(1).unwrap().to_owned());
                let response = format!(
                    "HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(response.as_bytes()).await.unwrap();
            }
            paths
        });

        let tasks: Vec<serde_json::Value> = client
            .all_tasks(&TaskListQuery {
                parent: Some("p".into()),
                ..TaskListQuery::default()
            })
            .await
            .unwrap();

        let ids: Vec<&str> = tasks
            .iter()
            .filter_map(|task| task["id"].as_str())
            .collect();
        assert_eq!(ids, ["01", "02", "03"]);
        assert_eq!(
            server.await.unwrap(),
            [
                "/v1/tasks?parent=p&limit=200",
                "/v1/tasks?parent=p&limit=200&cursor=more"
            ]
        );
    }

    /// A `204` with no body is the contract a bodyless operation documents,
    /// not a decoding failure: nothing is ever asked to parse it.
    #[tokio::test]
    async fn a_204_with_no_body_is_a_bodyless_success() {
        let (client, _server) = stub_daemon("204 No Content", "").await;
        client
            .send_no_content::<()>(Method::POST, "/v1/widgets/1", None)
            .await
            .expect("a 204 with no body is success");
    }

    /// A `200` whose body is empty too (rather than `204`) is the same
    /// bodyless success, since the contract is "no body a caller reads", not
    /// one status code.
    #[tokio::test]
    async fn a_200_with_an_empty_body_is_a_bodyless_success_too() {
        let (client, _server) = stub_daemon("200 OK", "").await;
        client
            .send_no_content::<()>(Method::DELETE, "/v1/widgets/1", None)
            .await
            .expect("a 200 with an empty body is success");
    }

    /// A JSON-returning operation still reports a malformed body as
    /// [`ClientError::Decode`]: the bodyless path never swallows a decoding
    /// failure of its own operations, and this is the plain one of those,
    /// unmediated by [`Client::send_no_content`].
    #[tokio::test]
    async fn a_malformed_body_on_a_json_operation_is_a_decode_error() {
        let (client, _server) = stub_daemon("200 OK", "not json").await;
        let err = client
            .get_json::<serde_json::Value>("/v1/widgets/1")
            .await
            .expect_err("malformed JSON is a decode error");
        assert!(matches!(err, ClientError::Decode(_)), "{err:?}");
    }

    /// A failed bodyless operation keeps the daemon's own error envelope: a
    /// `404` still reads as [`ClientError::Api`], never papered over as
    /// success because the operation ignores a successful body.
    #[tokio::test]
    async fn a_failed_bodyless_operation_keeps_the_daemons_error() {
        let (client, _server) = stub_daemon(
            "404 Not Found",
            r#"{"error":{"code":"not_found","message":"no such widget"}}"#,
        )
        .await;
        let err = client
            .send_no_content::<()>(Method::DELETE, "/v1/widgets/1", None)
            .await
            .expect_err("a 404 is still an error");
        assert!(
            matches!(&err, ClientError::Api { code, .. } if code == "not_found"),
            "{err:?}"
        );
    }

    /// A client asks for `gzip` (daemon-link, "Accept-Encoding of clients") and
    /// decodes the answer.
    #[tokio::test]
    async fn a_gzip_answer_is_decoded() {
        use std::io::Write;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            let mut buffer = [0; 1024];
            while !request.windows(4).any(|window| window == b"\r\n\r\n") {
                let read = socket.read(&mut buffer).await.unwrap();
                request.extend_from_slice(&buffer[..read]);
            }
            let mut encoder =
                flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            encoder
                .write_all(br#"{"status": "ok", "daemon_id": "d"}"#)
                .unwrap();
            let body = encoder.finish().unwrap();
            let head = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-encoding: gzip\r\ncontent-length: {}\r\n\r\n",
                body.len()
            );
            socket.write_all(head.as_bytes()).await.unwrap();
            socket.write_all(&body).await.unwrap();
            String::from_utf8(request).unwrap().to_lowercase()
        });
        let client = Client::tcp(format!("http://{address}"));

        let value: serde_json::Value = client.get_json("/v1/anything").await.unwrap();

        assert_eq!(value["status"], "ok");
        let request = server.await.unwrap();
        assert!(request.contains("accept-encoding: gzip\r\n"), "{request}");
    }
}
