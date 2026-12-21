pub mod restart;
pub mod settings;
pub mod status;

pub use restart::*;
pub use settings::*;
pub use status::*;

use crate::utils::server::SharedState;
use axum::{
    Router, middleware,
    routing::{get, post},
};
use nadeko_server::auth::check_api_key;

pub fn create_system_router(state: SharedState) -> Router<SharedState> {
    Router::new()
        .route("/restart", post(handle_restart))
        .route(
            "/settings",
            get(handle_get_settings).post(handle_update_settings),
        )
        .layer(middleware::from_fn_with_state(
            state.auth.clone(),
            check_api_key,
        ))
}
