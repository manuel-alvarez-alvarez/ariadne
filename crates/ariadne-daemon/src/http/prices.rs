//! The read of the model prices (model-prices).

use axum::extract::State;

use ariadne_api::prices::PriceTableDto;

use super::AppState;
use super::error::Json;

/// The price of each model, in USD for each million tokens.
#[utoipa::path(get, path = "/v1/prices", tag = "models",
    responses((status = 200, body = PriceTableDto)))]
pub(super) async fn price_table(State(state): State<AppState>) -> Json<PriceTableDto> {
    Json(state.prices.table())
}
