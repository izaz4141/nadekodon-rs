use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use crate::utils::{logger, zip_cache};
use anyhow::{Result, bail};
use nadeko_core::config::{self as shared_config, AppConfig};
use nadeko_core::master_key::KeyBytes;
use nadeko_core::security;
use serde_json::{Map, Value};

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

/// Config keys the server manages but does not encrypt.
///
/// The password is already an Argon2 hash that the Dart client reads directly,
/// so it is hidden from clients instead of being encrypted like a secret.
pub const SERVER_MANAGED_KEYS: &[&str] = &["username", "password"];

/// Returns true when a settings request may write `path`.
pub fn is_writable_setting(path: &str) -> bool {
    shared_config::schema().spec(path).is_some()
        && !shared_config::path_is_secret(path)
        && !shared_config::path_is_device(path)
        && !SERVER_MANAGED_KEYS.contains(&path)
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
    let document = shared_config::merge_into(&defaults, &legacy_value, &defaults);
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

/// Merges a JSON object encoded as text into `value`; non-objects rejected.
pub fn merge_settings_json(value: &mut Value, settings_json: &str) -> Result<()> {
    let patch: Map<String, Value> = serde_json::from_str(settings_json)?;
    let defaults = shared_config::default_settings();
    *value = shared_config::merge_into(value, &Value::Object(patch), &defaults);
    Ok(())
}

/// Reads the on-disk TOML document without decrypting secrets.
pub async fn read_document(path: &Path) -> Result<Value> {
    let contents = tokio::fs::read_to_string(path).await?;
    let document: Value = toml::from_str(&contents)?;
    zip_cache::validate(&document)?;
    Ok(document)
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
    use crate::utils::master_key::key_bytes;
    use serde_json::json;

    const TEST_KEY: &str = "1111111111111111111111111111111111111111111111111111111111111111";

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

        let key = key_bytes(TEST_KEY).expect("key");
        assert!(
            import_legacy(&config_path, Some(&key))
                .await
                .expect("import legacy")
        );
        assert!(home.path().join("config.json.bak").is_file());
        assert!(!home.path().join("config.json").is_file());

        let document = read_document(&config_path).await.expect("read document");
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
        let key = key_bytes(TEST_KEY).expect("key");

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

        let document = read_document(&config_path).await.expect("read document");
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

    #[test]
    fn writable_settings_follow_the_schema() {
        init_defaults().expect("install schema");
        for key in [
            "download_folder",
            "speed_limit",
            "speed_schedule",
            "server_host",
            "server_port",
            "require_login",
        ] {
            assert!(is_writable_setting(key), "`{key}` should be writable");
        }
        for key in [
            "server_api_key",
            "password",
            "username",
            "theme_mode",
            "accounts",
            "retreat_to_tray",
            "schema_version",
            "unknown",
        ] {
            assert!(!is_writable_setting(key), "`{key}` should be rejected");
        }
    }

    #[test]
    fn settings_responses_hide_secrets_devices_and_credentials() {
        init_defaults().expect("install schema");
        let value = serde_json::json!({
            "download_folder": "/downloads",
            "speed_limit": 2.0,
            "server_api_key": "secret",
            "username": "admin",
            "password": "hash",
            "theme_mode": 1,
            "accounts": [{"host": "127.0.0.1", "api_key": "secret"}],
        });

        let settings = shared_config::strip_paths(&value, |path| {
            shared_config::path_is_secret(path)
                || shared_config::path_is_device(path)
                || SERVER_MANAGED_KEYS.contains(&path)
        });

        assert_eq!(settings["download_folder"], "/downloads");
        assert_eq!(settings["speed_limit"], 2.0);
        for key in [
            "server_api_key",
            "username",
            "password",
            "theme_mode",
            "accounts",
        ] {
            assert!(settings.get(key).is_none(), "`{key}` leaked");
        }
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
        let key = key_bytes(TEST_KEY).expect("key");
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
