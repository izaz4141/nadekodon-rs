use crate::utils::response::json_error;
use crate::utils::security::create_session_response;
use crate::utils::server::SharedState;
use axum::Json;
use axum::extract::{Extension, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use nadeko_server::auth::SessionResponse;
use nadekodon_core::utils::logger;

#[utoipa::path(
    post,
    path = "/api/nadeko/auth/token",
    tags = ["nadeko.auth"],
    security(("ApiKeyAuth" = [])),
    responses(
        (status = 200, description = "Session issued", body = SessionResponse),
        (status = 401, description = "Missing or invalid API key"),
        (status = 500, description = "Failed to issue the session")
    )
)]
pub async fn handle_token(
    State(state): State<SharedState>,
    Extension(username): Extension<String>,
) -> impl IntoResponse {
    match create_session_response(&state, &username).await {
        Ok(session) => Json(session).into_response(),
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
