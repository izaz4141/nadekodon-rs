use crate::response::{json_error, json_ok};
use crate::server::{SharedState, nadeko_home};
use axum::{Json, extract::State, http::StatusCode, response::IntoResponse};
use nadeko_core::config::{path_is_device, path_is_secret, prune_empty, strip_paths};
use nadekodon_core::app_context::SaveOutcome;
use nadekodon_core::utils::config::{SERVER_MANAGED_KEYS, is_writable_setting};
use nadekodon_core::utils::types::DMSettings;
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
    let config = state.context.cfg().await;
    let settings = strip_paths(&config.value, |path| {
        path_is_secret(path) || path_is_device(path) || SERVER_MANAGED_KEYS.contains(&path)
    });
    Json(prune_empty(settings))
}

#[utoipa::path(
    post,
    path = "/api/nadeko/system/settings",
    tags = ["nadeko.system"],
    security(("ApiKeyAuth" = [])),
    request_body = Value,
    responses(
        (status = 200, description = "Settings updated successfully")
    )
)]
pub async fn handle_update_settings(
    State(state): State<SharedState>,
    Json(new_config): Json<Value>,
) -> impl IntoResponse {
    if let Err(error) = zip_cache::validate(&new_config) {
        return json_error(StatusCode::BAD_REQUEST, error.to_string()).into_response();
    }

    match state
        .context
        .update_config(|cfg| {
            if let Value::Object(incoming) = &new_config {
                for (key, value) in incoming {
                    if !value.is_null() && is_writable_setting(key) {
                        cfg[key] = value.clone();
                    }
                }
            }
            Ok(())
        })
        .await
    {
        Ok(SaveOutcome::Saved) => {}
        Ok(SaveOutcome::SkippedReadOnly) => {
            return json_error(StatusCode::CONFLICT, "Settings are read-only").into_response();
        }
        Err(e) => {
            logger::error(&format!("Failed to save settings: {:?}", e));
            return json_error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to save settings")
                .into_response();
        }
    }

    let cfg = state.context.cfg().await.value.clone();
    let dm_settings = DMSettings {
        speed_limit: cfg["speed_limit"].as_u64().unwrap_or(0),
        concurrency_limit: cfg["concurrency_limit"].as_u64().unwrap_or(3) as u8,
        download_threads: cfg["download_threads"].as_u64().unwrap_or(4) as u8,
        download_timeout: cfg["download_timeout"].as_u64().unwrap_or(300),
        download_retries: cfg["download_retries"].as_u64().unwrap_or(3) as u8,
        seeding_ratio: cfg["seeding_ratio"].as_f64().unwrap_or(0.0) as f32,
        seeding_time: cfg["seeding_time"].as_u64().unwrap_or(0),
        download_dir: format!("{}/downloads", nadeko_home()),
        stalled_time: cfg["stalled_time"].as_u64().unwrap_or(30),
    };
    if let Err(e) = state.context.dm().await.update_settings(dm_settings).await {
        nadekodon_core::utils::logger::error(&format!("Error in updating DMSettings: {:?}", e));
    }

    json_ok().into_response()
}
