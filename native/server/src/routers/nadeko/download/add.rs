use crate::utils::response::json_error;
use crate::utils::server::SharedState;
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use nadekodon_core::signals::{AddDownloadRequest, AddDownloadResponse};

#[utoipa::path(
    post,
    path = "/api/nadeko/download/add",
    tags = ["nadeko.download"],
    security(("ApiKeyAuth" = [])),
    request_body = AddDownloadRequest,
    responses(
        (status = 200, description = "Download request accepted", body = AddDownloadResponse),
        (status = 400, description = "Invalid request")
    )
)]
pub async fn handle_add_download(
    State(state): State<SharedState>,
    Json(payload): Json<AddDownloadRequest>,
) -> impl IntoResponse {
    if payload.url.trim().is_empty() {
        return json_error(StatusCode::BAD_REQUEST, "URL cannot be empty").into_response();
    }
    let id = payload.id.clone();
    state.context.notify_add_download(payload);
    Json(AddDownloadResponse { id, success: true }).into_response()
}
