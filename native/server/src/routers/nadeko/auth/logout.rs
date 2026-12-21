use crate::utils::security::revoke_refresh_token;
use crate::utils::server::COOKIE_NAMES;
use crate::utils::server::{SharedState, clear_session_cookie};
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
};
use axum_extra::extract::CookieJar;
use nadekodon_core::utils::logger;

#[utoipa::path(
    post,
    path = "/api/nadeko/auth/logout",
    tags = ["nadeko.auth"],
    responses(
        (status = 200, description = "Logged out, refresh token revoked, cookies cleared"),
        (status = 500, description = "Refresh token could not be revoked")
    )
)]
pub async fn handle_logout(
    State(state): State<SharedState>,
    jar: CookieJar,
    headers: HeaderMap,
) -> impl IntoResponse {
    let token = headers
        .get("x-refresh-token")
        .and_then(|value| value.to_str().ok())
        .map(String::from)
        .or_else(|| {
            jar.get(COOKIE_NAMES.refresh)
                .map(|cookie| cookie.value().to_string())
        });

    if let Some(token) = token
        && let Err(e) = revoke_refresh_token(&state, &token).await
    {
        logger::error(&format!("Failed to revoke refresh token: {e}"));
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    (clear_session_cookie(jar), StatusCode::OK).into_response()
}
