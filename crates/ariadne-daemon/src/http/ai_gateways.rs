//! AI gateway endpoints (ai-gateways).
use super::AppState;
use super::error::{ApiError, ApiResult, Json};
use ariadne_api::ai_gateways::{
    AiGatewayDto, AiGatewayModelDto, AiGatewayModelsResponse, CreateAiGatewayRequest,
    DecisionModelDto, SetCodingModelsRequest, UpdateAiGatewayRequest,
};
use ariadne_api::error::ErrorBody;
use ariadne_store::{StoreError, StoredAiGateway};
use axum::extract::{Path, State};
use axum::http::{HeaderValue, StatusCode};
use url::Url;

fn dto(row: StoredAiGateway) -> AiGatewayDto {
    AiGatewayDto {
        name: row.name,
        base_url: row.base_url,
        api_key_set: row.api_key.is_some(),
        coding_models: row.coding_models,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }
}

fn gateway_error(error: StoreError) -> ApiError {
    match error {
        StoreError::NotFound { .. } => ApiError::new(
            StatusCode::NOT_FOUND,
            "unknown_ai_gateway",
            error.to_string(),
        ),
        other => other.into(),
    }
}

/// Check the fields of gateway `name`, and answer the base URL as stored.
fn validate(name: &str, base_url: &str, api_key: Option<&str>) -> ApiResult<String> {
    let bad = |field: &str, why: &str| {
        ApiError::bad_request(format!("ai_gateways.{name}.{field}: {why}"))
    };
    if !crate::config::is_host_name(name) {
        return Err(bad(
            "name",
            "a gateway name has only letters, digits, - and _, and is not local or all",
        ));
    }
    if api_key.is_some_and(|key| HeaderValue::from_str(key).is_err()) {
        return Err(bad("api_key", "a key has only visible ASCII characters"));
    }
    let url = Url::parse(base_url)
        .ok()
        .filter(|url| {
            matches!(url.scheme(), "http" | "https")
                && url.query().is_none()
                && url.fragment().is_none()
                && url.username().is_empty()
                && url.password().is_none()
        })
        .ok_or_else(|| {
            bad(
                "base_url",
                "must be an http or https URL with no user, query or fragment",
            )
        })?;
    Ok(url.as_str().trim_end_matches('/').to_owned())
}

#[utoipa::path(get, path = "/v1/ai-gateways", tag = "ai-gateways",
    responses((status = 200, body = [AiGatewayDto])))]
pub(super) async fn list(State(s): State<AppState>) -> ApiResult<Json<Vec<AiGatewayDto>>> {
    let rows = s.store.list_ai_gateways().await?;
    Ok(Json(rows.into_iter().map(dto).collect()))
}

#[utoipa::path(post, path = "/v1/ai-gateways", tag = "ai-gateways",
    request_body = CreateAiGatewayRequest,
    responses(
        (status = 201, body = AiGatewayDto),
        (status = 400, body = ErrorBody, description = "a bad field; the message names it"),
        (status = 409, body = ErrorBody, description = "the name exists"),
    ))]
pub(super) async fn create(
    State(s): State<AppState>,
    Json(body): Json<CreateAiGatewayRequest>,
) -> ApiResult<(StatusCode, Json<AiGatewayDto>)> {
    let base_url = validate(&body.name, &body.base_url, body.api_key.as_deref())?;
    let row = s
        .store
        .create_ai_gateway(&body.name, &base_url, body.api_key.as_deref())
        .await?;
    let gateway = dto(row);
    s.events.ai_gateway_updated(gateway.clone());
    Ok((StatusCode::CREATED, Json(gateway)))
}

#[utoipa::path(get, path = "/v1/ai-gateways/{name}", tag = "ai-gateways",
    params(("name" = String, Path)),
    responses(
        (status = 200, body = AiGatewayDto),
        (status = 404, body = ErrorBody, description = "no gateway has the name"),
    ))]
pub(super) async fn get(
    State(s): State<AppState>,
    Path(name): Path<String>,
) -> ApiResult<Json<AiGatewayDto>> {
    let row = s.store.get_ai_gateway(&name).await.map_err(gateway_error)?;
    Ok(Json(dto(row)))
}

/// Write the address and the key of a gateway, and add it where no gateway has
/// the name. An absent `api_key` keeps the stored key, and an empty one clears
/// it. The coding models stay.
#[utoipa::path(put, path = "/v1/ai-gateways/{name}", tag = "ai-gateways",
    params(("name" = String, Path)),
    request_body = UpdateAiGatewayRequest,
    responses(
        (status = 200, body = AiGatewayDto),
        (status = 400, body = ErrorBody, description = "a bad field; the message names it"),
    ))]
pub(super) async fn update(
    State(s): State<AppState>,
    Path(name): Path<String>,
    Json(body): Json<UpdateAiGatewayRequest>,
) -> ApiResult<Json<AiGatewayDto>> {
    let base_url = validate(&name, &body.base_url, body.api_key.as_deref())?;
    let row = s
        .store
        .update_ai_gateway(&name, &base_url, body.api_key.as_deref())
        .await?;
    let gateway = dto(row);
    s.events.ai_gateway_updated(gateway.clone());
    Ok(Json(gateway))
}

#[utoipa::path(delete, path = "/v1/ai-gateways/{name}", tag = "ai-gateways",
    params(("name" = String, Path)),
    responses(
        (status = 204),
        (status = 404, body = ErrorBody, description = "no gateway has the name"),
    ))]
pub(super) async fn delete(
    State(s): State<AppState>,
    Path(name): Path<String>,
) -> ApiResult<StatusCode> {
    let row = s
        .store
        .delete_ai_gateway(&name)
        .await
        .map_err(gateway_error)?;
    s.agent_registry.read_gateway(&name).await;
    s.events.ai_gateway_deleted(dto(row));
    Ok(StatusCode::NO_CONTENT)
}

/// Replace the coding models of a gateway: the models that a coding agent can
/// run on. The gateway must list each model that is new to the list as a chat
/// model. A list that takes models away reads no gateway.
#[utoipa::path(put, path = "/v1/ai-gateways/{name}/coding-models", tag = "ai-gateways",
    params(("name" = String, Path)),
    request_body = SetCodingModelsRequest,
    responses(
        (status = 200, body = AiGatewayDto),
        (status = 400, body = ErrorBody, description = "a model is not a chat model of the gateway; the message names it"),
        (status = 404, body = ErrorBody, description = "no gateway has the name"),
        (status = 502, body = ErrorBody, description = "the gateway did not answer or refused; the message says why"),
    ))]
pub(super) async fn set_coding_models(
    State(s): State<AppState>,
    Path(name): Path<String>,
    Json(body): Json<SetCodingModelsRequest>,
) -> ApiResult<Json<AiGatewayDto>> {
    let gateway = s.store.get_ai_gateway(&name).await.map_err(gateway_error)?;
    let mut models: Vec<String> = Vec::new();
    for model in body.models {
        if !models.contains(&model) {
            models.push(model);
        }
    }
    let added: Vec<&String> = models
        .iter()
        .filter(|model| !gateway.coding_models.contains(model))
        .collect();
    let adds = !added.is_empty();
    let mut listed = None;
    if !body.synced && adds {
        let listed = listed.insert(listed_models(&s, &gateway).await?);
        for model in added {
            if !listed
                .iter()
                .any(|entry| entry.id == *model && crate::ai_gateways::is_chat(entry))
            {
                return Err(ApiError::bad_request(format!(
                    "{model} is not a chat model of AI gateway {name}"
                )));
            }
        }
    }
    let row = s
        .store
        .set_ai_gateway_coding_models(&name, &models)
        .await
        .map_err(gateway_error)?;
    if body.synced && adds {
        // The source does not wait for a gateway that this host cannot reach.
        let registry = s.agent_registry.clone();
        tokio::spawn(async move { registry.read_gateway(&name).await });
    } else {
        s.agent_registry
            .select_coding_models(&row, listed.as_deref())
            .await;
    }
    let gateway = dto(row);
    s.events.ai_gateway_updated(gateway.clone());
    Ok(Json(gateway))
}

/// The models the gateway lists now, read from the gateway itself.
#[utoipa::path(get, path = "/v1/ai-gateways/{name}/models", tag = "ai-gateways",
    params(("name" = String, Path)),
    responses(
        (status = 200, body = AiGatewayModelsResponse),
        (status = 404, body = ErrorBody, description = "no gateway has the name"),
        (status = 502, body = ErrorBody, description = "the gateway did not answer or refused; the message says why"),
    ))]
pub(super) async fn models(
    State(s): State<AppState>,
    Path(name): Path<String>,
) -> ApiResult<Json<AiGatewayModelsResponse>> {
    let gateway = s.store.get_ai_gateway(&name).await.map_err(gateway_error)?;
    let items = listed_models(&s, &gateway).await?;
    Ok(Json(AiGatewayModelsResponse { items }))
}

async fn listed_models(
    s: &AppState,
    gateway: &StoredAiGateway,
) -> ApiResult<Vec<AiGatewayModelDto>> {
    crate::ai_gateways::models(gateway, s.hosts.timeouts().ai_gateway_models)
        .await
        .map_err(|error| {
            ApiError::new(
                StatusCode::BAD_GATEWAY,
                "ai_gateway_unreachable",
                format!("AI gateway {}: {error}", gateway.name),
            )
        })
}

#[utoipa::path(get, path = "/v1/decision-model", tag = "ai-gateways",
    responses((status = 200, body = DecisionModelDto)))]
pub(super) async fn default_model(State(s): State<AppState>) -> ApiResult<Json<DecisionModelDto>> {
    Ok(Json(s.store.default_decision_model().await?.into()))
}

#[utoipa::path(put, path = "/v1/decision-model", tag = "ai-gateways",
    request_body = DecisionModelDto,
    responses(
        (status = 200, body = DecisionModelDto),
        (status = 400, body = ErrorBody, description = "the gateway or decision model is invalid"),
        (status = 422, body = ErrorBody, description = "the request fields are missing or malformed"),
        (status = 502, body = ErrorBody, description = "the gateway could not list its models"),
    ))]
pub(super) async fn set_default_model(
    State(s): State<AppState>,
    Json(body): Json<DecisionModelDto>,
) -> ApiResult<Json<DecisionModelDto>> {
    let pair = match (body.gateway.as_deref(), body.model.as_deref()) {
        (None, None) => None,
        (Some(name), Some(model)) => {
            let gateway = s
                .store
                .get_ai_gateway(name)
                .await
                .map_err(|error| match error {
                    StoreError::NotFound { .. } => ApiError::bad_request(error.to_string()),
                    other => other.into(),
                })?;
            let models = listed_models(&s, &gateway).await?;
            if !models
                .iter()
                .any(|entry| entry.decision && entry.id == model)
            {
                return Err(ApiError::bad_request(format!(
                    "{model} is not a decision model of AI gateway {name}"
                )));
            }
            Some((name, model))
        }
        _ => {
            return Err(ApiError::bad_request(
                "gateway and model must both be set or both be null",
            ));
        }
    };
    // One turn with the settings changes, which check the default
    // (the-ai-permission-mode).
    let _change = s.ai_permissions.change().await;
    s.store.set_default_decision_model(pair).await?;
    s.events.decision_model_updated(body.clone());
    // The AI permission mode can use the default (the-ai-permission-mode).
    s.ai_permissions.default_changed().await?;
    Ok(Json(body))
}
