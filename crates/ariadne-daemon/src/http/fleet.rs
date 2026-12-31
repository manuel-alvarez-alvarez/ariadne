//! The fleet states that source daemons push to this host (daemon-link, part
//! C).
use super::AppState;
use super::error::{ApiError, ApiResult, Json};
use ariadne_api::fleet::{FleetStateDto, FleetStatesResponse, ReceivedFleetStateDto};
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};

/// The fleet state of each source daemon that pushed one, sorted by its
/// daemon ID, with the time at which this host received it.
#[utoipa::path(get, path = "/v1/fleet", tag = "hosts",
    responses((status = 200, body = FleetStatesResponse)))]
pub(super) async fn list(State(state): State<AppState>) -> Json<FleetStatesResponse> {
    Json(state.fleet.list())
}

/// Keep the fleet state of a source daemon where its revision is higher than
/// the one kept. A lower or equal revision changes nothing and answers the
/// state kept. A request with a session header is refused: no agent writes a
/// fleet state.
#[utoipa::path(put, path = "/v1/fleet", tag = "hosts",
    request_body = FleetStateDto,
    responses(
        (status = 200, body = ReceivedFleetStateDto),
        (status = 400),
        (status = 403, description = "the request carries a session header"),
    ))]
pub(super) async fn put(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(pushed): Json<FleetStateDto>,
) -> ApiResult<Json<ReceivedFleetStateDto>> {
    if headers.contains_key(ariadne_api::SESSION_HEADER) {
        return Err(ApiError::forbidden(
            "an agent session cannot write the fleet state",
        ));
    }
    if pushed.source.daemon_id.trim().is_empty() {
        return Err(ApiError::bad_request("name the source daemon"));
    }
    let (kept, changed) = state.fleet.put(pushed).map_err(|error| {
        ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            format!("cannot keep the fleet state: {error}"),
        )
    })?;
    if changed {
        state.events.fleet_updated(kept.state.clone());
    }
    Ok(Json(kept))
}
