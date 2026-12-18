use std::time::Duration;

use anyhow::{Result, bail};
use serde_json::Value;

pub const DOWNLOAD_ZIP_CACHE_TTL_KEY: &str = "download_zip_cache_ttl";
pub const MAX_DOWNLOAD_ZIP_CACHE_TTL_SECS: u64 = 365 * 24 * 60 * 60;

pub fn validate(config: &Value) -> Result<()> {
    let Some(seconds) = config
        .get(DOWNLOAD_ZIP_CACHE_TTL_KEY)
        .and_then(Value::as_u64)
    else {
        return Ok(());
    };

    if seconds > MAX_DOWNLOAD_ZIP_CACHE_TTL_SECS {
        bail!(
            "{} must be at most {} seconds",
            DOWNLOAD_ZIP_CACHE_TTL_KEY,
            MAX_DOWNLOAD_ZIP_CACHE_TTL_SECS
        );
    }

    Ok(())
}

pub fn duration(config: &Value) -> Result<Option<Duration>> {
    validate(config)?;

    Ok(config
        .get(DOWNLOAD_ZIP_CACHE_TTL_KEY)
        .and_then(Value::as_u64)
        .map(Duration::from_secs))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn accepts_bounded_ttls() {
        assert_eq!(duration(&json!({})).expect("missing ttl"), None);
        assert_eq!(
            duration(&json!({ DOWNLOAD_ZIP_CACHE_TTL_KEY: 0 })).expect("zero ttl"),
            Some(Duration::ZERO)
        );
        assert_eq!(
            duration(&json!({ DOWNLOAD_ZIP_CACHE_TTL_KEY: MAX_DOWNLOAD_ZIP_CACHE_TTL_SECS }))
                .expect("max ttl"),
            Some(Duration::from_secs(MAX_DOWNLOAD_ZIP_CACHE_TTL_SECS))
        );
    }

    #[test]
    fn rejects_oversized_ttl_with_key_specific_error() {
        let error = duration(&json!({
            DOWNLOAD_ZIP_CACHE_TTL_KEY: MAX_DOWNLOAD_ZIP_CACHE_TTL_SECS + 1
        }))
        .expect_err("oversized ttl must be rejected");

        assert!(error.to_string().contains(DOWNLOAD_ZIP_CACHE_TTL_KEY));
    }
}
