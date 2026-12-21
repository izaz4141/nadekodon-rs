use crate::utils::response::json_ok;
use crate::utils::server::SharedState;
use axum::extract::State;
use axum::response::IntoResponse;

#[utoipa::path(
    post,
    path = "/api/nadeko/system/restart",
    tags = ["nadeko.system"],
    security(("ApiKeyAuth" = [])),
    responses(
        (status = 200, description = "Server restart initiated")
    )
)]
pub async fn handle_restart(State(state): State<SharedState>) -> impl IntoResponse {
    state.context.operation_signals.request_restart();
    json_ok().into_response()
}
