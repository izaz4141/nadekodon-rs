//! Logging facade over the shared logger.

use nadeko_core::logger as shared;

pub use shared::{LogLevel, access, debug, enable_tracing, error, info, warn};

/// Reads `NADEKO_LOG_LEVEL`, falling back to `info`.
pub fn log_filter() -> String {
    shared::log_filter_for("NADEKO_LOG_LEVEL")
}
