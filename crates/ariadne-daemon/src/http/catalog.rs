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
        for agent in state.agent_registry.agents().await {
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
    /// The list is replaced whole, and an empty one is a legitimate answer.
    /// Restoring the defaults is this same call with the `default_flags` the
    /// GET hands out — nothing else to learn, and nothing that can drift from
    /// them.
    #[utoipa::path(put, path = "/v1/agents/{id}", tag = "agents",
        request_body = UpdateAgentConfigRequest,
        params(("id" = String, Path, description = "the agent's registry id")),
        responses(
            (status = 200, body = AgentConfigDto),
            (status = 400, description = "no such agent in the registry")
        ))]
    pub(crate) async fn update(
        State(state): State<AppState>,
        Path(id): Path<String>,
        Json(req): Json<UpdateAgentConfigRequest>,
    ) -> ApiResult<Json<AgentConfigDto>> {
        if state.agent_registry.command_of(&id).is_none() {
            return Err(ApiError::bad_request(format!(
                "unknown agent: {id} — name an agent of the ACP registry \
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

/// ACP agent registry endpoints.
pub(super) mod acp_agents {
    use std::time::Duration;

    use axum::extract::{Path, State};
    use axum::http::{HeaderValue, StatusCode, header};
    use axum::response::IntoResponse;

    use ariadne_api::agents::AcpAgentDto;

    use crate::http::AppState;
    use crate::http::error::{ApiError, ApiResult, Json};

    /// Ceiling on proxied agent icon responses (1 MiB).
    const MAX_ICON_BYTES: usize = 1024 * 1024;
    /// Maximum redirects followed while fetching a configured agent icon.
    const MAX_ICON_REDIRECTS: usize = 5;
    /// Timeout for one icon fetch attempt.
    const ICON_FETCH_TIMEOUT: Duration = Duration::from_secs(10);

    /// Every discovered and configured ACP agent with its cached probe result.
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

    /// Probe every registry entry and replace the cached discovery snapshot.
    #[utoipa::path(post, path = "/v1/acp-agents/refresh", tag = "acp-agents",
        responses((status = 200, body = [AcpAgentDto])))]
    pub(crate) async fn refresh(
        State(state): State<AppState>,
    ) -> ApiResult<Json<Vec<AcpAgentDto>>> {
        Ok(Json(
            state
                .agent_registry
                .download_and_refresh(&state.launcher.cfg.acp_registry_url)
                .await,
        ))
    }
}

/// Model catalog endpoint.
pub(super) mod models {
    use axum::extract::State;

    use ariadne_api::models::{
        ModelDto, SetModelEnabledRequest, SetModelRankRequest, SyncModelsRequest,
    };

    use crate::http::AppState;
    use crate::http::error::{ApiError, ApiResult, Json};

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
            entry.rank = ranks.get(&entry.id).copied();
        }
        Ok(Json(out))
    }

    /// Turn one entry of the catalog on or off.
    ///
    /// The catalog is discovery, so this writes only the exception:
    /// an id nothing in the catalog carries is a 404, and the last entry left
    /// on cannot be turned off — a plan needs something to be staffed on, and
    /// a daemon that can staff nothing is not a state to leave a user in.
    #[utoipa::path(put, path = "/v1/models/enabled", tag = "models",
        request_body = SetModelEnabledRequest,
        responses(
            (status = 200, body = ModelDto),
            (status = 404, description = "no such model in the catalog"),
            (status = 409, description = "it is the last model left enabled")
        ))]
    pub(crate) async fn set_enabled(
        State(state): State<AppState>,
        Json(req): Json<SetModelEnabledRequest>,
    ) -> ApiResult<Json<ModelDto>> {
        let mut catalog = catalog(&state).await;
        let off = state.store.disabled_models().await?;
        if !catalog.iter().any(|entry| entry.id == req.id) {
            return Err(ApiError::new(
                axum::http::StatusCode::NOT_FOUND,
                "not_found",
                format!("no model `{}` in the catalog", req.id),
            ));
        }
        if !req.enabled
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
        let mut entry = catalog
            .drain(..)
            .find(|entry| entry.id == req.id)
            .expect("the entry was found above");
        entry.enabled = req.enabled;
        entry.rank = state.store.model_ranks().await?.get(&entry.id).copied();
        Ok(Json(entry))
    }

    /// Set or clear a catalog entry's rank without changing its enabled flag.
    #[utoipa::path(put, path = "/v1/models/rank", tag = "models",
        request_body = SetModelRankRequest,
        responses(
            (status = 200, body = ModelDto),
            (status = 404, description = "no such model in the catalog"),
            (status = 422, description = "rank must be frontier, balanced, fast or local")
        ))]
    pub(crate) async fn set_rank(
        State(state): State<AppState>,
        Json(req): Json<SetModelRankRequest>,
    ) -> ApiResult<Json<ModelDto>> {
        let mut entry = catalog(&state)
            .await
            .into_iter()
            .find(|entry| entry.id == req.id)
            .ok_or_else(|| {
                ApiError::new(
                    axum::http::StatusCode::NOT_FOUND,
                    "not_found",
                    format!("no model `{}` in the catalog", req.id),
                )
            })?;
        state.store.set_model_rank(&req.id, req.rank).await?;
        entry.rank = req.rank;
        entry.enabled = !state.store.disabled_models().await?.contains(&entry.id);
        Ok(Json(entry))
    }

    /// Store the ranks and disabled flags another daemon pushes (037).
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
        registry
            .models()
            .await
            .into_iter()
            .find(|m| m.id == model)
            .map(|m| m.efforts.into_iter().map(|e| e.id).collect())
    }
}
