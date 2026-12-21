extern crate nadekodon_core as ncore;
use ncore::app_context::{AppContext, OperationSignals};
use ncore::utils;

use crate::routers::create_router;
use crate::utils::auth::NadekoAuth;
use crate::utils::ratelimit::RateLimiters;

use axum::Router;
use axum::http::StatusCode;
use axum_extra::extract::CookieJar;
use nadeko_core::master_key::KeyBytes;
use nadeko_server::auth::{AuthState, JwtResponse, SessionResponse};
use nadeko_server::cookies::{CookieNames, SessionTokens};
use std::env;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

pub use ncore::utils::paths::nadeko_home;

pub const COOKIE_NAMES: CookieNames = CookieNames {
    jwt: "nadekodon_jwt",
    csrf: "nadekodon_csrf",
    refresh: "nadekodon_refresh",
    secure: true,
};

pub fn get_logs_dir() -> String {
    format!("{}/logs", nadeko_home())
}

#[derive(Clone)]
pub struct AppState {
    pub context: Arc<AppContext>,
    pub auth: AuthState<NadekoAuth>,
    pub rate_limiters: Arc<RateLimiters>,
}
pub type SharedState = Arc<AppState>;

impl AppState {
    pub fn new(context: Arc<AppContext>) -> Arc<Self> {
        let auth = AuthState::new(Arc::new(NadekoAuth::new(context.clone())), COOKIE_NAMES);
        Arc::new(Self {
            context,
            auth,
            rate_limiters: Arc::new(RateLimiters::new()),
        })
    }

    /// Returns a zeroized-on-drop copy of the master key, logging the reason
    /// when it is unavailable.
    pub fn master_key(&self) -> Result<KeyBytes, StatusCode> {
        self.context.master_key_bytes().map_err(|e| {
            utils::logger::error(&format!("master key unavailable: {e}"));
            StatusCode::INTERNAL_SERVER_ERROR
        })
    }
}

pub fn build_jwt_cookie(jar: CookieJar, jwt: &JwtResponse) -> CookieJar {
    nadeko_server::cookies::build_jwt_cookies(
        jar,
        COOKIE_NAMES,
        jwt.expires_in as i64,
        jwt.access_token.expose(),
        jwt.csrf_token.expose(),
    )
}

pub fn build_session_cookie(jar: CookieJar, session: &SessionResponse) -> CookieJar {
    nadeko_server::cookies::build_session_cookies(
        jar,
        COOKIE_NAMES,
        &SessionTokens {
            access_token: session.access_token.expose(),
            csrf_token: session.csrf_token.expose(),
            refresh_token: session.refresh_token.expose(),
            expires_in: session.expires_in as i64,
            refresh_expires_in: session.refresh_expires_in as i64,
        },
    )
}

pub fn clear_session_cookie(jar: CookieJar) -> CookieJar {
    nadeko_server::cookies::clear_session_cookies(jar, COOKIE_NAMES)
}

#[derive(Debug)]
pub enum ServerExit {
    Restart,
    Shutdown,
    BindFailed(std::io::Error),
}

pub async fn run_server(
    router: Router,
    port: u16,
    operation_signals: Arc<OperationSignals>,
) -> ServerExit {
    if operation_signals.shutdown_requested() {
        return ServerExit::Shutdown;
    }

    let host = env::var("NADEKO_SERVER_HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
    let addr: SocketAddr = match host.parse() {
        Ok(ip) => SocketAddr::new(ip, port),
        Err(_) => SocketAddr::from(([127, 0, 0, 1], port)),
    };
    utils::logger::debug(&format!("HTTP server listening on {}", addr));

    let listener = match tokio::net::TcpListener::bind(addr).await {
        Ok(listener) => listener,
        Err(e) => {
            utils::logger::error(&format!("Failed to bind HTTP server: {}", e));
            return ServerExit::BindFailed(e);
        }
    };

    let shutdown_signals = operation_signals.clone();
    let serve = axum::serve(
        listener,
        router.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        tokio::select! {
            _ = shutdown_signals.restart_server.notified() => {}
            _ = shutdown_signals.wait_for_shutdown() => {}
        }
    });

    if let Err(e) = serve.await {
        utils::logger::error(&format!("HTTP server error: {}", e));
    }

    if operation_signals.shutdown_requested() {
        utils::logger::debug("Shutdown signal received, stopping HTTP server...");
        ServerExit::Shutdown
    } else {
        ServerExit::Restart
    }
}

pub async fn run_server_loop(state: SharedState) {
    loop {
        let port = {
            let app_cfg = state.context.cfg().await;
            app_cfg.value["server_port"].as_u64().unwrap_or(8080) as u16
        };
        match env::var("NADEKO_SERVER_PORT")
            .ok()
            .and_then(|p| p.parse::<u16>().ok())
        {
            Some(env_port) if env_port != port => utils::logger::warn(&format!(
                "config server_port ({}) differs from NADEKO_SERVER_PORT ({}); \
                 nginx proxies to {}, so the API will be unreachable if the wrong port is bound",
                port, env_port, env_port
            )),
            _ => utils::logger::debug(&format!("Server port from config: {}", port)),
        }

        let router = create_router(state.clone());
        let operation_signals = state.context.operation_signals.clone();
        utils::logger::debug(&format!(
            "Routes registered, attempting to bind port {}",
            port
        ));

        match run_server(router, port, operation_signals).await {
            ServerExit::Shutdown => {
                utils::logger::debug("Shutting down application...");
                state.context.shutdown().await;
                break;
            }
            ServerExit::Restart => {
                utils::logger::debug("Restarting HTTP server...");
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            ServerExit::BindFailed(_) => {
                utils::logger::debug("Retrying HTTP server after bind failure...");
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        }
    }
}
