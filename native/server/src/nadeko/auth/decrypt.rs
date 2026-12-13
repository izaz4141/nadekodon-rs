use crate::response::json_error;
use crate::server::SharedState;
use axum::{Json, extract::State, response::IntoResponse};
use nadekodon_core::signals::{DecryptRequest, DecryptResponse};

#[utoipa::path(
    post,
    path = "/api/nadeko/auth/decrypt",
    tags = ["nadeko.auth"],
    security(("ApiKeyAuth" = [])),
    request_body = DecryptRequest,
    responses(
        (status = 200, description = "Key decrypted successfully", body = DecryptResponse),
        (status = 500, description = "Decryption failed"),
    )
)]
pub async fn handle_decrypt(
    State(state): State<SharedState>,
    Json(req): Json<DecryptRequest>,
) -> impl IntoResponse {
    let decrypted_key = match state
        .context
        .master_key_bytes()
        .and_then(|key| key.decrypt(&req.encrypted_key))
    {
        Ok(key) => key,
        Err(e) => {
            nadekodon_core::utils::logger::error(&format!("Unable to decrypt key: {:#}", &e));
            return json_error(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "Decryption failed",
            )
            .into_response();
        }
    };
    Json(DecryptResponse {
        id: req.id,
        decrypted_key,
    })
    .into_response()
}
