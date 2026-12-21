//! Nadek's authentication backend over the shared server auth layer.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use nadeko_core::config::normalize_secret;
use nadeko_core::helper::sha256_hex;
use nadeko_core::master_key::KeyBytes;
use nadeko_core::security;
use nadeko_server::auth::{AuthBackend, AuthError, REFRESH_EXPIRY_DAYS};
use nadekodon_core::app_context::AppContext;
use nadekodon_core::utils::config;
use subtle::ConstantTimeEq;

const SECONDS_PER_DAY: i64 = 86_400;

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

fn backend_error(error: impl std::fmt::Display) -> AuthError {
    AuthError::Backend(error.to_string())
}

pub struct NadekoAuth {
    context: Arc<AppContext>,
}

impl NadekoAuth {
    pub fn new(context: Arc<AppContext>) -> Self {
        Self { context }
    }

    async fn credentials(&self) -> (String, String, String) {
        let cfg = self.context.cfg().await;
        let value = &cfg.value;
        let username =
            normalize_secret(value.get("username").and_then(|v| v.as_str()).unwrap_or(""))
                .to_string();
        let password =
            normalize_secret(value.get("password").and_then(|v| v.as_str()).unwrap_or(""))
                .to_string();
        let api_key = normalize_secret(
            value
                .get("server_api_key")
                .and_then(|v| v.as_str())
                .unwrap_or(""),
        )
        .to_string();
        (username, password, api_key)
    }
}

impl AuthBackend for NadekoAuth {
    type Principal = String;

    fn master_key(&self) -> Result<KeyBytes, AuthError> {
        self.context
            .master_key_bytes()
            .map_err(|error| AuthError::Config(error.to_string()))
    }

    async fn verify_credentials(
        &self,
        user: &str,
        password: &str,
    ) -> Result<Option<Self::Principal>, AuthError> {
        let (username, stored_password, _) = self.credentials().await;

        let password_matches = if security::is_valid_hash(&stored_password) {
            security::validate_password(&stored_password, password).unwrap_or(false)
        } else {
            stored_password == password
        };

        Ok((user == username && password_matches).then_some(username))
    }

    async fn principal_from_subject(
        &self,
        subject: &str,
    ) -> Result<Option<Self::Principal>, AuthError> {
        let (username, _, _) = self.credentials().await;
        Ok((subject == username).then_some(username))
    }

    async fn principal_from_api_key(
        &self,
        key: &str,
    ) -> Result<Option<Self::Principal>, AuthError> {
        let (username, _, expected) = self.credentials().await;
        if config::is_unusable_api_key(&expected) {
            return Ok(None);
        }
        let matches: bool = key.as_bytes().ct_eq(expected.as_bytes()).into();
        Ok(matches.then_some(username))
    }

    async fn is_admin(&self, _principal: &Self::Principal) -> bool {
        true
    }

    async fn store_refresh_token(&self, token: &str, subject: &str) -> Result<(), AuthError> {
        let db = self
            .context
            .try_db()
            .await
            .ok_or_else(|| AuthError::Backend("database is not ready".to_string()))?;
        let now = now_secs();
        let expires_at = now + REFRESH_EXPIRY_DAYS as i64 * SECONDS_PER_DAY;

        db.store_refresh_token(&sha256_hex(token), subject, expires_at, now)
            .await
            .map_err(backend_error)
    }

    async fn load_refresh_token(&self, token: &str) -> Result<Option<String>, AuthError> {
        let Some(db) = self.context.try_db().await else {
            return Ok(None);
        };
        let now = now_secs();
        let extends_to = now + REFRESH_EXPIRY_DAYS as i64 * SECONDS_PER_DAY;

        db.load_refresh_token(&sha256_hex(token), now, extends_to)
            .await
            .map_err(backend_error)
    }

    async fn revoke_refresh_token(&self, token: &str) -> Result<(), AuthError> {
        let db = self
            .context
            .try_db()
            .await
            .ok_or_else(|| AuthError::Backend("database is not ready".to_string()))?;

        db.revoke_refresh_token(&sha256_hex(token))
            .await
            .map_err(backend_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nadeko_core::master_key::MasterKey;
    use serde_json::json;

    async fn backend(username: &str, password: &str, api_key: &str) -> NadekoAuth {
        nadekodon_core::utils::config::init_defaults().expect("install schema");
        let home = tempfile::tempdir().expect("temp dir");
        let config_path = home.path().join("config").join("config.toml");
        let context = AppContext::new(reqwest::Client::new());
        context
            .set_master_key(MasterKey::from_hex(&"11".repeat(32)).expect("key"))
            .expect("install key");
        context
            .init_config(config_path.to_string_lossy().into_owned())
            .await
            .expect("init config");
        context
            .update_config(&json!({
                "username": username,
                "password": password,
                "server_api_key": api_key
            }))
            .await
            .expect("update config");
        NadekoAuth::new(context)
    }

    #[tokio::test]
    async fn credentials_must_match_the_configured_username_and_hash() {
        let auth = backend("alice", "correct horse", "key").await;

        assert_eq!(
            auth.verify_credentials("alice", "correct horse")
                .await
                .expect("verify"),
            Some("alice".to_string())
        );
        assert_eq!(
            auth.verify_credentials("alice", "wrong")
                .await
                .expect("verify"),
            None
        );
        assert_eq!(
            auth.verify_credentials("bob", "correct horse")
                .await
                .expect("verify"),
            None
        );
    }

    #[tokio::test]
    async fn api_keys_are_compared_against_the_configured_key() {
        let auth = backend("alice", "secret", "expected-key").await;

        assert_eq!(
            auth.principal_from_api_key("expected-key")
                .await
                .expect("api key"),
            Some("alice".to_string())
        );
        assert_eq!(
            auth.principal_from_api_key("other-key")
                .await
                .expect("api key"),
            None
        );
    }

    #[tokio::test]
    async fn an_empty_api_key_never_authenticates() {
        let auth = backend("alice", "secret", "").await;

        assert_eq!(
            auth.principal_from_api_key("").await.expect("api key"),
            None
        );
    }

    #[tokio::test]
    async fn subjects_resolve_only_to_the_configured_username() {
        let auth = backend("alice", "secret", "key").await;

        assert_eq!(
            auth.principal_from_subject("alice").await.expect("subject"),
            Some("alice".to_string())
        );
        assert_eq!(
            auth.principal_from_subject("bob").await.expect("subject"),
            None
        );
    }

    #[tokio::test]
    async fn refresh_storage_waits_for_the_database() {
        let auth = backend("alice", "secret", "key").await;

        assert!(auth.store_refresh_token("token", "alice").await.is_err());
        assert_eq!(auth.load_refresh_token("token").await.expect("load"), None);
        assert!(matches!(
            auth.revoke_refresh_token("token").await,
            Err(AuthError::Backend(_))
        ));
    }
}
