use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use nadeko_core::config::{
    AppConfig, config_file_mtime, default_settings, environment_server_port, is_local_host,
    is_unusable_config, load_config, path_is_secret, readonly_default_config, strip_paths,
};
use nadeko_core::master_key::{KeyBytes, MasterKey, MasterKeyError, MasterKeySlot};
use nadeko_core::security;
use serde_json::{Value, json};
use tokio::sync::{Notify, OnceCell, RwLock, broadcast, watch};
use uuid::Uuid;

use crate::downloader::manager::DownloadManager;
use crate::utils::config;
use crate::utils::database::DatabaseManager;
use crate::utils::logger;
use crate::utils::paths;
use crate::utils::types::DMSettings;

#[derive(Debug)]
pub struct OperationSignals {
    pub restart_server: Arc<Notify>,
    shutdown: watch::Sender<bool>,
    pub database_done: Arc<Notify>,
}

impl OperationSignals {
    pub fn new() -> Self {
        let (shutdown, _) = watch::channel(false);
        Self {
            restart_server: Arc::new(Notify::new()),
            shutdown,
            database_done: Arc::new(Notify::new()),
        }
    }

    pub fn request_restart(&self) {
        self.restart_server.notify_waiters();
    }

    pub fn request_shutdown(&self) {
        self.shutdown.send_replace(true);
    }

    pub fn shutdown_requested(&self) -> bool {
        *self.shutdown.borrow()
    }

    pub async fn wait_for_shutdown(&self) {
        let mut shutdown = self.shutdown.subscribe();
        if *shutdown.borrow() {
            return;
        }
        let _ = shutdown.changed().await;
    }
}

impl Default for OperationSignals {
    fn default() -> Self {
        Self::new()
    }
}

struct ArchiveCache {
    cache: Arc<nadeko_server::attachment::ZipCache>,
    dir: tempfile::TempDir,
}

pub struct AppContext {
    db: OnceCell<Arc<DatabaseManager>>,
    client: reqwest::Client,
    config: Arc<RwLock<Option<Arc<AppConfig>>>>,
    pub operation_signals: Arc<OperationSignals>,
    pub version: OnceCell<String>,
    master_key: MasterKeySlot,
    dm: Arc<RwLock<Option<Arc<DownloadManager>>>>,
    archive_cache: Arc<OnceCell<ArchiveCache>>,
    add_download_tx: broadcast::Sender<crate::signals::AddDownloadRequest>,
}

impl fmt::Debug for AppContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppContext")
            .field("operation_signals", &self.operation_signals)
            .finish()
    }
}

impl AppContext {
    pub fn new(client: reqwest::Client) -> Arc<Self> {
        let (add_download_tx, _) = broadcast::channel(16);
        Arc::new(AppContext {
            db: OnceCell::new(),
            client,
            config: Arc::new(RwLock::new(None)),
            operation_signals: Arc::new(OperationSignals::new()),
            version: OnceCell::new(),
            master_key: MasterKeySlot::new(),
            dm: Arc::new(RwLock::new(None)),
            archive_cache: Arc::new(OnceCell::new()),
            add_download_tx,
        })
    }

    pub fn subscribe_add_download(
        &self,
    ) -> broadcast::Receiver<crate::signals::AddDownloadRequest> {
        self.add_download_tx.subscribe()
    }

    pub fn notify_add_download(&self, request: crate::signals::AddDownloadRequest) {
        let _ = self.add_download_tx.send(request);
    }

    pub async fn version(&self) -> &str {
        self.version
            .get_or_init(|| async {
                if let Ok(content) = std::fs::read_to_string("./assets/docs/pubspec.yaml") {
                    let (version, build) = crate::utils::version::parse_pubspec_version(&content);
                    if let Some(version) = version {
                        return match build {
                            Some(build) => format!("{}+{}", version, build),
                            None => version,
                        };
                    }
                }
                "Unknown".to_string()
            })
            .await
    }

    pub fn client(&self) -> &reqwest::Client {
        &self.client
    }

    /// Stores the process-wide master key. Succeeds when no key is set or when
    /// the supplied key matches the stored one; a different key is rejected.
    pub fn set_master_key(&self, key: MasterKey) -> Result<(), MasterKeyError> {
        self.master_key.install(key)
    }

    /// Returns a zeroized-on-drop copy of the master key for use across an
    /// `await`.
    pub fn master_key_bytes(&self) -> Result<KeyBytes, MasterKeyError> {
        self.master_key.bytes()
    }

    pub fn has_master_key(&self) -> bool {
        self.master_key.is_set()
    }

    /// Reports whether the installed key equals `key`.
    pub fn master_key_matches(&self, key: &MasterKey) -> bool {
        self.master_key.matches(key)
    }

    pub async fn db(&self) -> Arc<DatabaseManager> {
        self.db
            .get()
            .unwrap_or_else(|| {
                let bt = std::backtrace::Backtrace::force_capture();
                panic!("DatabaseManager not initialized; called from:\n{bt}")
            })
            .clone()
    }

    /// Database handle when [`Self::init_database`] has completed.
    pub async fn try_db(&self) -> Option<Arc<DatabaseManager>> {
        self.db.get().cloned()
    }

    /// Returns the download manager, creating it from the current config on
    /// first use.
    pub async fn dm(self: &Arc<Self>) -> Arc<DownloadManager> {
        if let Some(dm) = self.dm.read().await.clone() {
            return dm;
        }

        let mut write = self.dm.write().await;
        if let Some(dm) = write.clone() {
            return dm;
        }

        let value = self
            .config
            .read()
            .await
            .as_ref()
            .map(|config| config.value.clone())
            .unwrap_or_else(default_settings);
        let settings = dm_settings(&value);
        let dm = DownloadManager::new(self.client.clone(), settings, Arc::downgrade(self));
        let torrent_dir = PathBuf::from(format!("{}/config/torrent_data", paths::nadeko_home()));
        dm.init_torrent_session(torrent_dir).await;
        *write = Some(dm.clone());
        dm
    }

    async fn apply_dm_settings(&self, value: &Value) {
        let dm = self.dm.read().await.clone();
        if let Some(dm) = dm
            && let Err(error) = dm.update_settings(dm_settings(value)).await
        {
            logger::error(&format!("Failed to apply download settings: {error:?}"));
        }
    }

    pub async fn is_config_loaded(&self) -> bool {
        self.config.read().await.is_some()
    }

    pub async fn cfg(&self) -> Arc<AppConfig> {
        let current = self
            .config
            .read()
            .await
            .as_ref()
            .unwrap_or_else(|| {
                let bt = std::backtrace::Backtrace::force_capture();
                panic!("No config loaded; called from:\n{bt}")
            })
            .clone();
        let current_path = current.path.clone();
        let current_mtime = current.mtime;

        let observed_mtime = config_file_mtime(&current_path).await;

        let need_reload = match observed_mtime {
            Some(mtime) => mtime != current_mtime,
            None => {
                if !current.writable && current_mtime != 0 {
                    let refreshed =
                        readonly_default_config(current_path.to_string_lossy().into_owned(), 0);
                    *self.config.write().await = Some(refreshed.clone());
                    self.apply_cached_ttl(&refreshed).await;
                    return refreshed;
                }
                false
            }
        };

        if !need_reload {
            return current;
        }

        let mut write = self.config.write().await;
        let key = self.master_key_bytes().ok();
        match load_config(current_path.to_string_lossy().into_owned(), key.as_ref()).await {
            Ok(new_config) => {
                *write = Some(new_config.clone());
                self.apply_cached_ttl(&new_config).await;
                self.apply_dm_settings(&new_config.value).await;
                new_config
            }
            Err(e) => {
                logger::error(&format!("Failed to reload config: {}", e));
                if is_unusable_config(&e) {
                    let rejected = readonly_default_config(
                        current_path.to_string_lossy().into_owned(),
                        observed_mtime.unwrap_or(0),
                    );
                    *write = Some(rejected.clone());
                    self.apply_cached_ttl(&rejected).await;
                    rejected
                } else {
                    current
                }
            }
        }
    }

    /// Loads the config file at `path`, or bootstraps a default config when the
    /// file is missing. Returns `true` when a default config was created
    /// (first run). An existing file that cannot be read or parsed is never
    /// overwritten: the process runs on read-only defaults instead.
    pub async fn init_config(&self, path: String) -> Result<bool> {
        let key = self.master_key_bytes().ok();
        let (app_config, is_first_run) = config::load_or_bootstrap(path, key.as_ref()).await?;
        *self.config.write().await = Some(app_config.clone());
        self.apply_cached_ttl(&app_config).await;
        self.apply_dm_settings(&app_config.value).await;
        self.normalize_credentials().await?;
        Ok(is_first_run)
    }

    /// Ensures the stored server credentials are usable: a non-empty username,
    /// a hashed password and a generated API key when none is stored.
    async fn normalize_credentials(&self) -> Result<()> {
        let app_config = self.cfg().await;
        if !app_config.writable || !self.has_master_key() {
            return Ok(());
        }

        let mut patch = serde_json::Map::new();

        let username = app_config
            .value
            .get("username")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if username.is_empty() {
            patch.insert("username".to_string(), json!("admin"));
        }

        let password = app_config
            .value
            .get("password")
            .and_then(Value::as_str)
            .unwrap_or("");
        let hashes_empty = security::is_valid_hash(password)
            && security::validate_password(password, "").unwrap_or(false);
        if !security::is_valid_hash(password) || hashes_empty {
            let password = if password.trim().is_empty() || hashes_empty {
                "admin"
            } else {
                password
            };
            patch.insert("password".to_string(), json!(password));
        }

        let api_key = app_config
            .value
            .get("server_api_key")
            .and_then(Value::as_str)
            .unwrap_or("");
        if config::is_unusable_api_key(api_key) {
            patch.insert(
                "server_api_key".to_string(),
                json!(Uuid::new_v4().to_string()),
            );
        }

        if patch.is_empty() {
            return Ok(());
        }

        self.update_config(&Value::Object(patch)).await
    }

    /// Returns the current config with secrets stripped, suitable for sending
    /// to the client.
    pub async fn client_config(&self) -> Value {
        strip_paths(&self.cfg().await.value, path_is_secret)
    }

    /// Merges `partial` into the current config and persists it.
    ///
    /// Objects merge recursively, arrays replace wholesale except accounts,
    /// which keep a stored API key when the incoming account omits or blanks
    /// it, and `null` resets a path to its schema default. An empty string for
    /// a secret path is dropped, so a partial save can't wipe a stored
    /// credential.
    pub async fn update_config(&self, partial: &Value) -> Result<()> {
        let current = self.cfg().await.value.clone();

        let mut incoming = partial.clone();
        for (path, spec) in &nadeko_core::config::schema().entries {
            if !spec.secret {
                continue;
            }
            let empty = incoming
                .get(path)
                .and_then(|v| v.as_str())
                .map(|s| s.trim().is_empty())
                .unwrap_or(false);
            if empty && let Some(map) = incoming.as_object_mut() {
                map.remove(path);
            }
        }

        let mut merged = config::merge_config(&current, &incoming, &default_settings());

        if let Some(new_port) = incoming.get("server_port").and_then(Value::as_u64) {
            let host = incoming
                .get("server_host")
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| {
                    current
                        .get("server_host")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                })
                .unwrap_or_default();
            let old_port = current
                .get("server_port")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let effective_port = environment_server_port().unwrap_or(new_port);
            if is_local_host(&host)
                && effective_port != old_port
                && let Some(accounts) = merged.get_mut("accounts").and_then(Value::as_array_mut)
            {
                for account in accounts.iter_mut() {
                    let local = account
                        .get("host")
                        .and_then(Value::as_str)
                        .map(is_local_host)
                        .unwrap_or(false);
                    if local {
                        account["port"] = json!(effective_port);
                    }
                }
            }
        }

        self.save_config(&merged).await
    }

    pub async fn save_config(&self, settings: &Value) -> Result<()> {
        let app_config = self
            .config
            .read()
            .await
            .clone()
            .ok_or_else(|| anyhow::anyhow!("Config not initialized"))?;

        if !app_config.writable {
            logger::warn("Config is read-only; skipping save");
            return Ok(());
        }

        let master_key = self.master_key_bytes()?;
        config::save_config(&app_config.path, settings, &master_key).await?;

        let new_config = load_config(
            app_config.path.to_string_lossy().into_owned(),
            Some(&master_key),
        )
        .await?;
        *self.config.write().await = Some(new_config.clone());
        self.apply_cached_ttl(&new_config).await;
        self.apply_dm_settings(&new_config.value).await;
        Ok(())
    }

    /// Shared download archive cache in a process-private temp directory,
    /// created with the configured TTL on first use.
    async fn zip_cache(&self) -> Result<&ArchiveCache> {
        let config = self.config.read().await;
        let ttl = match config.as_ref() {
            Some(config) => crate::utils::zip_cache::duration(&config.value)?,
            None => None,
        };
        let cache = self
            .archive_cache
            .get_or_try_init(|| async {
                let dir = tempfile::Builder::new()
                    .prefix("nadekodon-download-zips-")
                    .tempdir()?;
                let cache = Arc::new(nadeko_server::attachment::ZipCache::new(dir.path(), ttl)?);
                Ok::<_, anyhow::Error>(ArchiveCache { cache, dir })
            })
            .await?;
        Ok(cache)
    }

    /// Builds or returns the cached archive for download `id`.
    ///
    /// Rejects sources that overlap the archive cache directory so an archive
    /// cannot include itself while it is being written.
    pub async fn get_or_build_archive(
        &self,
        id: Uuid,
        source: &Path,
    ) -> Result<nadeko_server::attachment::CachedArtifact> {
        let archive_cache = self.zip_cache().await?;
        let canonical_source = tokio::fs::canonicalize(source).await?;
        let canonical_cache = tokio::fs::canonicalize(archive_cache.dir.path()).await?;
        if canonical_source.starts_with(&canonical_cache)
            || canonical_cache.starts_with(&canonical_source)
        {
            anyhow::bail!(
                "download source {} overlaps the download archive cache {}",
                canonical_source.display(),
                canonical_cache.display()
            );
        }
        archive_cache.cache.get_or_build(id, source).await
    }

    /// Drops any cached archive for download `id` when the cache has already
    /// been initialized.
    pub async fn purge_zip_cache(&self, id: Uuid) {
        if let Some(cache) = self.archive_cache.get() {
            cache.cache.purge(id).await;
        }
    }

    /// Applies the TTL from `config` to an already-created cache.
    async fn apply_cached_ttl(&self, config: &AppConfig) {
        let Some(cache) = self.archive_cache.get() else {
            return;
        };
        match crate::utils::zip_cache::duration(&config.value) {
            Ok(ttl) => cache.cache.set_ttl(ttl).await,
            Err(error) => logger::error(&format!("Invalid download archive cache TTL: {error}")),
        }
    }

    /// Creates the pool, publishes it through [`Self::db`], waits for the
    /// torrent pre-clean, and restores categories/downloads.
    ///
    /// Callers must await this before serving requests, then spawn
    /// [`Self::run_database_loop`]. This removes any window in which
    /// [`Self::db`] is missing.
    pub async fn init_database(self: &Arc<Self>, db_path: &Path) -> Result<()> {
        if self.db.get().is_some() {
            return Err(anyhow::anyhow!("Database already initialized"));
        }

        self.db
            .get_or_try_init(|| async {
                let pool = DatabaseManager::init_db(db_path).await?;
                let weak_ctx = Arc::downgrade(self);
                let db = DatabaseManager::new(pool, weak_ctx).await;
                Ok::<_, anyhow::Error>(db)
            })
            .await?;

        // Wait for the pre-clean so pruned rows aren't restored. Poll (not a
        // one-shot Notify) so an early publish can't be missed.
        let dm = self.dm().await;
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            let ready = dm.pruned_torrent_hashes.read().await.is_some();
            if ready || std::time::Instant::now() >= deadline {
                if !ready {
                    logger::warn(
                        "Timed out waiting for torrent pre-clean; orphaned torrent rows may remain",
                    );
                }
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }

        let db = self.db().await;
        match db.load_categories().await {
            Ok(categories) => {
                logger::debug(&format!("Loaded {} categories from DB", categories.len()));
                let mut cats = dm.categories.write().await;
                for (name, info) in categories {
                    cats.entry(name).or_insert(info);
                }
            }
            Err(e) => logger::error(&format!("Failed to load categories from DB: {:?}", e)),
        }

        match db.load_downloads().await {
            Ok(downloads) => {
                logger::debug(&format!("Loaded {} downloads from DB", downloads.len()));
                dm.load_snapshot(downloads).await;
            }
            Err(e) => logger::error(&format!("Failed to load downloads from DB: {:?}", e)),
        }

        Ok(())
    }

    pub async fn run_database_loop(self: Arc<Self>) {
        let db = self.db().await;
        db.run_loop().await;
    }

    pub async fn shutdown(&self) {
        self.operation_signals.request_shutdown();
        if self.db.get().is_some() {
            let flushed = tokio::time::timeout(
                Duration::from_secs(10),
                self.operation_signals.database_done.notified(),
            )
            .await;
            if flushed.is_err() {
                logger::error("Timed out waiting for database to flush before shutdown");
            }
        }
        if let Some(dm) = self.dm.read().await.clone() {
            dm.shutdown().await;
        }
    }
}

fn dm_settings(value: &Value) -> DMSettings {
    let download_dir = value
        .get("download_folder")
        .and_then(Value::as_str)
        .filter(|dir| !dir.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("{}/downloads", paths::nadeko_home()));

    DMSettings {
        speed_limit: value
            .get("speed_limit")
            .and_then(Value::as_u64)
            .unwrap_or(0),
        concurrency_limit: value
            .get("concurrency_limit")
            .and_then(Value::as_u64)
            .unwrap_or(3) as u8,
        download_threads: value
            .get("download_threads")
            .and_then(Value::as_u64)
            .unwrap_or(8) as u8,
        download_timeout: value
            .get("download_timeout")
            .and_then(Value::as_u64)
            .unwrap_or(30),
        download_retries: value
            .get("download_retries")
            .and_then(Value::as_u64)
            .unwrap_or(5) as u8,
        seeding_ratio: value
            .get("seeding_ratio")
            .and_then(Value::as_f64)
            .unwrap_or(1.0) as f32,
        seeding_time: value
            .get("seeding_time")
            .and_then(Value::as_u64)
            .unwrap_or(30),
        download_dir,
        stalled_time: value
            .get("stalled_time")
            .and_then(Value::as_u64)
            .unwrap_or(30),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_KEY: &str = "1111111111111111111111111111111111111111111111111111111111111111";

    fn test_key() -> MasterKey {
        MasterKey::from_hex(TEST_KEY).expect("valid key")
    }

    fn bump_mtime(path: &Path) {
        let current = std::fs::metadata(path)
            .expect("config metadata")
            .modified()
            .expect("config mtime");
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(path)
            .expect("open config");
        file.set_modified(current + Duration::from_secs(1))
            .expect("set config mtime");
    }

    async fn context_with_config(path: &Path) -> Arc<AppContext> {
        config::init_defaults().expect("install schema");
        let context = AppContext::new(reqwest::Client::new());
        context.set_master_key(test_key()).expect("set key");
        context
            .init_config(path.to_string_lossy().into_owned())
            .await
            .expect("init config");
        context
    }

    #[tokio::test]
    async fn read_only_save_reports_skipped_outcome() {
        config::init_defaults().expect("install schema");
        let home = tempfile::tempdir().expect("temp home");
        let config_path = home.path().join("config").join("config.toml");
        tokio::fs::create_dir_all(config_path.parent().expect("config parent"))
            .await
            .expect("create config dir");
        tokio::fs::write(&config_path, "[[[not toml")
            .await
            .expect("write broken config");

        let context = AppContext::new(reqwest::Client::new());
        context
            .init_config(config_path.to_string_lossy().into_owned())
            .await
            .expect("init config");

        assert!(!context.cfg().await.writable);
        context
            .update_config(&json!({ "server_host": "10.0.0.1" }))
            .await
            .expect("save config");
    }

    #[tokio::test]
    async fn update_config_preserves_external_edits() {
        config::init_defaults().expect("install schema");
        let home = tempfile::tempdir().expect("temp home");
        let config_path = home.path().join("config").join("config.toml");
        tokio::fs::create_dir_all(config_path.parent().expect("config parent"))
            .await
            .expect("create config dir");

        let context = context_with_config(&config_path).await;
        let key = context.master_key_bytes().expect("key");
        config::save_config(&config_path, &json!({"username": "initial"}), &key)
            .await
            .expect("seed config");
        context
            .init_config(config_path.to_string_lossy().into_owned())
            .await
            .expect("reload config");

        config::save_config(&config_path, &json!({"username": "external"}), &key)
            .await
            .expect("external save");
        bump_mtime(&config_path);

        context
            .update_config(&json!({ "server_host": "10.0.0.1" }))
            .await
            .expect("update config");

        let memory = context.cfg().await;
        assert_eq!(memory.value["username"], "external");
        assert_eq!(memory.value["server_host"], "10.0.0.1");

        let disk = config::load_config(config_path.to_string_lossy().into_owned(), Some(&key))
            .await
            .expect("load config");
        assert_eq!(disk.value["username"], "external");
        assert_eq!(disk.value["server_host"], "10.0.0.1");
    }

    #[tokio::test]
    async fn init_config_hashes_password_and_generates_api_key() {
        config::init_defaults().expect("install schema");
        let home = tempfile::tempdir().expect("temp home");
        let config_path = home.path().join("config").join("config.toml");

        let context = context_with_config(&config_path).await;
        let cfg = context.cfg().await.value.clone();
        assert!(security::is_valid_hash(
            cfg["password"].as_str().expect("password")
        ));
        assert!(
            !config::is_unusable_api_key(cfg["server_api_key"].as_str().expect("api key")),
            "api key should be generated"
        );
    }

    #[tokio::test]
    async fn client_config_omits_account_api_keys() {
        let home = tempfile::tempdir().expect("temp home");
        let config_path = home.path().join("config").join("config.toml");
        let context = context_with_config(&config_path).await;

        context
            .update_config(&json!({
                "accounts": [{
                    "host": "127.0.0.1",
                    "port": 8080,
                    "username": "alice",
                    "label": "alice",
                    "api_key": "account-secret"
                }]
            }))
            .await
            .expect("update config");

        let decrypted = context.cfg().await.value.clone();
        assert_eq!(decrypted["accounts"][0]["api_key"], "account-secret");

        let client = context.client_config().await;
        assert!(client["accounts"][0].get("api_key").is_none());
        assert_eq!(client["accounts"][0]["username"], "alice");
        assert!(client.get("password").is_none());
        assert!(client.get("server_api_key").is_none());
    }
}
