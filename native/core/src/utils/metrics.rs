//! Nadek's metric names over the shared instruments.

use nadeko_core::metrics::MetricsConfig;

/// Installs Nadek's meter name and namespace. Call once before recording.
pub fn configure() -> bool {
    nadeko_core::metrics::configure(MetricsConfig {
        meter_name: "nadekodon-server",
        namespace: "nadekodon",
    })
}
