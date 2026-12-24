use crate::utils::response::json_error;
use crate::utils::security::create_session_response;
use crate::utils::server::SharedState;
use axum::Json;
use axum::extract::{Extension, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use nadeko_core::redacted::Redacted;
use nadekodon_core::utils::logger;
use serde::Serialize;
use utoipa::ToSchema;

#[derive(Debug, Serialize, ToSchema)]
pub struct TokenResponse {
    #[schema(value_type = String)]
    pub access_token: Redacted<String>,
    #[schema(value_type = String)]
    pub csrf_token: Redacted<String>,
    pub expires_in: u64,
    #[schema(value_type = String)]
    pub refresh_token: Redacted<String>,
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
            access_token: session.access_token,
            csrf_token: session.csrf_token,
            expires_in: session.expires_in,
            refresh_token: session.refresh_token,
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

#[cfg(test)]
mod tests {
    use super::TokenResponse;
    use nadeko_core::redacted::Redacted;

    fn response() -> TokenResponse {
        TokenResponse {
            access_token: Redacted::new("access-s3cret".to_string()),
            csrf_token: Redacted::new("csrf-s3cret".to_string()),
            expires_in: 900,
            refresh_token: Redacted::new("refresh-s3cret".to_string()),
            refresh_expires_in: 1209600,
            username: "alice".to_string(),
        }
    }

    #[test]
    fn token_response_debug_redacts_tokens() {
        let debug = format!("{:?}", response());

        assert!(!debug.contains("access-s3cret"));
        assert!(!debug.contains("csrf-s3cret"));
        assert!(!debug.contains("refresh-s3cret"));
        assert!(debug.contains("Redacted(<redacted>)"));
    }

    #[test]
    fn token_response_serialises_tokens_as_strings() {
        let json = serde_json::to_value(response()).ok();

        assert!(matches!(
            json,
            Some(value)
                if value.get("access_token").and_then(|v| v.as_str()) == Some("access-s3cret")
                    && value.get("csrf_token").and_then(|v| v.as_str()) == Some("csrf-s3cret")
                    && value.get("refresh_token").and_then(|v| v.as_str())
                        == Some("refresh-s3cret")
        ));
    }
}
