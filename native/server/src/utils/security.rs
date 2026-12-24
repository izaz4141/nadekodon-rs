//! Adapters from the app's state onto the shared auth middleware.

use axum::body::Body;
use axum::extract::{FromRequestParts, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use axum_extra::extract::CookieJar;
use jsonwebtoken::TokenData;
use nadeko_server::auth::{AuthBackend, AuthState, validate_jwt_token as validate_jwt_for_auth};

pub use nadeko_server::auth::{AuthError, JwtClaims, JwtResponse, SessionResponse};

use crate::utils::server::SharedState;

/// Authenticates lax-auth requests: API key, JWT cookie + CSRF, or JWT
/// cookie alone. The cookie-only allowance exists solely for browser-native
/// navigations that cannot attach custom headers.
pub async fn check_auth_lax<B: AuthBackend>(
    State(auth): State<AuthState<B>>,
    req: Request<Body>,
    next: Next,
) -> Result<Response, StatusCode> {
    let (mut parts, body) = req.into_parts();

    if let Some(key) = parts
        .headers
        .get("X-API-Key")
        .and_then(|value| value.to_str().ok())
        && let Some(principal) =
            auth.backend()
                .principal_from_api_key(key)
                .await
                .map_err(|error| {
                    tracing::error!("auth backend failed: {error}");
                    StatusCode::INTERNAL_SERVER_ERROR
                })?
    {
        let mut req = Request::from_parts(parts, body);
        req.extensions_mut().insert(principal);
        return Ok(next.run(req).await);
    }

    let jar = CookieJar::from_request_parts(&mut parts, &())
        .await
        .map_err(|_| StatusCode::UNAUTHORIZED)?;
    let token = jar
        .get(auth.cookies().jwt)
        .map(|cookie| cookie.value().to_string())
        .ok_or(StatusCode::UNAUTHORIZED)?;
    let claims = validate_jwt_for_auth(&auth, &token).map_err(|_| StatusCode::UNAUTHORIZED)?;
    let principal = auth
        .backend()
        .principal_from_subject(&claims.claims.sub)
        .await
        .map_err(|error| {
            tracing::error!("auth backend failed: {error}");
            StatusCode::INTERNAL_SERVER_ERROR
        })?
        .ok_or(StatusCode::UNAUTHORIZED)?;

    let mut req = Request::from_parts(parts, body);
    req.extensions_mut().insert(principal);
    Ok(next.run(req).await)
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use axum::Router;
    use axum::middleware as axum_middleware;
    use axum::routing::get;
    use nadeko_core::master_key::{KeyBytes, MasterKey, MasterKeySlot};
    use nadeko_server::auth::{AuthBackend, AuthError, check_api_key, create_jwt_response};
    use nadeko_server::cookies::CookieNames;
    use std::sync::{Arc, Mutex};
    use tower::ServiceExt;

    const COOKIES: CookieNames = CookieNames {
        jwt: "app_jwt",
        csrf: "app_csrf",
        refresh: "app_refresh",
        secure: false,
    };

    struct FakeBackend {
        key: MasterKeySlot,
        refresh: Mutex<Vec<(String, String)>>,
    }

    impl FakeBackend {
        fn new() -> Self {
            let slot = MasterKeySlot::new();
            let hex = "11".repeat(32);
            slot.set(MasterKey::from_hex(&hex).expect("valid key"))
                .expect("empty slot");
            Self {
                key: slot,
                refresh: Mutex::new(Vec::new()),
            }
        }
    }

    impl AuthBackend for FakeBackend {
        type Principal = String;

        fn master_key(&self) -> Result<KeyBytes, AuthError> {
            self.key
                .bytes()
                .map_err(|error| AuthError::Config(error.to_string()))
        }

        async fn verify_credentials(
            &self,
            user: &str,
            password: &str,
        ) -> Result<Option<Self::Principal>, AuthError> {
            Ok((user == "admin" && password == "secret").then(|| user.to_string()))
        }

        async fn principal_from_subject(
            &self,
            subject: &str,
        ) -> Result<Option<Self::Principal>, AuthError> {
            Ok((subject == "admin").then(|| subject.to_string()))
        }

        async fn principal_from_api_key(
            &self,
            key: &str,
        ) -> Result<Option<Self::Principal>, AuthError> {
            Ok((key == "api-key").then(|| "admin".to_string()))
        }

        async fn is_admin(&self, principal: &Self::Principal) -> bool {
            principal == "admin"
        }

        async fn store_refresh_token(&self, token: &str, subject: &str) -> Result<(), AuthError> {
            self.refresh
                .lock()
                .expect("refresh lock")
                .push((token.to_string(), subject.to_string()));
            Ok(())
        }

        async fn load_refresh_token(&self, token: &str) -> Result<Option<String>, AuthError> {
            Ok(self
                .refresh
                .lock()
                .expect("refresh lock")
                .iter()
                .find(|(stored, _)| stored == token)
                .map(|(_, subject)| subject.clone()))
        }

        async fn revoke_refresh_token(&self, token: &str) -> Result<(), AuthError> {
            self.refresh
                .lock()
                .expect("refresh lock")
                .retain(|(stored, _)| stored != token);
            Ok(())
        }
    }

    fn auth_state() -> AuthState<FakeBackend> {
        AuthState::new(Arc::new(FakeBackend::new()), COOKIES)
    }

    fn test_router(auth: AuthState<FakeBackend>) -> Router {
        let lax = Router::new().route("/lax", get(|| async { "lax" })).layer(
            axum_middleware::from_fn_with_state(auth.clone(), check_auth_lax::<FakeBackend>),
        );
        let private = Router::new()
            .route("/private", get(|| async { "private" }))
            .layer(axum_middleware::from_fn_with_state(
                auth,
                check_api_key::<FakeBackend>,
            ));
        lax.merge(private)
    }

    async fn status(router: Router, request: Request<Body>) -> StatusCode {
        router.oneshot(request).await.expect("response").status()
    }

    fn cookie_header(token: &str) -> String {
        format!("app_jwt={token}")
    }

    #[tokio::test]
    async fn lax_and_private_accept_api_key() {
        let auth = auth_state();
        for uri in ["/lax", "/private"] {
            let request = Request::builder()
                .uri(uri)
                .header("X-API-Key", "api-key")
                .body(Body::empty())
                .expect("request");
            assert_eq!(
                status(test_router(auth.clone()), request).await,
                StatusCode::OK
            );
        }
    }

    #[tokio::test]
    async fn lax_and_private_accept_cookie_and_csrf() {
        let auth = auth_state();
        let token = create_jwt_response(&auth, &"admin".to_string()).expect("token");
        let cookie = cookie_header(token.access_token.expose());
        for uri in ["/lax", "/private"] {
            let request = Request::builder()
                .uri(uri)
                .header("Cookie", &cookie)
                .header("X-CSRF-Token", token.csrf_token.expose())
                .body(Body::empty())
                .expect("request");
            assert_eq!(
                status(test_router(auth.clone()), request).await,
                StatusCode::OK
            );
        }
    }

    #[tokio::test]
    async fn cookie_only_is_accepted_on_lax_but_rejected_elsewhere() {
        let auth = auth_state();
        let token = create_jwt_response(&auth, &"admin".to_string()).expect("token");
        let cookie = cookie_header(token.access_token.expose());

        let lax_request = Request::builder()
            .uri("/lax")
            .header("Cookie", &cookie)
            .body(Body::empty())
            .expect("request");
        assert_eq!(
            status(test_router(auth.clone()), lax_request).await,
            StatusCode::OK
        );

        let private_request = Request::builder()
            .uri("/private")
            .header("Cookie", &cookie)
            .body(Body::empty())
            .expect("request");
        assert_eq!(
            status(test_router(auth), private_request).await,
            StatusCode::UNAUTHORIZED
        );
    }
}
