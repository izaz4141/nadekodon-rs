pub mod api;
pub mod login;
pub mod logout;
pub mod refresh;
pub mod token;
pub mod verify_password;

pub use api::*;
pub use login::*;
pub use logout::*;
pub use refresh::*;
pub use token::*;
pub use verify_password::*;

use crate::utils::server::SharedState;
use axum::middleware;
use axum::{
    Router,
    routing::{get, post},
};
use nadeko_server::auth::check_api_key;

pub fn create_auth_router(state: SharedState) -> Router<SharedState> {
    let public_router = Router::new()
        .route("/login", post(handle_login))
        .route("/refresh", post(handle_refresh))
        .route("/logout", post(handle_logout))
        .layer(state.rate_limiters.auth_layer());

    let protected_router = Router::new()
        .route("/api-key", get(handle_get_api_key))
        .route("/generate-api", get(handle_generate_api))
        .route("/token", post(handle_token))
        .route("/verify-password", post(handle_verify_password))
        .layer(middleware::from_fn_with_state(
            state.auth.clone(),
            check_api_key,
        ))
        .layer(state.rate_limiters.auth_layer());

    public_router.merge(protected_router).with_state(state)
}
