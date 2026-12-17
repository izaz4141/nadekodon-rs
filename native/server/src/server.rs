extern crate nadekodon_core as ncore;
use ncore::app_context::AppContext;
use ncore::utils;

use crate::auth::{COOKIE_NAMES, NadekoAuth};
use crate::observability;
use crate::ratelimit::RateLimiters;
use crate::security::SessionResponse;

use axum::{Router, middleware, routing::get};
use axum_extra::extract::CookieJar;
use axum_tracing_opentelemetry::middleware::{OtelAxumLayer, OtelInResponseLayer};
use nadeko_core::security;
use nadeko_server::attachment::ZipCache;
use nadeko_server::auth::AuthState;
use std::env;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use subtle::ConstantTimeEq;
use tokio::sync::{Notify, RwLock};

pub use ncore::utils::paths::nadeko_home;

pub fn get_logs_dir() -> String {
    format!("{}/logs", nadeko_home())
}

#[derive(Clone)]
pub struct AppState {
    pub context: Arc<AppContext>,
    pub zip_cache: Arc<ZipCache>,
    pub api_key: Arc<RwLock<String>>,
    pub username: Arc<RwLock<String>>,
    pub password: Arc<RwLock<String>>,
    pub auth: AuthState<NadekoAuth>,
    pub rate_limiters: Arc<RateLimiters>,
    pub restart_signal: Arc<Notify>,
    pub shutdown_signal: Arc<Notify>,
    pub restart_requested: Arc<AtomicBool>,
    pub shutdown_requested: Arc<AtomicBool>,
    pub version: Arc<RwLock<Option<String>>>,
}
pub type SharedState = Arc<AppState>;

impl AppState {
    pub fn new(
        context: Arc<AppContext>,
        api_key: Arc<RwLock<String>>,
        username: Arc<RwLock<String>>,
        password: Arc<RwLock<String>>,
        zip_cache_ttl: Option<Duration>,
        restart_signal: Arc<Notify>,
        shutdown_signal: Arc<Notify>,
        restart_requested: Arc<AtomicBool>,
        shutdown_requested: Arc<AtomicBool>,
    ) -> SharedState {
        let backend = NadekoAuth::new(
            context.clone(),
            api_key.clone(),
            username.clone(),
            password.clone(),
        );
        let zip_cache = Arc::new(
            ZipCache::new(
                PathBuf::from(utils::paths::data_dir()).join("cache/download-zips"),
                zip_cache_ttl,
            )
            .expect("create download archive cache"),
        );
        Arc::new(Self {
            context,
            zip_cache,
            api_key,
            username,
            password,
            auth: backend.auth_state(),
            rate_limiters: Arc::new(RateLimiters::new()),
            restart_signal,
            shutdown_signal,
            restart_requested,
            shutdown_requested,
            version: Arc::new(RwLock::new(None)),
        })
    }
}

/// Resolves the download archive cache TTL from the configured seconds.
pub fn zip_cache_ttl(config: &serde_json::Value) -> anyhow::Result<Option<Duration>> {
    utils::zip_cache::duration(config)
}

/// Updates the archive cache TTL only when its effective value changes.
pub async fn apply_zip_cache_ttl(state: &SharedState, ttl: Option<Duration>) {
    if state.zip_cache.ttl() != nadeko_server::attachment::effective_ttl(ttl) {
        state.zip_cache.set_ttl(ttl).await;
    }
}

pub fn normalize_secret(s: &str) -> &str {
    let s = s.trim();

    if s.len() >= 2 {
        let b = s.as_bytes();
        if (b[0] == b'"' && b[s.len() - 1] == b'"') || (b[0] == b'\'' && b[s.len() - 1] == b'\'') {
            return &s[1..s.len() - 1];
        }
    }

    s
}

pub fn secure_compare(a: &str, b: &str) -> bool {
    a.as_bytes().ct_eq(b.as_bytes()).into()
}

/// Default credentials used when none are configured.
pub const DEFAULT_USERNAME: &str = "admin";
pub const DEFAULT_PASSWORD: &str = "admin";

/// Falls back to [`DEFAULT_USERNAME`] when no username is configured.
pub fn resolve_username(raw: &str) -> String {
    if raw.is_empty() {
        DEFAULT_USERNAME.to_string()
    } else {
        raw.to_string()
    }
}

/// Resolves a configured password (plaintext or argon2 hash); falls back to
/// [`DEFAULT_PASSWORD`] when missing or a hash of the empty string.
pub fn resolve_password(raw: &str) -> String {
    let hashes_empty =
        security::is_valid_hash(raw) && security::validate_password(raw, "").unwrap_or(false);
    if raw.is_empty() || hashes_empty {
        DEFAULT_PASSWORD.to_string()
    } else {
        raw.to_string()
    }
}

/// Resolves the configured API key; empty, sample, or still-encrypted
/// (`NDK:`) values are treated as unset.
pub fn resolve_api_key(raw: &str) -> Option<String> {
    if raw.is_empty() || raw == ncore::utils::config::SAMPLE_API_KEY || raw.starts_with("NDK:") {
        None
    } else {
        Some(raw.to_string())
    }
}

pub fn build_session_cookie(jar: CookieJar, session: &SessionResponse) -> CookieJar {
    nadeko_server::cookies::build_session_cookies(
        jar,
        COOKIE_NAMES,
        &nadeko_server::cookies::SessionTokens {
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

pub fn get_config_path() -> String {
    ncore::utils::paths::config_path()
}

pub fn create_router(state: SharedState) -> Router {
    let qbt_router = crate::qbittorrent::get_router(state.clone());
    let nadeko_router = crate::nadeko::create_nadeko_router(state.clone());
    let docs_router = crate::docs::create_docs_router(state.clone());

    Router::new()
        .nest("/api/v2", qbt_router)
        .nest("/api/nadeko", nadeko_router)
        .merge(docs_router)
        .layer(state.rate_limiters.global_layer())
        .route(
            "/api/nadeko/system/status",
            get(crate::nadeko::system::handle_status),
        )
        .layer(middleware::from_fn(observability::restore_request_uri))
        .layer(OtelInResponseLayer::default())
        .layer(middleware::from_fn(observability::access_log))
        .layer(OtelAxumLayer::default().filter(observability::should_trace))
        .layer(middleware::from_fn(observability::redact_request_uri))
        .with_state(state)
}

pub async fn run_server(
    router: Router,
    port: u16,
    restart_signal: Arc<Notify>,
    shutdown_signal: Arc<Notify>,
) {
    let host = env::var("NADEKO_SERVER_HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
    let addr: SocketAddr = match host.parse() {
        Ok(ip) => SocketAddr::new(ip, port),
        Err(_) => SocketAddr::from(([127, 0, 0, 1], port)),
    };
    utils::logger::debug(&format!("HTTP server listening on {}", addr));
    match tokio::net::TcpListener::bind(addr).await {
        Ok(listener) => {
            tokio::select! {
                _ = axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>())
                    .with_graceful_shutdown(async move {
                        restart_signal.notified().await;
                    }) => {}
                _ = shutdown_signal.notified() => {
                    utils::logger::debug("Shutdown signal received, stopping HTTP server...");
                }
            }
        }
        Err(e) => utils::logger::error(&format!("Failed to bind HTTP server on {}: {}", addr, e)),
    }
}

pub async fn run_server_loop(state: SharedState) {
    loop {
        let (port, cache_ttl) = {
            let config = state.context.cfg().await;
            let port = config.value["server_port"].as_u64().unwrap_or(8080) as u16;
            let cache_ttl = match zip_cache_ttl(&config.value) {
                Ok(ttl) => ttl,
                Err(error) => {
                    utils::logger::error(&format!("Invalid download archive cache TTL: {error}"));
                    None
                }
            };
            (port, cache_ttl)
        };
        apply_zip_cache_ttl(&state, cache_ttl).await;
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
        let restart_signal = state.restart_signal.clone();
        let shutdown_signal = state.shutdown_signal.clone();

        let router = create_router(state.clone());
        utils::logger::debug(&format!(
            "Routes registered, attempting to bind port {}",
            port
        ));
        run_server(router, port, restart_signal, shutdown_signal).await;

        if state.shutdown_requested.load(Ordering::SeqCst) {
            utils::logger::debug("Shutting down application...");
            state.context.shutdown().await;
            break;
        }

        state.restart_requested.store(false, Ordering::SeqCst);
        utils::logger::debug("Restarting HTTP server...");
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}
