//! The AI permission settings behind the `ai` permission mode
//! (the-ai-permission-mode).
//!
//! Three endpoints over one settings row: read it, write it, or test a
//! request. The model runs on an AI gateway (ai-gateways), so turning it on
//! asks that gateway whether it lists the model, and starts nothing.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;

use ariadne_api::error::ErrorBody;
use ariadne_api::permissions::{
    AiPermissionsStatusDto, LearnedPermissionDto, LearnedPermissionQuery,
    LearnedPermissionsResponse, RecordLearnedPermissionRequest, TestAiPermissionRequest,
    TestAiPermissionResponse, UpdateAiPermissionsRequest, UpdateLearnedPermissionRequest,
};
use ariadne_store::{AiPermissionSettingsUpdate, NewLearnedPermission, StoreError};

use super::AppState;
use super::convert::learned_permission_dto;
use super::error::{ApiError, ApiResult, Json};

#[utoipa::path(get, path = "/v1/permissions/learned", tag = "permissions", params(LearnedPermissionQuery), responses((status = 200, body = LearnedPermissionsResponse)))]
pub(super) async fn list_learned(
    State(state): State<AppState>,
    Query(query): Query<LearnedPermissionQuery>,
) -> ApiResult<Json<LearnedPermissionsResponse>> {
    let items = state
        .store
        .list_learned_permissions(query.repository.as_deref())
        .await?
        .into_iter()
        .map(learned_permission_dto)
        .collect();
    Ok(Json(LearnedPermissionsResponse { items }))
}

#[utoipa::path(get, path = "/v1/permissions/learned/{id}", tag = "permissions", params(("id" = String, Path)), responses((status = 200, body = LearnedPermissionDto), (status = 404)))]
pub(super) async fn get_learned(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Json<LearnedPermissionDto>> {
    state
        .store
        .get_learned_permission(&id)
        .await
        .map(learned_permission_dto)
        .map(Json)
        .map_err(learned_error)
}

#[utoipa::path(delete, path = "/v1/permissions/learned/{id}", tag = "permissions", params(("id" = String, Path)), responses((status = 204), (status = 404)))]
pub(super) async fn delete_learned(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    state
        .store
        .delete_learned_permission(&id)
        .await
        .map_err(learned_error)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Write one learned row whole: what another daemon pushes when it syncs
/// this one (hosts). A row with the same repository, tool name, level and key
/// keeps its id and `created_at`.
#[utoipa::path(post, path = "/v1/permissions/learned", tag = "permissions",
    request_body = RecordLearnedPermissionRequest,
    responses((status = 200, body = LearnedPermissionDto), (status = 404), (status = 422)))]
pub(super) async fn record_learned(
    State(state): State<AppState>,
    Json(req): Json<RecordLearnedPermissionRequest>,
) -> ApiResult<Json<LearnedPermissionDto>> {
    state.store.get_repository(&req.repository_id).await?;
    let row = state
        .store
        .record_learned_permission(NewLearnedPermission {
            repository_id: req.repository_id,
            tool_name: req.tool_name,
            key: req.key,
            level: req.level.as_str().to_string(),
            family: req.family,
            risk_tags: req.risk_tags,
            scope: req.scope.as_str().to_string(),
            tool_call: req.tool_call,
            options: req.options,
            selected_option: req.selected_option,
            target: req.target.as_str().to_string(),
            output: req.output,
        })
        .await?;
    Ok(Json(learned_permission_dto(row)))
}

/// Widen or narrow a learned row: the only write a person makes on one.
#[utoipa::path(put, path = "/v1/permissions/learned/{id}", tag = "permissions",
    params(("id" = String, Path)),
    request_body = UpdateLearnedPermissionRequest,
    responses((status = 200, body = LearnedPermissionDto), (status = 404), (status = 422)))]
pub(super) async fn update_learned(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<UpdateLearnedPermissionRequest>,
) -> ApiResult<Json<LearnedPermissionDto>> {
    state
        .store
        .update_learned_permission_scope(&id, req.scope.as_str())
        .await
        .map(learned_permission_dto)
        .map(Json)
        .map_err(learned_error)
}

fn learned_error(error: StoreError) -> ApiError {
    match error {
        StoreError::NotFound { .. } => ApiError::new(
            StatusCode::NOT_FOUND,
            "learned_permission_not_found",
            error.to_string(),
        ),
        other => other.into(),
    }
}

/// The AI permission settings, and whether the gateway lists the model now.
#[utoipa::path(get, path = "/v1/permissions/ai", tag = "permissions",
    responses((status = 200, body = AiPermissionsStatusDto)))]
pub(super) async fn get(State(state): State<AppState>) -> ApiResult<Json<AiPermissionsStatusDto>> {
    Ok(Json(state.ai_permissions.status().await?))
}

/// Change the AI permission settings. An absent field stays as it was, and a
/// `null` gateway or model is cleared.
///
/// `enabled: true` is refused, and writes nothing, unless the gateway lists
/// the model as a decision model now.
#[utoipa::path(put, path = "/v1/permissions/ai", tag = "permissions",
    request_body = UpdateAiPermissionsRequest,
    responses(
        (status = 200, body = AiPermissionsStatusDto),
        (status = 422, body = ErrorBody, description = "invalid thresholds, or a model that cannot be turned on; the message says why")
    ))]
pub(super) async fn update(
    State(state): State<AppState>,
    Json(req): Json<UpdateAiPermissionsRequest>,
) -> ApiResult<Json<AiPermissionsStatusDto>> {
    for (name, threshold) in [
        ("allow threshold", req.allow_threshold),
        ("deny threshold", req.deny_threshold),
    ] {
        if let Some(threshold) = threshold
            && !(0.0..=1.0).contains(&threshold)
        {
            return Err(invalid(format!(
                "{name} must be between 0 and 1, not {threshold}"
            )));
        }
    }

    let _change = state.ai_permissions.change().await;
    let before = state.store.ai_permission_settings().await?;
    let allow_threshold = req.allow_threshold.unwrap_or(before.allow_threshold);
    let deny_threshold = req.deny_threshold.unwrap_or(before.deny_threshold);
    if allow_threshold >= deny_threshold {
        return Err(invalid(format!(
            "allow threshold must be less than deny threshold, not {allow_threshold} and {deny_threshold}"
        )));
    }

    let gateway = req.gateway.clone().unwrap_or(before.gateway);
    let model = req.model.clone().unwrap_or(before.model);
    let in_use = state
        .ai_permissions
        .in_use(gateway.as_deref(), model.as_deref())
        .await?;
    let unavailable = match req.enabled.unwrap_or(before.enabled) {
        true => {
            state
                .ai_permissions
                .unavailable(in_use.as_ref(), gateway.as_deref(), model.as_deref())
                .await?
        }
        false => None,
    };
    if req.enabled == Some(true)
        && let Some(reason) = unavailable
    {
        return Err(invalid(format!(
            "the AI permission model cannot be turned on: {reason}"
        )));
    }

    let row = state
        .store
        .update_ai_permission_settings(AiPermissionSettingsUpdate {
            enabled: req.enabled,
            allow_threshold: req.allow_threshold,
            deny_threshold: req.deny_threshold,
            gateway: req.gateway,
            model: req.model,
        })
        .await?;
    Ok(Json(state.ai_permissions.announce(
        row,
        in_use,
        unavailable,
    )))
}

/// Score one request with the AI permission model without selecting an option
/// or changing any permission state.
#[utoipa::path(post, path = "/v1/permissions/ai/test", tag = "permissions",
    request_body = TestAiPermissionRequest,
    responses(
        (status = 200, body = TestAiPermissionResponse),
        (status = 409, description = "the AI permission model is off"),
        (status = 422, description = "the tool is empty")
    ))]
pub(super) async fn test(
    State(state): State<AppState>,
    Json(req): Json<TestAiPermissionRequest>,
) -> ApiResult<Json<TestAiPermissionResponse>> {
    if req.tool.is_empty() {
        return Err(invalid("tool must not be empty".to_string()));
    }
    let settings = state.store.ai_permission_settings().await?;
    if !settings.enabled {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "ai_disabled",
            "the AI permission model is off; turn it on before testing a request",
        ));
    }
    let tool = req.tool.clone();
    let workspace = req.workspace.clone();
    let (tool_call, options) = crate::ai_permissions::decide::test_call(
        req.tool,
        req.kind,
        req.input,
        req.locations.as_deref().unwrap_or_default(),
        req.options.as_deref().unwrap_or_default(),
    );
    let prepared =
        crate::ai_permissions::decide::prepare(&tool_call, &options, workspace.as_deref());
    let decision = match state.ai_permissions.live().await {
        Some(live) => {
            crate::ai_permissions::decide::decide(
                &live,
                &prepared,
                state.ai_permissions.decision_timeout(),
            )
            .await
        }
        None => prepared.unanswered("unavailable"),
    };
    let label = match &decision {
        crate::ai_permissions::decide::Decision::Allow { .. } => Some("allow".into()),
        crate::ai_permissions::decide::Decision::Ask { .. } => Some("ask".into()),
        crate::ai_permissions::decide::Decision::Deny { .. } => Some("deny".into()),
        crate::ai_permissions::decide::Decision::Unanswered { .. } => None,
    };
    let score = decision.score();
    let derived = decision.derived();
    let response = TestAiPermissionResponse {
        label,
        danger: score.map(|score| score.danger),
        allow_threshold: score.map_or(settings.allow_threshold, |score| score.allow_threshold),
        deny_threshold: score.map_or(settings.deny_threshold, |score| score.deny_threshold),
        ai_error: match &decision {
            crate::ai_permissions::decide::Decision::Unanswered { reason, .. } => {
                Some((*reason).into())
            }
            _ => None,
        },
        operation: derived.operation.map(str::to_string),
        risk_tags: Some(derived.risk_tags.iter().map(ToString::to_string).collect()),
        cap: decision.cap().map(str::to_string),
        probabilities: score.map(|score| score.probabilities.clone()),
    };
    tracing::info!(tool, label = ?response.label, danger = ?response.danger, ai_error = ?response.ai_error, "AI permission test");
    Ok(Json(response))
}

/// Refuse a repository set to `ai` while the AI permission model is off.
///
/// The mode would answer nothing: `ai` asks the model, and a disabled model
/// is not asked. It is refused where it is set rather than
/// at the first permission request, which is an hour into an agent's work.
pub(super) async fn ai_needs_the_model(state: &AppState) -> Result<(), ApiError> {
    if state.store.ai_permission_settings().await?.enabled {
        return Ok(());
    }
    Err(ApiError::new(
        StatusCode::CONFLICT,
        "ai_disabled",
        "the `ai` permission mode needs the AI permission model; turn it on with \
         `ariadne permissions ai enable` first",
    ))
}

/// A refusal of what the body says, as against what the daemon is in: the
/// same code and status every DTO-level refusal carries.
fn invalid(message: String) -> ApiError {
    ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, "invalid_request", message)
}
