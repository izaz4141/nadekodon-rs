use crate::response::json_error;
use crate::server::SharedState;
use axum::{Json, extract::State, response::IntoResponse};
use nadekodon_core::signals::{EncryptRequest, EncryptResponse};

#[utoipa::path(
    post,
    path = "/api/nadeko/auth/encrypt",
    tags = ["nadeko.auth"],
    security(("ApiKeyAuth" = [])),
    request_body = EncryptRequest,
    responses(
        (status = 200, description = "Text encrypted successfully", body = EncryptResponse),
        (status = 500, description = "Encryption Failed")
    )
)]
pub async fn handle_encrypt(
    State(state): State<SharedState>,
    Json(req): Json<EncryptRequest>,
) -> impl IntoResponse {
    let master_key = state.context.master_key_hex();
    let encrypted_text = match state
        .context
        .master_key_bytes()
        .and_then(|key| key.encrypt(&req.plain_key))
    {
        Ok(encrypted) => encrypted,
        Err(e) => {
            nadekodon_core::utils::logger::error(&format!("Unable to encrypt text: {:#}", &e));
            return json_error(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "Encryption failed",
            )
            .into_response();
        }
    };
    Json(EncryptResponse {
        id: req.id,
        encrypted_key: encrypted_text,
        master_key,
    })
    .into_response()
}
