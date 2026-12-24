use crate::utils::response::json_error;
use crate::utils::security::{create_session_response, revoke_refresh_token};
use crate::utils::server::{COOKIE_NAMES, SharedState, build_session_cookie};
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum_extra::extract::CookieJar;
use nadeko_core::config::normalize_secret;
use nadeko_core::redacted::Redacted;
use nadekodon_core::signals::AuthResponse;
use nadekodon_core::utils::{config as core_config, logger};
use serde::Serialize;
use serde_json::json;
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Serialize, ToSchema)]
pub struct ApiKeyResponse {
    #[schema(value_type = String)]
    pub api_key: Redacted<String>,
}

#[utoipa::path(
    get,
    path = "/api/nadeko/auth/api-key",
    tags = ["nadeko.auth"],
    security(("ApiKeyAuth" = [])),
    responses(
        (status = 200, description = "Current API key", body = ApiKeyResponse),
        (status = 404, description = "API key is unavailable")
    )
)]
pub async fn handle_get_api_key(State(state): State<SharedState>) -> impl IntoResponse {
    let cfg = state.context.cfg().await;
    let key = cfg
        .value
        .get("server_api_key")
        .and_then(|value| value.as_str())
        .map(normalize_secret)
        .filter(|key| !key.is_empty() && !core_config::is_unusable_api_key(key))
        .map(str::to_string);
    drop(cfg);
    match key {
        Some(key) => Json(ApiKeyResponse {
            api_key: key.into(),
        })
        .into_response(),
        None => json_error(StatusCode::NOT_FOUND, "API key is unavailable").into_response(),
    }
}

#[utoipa::path(
    get,
    path = "/api/nadeko/auth/generate-api",
    tags = ["nadeko.auth"],
    security(("ApiKeyAuth" = [])),
    responses(
        (status = 200, description = "API key generated successfully", body = AuthResponse),
        (status = 409, description = "Settings are read-only")
    )
)]
pub async fn handle_generate_api(
    State(state): State<SharedState>,
    jar: CookieJar,
) -> impl IntoResponse {
    if !state.context.cfg().await.writable {
        return json_error(StatusCode::CONFLICT, "Settings are read-only").into_response();
    }

    let key = Uuid::new_v4().to_string();
    if let Err(e) = state
        .context
        .update_config(&json!({ "server_api_key": key }))
        .await
    {
        logger::error(&format!("Failed to persist the new API key: {e:?}"));
        return json_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to persist the new API key",
        )
        .into_response();
    }

    let username = state
        .context
        .cfg()
        .await
        .value
        .get("username")
        .and_then(|value| value.as_str())
        .unwrap_or("admin")
        .to_string();

    let session = match create_session_response(&state, &username).await {
        Ok(session) => session,
        Err(e) => {
            logger::error(&format!("Failed to issue a session: {e}"));
            return json_error(StatusCode::INTERNAL_SERVER_ERROR, "Server error").into_response();
        }
    };
    if let Some(existing) = jar.get(COOKIE_NAMES.refresh)
        && let Err(e) = revoke_refresh_token(&state, existing.value()).await
    {
        logger::warn(&format!("Failed revoking previous refresh token: {e}"));
    }
    let jar = build_session_cookie(jar, &session);

    let json_response = AuthResponse {
        access_token: session.access_token,
        csrf_token: session.csrf_token,
        expires_in: session.expires_in,
        refresh_token: session.refresh_token,
        refresh_expires_in: session.refresh_expires_in,
    };
    (jar, Json(json_response)).into_response()
}

#[cfg(test)]
mod tests {
    use super::ApiKeyResponse;
    use nadeko_core::redacted::Redacted;

    #[test]
    fn api_key_response_debug_redacts_key() {
        let response = ApiKeyResponse {
            api_key: Redacted::new("api-s3cret".to_string()),
        };
        let debug = format!("{response:?}");

        assert!(!debug.contains("api-s3cret"));
        assert!(debug.contains("Redacted(<redacted>)"));
    }

    #[test]
    fn api_key_response_serialises_key_as_string() {
        let response = ApiKeyResponse {
            api_key: Redacted::new("api-s3cret".to_string()),
        };
        let json = serde_json::to_value(response).ok();

        assert!(matches!(
            json,
            Some(value) if value.get("api_key").and_then(|v| v.as_str()) == Some("api-s3cret")
        ));
    }
}
