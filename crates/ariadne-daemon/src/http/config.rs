//! Worker configuration transfer and status (hosts).
use super::{
    AppState,
    error::{ApiError, ApiResult, Json},
};
use ariadne_api::hosts::{ConfigSyncDto, MaintenanceDto, PortableConfigDto, SyncDigestDto};
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};

#[utoipa::path(get, path="/v1/config/sync", tag="hosts", responses((status=200,body=ConfigSyncDto)))]
pub(super) async fn status(State(s): State<AppState>) -> ApiResult<Json<ConfigSyncDto>> {
    let cfg = &s.launcher.cfg;
    cfg.portable
        .status(cfg, &s.store)
        .await
        .map(Json)
        .map_err(|e| ApiError::bad_request(e.to_string()))
}

/// What this daemon holds of each setting a source syncs to it (daemon-link,
/// "Digest route"). The `ETag` is the digest of the whole, and an equal
/// `If-None-Match` gets `304`.
#[utoipa::path(get, path="/v1/sync/digest", tag="hosts",
    responses((status=200,body=SyncDigestDto),(status=304)))]
pub(super) async fn digest(State(s): State<AppState>, headers: HeaderMap) -> ApiResult<Response> {
    let answer = crate::sync_digest::host_digest(&s.launcher.cfg, &s.store)
        .await
        .map_err(ApiError::bad_request)?;
    s.agent_registry.source_came();
    let tag = format!("\"{}\"", answer.digest);
    let held = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| {
            value.split(',').any(|candidate| {
                candidate.trim().trim_start_matches("W/").trim_matches('"') == answer.digest
            })
        });
    let etag = HeaderValue::from_str(&tag).expect("a hex digest is a header value");
    if held {
        return Ok((StatusCode::NOT_MODIFIED, [(header::ETAG, etag)]).into_response());
    }
    Ok(([(header::ETAG, etag)], Json(answer)).into_response())
}

#[utoipa::path(put, path="/v1/config/sync", tag="hosts", request_body=PortableConfigDto,
    responses((status=200,body=ConfigSyncDto),(status=400)))]
pub(super) async fn apply(
    State(s): State<AppState>,
    Json(request): Json<PortableConfigDto>,
) -> ApiResult<Json<ConfigSyncDto>> {
    let cfg = &s.launcher.cfg;
    cfg.portable
        .apply(cfg, &s.store, request)
        .await
        .map(Json)
        .map_err(|e| ApiError::bad_request(e.to_string()))
}

#[derive(serde::Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct MaintenanceRequest {
    active: bool,
}

#[utoipa::path(get, path="/v1/maintenance", tag="hosts", responses((status=200,body=MaintenanceDto)))]
pub(super) async fn maintenance_status(
    State(s): State<AppState>,
) -> ApiResult<Json<MaintenanceDto>> {
    let runtime = &s.launcher.cfg.portable;
    let ready = runtime
        .restart_ready(&s.store, &s.launcher.acp)
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    Ok(Json(MaintenanceDto {
        active: runtime.explicit_maintenance(),
        ready,
    }))
}

#[utoipa::path(post, path="/v1/maintenance", tag="hosts", request_body=MaintenanceRequest,
    responses((status=200,body=MaintenanceDto)))]
pub(super) async fn maintenance(
    State(s): State<AppState>,
    Json(request): Json<MaintenanceRequest>,
) -> ApiResult<Json<MaintenanceDto>> {
    s.launcher
        .cfg
        .portable
        .hold(&s.launcher.cfg, &s.store, &s.launcher.acp, request.active)
        .await
        .map(|ready| {
            Json(MaintenanceDto {
                active: request.active,
                ready,
            })
        })
        .map_err(|e| ApiError::bad_request(e.to_string()))
}
