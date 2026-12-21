use crate::utils::security::refresh_session;
use crate::utils::server::COOKIE_NAMES;
use crate::utils::server::{SharedState, build_session_cookie};
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
};
use axum_extra::extract::CookieJar;
use nadekodon_core::utils::logger;

#[utoipa::path(
    post,
    path = "/api/nadeko/auth/refresh",
    tags = ["nadeko.auth"],
    responses(
        (status = 200, description = "Session refreshed"),
        (status = 401, description = "Missing, expired, or revoked refresh token"),
        (status = 500, description = "Session could not be refreshed")
    )
)]
pub async fn handle_refresh(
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

    let Some(token) = token else {
        return StatusCode::UNAUTHORIZED.into_response();
    };

    match refresh_session(&state, &token).await {
        Ok(Some(session)) => {
            let jar = build_session_cookie(jar, &session);
            (jar, Json(session)).into_response()
        }
        Ok(None) => StatusCode::UNAUTHORIZED.into_response(),
        Err(e) => {
            logger::error(&format!("Failed to refresh session: {e}"));
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}
