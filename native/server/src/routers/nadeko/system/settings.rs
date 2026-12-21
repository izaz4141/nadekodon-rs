use crate::utils::response::{json_error, json_ok};
use crate::utils::server::SharedState;
use axum::{Json, extract::State, http::StatusCode, response::IntoResponse};
use nadekodon_core::utils::{logger, zip_cache};
use serde::Serialize;
use serde_json::Value;
use utoipa::ToSchema;

#[derive(Serialize, ToSchema)]
pub struct SettingsResponse {
    #[serde(flatten)]
    pub settings: Value,
}

#[utoipa::path(
    get,
    path = "/api/nadeko/system/settings",
    tags = ["nadeko.system"],
    security(("ApiKeyAuth" = [])),
    responses(
        (status = 200, description = "Current settings", body = SettingsResponse)
    )
)]
pub async fn handle_get_settings(State(state): State<SharedState>) -> impl IntoResponse {
    let settings = state.context.client_config().await;
    Json(SettingsResponse { settings })
}

#[utoipa::path(
    post,
    path = "/api/nadeko/system/settings",
    tags = ["nadeko.system"],
    security(("ApiKeyAuth" = [])),
    request_body = Value,
    responses(
        (status = 200, description = "Settings updated successfully"),
        (status = 409, description = "Settings are read-only")
    )
)]
pub async fn handle_update_settings(
    State(state): State<SharedState>,
    Json(new_config): Json<Value>,
) -> impl IntoResponse {
    if !state.context.cfg().await.writable {
        return json_error(StatusCode::CONFLICT, "Settings are read-only").into_response();
    }
    if let Err(error) = zip_cache::validate(&new_config) {
        return json_error(StatusCode::BAD_REQUEST, error.to_string()).into_response();
    }

    if let Err(e) = state.context.update_config(&new_config).await {
        logger::error(&format!("Failed to save settings: {e:?}"));
        return json_error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to save settings")
            .into_response();
    }

    json_ok().into_response()
}
