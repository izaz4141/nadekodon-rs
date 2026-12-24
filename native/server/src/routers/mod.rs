pub mod docs;
pub mod nadeko;
pub mod qbittorrent;

use axum::Router;
use axum::middleware;
use axum::routing::{get, post};
use axum_tracing_opentelemetry::middleware::{OtelAxumLayer, OtelInResponseLayer};

use crate::utils::observability;
use crate::utils::server::SharedState;

pub fn create_router(state: SharedState) -> Router {
    let qbt_router =
        qbittorrent::get_router(state.clone()).layer(state.rate_limiters.global_layer());
    let nadeko_router =
        nadeko::create_nadeko_router(state.clone()).layer(state.rate_limiters.global_layer());
    let docs_router =
        docs::create_docs_router(state.clone()).layer(state.rate_limiters.global_layer());

    let status_router = Router::new()
        .route(
            "/api/nadeko/system/status",
            get(nadeko::system::handle_status),
        )
        .layer(state.rate_limiters.public_layer());

    let add_download_router = Router::new()
        .route(
            "/api/nadeko/download/add",
            post(nadeko::download::add::handle_add_download),
        )
        .layer(middleware::from_fn_with_state(
            state.auth.clone(),
            nadeko_server::auth::check_api_key,
        ))
        .layer(state.rate_limiters.global_layer());

    Router::new()
        .nest("/api/v2", qbt_router)
        .nest("/api/nadeko", nadeko_router)
        .merge(add_download_router)
        .merge(docs_router)
        .merge(status_router)
        .layer(middleware::from_fn(observability::restore_request_uri))
        .layer(OtelInResponseLayer::default())
        .layer(middleware::from_fn(observability::access_log))
        .layer(OtelAxumLayer::default().filter(observability::should_trace))
        .layer(middleware::from_fn(observability::redact_request_uri))
        .with_state(state)
}
