use crate::utils::server::SharedState;
use axum::{Json, extract::State, response::IntoResponse};
use nadekodon_core::signals::ServerStatus;

#[utoipa::path(
    get,
    path = "/api/nadeko/system/status",
    tags = ["nadeko.system"],
    responses(
        (status = 200, description = "Server status", body = ServerStatus)
    )
)]
pub async fn handle_status(State(state): State<SharedState>) -> impl IntoResponse {
    let version = state.context.version().await.to_string();
    Json(ServerStatus {
        status: "Online".to_string(),
        version,
    })
}
