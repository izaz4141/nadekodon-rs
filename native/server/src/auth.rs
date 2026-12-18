//! Nadek's authentication backend over the shared server auth layer.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use nadeko_core::helper::sha256_hex;
use nadeko_core::master_key::KeyBytes;
use nadeko_core::security;
use nadeko_server::auth::{AuthBackend, AuthError, AuthState, REFRESH_EXPIRY_DAYS};
use nadeko_server::cookies::CookieNames;
use nadekodon_core::app_context::AppContext;
use tokio::sync::RwLock;

use crate::server::secure_compare;

const SECONDS_PER_DAY: i64 = 86_400;

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

/// Cookie names used by the Nadek web client.
pub const COOKIE_NAMES: CookieNames = CookieNames {
    jwt: "nadekodon_jwt",
    csrf: "nadekodon_csrf",
    refresh: "nadekodon_refresh",
    secure: true,
};

pub struct NadekoAuth {
    context: Arc<AppContext>,
    api_key: Arc<RwLock<String>>,
    username: Arc<RwLock<String>>,
    password: Arc<RwLock<String>>,
}

impl NadekoAuth {
    pub fn new(
        context: Arc<AppContext>,
        api_key: Arc<RwLock<String>>,
        username: Arc<RwLock<String>>,
        password: Arc<RwLock<String>>,
    ) -> Self {
        Self {
            context,
            api_key,
            username,
            password,
        }
    }

    pub fn auth_state(self) -> AuthState<Self> {
        AuthState::new(Arc::new(self), COOKIE_NAMES)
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
        let username = self.username.read().await.clone();
        let hash = self.password.read().await.clone();

        let matches =
            user == username && security::validate_password(&hash, password).unwrap_or(false);

        Ok(matches.then_some(username))
    }

    async fn principal_from_subject(
        &self,
        subject: &str,
    ) -> Result<Option<Self::Principal>, AuthError> {
        let username = self.username.read().await.clone();
        Ok((subject == username).then_some(username))
    }

    async fn principal_from_api_key(
        &self,
        key: &str,
    ) -> Result<Option<Self::Principal>, AuthError> {
        let matches = {
            let expected = self.api_key.read().await;
            !expected.is_empty() && secure_compare(key, &expected)
        };
        if !matches {
            return Ok(None);
        }

        Ok(Some(self.username.read().await.clone()))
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
            .map_err(|e| AuthError::Backend(e.to_string()))
    }

    async fn load_refresh_token(&self, token: &str) -> Result<Option<String>, AuthError> {
        let Some(db) = self.context.try_db().await else {
            return Ok(None);
        };
        let now = now_secs();
        let extends_to = now + REFRESH_EXPIRY_DAYS as i64 * SECONDS_PER_DAY;

        db.load_refresh_token(&sha256_hex(token), now, extends_to)
            .await
            .map_err(|e| AuthError::Backend(e.to_string()))
    }

    async fn revoke_refresh_token(&self, token: &str) -> Result<(), AuthError> {
        let db = self
            .context
            .try_db()
            .await
            .ok_or_else(|| AuthError::Backend("database is not ready".to_string()))?;

        db.revoke_refresh_token(&sha256_hex(token))
            .await
            .map_err(|e| AuthError::Backend(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nadekodon_core::utils::types::DMSettings;
    use tokio::sync::Notify;

    async fn backend(username: &str, password: &str, api_key: &str) -> NadekoAuth {
        let settings = DMSettings {
            speed_limit: 0,
            download_threads: 1,
            concurrency_limit: 1,
            download_timeout: 1,
            download_retries: 1,
            seeding_ratio: 0.0,
            seeding_time: 0,
            download_dir: ".".to_string(),
            stalled_time: 1,
        };
        let context =
            AppContext::new(reqwest::Client::new(), settings, Arc::new(Notify::new())).await;
        let hash = security::hash_password(password).expect("hash password");
        NadekoAuth::new(
            context,
            Arc::new(RwLock::new(api_key.to_string())),
            Arc::new(RwLock::new(username.to_string())),
            Arc::new(RwLock::new(hash)),
        )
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
