use std::sync::Arc;
use std::time::Duration;

use nadeko_core::config::{is_local_host, normalize_secret};
use nadeko_core::security::{is_valid_hash, validate_password};
use nadekodon_core::app_context::AppContext;
use nadekodon_core::utils::config as core_config;
use rinf::{DartSignal, RustSignal};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::secret;
use crate::signals::auth::{
    AddAccountRequest, AddAccountResponse, Login, LoginResult, RegenerateApiKeyRequest,
    RegenerateApiKeyResponse, RemoveAccountRequest, RemoveAccountResponse, SignInStoredAccount,
    SignInStoredAccountResult, TestLoginRequest, TestLoginResponse, UpdateCredentialsRequest,
    UpdateCredentialsResponse,
};
use crate::utils::{logger, master_key_or_log};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Deserialize)]
struct SessionTokens {
    access_token: String,
    csrf_token: String,
    #[serde(default)]
    expires_in: u64,
    #[serde(default)]
    refresh_token: String,
    #[serde(default)]
    refresh_expires_in: u64,
}

fn base_url(host: &str, port: u16) -> String {
    let host = host.trim().trim_end_matches('/');
    let base = if host.contains("://") {
        host.to_string()
    } else {
        format!("http://{host}")
    };
    format!("{base}:{port}")
}

fn token_url(host: &str, port: u16) -> String {
    format!("{}/api/nadeko/auth/token", base_url(host, port))
}

fn login_url(host: &str, port: u16) -> String {
    format!("{}/api/nadeko/auth/login", base_url(host, port))
}

fn bare_host(host: &str) -> &str {
    let host = host.trim();
    let host = host
        .strip_prefix("http://")
        .or_else(|| host.strip_prefix("https://"))
        .unwrap_or(host);
    host.split('/').next().unwrap_or(host)
}

fn password_matches(stored: &str, supplied: &str) -> bool {
    let stored = normalize_secret(stored);
    if is_valid_hash(stored) {
        validate_password(stored, supplied).unwrap_or(false)
    } else {
        stored == supplied
    }
}

struct StoredAccount {
    api_key: String,
    username: String,
    label: String,
}

fn find_stored_account(
    value: &Value,
    host: &str,
    port: u16,
    username: &str,
) -> Result<StoredAccount, String> {
    let accounts = value
        .get("accounts")
        .and_then(Value::as_array)
        .ok_or_else(|| "Saved account not found".to_string())?;
    let account = accounts
        .iter()
        .find(|account| {
            let stored_host = account
                .get("host")
                .and_then(Value::as_str)
                .unwrap_or_default();
            stored_host.trim().trim_end_matches('/') == host.trim().trim_end_matches('/')
                && account.get("port").and_then(Value::as_u64) == Some(u64::from(port))
                && account.get("username").and_then(Value::as_str) == Some(username)
        })
        .ok_or_else(|| "Saved account not found".to_string())?;

    let api_key = account
        .get("api_key")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .ok_or_else(|| "Saved account has no stored credential".to_string())?;

    let label = account
        .get("label")
        .and_then(Value::as_str)
        .filter(|label| !label.trim().is_empty())
        .unwrap_or_else(|| account.get("host").and_then(Value::as_str).unwrap_or(host))
        .to_string();

    Ok(StoredAccount {
        api_key: api_key.to_string(),
        username: account
            .get("username")
            .and_then(Value::as_str)
            .unwrap_or(username)
            .to_string(),
        label,
    })
}

fn failure(
    id: String,
    host: String,
    username: String,
    label: String,
    error: String,
    unauthorized: bool,
) -> SignInStoredAccountResult {
    let label = if label.is_empty() { host } else { label };
    SignInStoredAccountResult {
        id,
        success: false,
        unauthorized,
        access_token: secret::String::default(),
        csrf_token: secret::String::default(),
        expires_in: 0,
        refresh_token: secret::String::default(),
        refresh_expires_in: 0,
        username,
        label,
        error: Some(error),
    }
}

fn simple_account_failure(id: String, error: String) -> AddAccountResponse {
    AddAccountResponse {
        id,
        success: false,
        error: Some(error),
    }
}

async fn verify_login(
    context: &AppContext,
    host: &str,
    port: u16,
    username: &str,
    password: &str,
) -> Result<(), String> {
    let response = context
        .client()
        .post(login_url(host, port))
        .basic_auth(username, Some(password))
        .timeout(REQUEST_TIMEOUT)
        .send()
        .await
        .map_err(|e| format!("Connection failed: {e}"))?;

    let status = response.status();
    if status.is_success() {
        Ok(())
    } else if status == reqwest::StatusCode::UNAUTHORIZED
        || status == reqwest::StatusCode::FORBIDDEN
    {
        Err("Invalid credentials".to_string())
    } else {
        Err(format!("Login failed: {status}"))
    }
}

pub async fn handle_login(context: Arc<AppContext>) {
    let receiver = Login::get_dart_signal_receiver();
    while let Some(signal_pack) = receiver.recv().await {
        let msg = signal_pack.message;

        let hash_matches = validate_password(msg.ipass.as_str(), msg.rpass.as_str())
            .unwrap_or(false)
            || validate_password(msg.rpass.as_str(), msg.ipass.as_str()).unwrap_or(false);
        let mut success = hash_matches && msg.iuser == msg.ruser;
        let mut username = msg.iuser.clone();

        if context.is_config_loaded().await {
            let cfg = context.cfg().await.value.clone();
            let stored_username = cfg
                .get("username")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let stored_password = cfg
                .get("password")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if msg.ruser == stored_username && password_matches(stored_password, msg.rpass.as_str())
            {
                success = true;
                username = stored_username.to_string();
            }
        }

        LoginResult {
            id: msg.id,
            success,
            user_id: username.clone(),
            username,
        }
        .send_signal_to_dart();
    }
}

pub async fn handle_sign_in_stored_account(context: Arc<AppContext>) {
    let receiver = SignInStoredAccount::get_dart_signal_receiver();
    while let Some(signal_pack) = receiver.recv().await {
        let msg = signal_pack.message;
        if master_key_or_log(&context).is_none() {
            failure(
                msg.id,
                msg.host,
                msg.username,
                String::new(),
                "Master key is unavailable".to_string(),
                false,
            )
            .send_signal_to_dart();
            continue;
        }
        if !context.is_config_loaded().await {
            failure(
                msg.id,
                msg.host,
                msg.username,
                String::new(),
                "Config is not initialized".to_string(),
                false,
            )
            .send_signal_to_dart();
            continue;
        }

        let cfg = context.cfg().await.value.clone();
        let account = match find_stored_account(&cfg, &msg.host, msg.port, &msg.username) {
            Ok(account) => account,
            Err(error) => {
                failure(msg.id, msg.host, msg.username, String::new(), error, false)
                    .send_signal_to_dart();
                continue;
            }
        };

        let url = token_url(&msg.host, msg.port);
        let response = context
            .client()
            .post(url)
            .header("X-API-Key", &account.api_key)
            .timeout(REQUEST_TIMEOUT)
            .send()
            .await;

        let tokens = match response {
            Ok(response) if response.status().is_success() => {
                match response.json::<SessionTokens>().await {
                    Ok(tokens) => tokens,
                    Err(e) => {
                        failure(
                            msg.id,
                            msg.host,
                            account.username,
                            account.label,
                            format!("Invalid token response: {e}"),
                            false,
                        )
                        .send_signal_to_dart();
                        continue;
                    }
                }
            }
            Ok(response) => {
                let status = response.status();
                failure(
                    msg.id,
                    msg.host,
                    account.username,
                    account.label,
                    format!("Token exchange failed: {status}"),
                    status == reqwest::StatusCode::UNAUTHORIZED
                        || status == reqwest::StatusCode::FORBIDDEN,
                )
                .send_signal_to_dart();
                continue;
            }
            Err(e) => {
                failure(
                    msg.id,
                    msg.host,
                    account.username,
                    account.label,
                    format!("Token exchange failed: {e}"),
                    false,
                )
                .send_signal_to_dart();
                continue;
            }
        };

        SignInStoredAccountResult {
            id: msg.id,
            success: true,
            unauthorized: false,
            access_token: tokens.access_token.into(),
            csrf_token: tokens.csrf_token.into(),
            expires_in: tokens.expires_in,
            refresh_token: tokens.refresh_token.into(),
            refresh_expires_in: tokens.refresh_expires_in,
            username: account.username,
            label: account.label,
            error: None,
        }
        .send_signal_to_dart();
    }
}

pub async fn handle_test_login(context: Arc<AppContext>) {
    let receiver = TestLoginRequest::get_dart_signal_receiver();
    while let Some(signal_pack) = receiver.recv().await {
        let msg = signal_pack.message;
        let result = verify_login(
            &context,
            &msg.host,
            msg.port,
            &msg.username,
            msg.password.as_str(),
        )
        .await;
        let (success, error) = match result {
            Ok(()) => (true, None),
            Err(error) => (false, Some(error)),
        };
        TestLoginResponse {
            id: msg.id,
            success,
            error,
        }
        .send_signal_to_dart();
    }
}

pub async fn handle_add_account(context: Arc<AppContext>) {
    let receiver = AddAccountRequest::get_dart_signal_receiver();
    while let Some(signal_pack) = receiver.recv().await {
        let msg = signal_pack.message;
        if let Err(error) = verify_login(
            &context,
            &msg.host,
            msg.port,
            &msg.username,
            msg.password.as_str(),
        )
        .await
        {
            simple_account_failure(msg.id, error).send_signal_to_dart();
            continue;
        }

        if !context.is_config_loaded().await {
            simple_account_failure(msg.id, "Config is not initialized".to_string())
                .send_signal_to_dart();
            continue;
        }
        let cfg = context.cfg().await;
        if !cfg.writable {
            simple_account_failure(msg.id, "Config is read-only".to_string()).send_signal_to_dart();
            continue;
        }
        let configured_port = cfg
            .value
            .get("server_port")
            .and_then(Value::as_u64)
            .and_then(|port| u16::try_from(port).ok())
            .unwrap_or(8080);
        let local = is_local_host(bare_host(&msg.host)) && configured_port == msg.port;
        if !local {
            simple_account_failure(
                msg.id,
                "Cannot retrieve an API key from a remote server".to_string(),
            )
            .send_signal_to_dart();
            continue;
        }

        let api_key = cfg
            .value
            .get("server_api_key")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|key| !key.is_empty() && !core_config::is_unusable_api_key(key))
            .map(str::to_string);
        let Some(api_key) = api_key else {
            simple_account_failure(msg.id, "Server API key is unavailable".to_string())
                .send_signal_to_dart();
            continue;
        };
        drop(cfg);

        let label = if msg.label.trim().is_empty() {
            msg.host.clone()
        } else {
            msg.label.clone()
        };
        let mut accounts = context
            .cfg()
            .await
            .value
            .get("accounts")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let entry = json!({
            "host": msg.host,
            "port": msg.port,
            "username": msg.username,
            "label": label,
            "api_key": api_key,
        });
        if let Some(index) = accounts.iter().position(|account| {
            account.get("host").and_then(Value::as_str) == Some(msg.host.as_str())
                && account.get("port").and_then(Value::as_u64) == Some(u64::from(msg.port))
                && account.get("username").and_then(Value::as_str) == Some(msg.username.as_str())
        }) {
            accounts[index] = entry;
        } else {
            accounts.push(entry);
        }

        match context
            .update_config(&json!({ "accounts": accounts }))
            .await
        {
            Ok(()) => AddAccountResponse {
                id: msg.id,
                success: true,
                error: None,
            }
            .send_signal_to_dart(),
            Err(e) => {
                logger::error(&format!("Failed to save account: {e:?}"));
                simple_account_failure(msg.id, format!("Failed to save account: {e}"))
                    .send_signal_to_dart();
            }
        }
    }
}

pub async fn handle_remove_account(context: Arc<AppContext>) {
    let receiver = RemoveAccountRequest::get_dart_signal_receiver();
    while let Some(signal_pack) = receiver.recv().await {
        let msg = signal_pack.message;
        if !context.is_config_loaded().await {
            RemoveAccountResponse {
                id: msg.id,
                success: false,
                error: Some("Config is not initialized".to_string()),
            }
            .send_signal_to_dart();
            continue;
        }
        let accounts: Vec<Value> = context
            .cfg()
            .await
            .value
            .get("accounts")
            .and_then(Value::as_array)
            .map(|accounts| {
                accounts
                    .iter()
                    .filter(|account| {
                        !(account.get("host").and_then(Value::as_str) == Some(msg.host.as_str())
                            && account.get("port").and_then(Value::as_u64)
                                == Some(u64::from(msg.port))
                            && account.get("username").and_then(Value::as_str)
                                == Some(msg.username.as_str()))
                    })
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();

        match context
            .update_config(&json!({ "accounts": accounts }))
            .await
        {
            Ok(()) => RemoveAccountResponse {
                id: msg.id,
                success: true,
                error: None,
            }
            .send_signal_to_dart(),
            Err(e) => RemoveAccountResponse {
                id: msg.id,
                success: false,
                error: Some(e.to_string()),
            }
            .send_signal_to_dart(),
        }
    }
}

pub async fn handle_update_credentials(context: Arc<AppContext>) {
    let receiver = UpdateCredentialsRequest::get_dart_signal_receiver();
    while let Some(signal_pack) = receiver.recv().await {
        let msg = signal_pack.message;
        if !context.is_config_loaded().await {
            UpdateCredentialsResponse {
                id: msg.id,
                success: false,
                error: Some("Config is not initialized".to_string()),
            }
            .send_signal_to_dart();
            continue;
        }
        let cfg = context.cfg().await;
        if !cfg.writable {
            UpdateCredentialsResponse {
                id: msg.id,
                success: false,
                error: Some("Config is read-only".to_string()),
            }
            .send_signal_to_dart();
            continue;
        }
        let stored_password = cfg
            .value
            .get("password")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if !password_matches(stored_password, msg.current_password.as_str()) {
            UpdateCredentialsResponse {
                id: msg.id,
                success: false,
                error: Some("Current password is incorrect".to_string()),
            }
            .send_signal_to_dart();
            continue;
        }
        drop(cfg);

        let mut patch = serde_json::Map::new();
        if let Some(username) = &msg.new_username {
            let username = username.trim();
            if username.is_empty() {
                UpdateCredentialsResponse {
                    id: msg.id,
                    success: false,
                    error: Some("Username cannot be empty".to_string()),
                }
                .send_signal_to_dart();
                continue;
            }
            patch.insert("username".to_string(), json!(username));
        }
        if let Some(password) = &msg.new_password
            && !password.as_str().is_empty()
        {
            patch.insert("password".to_string(), json!(password.as_str()));
        }
        if let Some(port) = msg.server_port {
            patch.insert("server_port".to_string(), json!(port));
        }

        let result = if patch.is_empty() {
            Ok(())
        } else {
            context.update_config(&Value::Object(patch)).await
        };
        match result {
            Ok(()) => UpdateCredentialsResponse {
                id: msg.id,
                success: true,
                error: None,
            }
            .send_signal_to_dart(),
            Err(e) => UpdateCredentialsResponse {
                id: msg.id,
                success: false,
                error: Some(e.to_string()),
            }
            .send_signal_to_dart(),
        }
    }
}

pub async fn handle_regenerate_api_key(context: Arc<AppContext>) {
    let receiver = RegenerateApiKeyRequest::get_dart_signal_receiver();
    while let Some(signal_pack) = receiver.recv().await {
        let msg = signal_pack.message;
        if !context.is_config_loaded().await {
            RegenerateApiKeyResponse {
                id: msg.id,
                success: false,
                error: Some("Config is not initialized".to_string()),
            }
            .send_signal_to_dart();
            continue;
        }
        if !context.cfg().await.writable {
            RegenerateApiKeyResponse {
                id: msg.id,
                success: false,
                error: Some("Config is read-only".to_string()),
            }
            .send_signal_to_dart();
            continue;
        }
        let key = Uuid::new_v4().to_string();
        match context
            .update_config(&json!({ "server_api_key": key }))
            .await
        {
            Ok(()) => RegenerateApiKeyResponse {
                id: msg.id,
                success: true,
                error: None,
            }
            .send_signal_to_dart(),
            Err(e) => RegenerateApiKeyResponse {
                id: msg.id,
                success: false,
                error: Some(e.to_string()),
            }
            .send_signal_to_dart(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{bare_host, base_url, token_url};

    #[test]
    fn token_url_adds_scheme_and_port_to_bare_host() {
        assert_eq!(
            token_url("127.0.0.1", 8080),
            "http://127.0.0.1:8080/api/nadeko/auth/token"
        );
    }

    #[test]
    fn token_url_keeps_existing_scheme() {
        assert_eq!(
            token_url("https://example.com", 443),
            "https://example.com:443/api/nadeko/auth/token"
        );
    }

    #[test]
    fn token_url_trims_trailing_slashes_before_port() {
        assert_eq!(
            token_url("https://example.com/", 8080),
            "https://example.com:8080/api/nadeko/auth/token"
        );
    }

    #[test]
    fn bare_host_strips_scheme_and_path() {
        assert_eq!(bare_host("http://127.0.0.1/"), "127.0.0.1");
        assert_eq!(base_url("localhost", 8080), "http://localhost:8080");
    }
}
