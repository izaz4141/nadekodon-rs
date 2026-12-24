pub mod add;
pub mod cancel;
pub mod categories;
pub mod create;
pub mod delete;
pub mod details;
pub mod file;
pub mod list;
pub mod pause;
pub mod resume;
pub mod update_url;

pub use cancel::handle_cancel_download;
pub use categories::{handle_get_categories, handle_update_categories};
pub use create::handle_create_download;
pub use delete::*;
pub use details::*;
pub use file::handle_download_file;
pub use list::*;
pub use pause::handle_pause_download;
pub use resume::*;
pub use update_url::*;

use crate::utils::security::check_auth_lax;
use crate::utils::server::SharedState;
use axum::middleware;
use axum::{
    Router,
    routing::{get, post},
};
use nadeko_server::auth::check_api_key;

pub fn create_download_router(state: SharedState) -> Router<SharedState> {
    let protected = Router::new()
        .route("/list", post(handle_get_download_list))
        .route("/list/stream", post(handle_get_download_list_stream))
        .route("/details/{id}", get(handle_get_download_details))
        .route("/create", post(handle_create_download))
        .route("/pause", post(handle_pause_download))
        .route("/resume", post(handle_resume_download))
        .route("/cancel", post(handle_cancel_download))
        .route("/delete", post(handle_delete_download))
        .route("/update-url", post(handle_update_url))
        .route(
            "/categories",
            get(handle_get_categories).post(handle_update_categories),
        )
        .layer(middleware::from_fn_with_state(
            state.auth.clone(),
            check_api_key,
        ));

    let lax = Router::new()
        .route("/file/{id}", get(handle_download_file))
        .layer(middleware::from_fn_with_state(
            state.auth.clone(),
            check_auth_lax,
        ));

    protected.merge(lax)
}
