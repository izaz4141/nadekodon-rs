//! Adapters from the app's state onto the shared auth middleware.

use axum::{
    body::Body,
    extract::State,
    http::{HeaderMap, Request, StatusCode},
    middleware::Next,
    response::Response,
};
use axum_extra::extract::CookieJar;
use jsonwebtoken::TokenData;

pub use nadeko_server::auth::{AuthError, JwtClaims, JwtResponse, SessionResponse};

use crate::server::SharedState;

/// Issues an access token for `username` through the shared auth layer.
pub fn create_jwt_response(state: &SharedState, username: &str) -> Result<JwtResponse, AuthError> {
    nadeko_server::auth::create_jwt_response(&state.auth, &username.to_string())
}

/// Issues an access token and a stored refresh token for `username`.
pub async fn create_session_response(
    state: &SharedState,
    username: &str,
) -> Result<SessionResponse, AuthError> {
    nadeko_server::auth::create_session_response(&state.auth, &username.to_string()).await
}

/// Exchanges a live refresh token for a new access token.
pub async fn refresh_session(
    state: &SharedState,
    token: &str,
) -> Result<Option<SessionResponse>, AuthError> {
    nadeko_server::auth::refresh_session(&state.auth, token).await
}

/// Resolves a live refresh token to its subject without extending it.
pub async fn refresh_token_user(
    state: &SharedState,
    token: &str,
) -> Result<Option<String>, AuthError> {
    nadeko_server::auth::refresh_token_user(&state.auth, token).await
}

/// Revokes a refresh token.
pub async fn revoke_refresh_token(state: &SharedState, token: &str) -> Result<(), AuthError> {
    nadeko_server::auth::revoke_refresh_token(&state.auth, token).await
}

/// Verifies a JWT signed with the app's master key.
pub fn validate_jwt_token(
    state: &SharedState,
    token: &str,
) -> Result<TokenData<JwtClaims>, AuthError> {
    nadeko_server::auth::validate_jwt_token(&state.auth, token)
}

/// Reads the JWT cookie and checks the CSRF header.
pub fn validate_jwt_request(
    state: &SharedState,
    jar: &CookieJar,
    headers: &HeaderMap,
) -> Result<JwtClaims, AuthError> {
    nadeko_server::auth::validate_jwt_request(&state.auth, jar, headers)
}

/// Protects a router with the shared API-key/JWT middleware.
pub async fn check_api_key(
    State(state): State<SharedState>,
    req: Request<Body>,
    next: Next,
) -> Result<Response, StatusCode> {
    nadeko_server::auth::require_auth(State(state.auth.clone()), req, next).await
}
