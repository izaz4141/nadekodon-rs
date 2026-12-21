pub mod img;
pub mod query_url;
pub mod query_ytdl;
pub mod search_ytdl;

pub use img::*;
pub use query_url::*;
pub use query_ytdl::*;
pub use search_ytdl::*;

use crate::utils::server::SharedState;
use axum::middleware;
use axum::{
    Router,
    routing::{get, post},
};
use nadeko_server::auth::check_api_key;

pub fn create_utils_router(state: SharedState) -> Router<SharedState> {
    Router::new()
        .route("/query-url", post(handle_query_url))
        .route("/query-ytdl", post(handle_query_ytdl))
        .route("/search-ytdl", post(handle_search_ytdl))
        .route("/img", get(handle_proxy_image))
        .layer(middleware::from_fn_with_state(
            state.auth.clone(),
            check_api_key,
        ))
}
