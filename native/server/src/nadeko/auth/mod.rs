pub mod api;
pub mod change_credentials;
pub mod decrypt;
pub mod encrypt;
pub mod hash;
pub mod login;
pub mod logout;
pub mod refresh;
pub mod verify_password;

pub use api::*;
pub use change_credentials::*;
pub use decrypt::*;
pub use encrypt::*;
pub use hash::*;
pub use login::*;
pub use logout::*;
pub use refresh::*;
pub use verify_password::*;

use crate::security::check_api_key;
use crate::server::SharedState;
use axum::middleware;
use axum::{
    Router,
    routing::{get, post},
};

pub fn create_auth_router(state: SharedState) -> Router<SharedState> {
    let public_router = Router::new()
        .route("/login", post(handle_login))
        .route("/refresh", post(handle_refresh))
        .route("/logout", post(handle_logout))
        .layer(state.rate_limiters.auth_layer());

    let protected_router = Router::new()
        .route("/hash", post(handle_hashing_password))
        .route("/generate-api", get(handle_generate_api))
        .route("/change-credentials", post(handle_change_credentials))
        .route("/verify-password", post(handle_verify_password))
        .route("/decrypt", post(handle_decrypt))
        .route("/encrypt", post(handle_encrypt))
        .layer(middleware::from_fn_with_state(state.clone(), check_api_key))
        .layer(state.rate_limiters.auth_layer());

    public_router.merge(protected_router).with_state(state)
}
