use crate::auth::COOKIE_NAMES;
use crate::response::json_error;
use crate::security::{
    create_session_response, refresh_token_user, revoke_refresh_token, validate_jwt_request,
};
use crate::server::{SharedState, build_session_cookie};
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
};
use axum_extra::{TypedHeader, extract::CookieJar};
use headers::{Authorization, authorization::Basic};
use nadeko_core::security;
use nadekodon_core::signals::AuthResponse;
use nadekodon_core::utils::logger;

#[utoipa::path(
    post,
    path = "/api/nadeko/auth/login",
    tags = ["nadeko.auth"],
    security(("BasicAuth" = [])),
    responses(
        (status = 200, description = "Login successful", body = AuthResponse),
        (status = 401, description = "Invalid credentials"),
        (status = 500, description = "Session could not be issued")
    )
)]
pub async fn handle_login(
    State(state): State<SharedState>,
    jar: CookieJar,
    headers: HeaderMap,
    TypedHeader(Authorization(auth)): TypedHeader<Authorization<Basic>>,
) -> impl IntoResponse {
    let mut authorized = false;

    if validate_jwt_request(&state, &jar, &headers).is_ok() {
        authorized = true;
    }

    if !authorized {
        let username = auth.username();
        let password = auth.password();
        let current_username = state.username.read().await;
        let current_hash = state.password.read().await;

        authorized = username == *current_username
            && security::validate_password(&current_hash, &password).unwrap_or(false);
    }

    // A still-valid refresh cookie keeps a browser session alive after the
    // short-lived access token expires.
    if !authorized && let Some(token) = jar.get(COOKIE_NAMES.refresh) {
        match refresh_token_user(&state, token.value()).await {
            Ok(Some(subject)) if subject == *state.username.read().await => {
                authorized = true;
            }
            Ok(_) => {}
            Err(e) => logger::warn(&format!("Refresh token lookup failed: {e}")),
        }
    }

    if !authorized {
        return json_error(StatusCode::UNAUTHORIZED, "Invalid credentials").into_response();
    }

    let username = state.username.read().await.clone();
    let api_key = state.api_key.read().await.clone();
    let session = match create_session_response(&state, &username).await {
        Ok(session) => session,
        Err(e) => {
            logger::error(&format!("Failed to issue a session: {e}"));
            return json_error(StatusCode::INTERNAL_SERVER_ERROR, "Server error").into_response();
        }
    };

    // Only invalidate the previous credential once its replacement exists, so
    // a failed session creation leaves the caller logged in.
    if let Some(existing) = jar.get(COOKIE_NAMES.refresh)
        && let Err(e) = revoke_refresh_token(&state, existing.value()).await
    {
        logger::warn(&format!("Failed revoking previous refresh token: {e}"));
    }

    let jar = build_session_cookie(jar, &session);

    (
        jar,
        axum::Json(AuthResponse {
            api_key,
            access_token: session.access_token.into_inner(),
            csrf_token: session.csrf_token.into_inner(),
            expires_in: session.expires_in,
            refresh_token: session.refresh_token.into_inner(),
            refresh_expires_in: session.refresh_expires_in,
        }),
    )
        .into_response()
}
