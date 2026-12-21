use crate::utils::response::json_error;
use crate::utils::security::{
    create_session_response, refresh_token_user, revoke_refresh_token, validate_jwt_request,
};
use crate::utils::server::{COOKIE_NAMES, SharedState, build_session_cookie};
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
};
use axum_extra::{TypedHeader, extract::CookieJar};
use headers::{Authorization, authorization::Basic};
use nadeko_server::auth::AuthBackend;
use nadekodon_core::signals::AuthResponse;
use nadekodon_core::utils::logger;

#[utoipa::path(
    post,
    path = "/api/nadeko/auth/login",
    tags = ["nadeko.auth"],
    security(("BasicAuth" = [])),
    responses(
        (status = 200, description = "Login successful", body = AuthResponse),
        (status = 401, description = "Invalid credentials"),
        (status = 500, description = "Session could not be issued")
    )
)]
pub async fn handle_login(
    State(state): State<SharedState>,
    jar: CookieJar,
    headers: HeaderMap,
    TypedHeader(Authorization(auth)): TypedHeader<Authorization<Basic>>,
) -> impl IntoResponse {
    let mut authorized = false;
    let mut logged_in_user: Option<String> = None;

    if let Ok(claims) = validate_jwt_request(&state, &jar, &headers) {
        match state
            .auth
            .backend()
            .principal_from_subject(&claims.sub)
            .await
        {
            Ok(Some(principal)) => {
                authorized = true;
                logged_in_user = Some(principal);
            }
            Ok(None) => {}
            Err(e) => {
                logger::error(&format!("Failed resolving JWT subject: {e}"));
                return json_error(StatusCode::INTERNAL_SERVER_ERROR, "Server error")
                    .into_response();
            }
        }
    }

    if !authorized {
        match state
            .auth
            .backend()
            .verify_credentials(auth.username(), auth.password())
            .await
        {
            Ok(Some(principal)) => {
                authorized = true;
                logged_in_user = Some(principal);
            }
            Ok(None) => {}
            Err(e) => {
                logger::error(&format!("Credential check failed: {e}"));
                return json_error(StatusCode::INTERNAL_SERVER_ERROR, "Server error")
                    .into_response();
            }
        }
    }

    if !authorized && let Some(token) = jar.get(COOKIE_NAMES.refresh) {
        match refresh_token_user(&state, token.value()).await {
            Ok(Some(subject)) => {
                match state.auth.backend().principal_from_subject(&subject).await {
                    Ok(Some(principal)) => {
                        authorized = true;
                        logged_in_user = Some(principal);
                    }
                    Ok(None) => {}
                    Err(e) => logger::warn(&format!("Refresh token user lookup failed: {e}")),
                }
            }
            Ok(None) => {}
            Err(e) => logger::warn(&format!("Refresh token lookup failed: {e}")),
        }
    }

    if !authorized {
        return json_error(StatusCode::UNAUTHORIZED, "Invalid credentials").into_response();
    }

    let username = match logged_in_user {
        Some(username) => username,
        None => {
            return json_error(StatusCode::INTERNAL_SERVER_ERROR, "Server error").into_response();
        }
    };

    let session = match create_session_response(&state, &username).await {
        Ok(session) => session,
        Err(e) => {
            logger::error(&format!("Failed to issue a session: {e}"));
            return json_error(StatusCode::INTERNAL_SERVER_ERROR, "Server error").into_response();
        }
    };

    if let Some(existing) = jar.get(COOKIE_NAMES.refresh)
        && let Err(e) = revoke_refresh_token(&state, existing.value()).await
    {
        logger::warn(&format!("Failed revoking previous refresh token: {e}"));
    }

    let jar = build_session_cookie(jar, &session);

    (
        jar,
        axum::Json(AuthResponse {
            access_token: session.access_token.into_inner(),
            csrf_token: session.csrf_token.into_inner(),
            expires_in: session.expires_in,
            refresh_token: session.refresh_token.into_inner(),
            refresh_expires_in: session.refresh_expires_in,
        }),
    )
        .into_response()
}
