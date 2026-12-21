//! Nadek's observability policy over the shared server telemetry.

use init_tracing_opentelemetry::Guard;
use nadeko_server::observability::ObservabilityConfig;

pub use nadeko_server::observability::{
    access_log, init_metrics, is_excluded, redact_request_uri, restore_request_uri, should_trace,
};

/// Installs Nadek's service name, env prefix, and excluded paths.
pub fn configure() {
    nadeko_server::observability::configure(ObservabilityConfig {
        service_name: "nadekodon-server",
        env_prefix: "NADEKO",
        excluded_paths: &["/api/openapi.json"],
        excluded_prefixes: &["/api/docs", "/api/nadeko/system/status"],
        log_level_env: "NADEKO_LOG_LEVEL",
    });
}

/// Maps `NADEKO_OTEL_*` onto `OTEL_*` and `NADEKO_LOG_LEVEL` onto the shared
/// log-level variable.
///
/// Must run from the synchronous entry point before the Tokio runtime starts.
pub fn apply_env_aliases() {
    nadeko_server::observability::apply_env_aliases();
}

pub fn init() -> (Guard, bool) {
    nadeko_server::observability::init()
}
