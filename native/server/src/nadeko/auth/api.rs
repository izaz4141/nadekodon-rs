use crate::auth::COOKIE_NAMES;
use crate::response::json_error;
use crate::security::{create_session_response, revoke_refresh_token};
use crate::server::{SharedState, build_session_cookie, normalize_secret};
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum_extra::extract::CookieJar;
use nadekodon_core::app_context::SaveOutcome;
use nadekodon_core::signals::AuthResponse;
use nadekodon_core::utils::logger;
use serde_json::json;
use uuid::Uuid;

#[utoipa::path(
    get,
    path = "/api/nadeko/auth/generate-api",
    tags = ["nadeko.auth"],
    security(("ApiKeyAuth" = [])),
    responses(
        (status = 200, description = "API key generated successfully", body = AuthResponse)
    )
)]
pub async fn handle_generate_api(
    State(state): State<SharedState>,
    jar: CookieJar,
) -> impl IntoResponse {
    let key = Uuid::new_v4().to_string();
    let encrypted_key = state
        .context
        .master_key_bytes()
        .and_then(|bytes| bytes.encrypt(&key))
        .unwrap_or_else(|_| key.clone());
    {
        let mut cfg = state.context.cfg().await.value.clone();
        cfg["server_api_key"] = json!(encrypted_key);
        match state.context.save_config(&cfg).await {
            Ok(SaveOutcome::Saved) => {}
            Ok(SaveOutcome::SkippedReadOnly) => {
                return json_error(StatusCode::CONFLICT, "Settings are read-only").into_response();
            }
            Err(e) => {
                logger::error(&format!("Failed to persist the new API key: {:?}", e));
            }
        }
    }
    *state.api_key.write().await = normalize_secret(&key).to_string();

    let username = state.username.read().await.clone();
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
        api_key: state.api_key.read().await.clone(),
        access_token: session.access_token.into_inner(),
        csrf_token: session.csrf_token.into_inner(),
        expires_in: session.expires_in,
        refresh_token: session.refresh_token.into_inner(),
        refresh_expires_in: session.refresh_expires_in,
    };
    (jar, Json(json_response)).into_response()
}
