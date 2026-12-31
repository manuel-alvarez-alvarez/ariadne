//! The host list, and the reconnect and the sync of one host (hosts).
use super::AppState;
use super::error::{ApiError, ApiResult, Json};
use crate::hosts::{DiscardError, ReconnectError, SkipError, SyncRequestError};
use ariadne_api::error::ErrorBody;
use ariadne_api::hosts::HostDto;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::Deserialize;

#[utoipa::path(get, path="/v1/hosts", tag="hosts", responses((status=200,body=[HostDto])))]
pub(super) async fn list(State(s): State<AppState>) -> ApiResult<Json<Vec<HostDto>>> {
    Ok(Json(s.hosts.list()))
}

/// The model catalog of one host: this daemon's own for `local`, the far
/// daemon's `GET /v1/models` for a `ready` host.
#[utoipa::path(get, path = "/v1/hosts/{host}/models", tag = "hosts",
    params(("host" = String, Path, description = "host name, or `local`")),
    responses(
        (status = 200, body = [ariadne_api::models::ModelDto]),
        (status = 404, description = "no host has the name"),
        (status = 503, description = "the host is not ready; the message names its status"),
    ))]
pub(super) async fn models(
    State(s): State<AppState>,
    Path(name): Path<String>,
) -> ApiResult<Json<Vec<ariadne_api::models::ModelDto>>> {
    let host = s
        .hosts
        .list()
        .into_iter()
        .find(|host| host.name == name)
        .ok_or_else(|| {
            ApiError::new(
                StatusCode::NOT_FOUND,
                "not_found",
                format!("unknown host {name}"),
            )
        })?;
    if host.name == "local" {
        return super::catalog::models::list(State(s)).await;
    }
    let endpoint = match (host.status, host.endpoint.as_deref()) {
        (ariadne_api::hosts::HostStatus::Ready, Some(endpoint)) => endpoint,
        _ => {
            return Err(ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "host_unavailable",
                format!(
                    "host {} is {}",
                    host.name,
                    format!("{:?}", host.status).to_lowercase()
                ),
            ));
        }
    };
    let models = s
        .hosts
        .client(&host.name, endpoint)
        .get_json("/v1/models")
        .await
        .map_err(|error| {
            ApiError::new(
                StatusCode::BAD_GATEWAY,
                "host_unreachable",
                format!("host {} did not answer: {error}", host.name),
            )
        })?;
    Ok(Json(models))
}

/// Make one configured host reconnect at once, and answer the host once it
/// has acted on it.
#[utoipa::path(post, path = "/v1/hosts/{name}/reconnect", tag = "hosts",
    params(("name" = String, Path, description = "host name; not `local`")),
    responses(
        (status = 200, body = HostDto),
        (status = 400, description = "the name is `local`"),
        (status = 404, description = "no configured host has the name"),
    ))]
pub(super) async fn reconnect(
    State(s): State<AppState>,
    Path(name): Path<String>,
) -> ApiResult<Json<HostDto>> {
    match s.hosts.reconnect(&name).await {
        Ok(host) => Ok(Json(host)),
        Err(ReconnectError::Local) => Err(ApiError::bad_request(
            "local is this daemon: there is nothing to reconnect",
        )),
        Err(ReconnectError::Unknown) => Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "not_found",
            format!("unknown host {name}"),
        )),
    }
}

/// Start the push of everything to one `ready` host now, and reset the wait
/// of its retries. Answers the host once the push has started.
#[utoipa::path(post, path = "/v1/hosts/{name}/sync", tag = "hosts",
    params(("name" = String, Path, description = "host name; not `local`")),
    responses(
        (status = 202, body = HostDto),
        (status = 400, body = ErrorBody, description = "the name is `local`"),
        (status = 404, body = ErrorBody, description = "no configured host has the name"),
        (status = 409, body = ErrorBody, description = "the host is not ready; the message names its status"),
    ))]
pub(super) async fn sync(
    State(s): State<AppState>,
    Path(name): Path<String>,
) -> ApiResult<(StatusCode, Json<HostDto>)> {
    match s.hosts.sync_now(&name).await {
        Ok(host) => Ok((StatusCode::ACCEPTED, Json(host))),
        Err(SyncRequestError::Local) => Err(ApiError::bad_request(
            "local is this daemon: there is nothing to sync",
        )),
        Err(SyncRequestError::Unknown) => Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "not_found",
            format!("unknown host {name}"),
        )),
        Err(SyncRequestError::NotReady(status)) => Err(ApiError::new(
            StatusCode::CONFLICT,
            "host_not_ready",
            format!(
                "host {name} is {}: a sync needs a ready host",
                format!("{status:?}").to_lowercase()
            ),
        )),
    }
}

#[utoipa::path(post, path="/v1/hosts/{name}/setup", tag="hosts", params(("name"=String, Path)), request_body=ariadne_api::hosts::SetupRequest, responses((status=202,body=ariadne_api::hosts::SetupDto)))]
pub(super) async fn setup(
    State(s): State<AppState>,
    Path(name): Path<String>,
    Json(request): Json<ariadne_api::hosts::SetupRequest>,
) -> ApiResult<(StatusCode, Json<ariadne_api::hosts::SetupDto>)> {
    let progress = s
        .hosts
        .setup(name, request)
        .map_err(ApiError::bad_request)?;
    Ok((StatusCode::ACCEPTED, Json(progress)))
}

#[utoipa::path(get, path="/v1/hosts/{name}/setup", tag="hosts", params(("name"=String, Path)), responses((status=200,body=ariadne_api::hosts::SetupDto), (status=404)))]
pub(super) async fn setup_status(
    State(s): State<AppState>,
    Path(name): Path<String>,
) -> ApiResult<Json<ariadne_api::hosts::SetupDto>> {
    s.hosts
        .setup_status(&name)
        .map(Json)
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "not_found", "unknown worker setup"))
}

#[utoipa::path(post, path="/v1/hosts/{name}/update", tag="hosts", params(("name"=String, Path)), request_body=ariadne_api::hosts::UpdateRequest, responses((status=202,body=ariadne_api::hosts::SetupDto)))]
pub(super) async fn update(
    State(s): State<AppState>,
    Path(name): Path<String>,
    Json(request): Json<ariadne_api::hosts::UpdateRequest>,
) -> ApiResult<(StatusCode, Json<ariadne_api::hosts::SetupDto>)> {
    let progress = s
        .hosts
        .update(name, request)
        .map_err(ApiError::bad_request)?;
    Ok((StatusCode::ACCEPTED, Json(progress)))
}

#[utoipa::path(get, path="/v1/hosts/{name}/update", tag="hosts", params(("name"=String, Path)), responses((status=200,body=ariadne_api::hosts::SetupDto), (status=404)))]
pub(super) async fn update_status(
    State(s): State<AppState>,
    Path(name): Path<String>,
) -> ApiResult<Json<ariadne_api::hosts::SetupDto>> {
    s.hosts
        .update_status(&name)
        .map(Json)
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "not_found", "unknown worker update"))
}

#[derive(serde::Deserialize, utoipa::ToSchema)]
pub(super) struct CreateHost {
    name: String,
    endpoint: String,
    remote: Option<String>,
    color: Option<ariadne_api::hosts::HostColor>,
    icon: Option<String>,
}

#[derive(Default, serde::Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct PatchHost {
    #[serde(default, deserialize_with = "present")]
    #[schema(nullable = false)]
    endpoint: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    remote: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    color: Option<Option<ariadne_api::hosts::HostColor>>,
    #[serde(default, deserialize_with = "present")]
    icon: Option<Option<String>>,
}

fn present<'de, D: serde::Deserializer<'de>, T: serde::Deserialize<'de>>(
    d: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
}

fn validate(name: &str, endpoint: &str, remote: Option<String>) -> ApiResult<()> {
    let mut file = ariadne_client::endpoint::FileConfig::default();
    file.hosts.0.push((
        name.into(),
        ariadne_client::endpoint::HostConfig {
            endpoint: endpoint.into(),
            remote,
        },
    ));
    crate::config::validate_hosts(&file).map_err(|e| ApiError::bad_request(e.to_string()))
}

fn validate_icon(icon: Option<&str>) -> ApiResult<()> {
    if icon.is_some_and(|icon| {
        icon.len() > 64
            || !icon.split('-').all(|segment| {
                !segment.is_empty()
                    && segment
                        .bytes()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            })
    }) {
        return Err(ApiError::bad_request(
            "icon must be lowercase kebab-case (1 to 64 characters)",
        ));
    }
    Ok(())
}

fn unknown() -> ApiError {
    ApiError::new(StatusCode::NOT_FOUND, "unknown_host", "unknown host")
}

#[utoipa::path(post, path="/v1/hosts", tag="hosts", request_body=CreateHost, responses((status=201,body=HostDto),(status=400),(status=409)))]
pub(super) async fn create(
    State(s): State<AppState>,
    Json(body): Json<CreateHost>,
) -> ApiResult<(StatusCode, Json<HostDto>)> {
    let _mutation = s.hosts.mutation().await;
    validate(&body.name, &body.endpoint, body.remote.clone())?;
    validate_icon(body.icon.as_deref())?;
    if s.hosts.list().iter().any(|h| h.name == body.name) {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "conflict",
            "host name exists",
        ));
    }
    let host = s
        .hosts
        .save_connection(
            &body.name,
            Some(&body.endpoint),
            body.remote.as_deref(),
            body.color,
            body.icon.as_deref(),
        )
        .await
        .map_err(ApiError::bad_request)?;
    Ok((StatusCode::CREATED, Json(host)))
}

#[utoipa::path(patch, path="/v1/hosts/{name}", tag="hosts", params(("name"=String,Path)), request_body=PatchHost, responses((status=200,body=HostDto),(status=400),(status=404)))]
pub(super) async fn patch(
    State(s): State<AppState>,
    Path(name): Path<String>,
    Json(body): Json<PatchHost>,
) -> ApiResult<Json<HostDto>> {
    let _mutation = s.hosts.mutation().await;
    let old = s
        .hosts
        .list()
        .into_iter()
        .find(|h| h.name == name)
        .ok_or_else(unknown)?;
    if name == "local" && (body.endpoint.is_some() || body.remote.is_some()) {
        return Err(ApiError::bad_request("local accepts only color and icon"));
    }
    if body.endpoint == Some(None) {
        return Err(ApiError::bad_request("endpoint cannot be null"));
    }
    let connection = s.hosts.connection(&name);
    let endpoint = body
        .endpoint
        .flatten()
        .or_else(|| connection.as_ref().map(|c| c.endpoint.clone()));
    let remote = body
        .remote
        .unwrap_or_else(|| connection.and_then(|c| c.remote));
    if let Some(endpoint) = &endpoint {
        validate(&name, endpoint, remote.clone())?;
    }
    let icon = body.icon.unwrap_or(old.icon);
    validate_icon(icon.as_deref())?;
    s.hosts
        .save_connection(
            &name,
            endpoint.as_deref(),
            remote.as_deref(),
            body.color.unwrap_or(old.color),
            icon.as_deref(),
        )
        .await
        .map(Json)
        .map_err(ApiError::bad_request)
}

#[utoipa::path(delete, path="/v1/hosts/{name}", tag="hosts", params(("name"=String,Path)), responses((status=204),(status=400),(status=404)))]
pub(super) async fn delete(
    State(s): State<AppState>,
    Path(name): Path<String>,
) -> ApiResult<StatusCode> {
    let _mutation = s.hosts.mutation().await;
    if name == "local" {
        return Err(ApiError::bad_request("local cannot be removed"));
    }
    if !s.hosts.list().iter().any(|h| h.name == name) {
        return Err(unknown());
    }
    s.hosts
        .remove_connection(&name)
        .await
        .map_err(ApiError::bad_request)?;
    Ok(StatusCode::NO_CONTENT)
}

/// The agents this daemon can run on its own machine now.
async fn ready_agents(s: &AppState) -> Vec<String> {
    s.agent_registry
        .agents()
        .await
        .into_iter()
        .filter(|a| a.status == ariadne_api::agents::AcpAgentStatus::Ready)
        .map(|a| a.id)
        .collect()
}

#[utoipa::path(post, path="/v1/hosts/{name}/setup/inspect", tag="hosts", params(("name"=String, Path)), request_body=ariadne_api::hosts::InspectRequest, responses((status=200,body=ariadne_api::hosts::InspectionDto)))]
pub(super) async fn inspect_setup(
    State(s): State<AppState>,
    Path(name): Path<String>,
    Json(request): Json<ariadne_api::hosts::InspectRequest>,
) -> ApiResult<Json<ariadne_api::hosts::InspectionDto>> {
    s.hosts
        .inspect_setup(&name, request, &ready_agents(&s).await)
        .await
        .map(Json)
        .map_err(ApiError::bad_request)
}
#[utoipa::path(post, path="/v1/hosts/{name}/setup/review", tag="hosts", params(("name"=String, Path)), request_body=ariadne_api::hosts::SetupRequest, responses((status=200,body=ariadne_api::hosts::SetupReviewDto)))]
pub(super) async fn review_setup(
    State(s): State<AppState>,
    Path(name): Path<String>,
    Json(request): Json<ariadne_api::hosts::SetupRequest>,
) -> ApiResult<Json<ariadne_api::hosts::SetupReviewDto>> {
    s.hosts
        .review_setup(&name, request, &ready_agents(&s).await)
        .await
        .map(Json)
        .map_err(ApiError::bad_request)
}

#[utoipa::path(get, path="/v1/host-setups", tag="hosts", responses((status=200,body=[ariadne_api::hosts::HostSetupDto])))]
pub(super) async fn list_setups(
    State(s): State<AppState>,
) -> Json<Vec<ariadne_api::hosts::HostSetupDto>> {
    Json(s.hosts.setups())
}

/// Delete the saved record of a setup that stopped. The worker keeps its files.
#[utoipa::path(delete, path="/v1/hosts/{name}/setup", tag="hosts", params(("name"=String, Path)),
    responses(
        (status=204),
        (status=404, description="no saved setup has the name"),
        (status=409, description="the setup is pending, running or complete"),
    ))]
pub(super) async fn discard_setup(
    State(s): State<AppState>,
    Path(name): Path<String>,
) -> ApiResult<StatusCode> {
    match s.hosts.discard_setup(&name) {
        Ok(()) => Ok(StatusCode::NO_CONTENT),
        Err(DiscardError::Unknown) => Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "not_found",
            format!("unknown worker setup {name}"),
        )),
        Err(DiscardError::Active(state)) => Err(ApiError::conflict(format!(
            "worker setup {name} is {state}; only an incomplete or failed setup can be discarded"
        ))),
        Err(DiscardError::Save(error)) => Err(ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            error,
        )),
    }
}

#[utoipa::path(post, path="/v1/hosts/{name}/setup/resume", tag="hosts", params(("name"=String, Path)), responses((status=202,body=ariadne_api::hosts::SetupDto)))]
pub(super) async fn resume_setup(
    State(s): State<AppState>,
    Path(name): Path<String>,
) -> ApiResult<(StatusCode, Json<ariadne_api::hosts::SetupDto>)> {
    s.hosts
        .resume_setup(name)
        .map(|p| (StatusCode::ACCEPTED, Json(p)))
        .map_err(ApiError::bad_request)
}

/// Skip one failed step of a stopped setup or update, so that it goes on past it.
#[utoipa::path(post, path="/v1/hosts/{name}/setup/steps/{step}/skip", tag="hosts",
    params(("name"=String, Path), ("step"=String, Path, description="a failed `tool:`, `credential:` or `authentication:` step; not `tool:git`")),
    responses(
        (status=200, body=ariadne_api::hosts::SetupDto),
        (status=400, description="the step cannot be skipped, or it has not failed"),
        (status=404, description="no saved setup has the name, or it has no such step"),
        (status=409, description="the setup is pending or running"),
    ))]
pub(super) async fn skip_setup_step(
    State(s): State<AppState>,
    Path((name, step)): Path<(String, String)>,
) -> ApiResult<Json<ariadne_api::hosts::SetupDto>> {
    match s.hosts.skip_setup_step(&name, &step) {
        Ok(progress) => Ok(Json(progress)),
        Err(SkipError::Unknown(message)) => {
            Err(ApiError::new(StatusCode::NOT_FOUND, "not_found", message))
        }
        Err(SkipError::Refused(message)) => Err(ApiError::bad_request(message)),
        Err(SkipError::Running) => Err(ApiError::conflict(format!(
            "worker setup {name} is running; skip a step after it stops"
        ))),
        Err(SkipError::Save(error)) => Err(ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            error,
        )),
    }
}

/// Resolve a named host on this daemon, where its SSH forward is reachable.
#[utoipa::path(get, path="/v1/hosts/{name}/version", tag="hosts",
    params(("name" = String, Path, description = "Host name")),
    responses((status=200,body=ariadne_api::VersionResponse),(status=404),(status=503)))]
pub(super) async fn version(
    State(s): State<AppState>,
    Path(name): Path<String>,
) -> ApiResult<Json<ariadne_api::VersionResponse>> {
    let host = s
        .hosts
        .list()
        .into_iter()
        .find(|host| host.name == name)
        .ok_or_else(|| {
            ApiError::new(
                StatusCode::NOT_FOUND,
                "not_found",
                format!("unknown host {name}"),
            )
        })?;
    if name == "local" {
        return Ok(Json(super::version(State(s)).await.0));
    }
    let endpoint = host.endpoint.as_deref().ok_or_else(|| {
        ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "host_unavailable",
            format!("host {name} has no active connection"),
        )
    })?;
    s.hosts
        .client(&name, endpoint)
        .version()
        .await
        .map(Json)
        .map_err(|error| {
            ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "host_unavailable",
                error.human(),
            )
        })
}
