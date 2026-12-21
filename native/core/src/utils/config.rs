//! Nadek's settings policy over the shared config engine.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use crate::utils::{logger, zip_cache};
use anyhow::{Result, bail};
use nadeko_core::config::{self as shared_config, AppConfig};
use nadeko_core::master_key::KeyBytes;
use nadeko_core::security;
use serde_json::Value;

/// The settings schema, embedded at compile time.
const SETTINGS_SCHEMA_TOML: &str = include_str!("../../../../assets/docs/settings_schema.toml");

const NADEKO_ENV: shared_config::ConfigEnv = shared_config::ConfigEnv {
    prefix: "NADEKO",
    mappings: &[
        ("NADEKO_SERVER_HOST", "server_host"),
        ("NADEKO_SERVER_API_KEY", "server_api_key"),
        ("NADEKO_USERNAME", "username"),
        ("NADEKO_PASSWORD", "password"),
    ],
};

static INIT: OnceLock<Result<(), String>> = OnceLock::new();

/// Installs Nadek's schema and environment mappings once per process.
///
/// Repeated calls return the first result, so the hub and tests can call it
/// without racing.
pub fn init_defaults() -> Result<(), String> {
    INIT.get_or_init(|| {
        shared_config::init(
            shared_config::ConfigSchema {
                toml: SETTINGS_SCHEMA_TOML,
            },
            NADEKO_ENV,
        )
    })
    .clone()
}

/// Sample API key from the legacy defaults; never a usable credential.
pub const SAMPLE_API_KEY: &str = "aReallylongR4ndomsTring";

/// Returns true when a stored API key is blank, the legacy sample, or still in
/// the encrypted `NDK:` form, so it must be regenerated.
pub fn is_unusable_api_key(raw: &str) -> bool {
    let raw = shared_config::normalize_secret(raw);
    raw.is_empty() || raw == SAMPLE_API_KEY || raw.starts_with("NDK:")
}

/// Merges `incoming` into `current` with Nadek's array policy.
pub fn merge_config(current: &Value, incoming: &Value, default: &Value) -> Value {
    shared_config::merge_into_with(current, incoming, default, Some(merge_config_array))
}

fn merge_config_array(path: &str, current: &[Value], incoming: &[Value]) -> Option<Vec<Value>> {
    (path == "accounts").then(|| merge_accounts(current, incoming))
}

/// Merges accounts by host, port and username, keeping a stored nonempty
/// `api_key` when the incoming account omits or blanks it. Accounts missing
/// from `incoming` are deleted; an explicit nonempty incoming key replaces the
/// stored one.
fn merge_accounts(current: &[Value], incoming: &[Value]) -> Vec<Value> {
    incoming
        .iter()
        .map(|account| {
            let Some(prior) = retained_account(current, account) else {
                return account.clone();
            };
            let incoming_key = account.get("api_key").and_then(Value::as_str).unwrap_or("");
            if !incoming_key.trim().is_empty() {
                return account.clone();
            }
            let prior_key = prior.get("api_key").and_then(Value::as_str).unwrap_or("");
            if prior_key.is_empty() {
                return account.clone();
            }
            let mut account = account.clone();
            if let Some(map) = account.as_object_mut() {
                map.insert("api_key".to_string(), Value::String(prior_key.to_string()));
            }
            account
        })
        .collect()
}

/// Finds the single stored account that `account` refers to, or `None` when the
/// identity is missing or ambiguous.
fn retained_account<'a>(current: &'a [Value], account: &Value) -> Option<&'a Value> {
    let host = account.get("host").and_then(Value::as_str);
    let port = account.get("port");
    let username = account.get("username").and_then(Value::as_str);
    let mut matches = current.iter().filter(|prior| {
        prior.get("host").and_then(Value::as_str) == host
            && prior.get("port") == port
            && prior.get("username").and_then(Value::as_str) == username
    });
    let first = matches.next()?;
    if matches.next().is_some() {
        None
    } else {
        Some(first)
    }
}

/// Loads the config file at `path`, decrypting secrets in memory.
pub async fn load_config(path: String, key: Option<&KeyBytes>) -> Result<Arc<AppConfig>> {
    let config = shared_config::load_config(path, key).await?;
    zip_cache::validate(&config.value)?;
    Ok(config)
}

/// Loads the config at `path`, importing legacy JSON or bootstrapping embedded
/// defaults when the TOML document is missing. Returns `(config, first_run)`.
pub async fn load_or_bootstrap(
    path: String,
    key: Option<&KeyBytes>,
) -> Result<(Arc<AppConfig>, bool)> {
    let config_path = PathBuf::from(&path);

    if config_path.is_file() {
        match load_config(path.clone(), key).await {
            Ok(config) => return Ok((config, false)),
            Err(error) if shared_config::is_unusable_config(&error) => {
                let mtime = shared_config::config_file_mtime(&config_path)
                    .await
                    .unwrap_or(0);
                logger::error(&format!(
                    "Config at {} is unusable, running on defaults: {error}",
                    config_path.display()
                ));
                return Ok((shared_config::readonly_default_config(path, mtime), false));
            }
            Err(error) => return Err(error),
        }
    }

    match import_legacy(&config_path, key).await {
        Ok(true) => {
            logger::info(&format!(
                "Imported the legacy config into {}",
                config_path.display()
            ));
            return load_config(path, key).await.map(|config| (config, true));
        }
        Ok(false) => {}
        Err(error) => logger::warn(&format!("Could not import the legacy config: {error}")),
    }

    Ok((shared_config::load_default_config(path).await?, true))
}

/// Converts a pre-TOML flat `config.json` into the schema document, encrypting
/// secrets with `key`, then keeps the old file as `config.json.bak`.
pub async fn import_legacy(config_path: &Path, key: Option<&KeyBytes>) -> Result<bool> {
    let Some(home) = config_path.parent().and_then(Path::parent) else {
        return Ok(false);
    };
    let legacy = home.join("config.json");
    if !legacy.is_file() {
        return Ok(false);
    }

    let Some(key) = key else {
        bail!("a master key is required to import {}", legacy.display());
    };

    let raw = tokio::fs::read_to_string(&legacy).await?;
    let mut legacy_value: Value = serde_json::from_str(&raw)?;
    if !legacy_value.is_object() {
        bail!("legacy config is not a JSON object");
    }
    if let Some(map) = legacy_value.as_object_mut() {
        map.remove("encrypted_api_key");
        if map.get("server_api_key").and_then(Value::as_str) == Some(SAMPLE_API_KEY) {
            map.insert("server_api_key".to_string(), Value::String(String::new()));
        }
    }

    let defaults = shared_config::default_settings();
    let document = merge_config(&defaults, &legacy_value, &defaults);
    save_config(config_path, &document, key).await?;

    let backup = legacy.with_extension("json.bak");
    if let Err(error) = tokio::fs::rename(&legacy, &backup).await {
        logger::warn(&format!(
            "Could not keep the legacy config as {}: {error}",
            backup.display()
        ));
    }
    Ok(true)
}

/// Persists `settings` to `path`, hashing passwords and encrypting secrets.
pub async fn save_config(path: &Path, settings: &Value, key: &KeyBytes) -> Result<()> {
    zip_cache::validate(settings)?;
    let mut document = settings.clone();
    if let Some(password) = document.get("password").and_then(Value::as_str)
        && !password.is_empty()
        && !security::is_valid_hash(password)
    {
        document["password"] = Value::String(security::hash_password(password)?);
    }

    let text = shared_config::config_to_toml(&document, key)?;
    write_atomic(path, &text).await
}

/// Writes `contents` to `path` atomically (temp file + rename).
async fn write_atomic(path: &Path, contents: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let mut tmp_name = path.as_os_str().to_owned();
    tmp_name.push(".tmp");
    let tmp_path = PathBuf::from(tmp_name);
    tokio::fs::write(&tmp_path, contents).await?;
    tokio::fs::rename(&tmp_path, path).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use nadeko_core::master_key::MasterKey;
    use nadeko_core::master_key::MasterKeySlot;
    use serde_json::json;

    const TEST_KEY: &str = "1111111111111111111111111111111111111111111111111111111111111111";

    fn test_key() -> KeyBytes {
        let key = MasterKey::from_hex(TEST_KEY).expect("valid key");
        let slot = MasterKeySlot::new();
        slot.set(key).expect("empty slot");
        slot.bytes().expect("key")
    }

    async fn read_document(path: &Path) -> Value {
        let contents = tokio::fs::read_to_string(path).await.expect("read config");
        toml::from_str(&contents).expect("parse config")
    }

    #[test]
    fn schema_defaults_match_the_legacy_document() {
        init_defaults().expect("install schema");
        let defaults = nadeko_core::config::default_settings();
        let legacy: Value =
            serde_json::from_str(include_str!("../../../../assets/docs/default.json"))
                .expect("parse legacy defaults");

        for (key, value) in legacy.as_object().expect("legacy defaults are an object") {
            if key == "server_api_key" {
                continue;
            }
            assert_eq!(
                defaults.get(key),
                Some(value),
                "default mismatch for `{key}`"
            );
        }
    }

    #[tokio::test]
    async fn legacy_json_is_imported_once_and_kept_as_backup() {
        init_defaults().expect("install schema");
        let home = tempfile::tempdir().expect("temp home");
        let config_path = home.path().join("config").join("config.toml");
        tokio::fs::create_dir_all(config_path.parent().expect("config parent"))
            .await
            .expect("create config dir");
        tokio::fs::write(
            home.path().join("config.json"),
            r#"{"server_host":"10.0.0.1","username":"bob","server_api_key":"plain","speed_limit":2.5}"#,
        )
        .await
        .expect("write legacy config");

        let key = test_key();
        assert!(
            import_legacy(&config_path, Some(&key))
                .await
                .expect("import legacy")
        );
        assert!(home.path().join("config.json.bak").is_file());
        assert!(!home.path().join("config.json").is_file());

        let document = read_document(&config_path).await;
        assert_eq!(document["server_host"], "10.0.0.1");
        assert_eq!(document["username"], "bob");
        assert_eq!(document["speed_limit"], 2.5);
        assert!(
            document["server_api_key"]
                .as_str()
                .expect("api key")
                .starts_with("NDK:")
        );

        let loaded = load_config(config_path.to_string_lossy().into_owned(), Some(&key))
            .await
            .expect("load config");
        assert_eq!(loaded.value["server_api_key"], "plain");
    }

    #[tokio::test]
    async fn save_and_load_round_trip_secrets_arrays_and_passwords() {
        init_defaults().expect("install schema");
        let home = tempfile::tempdir().expect("temp home");
        let config_path = home.path().join("config").join("config.toml");
        let key = test_key();

        let settings = json!({
            "username": "alice",
            "password": "secret",
            "server_api_key": "api-key",
            "speed_schedule": [
                {
                    "start_hour": 1,
                    "start_minute": 2,
                    "end_hour": 3,
                    "end_minute": 4,
                    "speed_limit": 5.0
                }
            ],
            "accounts": [
                {
                    "host": "example.test",
                    "port": 9090,
                    "api_key": "account-key",
                    "username": "carol",
                    "label": "primary"
                }
            ]
        });

        save_config(&config_path, &settings, &key)
            .await
            .expect("save config");

        let document = read_document(&config_path).await;
        assert_eq!(document["speed_schedule"][0]["start_hour"], 1);
        assert_eq!(document["accounts"][0]["host"], "example.test");
        assert!(
            document["accounts"][0]["api_key"]
                .as_str()
                .expect("account api key")
                .starts_with("NDK:")
        );
        assert_ne!(document["password"], "secret");

        let loaded = load_config(config_path.to_string_lossy().into_owned(), Some(&key))
            .await
            .expect("load config");
        assert_eq!(loaded.value["server_api_key"], "api-key");
        assert_eq!(loaded.value["accounts"][0]["api_key"], "account-key");
        assert_eq!(loaded.value["speed_schedule"][0]["end_minute"], 4);
        assert!(nadeko_core::security::is_valid_hash(
            loaded.value["password"].as_str().expect("password")
        ));
    }

    #[test]
    fn merging_accounts_preserves_api_keys() {
        init_defaults().expect("install schema");
        let default = nadeko_core::config::default_settings();
        let mut current = default.clone();
        current["accounts"] = json!([
            {
                "host": "127.0.0.1",
                "port": 8080,
                "username": "alice",
                "label": "alice",
                "api_key": "alice-secret"
            },
            {
                "host": "127.0.0.1",
                "port": 8080,
                "username": "bob",
                "label": "bob",
                "api_key": "bob-secret"
            }
        ]);

        let incoming = json!({
            "accounts": [
                {
                    "host": "127.0.0.1",
                    "port": 8080,
                    "username": "alice",
                    "label": "alice updated"
                },
                {
                    "host": "127.0.0.1",
                    "port": 8080,
                    "username": "bob",
                    "label": "bob",
                    "api_key": ""
                },
                {
                    "host": "10.0.0.5",
                    "port": 8080,
                    "username": "carol",
                    "label": "carol",
                    "api_key": ""
                }
            ]
        });

        let merged = merge_config(&current, &incoming, &default);
        let accounts = merged["accounts"].as_array().expect("accounts");
        assert_eq!(accounts.len(), 3);
        assert_eq!(accounts[0]["api_key"], "alice-secret");
        assert_eq!(accounts[0]["label"], "alice updated");
        assert_eq!(accounts[1]["api_key"], "bob-secret");
        assert_eq!(accounts[2]["api_key"], "");
    }

    #[test]
    fn merging_accounts_replaces_explicit_keys_and_deletes_missing_accounts() {
        init_defaults().expect("install schema");
        let default = nadeko_core::config::default_settings();
        let mut current = default.clone();
        current["accounts"] = json!([
            {
                "host": "127.0.0.1",
                "port": 8080,
                "username": "alice",
                "api_key": "old"
            },
            {
                "host": "127.0.0.1",
                "port": 8080,
                "username": "bob",
                "api_key": "removed"
            }
        ]);
        let incoming = json!({
            "accounts": [
                {
                    "host": "127.0.0.1",
                    "port": 8080,
                    "username": "alice",
                    "api_key": "new"
                }
            ]
        });

        let merged = merge_config(&current, &incoming, &default);
        let accounts = merged["accounts"].as_array().expect("accounts");
        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts[0]["username"], "alice");
        assert_eq!(accounts[0]["api_key"], "new");
    }

    #[test]
    fn environment_mappings_target_flat_config_keys() {
        init_defaults().expect("install schema");
        for mapping in [
            ("NADEKO_SERVER_HOST", "server_host"),
            ("NADEKO_SERVER_API_KEY", "server_api_key"),
            ("NADEKO_USERNAME", "username"),
            ("NADEKO_PASSWORD", "password"),
        ] {
            assert!(
                NADEKO_ENV.mappings.contains(&mapping),
                "missing mapping for {mapping:?}"
            );
        }
        assert!(
            !NADEKO_ENV
                .mappings
                .iter()
                .any(|(_, path)| *path == "server_port"),
            "NADEKO_SERVER_PORT is resolved separately"
        );
    }

    #[tokio::test]
    async fn malformed_config_falls_back_to_read_only_defaults() {
        init_defaults().expect("install schema");
        let home = tempfile::tempdir().expect("temp home");
        let config_path = home.path().join("config").join("config.toml");
        tokio::fs::create_dir_all(config_path.parent().expect("config parent"))
            .await
            .expect("create config dir");
        tokio::fs::write(&config_path, "[[[not toml")
            .await
            .expect("write broken config");

        let (config, first_run) =
            load_or_bootstrap(config_path.to_string_lossy().into_owned(), None)
                .await
                .expect("bootstrap read-only defaults");

        assert!(!first_run);
        assert!(!config.writable);
        assert_eq!(config.value["server_port"], 8080);
        assert_eq!(
            tokio::fs::read_to_string(&config_path)
                .await
                .expect("read config"),
            "[[[not toml"
        );
    }

    #[tokio::test]
    async fn oversized_zip_cache_ttl_is_rejected_on_save_and_load() {
        init_defaults().expect("install schema");
        let home = tempfile::tempdir().expect("temp home");
        let config_path = home.path().join("config").join("config.toml");
        let key = test_key();
        let oversized = zip_cache::MAX_DOWNLOAD_ZIP_CACHE_TTL_SECS + 1;

        let save_error = save_config(
            &config_path,
            &json!({ zip_cache::DOWNLOAD_ZIP_CACHE_TTL_KEY: oversized }),
            &key,
        )
        .await
        .expect_err("oversized ttl must not be saved");
        assert!(
            save_error
                .to_string()
                .contains(zip_cache::DOWNLOAD_ZIP_CACHE_TTL_KEY)
        );
        assert!(!config_path.exists());

        tokio::fs::create_dir_all(config_path.parent().expect("config parent"))
            .await
            .expect("create config dir");
        tokio::fs::write(
            &config_path,
            format!("{} = {oversized}\n", zip_cache::DOWNLOAD_ZIP_CACHE_TTL_KEY),
        )
        .await
        .expect("write config");

        let load_error = load_config(config_path.to_string_lossy().into_owned(), Some(&key))
            .await
            .map(|_| ())
            .expect_err("oversized ttl must not load");
        assert!(
            load_error
                .to_string()
                .contains(zip_cache::DOWNLOAD_ZIP_CACHE_TTL_KEY)
        );
    }
}
