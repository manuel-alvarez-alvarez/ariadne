//! What the agents are: the flags each registry agent is launched with, the
//! registry itself, and the models each agent can be pointed at.
//!
//! Three endpoints of one subject, and each of them a `list`: an operation id
//! is the handler's name, so they live in a module apiece rather than sharing
//! one namespace and renaming an id the UI is generated from.

/// Agent configuration endpoints.
///
/// What each registry agent is launched with, editable in one place: the
/// flags ride behind the agent's registry command on every spawn and resume,
/// so an edit lands on the next launch.
pub(super) mod agents {
    use axum::extract::{Path, State};

    use ariadne_api::agents::{AgentConfigDto, UpdateAgentConfigRequest};

    use crate::http::AppState;
    use crate::http::error::{ApiError, ApiResult, Json};

    /// Every registry agent's flags, in registry order. An agent nobody set
    /// flags for is listed with none.
    #[utoipa::path(get, path = "/v1/agents", tag = "agents",
        responses((status = 200, body = [AgentConfigDto])))]
    pub(crate) async fn list(
        State(state): State<AppState>,
    ) -> ApiResult<Json<Vec<AgentConfigDto>>> {
        let mut out = Vec::new();
        for agent in state.agent_registry.known().await {
            let extra_flags = state.store.agent_flags(&agent.id).await?;
            out.push(AgentConfigDto {
                agent_id: agent.id,
                extra_flags,
                default_flags: Vec::new(),
            });
        }
        Ok(Json(out))
    }

    /// Replace a registry agent's flags.
    ///
    /// The agent may be one only a `ready` host's `GET /v1/acp-agents`
    /// lists: the flags are stored here and pushed to the hosts (hosts).
    ///
    /// The list is replaced whole, and an empty one is a legitimate answer.
    /// Restoring the defaults is this same call with the `default_flags` the
    /// GET hands out — nothing else to learn, and nothing that can drift from
    /// them.
    #[utoipa::path(put, path = "/v1/agents/{id}", tag = "agents",
        request_body = UpdateAgentConfigRequest,
        params(("id" = String, Path, description = "the agent's registry id")),
        responses(
            (status = 200, body = AgentConfigDto),
            (status = 400, description = "no installed or configured agent has the id, here or on any ready host")
        ))]
    pub(crate) async fn update(
        State(state): State<AppState>,
        Path(id): Path<String>,
        Json(req): Json<UpdateAgentConfigRequest>,
    ) -> ApiResult<Json<AgentConfigDto>> {
        if state.agent_registry.command_of(&id).is_none()
            && !super::remote_agent_known(&state, &id).await
        {
            return Err(ApiError::bad_request(format!(
                "unknown agent: {id} — name an installed or a configured agent \
                 (`GET /v1/acp-agents`)"
            )));
        }
        let config = state
            .store
            .update_agent_config(&id, req.extra_flags)
            .await?;
        state.hosts.config_changed();
        Ok(Json(AgentConfigDto {
            agent_id: config.agent_id.clone(),
            extra_flags: config.extra_flags(),
            default_flags: Vec::new(),
        }))
    }
}

/// Whether any `ready` host's ACP agent list carries `id`.
async fn remote_agent_known(state: &crate::http::AppState, id: &str) -> bool {
    for host in state.hosts.list() {
        let Some(endpoint) = crate::hosts::ready_endpoint(&host) else {
            continue;
        };
        let client = state.hosts.client(&host.name, &endpoint);
        if let Ok(agents) = client
            .get_json::<Vec<ariadne_api::agents::AcpAgentDto>>("/v1/acp-agents")
            .await
            && agents.iter().any(|agent| {
                agent.id == id && agent.status != ariadne_api::agents::AcpAgentStatus::NotInstalled
            })
        {
            return true;
        }
    }
    false
}

/// ACP agent registry endpoints.
pub(super) mod acp_agents {
    use std::time::Duration;

    use axum::extract::{Path, State};
    use axum::http::{HeaderValue, StatusCode, header};
    use axum::response::IntoResponse;

    use ariadne_api::agents::{AcpAgentDto, AgentSetDto, AgentSetStatusDto};

    use crate::agent_install::{Refusal, Refused};
    use crate::http::AppState;
    use crate::http::error::{ApiError, ApiResult, Json};

    /// Ceiling on proxied agent icon responses (1 MiB).
    const MAX_ICON_BYTES: usize = 1024 * 1024;
    /// Maximum redirects followed while fetching a configured agent icon.
    const MAX_ICON_REDIRECTS: usize = 5;
    /// Timeout for one icon fetch attempt.
    const ICON_FETCH_TIMEOUT: Duration = Duration::from_secs(10);

    /// Every installed and configured ACP agent with its last probe result,
    /// then every other agent of the index as `not_installed`.
    #[utoipa::path(get, path = "/v1/acp-agents", tag = "acp-agents",
        responses((status = 200, body = [AcpAgentDto])))]
    pub(crate) async fn list(State(state): State<AppState>) -> ApiResult<Json<Vec<AcpAgentDto>>> {
        Ok(Json(state.agent_registry.agents().await))
    }

    /// Proxy one agent's configured or registry icon image.
    ///
    /// The desktop webview's `img-src` allows no arbitrary external hosts so
    /// untrusted Markdown cannot load remote images. This route fetches only
    /// the URL recorded for a known agent in the registry, verifies that the
    /// upstream answers with an `image/*` content type within a size ceiling,
    /// and serves the bytes isolated with a sandbox CSP and `nosniff`.
    #[utoipa::path(get, path = "/v1/acp-agents/{id}/icon", tag = "acp-agents",
        params(("id" = String, Path, description = "the agent's registry id")),
        responses(
            (status = 200, description = "the agent's icon image bytes"),
            (status = 400, description = "the agent's icon URL is not HTTP or HTTPS"),
            (status = 404, description = "agent or icon not found"),
            (status = 502, description = "upstream icon fetch failed or returned a non-image"),
        ))]
    pub(crate) async fn icon(
        State(state): State<AppState>,
        Path(id): Path<String>,
    ) -> ApiResult<axum::response::Response> {
        let Some(raw_url) = state.agent_registry.icon_of(&id) else {
            return Err(ApiError::new(
                StatusCode::NOT_FOUND,
                "not_found",
                format!("agent icon not found: {id}"),
            ));
        };
        let initial = parse_icon_url(&raw_url, false)
            .map_err(|message| ApiError::bad_request(format!("agent {id}: {message}")))?;
        let https_only = initial.scheme() == "https";
        let client = reqwest::Client::builder()
            .timeout(ICON_FETCH_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|error| {
                ApiError::new(
                    StatusCode::BAD_GATEWAY,
                    "bad_gateway",
                    format!("building icon client: {error}"),
                )
            })?;

        let mut current = initial;
        let mut response = None;
        for _ in 0..=MAX_ICON_REDIRECTS {
            let reply = client.get(current.clone()).send().await.map_err(|error| {
                ApiError::new(
                    StatusCode::BAD_GATEWAY,
                    "bad_gateway",
                    format!("fetching icon for {id}: {error}"),
                )
            })?;
            if !reply.status().is_redirection() {
                response = Some(reply);
                break;
            }
            let location = reply
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|value| value.to_str().ok())
                .ok_or_else(|| {
                    ApiError::new(
                        StatusCode::BAD_GATEWAY,
                        "bad_gateway",
                        format!("icon redirect for {id} had no Location header"),
                    )
                })?;
            let joined = current.join(location).map_err(|error| {
                ApiError::new(
                    StatusCode::BAD_GATEWAY,
                    "bad_gateway",
                    format!("invalid icon redirect for {id}: {error}"),
                )
            })?;
            current = parse_icon_url(joined.as_str(), https_only).map_err(|message| {
                ApiError::new(
                    StatusCode::BAD_GATEWAY,
                    "bad_gateway",
                    format!("refused icon redirect for {id}: {message}"),
                )
            })?;
        }
        let mut reply = response.ok_or_else(|| {
            ApiError::new(
                StatusCode::BAD_GATEWAY,
                "bad_gateway",
                format!("too many redirects fetching icon for {id}"),
            )
        })?;
        if !reply.status().is_success() {
            return Err(ApiError::new(
                StatusCode::BAD_GATEWAY,
                "bad_gateway",
                format!("icon upstream for {id} answered {}", reply.status()),
            ));
        }
        let media_type = reply
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .map(|value| {
                value
                    .split(';')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase()
            })
            .filter(|value| value.starts_with("image/"))
            .and_then(|value| HeaderValue::from_str(&value).ok())
            .ok_or_else(|| {
                ApiError::new(
                    StatusCode::BAD_GATEWAY,
                    "bad_gateway",
                    format!("icon upstream for {id} did not answer with an image/* content type"),
                )
            })?;
        if reply
            .content_length()
            .is_some_and(|length| length > MAX_ICON_BYTES as u64)
        {
            return Err(ApiError::new(
                StatusCode::BAD_GATEWAY,
                "bad_gateway",
                format!("icon for {id} exceeds the {MAX_ICON_BYTES}-byte limit"),
            ));
        }
        let mut body = Vec::new();
        while let Some(chunk) = reply.chunk().await.map_err(|error| {
            ApiError::new(
                StatusCode::BAD_GATEWAY,
                "bad_gateway",
                format!("reading icon body for {id}: {error}"),
            )
        })? {
            if body.len() + chunk.len() > MAX_ICON_BYTES {
                return Err(ApiError::new(
                    StatusCode::BAD_GATEWAY,
                    "bad_gateway",
                    format!("icon for {id} exceeds the {MAX_ICON_BYTES}-byte limit"),
                ));
            }
            body.extend_from_slice(&chunk);
        }
        if body.is_empty() {
            return Err(ApiError::new(
                StatusCode::BAD_GATEWAY,
                "bad_gateway",
                format!("icon upstream for {id} returned an empty body"),
            ));
        }
        let mut out = (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, media_type),
                (
                    header::CACHE_CONTROL,
                    HeaderValue::from_static("private, max-age=300"),
                ),
            ],
            body,
        )
            .into_response();
        crate::http::trajectory::protect_blob(&mut out);
        Ok(out)
    }

    fn parse_icon_url(raw: &str, https_only: bool) -> Result<reqwest::Url, String> {
        let parsed =
            reqwest::Url::parse(raw).map_err(|error| format!("invalid icon URL: {error}"))?;
        let allowed_scheme = if https_only {
            parsed.scheme() == "https"
        } else {
            matches!(parsed.scheme(), "http" | "https")
        };
        if !allowed_scheme || parsed.host_str().is_none() {
            return Err(if https_only {
                "icon redirect must stay on HTTPS".into()
            } else {
                "icon URL must use HTTP or HTTPS".into()
            });
        }
        Ok(parsed)
    }

    /// Download the index, and probe every installed and configured agent
    /// again. It installs nothing: an agent with a newer version in the index
    /// gets an `upgrade_version`.
    ///
    /// With a default decision model, `local` then starts to give each
    /// unranked model of its own and of its ready hosts a rank
    /// (models-effort-and-pins). The answer does not wait for it:
    /// `GET /v1/models/ranking` and the event `model_ranking_updated` say how
    /// far it is.
    #[utoipa::path(post, path = "/v1/acp-agents/refresh", tag = "acp-agents",
        responses((status = 200, body = [AcpAgentDto])))]
    pub(crate) async fn refresh(
        State(state): State<AppState>,
    ) -> ApiResult<Json<Vec<AcpAgentDto>>> {
        let agents = state
            .agent_registry
            .download_and_refresh(&state.launcher.cfg.acp_registry_url)
            .await;
        // A host takes its ranks from its source.
        if !state.agent_registry.source_manages() {
            crate::model_ranking::start(&state);
        }
        Ok(Json(agents))
    }

    /// Install an agent of the index at the version of the index.
    ///
    /// The answer comes when the install starts. `GET /v1/acp-agents` and the
    /// event `acp_agent_updated` carry its `operation` until it ends.
    #[utoipa::path(post, path = "/v1/acp-agents/{id}/install", tag = "acp-agents",
        params(("id" = String, Path, description = "the agent's registry id")),
        responses(
            (status = 202, description = "the install started", body = AcpAgentDto),
            (status = 200, description = "the version of the index is installed already", body = AcpAgentDto),
            (status = 404, description = "`unknown_agent`"),
            (status = 409, description = "`custom_agent`, `agent_installed`, `agent_busy` or `agent_managed`"),
        ))]
    pub(crate) async fn install(
        State(state): State<AppState>,
        Path(id): Path<String>,
    ) -> ApiResult<(StatusCode, Json<AcpAgentDto>)> {
        let (started, agent) = state.agent_registry.install(&id).await?;
        let status = match started {
            true => StatusCode::ACCEPTED,
            false => StatusCode::OK,
        };
        Ok((status, Json(agent)))
    }

    /// Upgrade an installed agent to the version of the index. The old
    /// version stays until the new one passes its probe.
    #[utoipa::path(post, path = "/v1/acp-agents/{id}/upgrade", tag = "acp-agents",
        params(("id" = String, Path, description = "the agent's registry id")),
        responses(
            (status = 202, description = "the upgrade started", body = AcpAgentDto),
            (status = 404, description = "`unknown_agent` or `agent_not_installed`"),
            (status = 409, description = "`custom_agent`, `agent_current`, `agent_busy` or `agent_managed`"),
        ))]
    pub(crate) async fn upgrade(
        State(state): State<AppState>,
        Path(id): Path<String>,
    ) -> ApiResult<(StatusCode, Json<AcpAgentDto>)> {
        let agent = state.agent_registry.upgrade(&id).await?;
        Ok((StatusCode::ACCEPTED, Json(agent)))
    }

    /// Remove an installed agent and its files. Its flags, pins and model
    /// settings stay.
    #[utoipa::path(delete, path = "/v1/acp-agents/{id}/install", tag = "acp-agents",
        params(("id" = String, Path, description = "the agent's registry id")),
        responses(
            (status = 200, body = AcpAgentDto),
            (status = 404, description = "`unknown_agent` or `agent_not_installed`"),
            (status = 409, description = "`agent_busy`, `agent_in_use` or `agent_managed`"),
        ))]
    pub(crate) async fn uninstall(
        State(state): State<AppState>,
        Path(id): Path<String>,
    ) -> ApiResult<Json<AcpAgentDto>> {
        Ok(Json(state.agent_registry.uninstall(&id).await?))
    }

    /// Take the agents of a source, and install, upgrade and remove agents
    /// until this host has the same ones.
    ///
    /// The answer comes when the set is saved. `GET` on the same path tells
    /// how far the work is.
    #[utoipa::path(put, path = "/v1/acp-agents/installed", tag = "acp-agents",
        request_body = AgentSetDto,
        responses(
            (status = 202, description = "the set is saved", body = AgentSetStatusDto),
            (status = 400, description = "an agent of the set is refused, and nothing changed"),
        ))]
    pub(crate) async fn put_set(
        State(state): State<AppState>,
        Json(set): Json<AgentSetDto>,
    ) -> ApiResult<(StatusCode, Json<AgentSetStatusDto>)> {
        match state.agent_registry.accept_set(set).await {
            Ok(status) => Ok((StatusCode::ACCEPTED, Json(status))),
            Err(Refused::Invalid(reason)) => Err(ApiError::bad_request(reason)),
            Err(Refused::Store(error)) => Err(error.into()),
        }
    }

    /// How far this host is with the set of its source.
    #[utoipa::path(get, path = "/v1/acp-agents/installed", tag = "acp-agents",
        responses((status = 200, body = AgentSetStatusDto)))]
    pub(crate) async fn set_status(
        State(state): State<AppState>,
    ) -> ApiResult<Json<AgentSetStatusDto>> {
        Ok(Json(state.agent_registry.set_status().await?))
    }

    impl From<Refusal> for ApiError {
        fn from(refusal: Refusal) -> Self {
            let refusal = match refusal {
                Refusal::Store(error) => return error.into(),
                refusal => refusal,
            };
            let (status, code) = match &refusal {
                Refusal::Unknown(_) => (StatusCode::NOT_FOUND, "unknown_agent"),
                Refusal::NotInstalled(_) => (StatusCode::NOT_FOUND, "agent_not_installed"),
                Refusal::Custom(_) => (StatusCode::CONFLICT, "custom_agent"),
                Refusal::Installed { .. } => (StatusCode::CONFLICT, "agent_installed"),
                Refusal::Current { .. } => (StatusCode::CONFLICT, "agent_current"),
                Refusal::Busy(_) => (StatusCode::CONFLICT, "agent_busy"),
                Refusal::InUse { .. } => (StatusCode::CONFLICT, "agent_in_use"),
                Refusal::Managed(_) => (StatusCode::CONFLICT, "agent_managed"),
                Refusal::Store(_) => (StatusCode::INTERNAL_SERVER_ERROR, "internal_error"),
            };
            Self::new(status, code, refusal.to_string())
        }
    }
}

/// Model catalog endpoint.
pub(super) mod models {
    use axum::extract::State;

    use ariadne_api::models::{
        BatchUpdateModelsRequest, BatchUpdateModelsResponse, ModelDto, ModelRankingDto,
        SetModelEnabledRequest, SetModelRankRequest, SyncModelsRequest, UpdatedModelDto,
    };
    use ariadne_core::models::{ModelRank, ModelRef};

    use crate::http::AppState;
    use crate::http::error::{ApiError, ApiResult, Json};

    /// Held from a check of the model settings to the write it decides. Two
    /// writes that each leave one model on must not both land, and the
    /// ranking of a refresh must not replace a rank the user set.
    static MODEL_WRITES: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    /// Everything an agent can be pinned to, `<agent>:<model>` apiece: the
    /// models discovery found each registry agent offering, grouped by agent.
    /// No bare-agent entry: a model is required wherever an agent is pinned,
    /// so there is nothing an agent on its own could be staffed as.
    ///
    /// Each entry carries the efforts it can be run at, as the agent offered
    /// them, and which of them it runs by default. Every entry says whether
    /// an agent can be staffed on it. A model the user turned off stays in
    /// the list, off: a catalog that hid it would leave nothing to turn back
    /// on, and nothing to say why a pin naming it is refused.
    #[utoipa::path(get, path = "/v1/models", tag = "models",
        responses((status = 200, body = [ModelDto])))]
    pub(crate) async fn list(State(state): State<AppState>) -> ApiResult<Json<Vec<ModelDto>>> {
        let mut out = catalog(&state).await;
        let off = state.store.disabled_models().await?;
        let ranks = state.store.model_ranks().await?;
        for entry in &mut out {
            entry.enabled = !off.contains(&entry.id);
            entry.rank = rank_of(entry, &ranks);
        }
        Ok(Json(out))
    }

    /// Turn one entry of the catalog on or off.
    ///
    /// The catalog is discovery, so this writes only the exception:
    /// an id that neither this daemon's catalog nor a `ready` host's carries
    /// is a 404, and the last entry left
    /// on cannot be turned off — a plan needs something to be staffed on, and
    /// a daemon that can staff nothing is not a state to leave a user in.
    #[utoipa::path(put, path = "/v1/models/enabled", tag = "models",
        request_body = SetModelEnabledRequest,
        responses(
            (status = 200, body = ModelDto),
            (status = 404, description = "no such model on this daemon or any ready host"),
            (status = 409, description = "it is the last model left enabled")
        ))]
    pub(crate) async fn set_enabled(
        State(state): State<AppState>,
        Json(req): Json<SetModelEnabledRequest>,
    ) -> ApiResult<Json<ModelDto>> {
        let _write = MODEL_WRITES.lock().await;
        let mut catalog = catalog(&state).await;
        let off = state.store.disabled_models().await?;
        let mut remote = None;
        if !catalog.iter().any(|entry| entry.id == req.id) {
            remote = Some(remote_entry(&state, &req.id).await.ok_or_else(|| {
                ApiError::new(
                    axum::http::StatusCode::NOT_FOUND,
                    "not_found",
                    format!("no model `{}` in the catalog", req.id),
                )
            })?);
        }
        if !req.enabled
            && remote.is_none()
            && !catalog
                .iter()
                .any(|entry| entry.id != req.id && !off.contains(&entry.id))
        {
            return Err(ApiError::conflict(format!(
                "`{}` is the last model left enabled — turn another one on first",
                req.id
            )));
        }
        state.store.set_model_enabled(&req.id, req.enabled).await?;
        let mut entry = match remote {
            Some(entry) => entry,
            None => catalog
                .drain(..)
                .find(|entry| entry.id == req.id)
                .expect("the entry was found above"),
        };
        entry.enabled = req.enabled;
        entry.rank = rank_of(&entry, &state.store.model_ranks().await?);
        state.hosts.models_changed();
        Ok(Json(entry))
    }

    /// Set or clear a catalog entry's rank without changing its enabled flag.
    #[utoipa::path(put, path = "/v1/models/rank", tag = "models",
        request_body = SetModelRankRequest,
        responses(
            (status = 200, body = ModelDto),
            (status = 404, description = "no such model on this daemon or any ready host"),
            (status = 409, description = "`model_rank_fixed`: a model of an AI gateway always has the rank local"),
            (status = 422, description = "rank must be flagship, frontier, balanced, fast or local")
        ))]
    pub(crate) async fn set_rank(
        State(state): State<AppState>,
        Json(req): Json<SetModelRankRequest>,
    ) -> ApiResult<Json<ModelDto>> {
        if on_gateway(&state, &req.id).await? {
            return Err(rank_fixed(&req.id));
        }
        let local = catalog(&state)
            .await
            .into_iter()
            .find(|entry| entry.id == req.id);
        let mut entry = match local {
            Some(entry) => entry,
            None => remote_entry(&state, &req.id).await.ok_or_else(|| {
                ApiError::new(
                    axum::http::StatusCode::NOT_FOUND,
                    "not_found",
                    format!("no model `{}` in the catalog", req.id),
                )
            })?,
        };
        // A host can have a gateway that this daemon does not have.
        if entry.gateway.is_some() {
            return Err(rank_fixed(&req.id));
        }
        let write = MODEL_WRITES.lock().await;
        state.store.set_model_rank(&req.id, req.rank).await?;
        drop(write);
        entry.rank = req.rank;
        entry.enabled = !state.store.disabled_models().await?.contains(&entry.id);
        state.hosts.models_changed();
        Ok(Json(entry))
    }

    /// Update the rank and enabled flag of several models together.
    ///
    /// The ids need not be in this daemon's catalog: a model only a remote
    /// host discovered is stored all the same, as the sync push does. The
    /// batch lands whole or not at all, and it cannot leave a non-empty local
    /// catalog with nothing enabled. The answer lists each requested model as
    /// stored, in request order.
    #[utoipa::path(put, path = "/v1/models/batch", tag = "models",
        request_body = BatchUpdateModelsRequest,
        responses(
            (status = 200, body = BatchUpdateModelsResponse),
            (status = 400, description = "no models, or an id that is not `<agent>:<model>`"),
            (status = 409, description = "it would leave no enabled model in the local catalog, or `model_rank_fixed`: it ranks a model of an AI gateway"),
            (status = 422, description = "rank must be flagship, frontier, balanced, fast or local")
        ))]
    pub(crate) async fn batch(
        State(state): State<AppState>,
        Json(req): Json<BatchUpdateModelsRequest>,
    ) -> ApiResult<Json<BatchUpdateModelsResponse>> {
        if req.models.is_empty() {
            return Err(ApiError::bad_request(
                "`models` must name at least one model",
            ));
        }
        // A model of a gateway here keeps its rank while nothing lists it.
        let mut fixed = std::collections::BTreeSet::new();
        for entry in &req.models {
            entry
                .id
                .parse::<ModelRef>()
                .map_err(ApiError::bad_request)?;
            if on_gateway(&state, &entry.id).await? {
                fixed.insert(entry.id.clone());
            }
        }
        // A host can have a gateway that this daemon does not have. The hosts
        // are read before the lock, so a slow one holds up no other write.
        fixed.extend(remote_gateway_rows(&state, &req.models).await);
        if let Some(entry) = req
            .models
            .iter()
            .find(|entry| entry.rank.is_some() && fixed.contains(&entry.id))
        {
            return Err(rank_fixed(&entry.id));
        }
        let _write = MODEL_WRITES.lock().await;
        let catalog = catalog(&state).await;
        let mut off = state.store.disabled_models().await?;
        let mut ranks = state.store.model_ranks().await?;
        let mut rank_writes = Vec::new();
        let mut enabled_writes = Vec::new();
        for entry in &req.models {
            if let Some(rank) = entry.rank {
                rank_writes.push((entry.id.as_str(), rank));
                match rank {
                    Some(rank) => ranks.insert(entry.id.clone(), rank),
                    None => ranks.remove(&entry.id),
                };
            }
            if let Some(enabled) = entry.enabled {
                enabled_writes.push((entry.id.as_str(), enabled));
                if enabled {
                    off.remove(&entry.id);
                } else {
                    off.insert(entry.id.clone());
                }
            }
        }
        if !catalog.is_empty() && catalog.iter().all(|entry| off.contains(&entry.id)) {
            return Err(ApiError::conflict(
                "the batch would leave no model enabled — keep one on",
            ));
        }
        state
            .store
            .set_model_settings(&rank_writes, &enabled_writes)
            .await?;
        state.hosts.models_changed();
        Ok(Json(BatchUpdateModelsResponse {
            models: req
                .models
                .iter()
                .map(|entry| UpdatedModelDto {
                    id: entry.id.clone(),
                    enabled: !off.contains(&entry.id),
                    rank: match fixed.contains(&entry.id) {
                        true => Some(ModelRank::Local),
                        false => ranks.get(&entry.id).copied(),
                    },
                })
                .collect(),
        }))
    }

    /// How far the ranking that a refresh started is, or how the last one
    /// ended (models-effort-and-pins). A daemon start begins with no ranking.
    #[utoipa::path(get, path = "/v1/models/ranking", tag = "models",
        responses((status = 200, body = ModelRankingDto)))]
    pub(crate) async fn ranking(State(state): State<AppState>) -> Json<ModelRankingDto> {
        Json(state.model_ranking.status())
    }

    /// Store the rank for a model that still has none, and push it to the
    /// hosts.
    pub(crate) async fn add_rank(
        state: &AppState,
        id: &str,
        rank: ModelRank,
    ) -> anyhow::Result<()> {
        let _write = MODEL_WRITES.lock().await;
        if !state.store.model_ranks().await?.contains_key(id) {
            state.store.set_model_rank(id, Some(rank)).await?;
            state.hosts.models_changed();
        }
        Ok(())
    }

    /// Store the ranks and disabled flags another daemon pushes (hosts).
    ///
    /// An id that no catalog entry carries is stored all the same: the
    /// catalog lists only what discovery found, so the entry has no effect
    /// until the model appears, and the list stays as it was. The last model
    /// of the catalog left on still cannot be turned off.
    #[utoipa::path(put, path = "/v1/models/sync", tag = "models",
        request_body = SyncModelsRequest,
        responses(
            (status = 204, description = "every entry stored"),
            (status = 409, description = "it would turn off the last model left enabled")
        ))]
    pub(crate) async fn sync(
        State(state): State<AppState>,
        Json(req): Json<SyncModelsRequest>,
    ) -> ApiResult<axum::http::StatusCode> {
        let _write = MODEL_WRITES.lock().await;
        let catalog = catalog(&state).await;
        let mut off = state.store.disabled_models().await?;
        for entry in &req.models {
            match entry.enabled {
                Some(true) => {
                    off.remove(&entry.id);
                }
                Some(false) => {
                    off.insert(entry.id.clone());
                }
                None => {}
            }
        }
        if !catalog.is_empty() && catalog.iter().all(|entry| off.contains(&entry.id)) {
            return Err(ApiError::conflict(
                "the push would turn off the last model left enabled",
            ));
        }
        let ranks: Vec<_> = req
            .models
            .iter()
            .filter_map(|entry| Some((entry.id.as_str(), entry.rank?)))
            .collect();
        state.store.set_model_ranks(&ranks).await?;
        for entry in &req.models {
            if let Some(enabled) = entry.enabled {
                state.store.set_model_enabled(&entry.id, enabled).await?;
            }
        }
        Ok(axum::http::StatusCode::NO_CONTENT)
    }

    /// The rank of an entry: the user's, and always `local` for a model of an
    /// AI gateway (ai-gateways).
    fn rank_of(
        entry: &ModelDto,
        ranks: &std::collections::BTreeMap<String, ModelRank>,
    ) -> Option<ModelRank> {
        match entry.gateway {
            Some(_) => Some(ModelRank::Local),
            None => ranks.get(&entry.id).copied(),
        }
    }

    /// Whether `id` names a model of an AI gateway of this daemon.
    async fn on_gateway(state: &AppState, id: &str) -> ApiResult<bool> {
        Ok(state.agent_registry.gateway_of(id).await?.is_some())
    }

    fn rank_fixed(id: &str) -> ApiError {
        ApiError::new(
            axum::http::StatusCode::CONFLICT,
            "model_rank_fixed",
            format!("`{id}` is a model of an AI gateway: its rank is always local"),
        )
    }

    /// The entry of the first `ready` host whose `GET /v1/models` carries
    /// `id`, for a model this daemon's own discovery did not find.
    async fn remote_entry(state: &AppState, id: &str) -> Option<ModelDto> {
        for host in state.hosts.list() {
            let Some(endpoint) = crate::hosts::ready_endpoint(&host) else {
                continue;
            };
            let client = state.hosts.client(&host.name, &endpoint);
            if let Ok(models) = client.get_json::<Vec<ModelDto>>("/v1/models").await
                && let Some(entry) = models.into_iter().find(|entry| entry.id == id)
            {
                return Some(entry);
            }
        }
        None
    }

    /// The ids of `asked` that this daemon does not list and that a `ready`
    /// host lists as a model of an AI gateway. Each host is read once, and
    /// one that does not answer names none.
    async fn remote_gateway_rows(
        state: &AppState,
        asked: &[ariadne_api::models::SyncModelEntry],
    ) -> std::collections::BTreeSet<String> {
        let local = catalog(state).await;
        let unlisted: Vec<&str> = asked
            .iter()
            .map(|entry| entry.id.as_str())
            .filter(|id| local.iter().all(|held| held.id != *id))
            .collect();
        if unlisted.is_empty() {
            return Default::default();
        }
        let reads = state.hosts.list().into_iter().filter_map(|host| {
            let endpoint = crate::hosts::ready_endpoint(&host)?;
            let client = state.hosts.client(&host.name, &endpoint);
            Some(async move { client.get_json::<Vec<ModelDto>>("/v1/models").await })
        });
        futures_util::future::join_all(reads)
            .await
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.gateway.is_some() && unlisted.contains(&entry.id.as_str()))
            .map(|entry| entry.id)
            .collect()
    }

    /// The catalog as discovery found it, before anything the user turned
    /// off is read over it: every entry comes back `enabled`. Discovery runs
    /// at daemon startup and on an explicit refresh; this reads its cache.
    async fn catalog(state: &AppState) -> Vec<ModelDto> {
        state.agent_registry.models().await
    }

    /// The efforts one model can be run at, as the catalog knows them: the
    /// registry's cached snapshot, which lists a model under its catalog id
    /// whole.
    ///
    /// None where nothing here lists the model — a hand-typed id — which is
    /// what [`ariadne_core::models::effort_error`] reads as "take any effort
    /// that is not blank".
    pub(crate) async fn efforts_of(
        registry: &crate::acp_discovery::AgentRegistry,
        model: &str,
    ) -> Option<Vec<String>> {
        // A model of an AI gateway takes none, listed now or not (ai-gateways).
        if let Ok(Some(_)) = registry.gateway_of(model).await {
            return Some(Vec::new());
        }
        registry
            .models()
            .await
            .into_iter()
            .find(|m| m.id == model)
            .map(|m| m.efforts.into_iter().map(|e| e.id).collect())
    }
}
