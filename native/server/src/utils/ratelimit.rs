//! Proxy-aware rate limiting from the shared server, reading Nadek's env names.

pub use nadeko_server::ratelimit::{
    ClientKey, NadekoGovernorConfig, NadekoGovernorLayer, RateLimitEnv, TrustedProxyIpKeyExtractor,
};

/// The proxy variables Nadek reads.
pub const NADEKO_ENV: RateLimitEnv = RateLimitEnv {
    trusted_proxy: "NADEKO_TRUSTED_PROXY",
    forwarded_header: "NADEKO_FORWARDED_HEADER",
};

/// Nadek's limiters over the shared governor configuration.
#[derive(Debug)]
pub struct RateLimiters(nadeko_server::ratelimit::RateLimiters);

impl RateLimiters {
    pub fn new() -> Self {
        Self(nadeko_server::ratelimit::RateLimiters::new_with(NADEKO_ENV))
    }

    pub fn global_layer(&self) -> NadekoGovernorLayer {
        self.0.global_layer()
    }

    pub fn auth_layer(&self) -> NadekoGovernorLayer {
        self.0.auth_layer()
    }

    pub fn public_layer(&self) -> NadekoGovernorLayer {
        self.0.public_layer()
    }
}

impl Default for RateLimiters {
    fn default() -> Self {
        Self::new()
    }
}
