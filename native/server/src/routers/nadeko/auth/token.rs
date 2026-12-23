use crate::utils::response::json_error;
use crate::utils::security::create_session_response;
use crate::utils::server::SharedState;
use axum::Json;
use axum::extract::{Extension, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use nadekodon_core::utils::logger;
use serde::Serialize;
use utoipa::ToSchema;

#[derive(Serialize, ToSchema)]
pub struct TokenResponse {
    pub access_token: String,
    pub csrf_token: String,
    pub expires_in: u64,
    pub refresh_token: String,
    pub refresh_expires_in: u64,
    pub username: String,
}

#[utoipa::path(
    post,
    path = "/api/nadeko/auth/token",
    tags = ["nadeko.auth"],
    security(("ApiKeyAuth" = [])),
    responses(
        (status = 200, description = "Session issued", body = TokenResponse),
        (status = 401, description = "Missing or invalid API key"),
        (status = 500, description = "Failed to issue the session")
    )
)]
pub async fn handle_token(
    State(state): State<SharedState>,
    Extension(username): Extension<String>,
) -> impl IntoResponse {
    match create_session_response(&state, &username).await {
        Ok(session) => Json(TokenResponse {
            access_token: session.access_token.into_inner(),
            csrf_token: session.csrf_token.into_inner(),
            expires_in: session.expires_in,
            refresh_token: session.refresh_token.into_inner(),
            refresh_expires_in: session.refresh_expires_in,
            username,
        })
        .into_response(),
        Err(e) => {
            logger::error(&format!("Failed to issue session for '{username}': {e}"));
            json_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to issue the session",
            )
            .into_response()
        }
    }
}
