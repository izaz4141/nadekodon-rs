use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nadeko_core::master_key::KeyBytes;
use nadeko_server::attachment::{CachedArtifact, ZipCache};
use serde_json::Value;
use tokio::sync::{Notify, OnceCell, RwLock};

use crate::downloader::manager::DownloadManager;
use crate::utils::config;
use crate::utils::database::DatabaseManager;
use crate::utils::logger;
use crate::utils::types::DMSettings;
use nadeko_core::config::{
    AppConfig, config_file_mtime, is_unusable_config, readonly_default_config,
};

/// Locks a mutex, ignoring poisoning so a panic elsewhere cannot take the
/// config down with it.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Result of a configuration save request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveOutcome {
    /// The settings were written and the in-memory copy was refreshed.
    Saved,
    /// The configuration is read-only, so nothing was written.
    SkippedReadOnly,
}

struct ArchiveCache {
    cache: Arc<ZipCache>,
    dir: tempfile::TempDir,
}

#[derive(Clone)]
pub struct AppContext {
    dm: Arc<RwLock<Option<Arc<DownloadManager>>>>,
    db: Arc<RwLock<Option<Arc<DatabaseManager>>>>,
    config: Arc<RwLock<Option<Arc<AppConfig>>>>,
    archive_cache: Arc<OnceCell<ArchiveCache>>,
    master_key: Arc<Mutex<String>>,
    pub shutdown_signal: Arc<Notify>,
}

impl fmt::Debug for AppContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppContext")
            .field("dm", &self.dm)
            .field("shutdown_signal", &self.shutdown_signal)
            .finish()
    }
}

impl AppContext {
    pub async fn new(
        dm_client: reqwest::Client,
        dm_settings: DMSettings,
        shutdown_signal: Arc<Notify>,
    ) -> Arc<Self> {
        let context = Arc::new(AppContext {
            dm: Arc::new(RwLock::new(None)),
            db: Arc::new(RwLock::new(None)),
            config: Arc::new(RwLock::new(None)),
            archive_cache: Arc::new(OnceCell::new()),
            master_key: Arc::new(Mutex::new(String::new())),
            shutdown_signal,
        });

        let weak_context = Arc::downgrade(&context);
        let dm = DownloadManager::new(dm_client, dm_settings, weak_context).await;

        *context.dm.write().await = Some(dm);

        context
    }

    pub async fn dm(&self) -> Arc<DownloadManager> {
        self.dm
            .read()
            .await
            .as_ref()
            .expect("DownloadManager not initialized")
            .clone()
    }

    pub async fn db(&self) -> Arc<DatabaseManager> {
        self.try_db()
            .await
            .expect("DatabaseManager not initialized")
    }

    /// Database handle when [`Self::init_database`] has completed.
    pub async fn try_db(&self) -> Option<Arc<DatabaseManager>> {
        self.db.read().await.clone()
    }

    /// Sets the master key for config secrets. Call before [`Self::init_config`].
    pub fn set_master_key(&self, master_key: String) -> anyhow::Result<()> {
        crate::utils::master_key::key_bytes(&master_key)?;
        *lock(&self.master_key) = master_key;
        Ok(())
    }

    /// The configured master key as hex, or an empty string when unset.
    pub fn master_key_hex(&self) -> String {
        lock(&self.master_key).clone()
    }

    /// Builds the key used for secrets and JWTs, failing when it is unset or
    /// invalid.
    pub fn master_key_bytes(&self) -> anyhow::Result<KeyBytes> {
        let hex_key = lock(&self.master_key);
        if hex_key.trim().is_empty() {
            anyhow::bail!("Master key is not set");
        }
        Ok(crate::utils::master_key::key_bytes(&hex_key)?)
    }

    /// Whether [`AppContext::init_config`] has already loaded a config.
    pub async fn is_config_loaded(&self) -> bool {
        self.config.read().await.is_some()
    }

    /// Shared download archive cache in a process-private temp directory,
    /// created with the configured TTL on first use. Holds the config read
    /// lock while initializing so a concurrent save cannot leave the cache
    /// with a stale TTL.
    async fn zip_cache(&self) -> anyhow::Result<&ArchiveCache> {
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
                let cache = Arc::new(ZipCache::new(dir.path(), ttl)?);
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
        id: uuid::Uuid,
        source: &Path,
    ) -> anyhow::Result<CachedArtifact> {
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
    pub async fn purge_zip_cache(&self, id: uuid::Uuid) {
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

    /// Loads the config at `path`, bootstrapping defaults when missing.
    /// Returns `true` on first-run bootstrap.
    pub async fn init_config(&self, path: String) -> anyhow::Result<bool> {
        let key = self.master_key_bytes().ok();
        let (app_config, is_first_run) = config::load_or_bootstrap(path, key.as_ref()).await?;
        let mut write = self.config.write().await;
        *write = Some(app_config.clone());
        self.apply_cached_ttl(&app_config).await;
        drop(write);
        Ok(is_first_run)
    }

    /// Reloads the cached config when the file changed on disk. The caller
    /// must hold the config write lock so the refreshed snapshot is shared by
    /// every reader and writer.
    async fn reload_if_changed(&self, slot: &mut Option<Arc<AppConfig>>) -> Arc<AppConfig> {
        let current = slot
            .clone()
            .unwrap_or_else(|| panic!("No config loaded; call init_config first"));
        let current_path = current.path.to_string_lossy().into_owned();

        let observed_mtime = config_file_mtime(&current.path).await;

        let need_reload = match observed_mtime {
            Some(mtime) => mtime != current.mtime,
            None => {
                // The rejected file is gone; forget the cached rejection so a
                // file that reappears is loaded again.
                if !current.writable && current.mtime != 0 {
                    let refreshed = readonly_default_config(current_path, 0);
                    *slot = Some(refreshed.clone());
                    self.apply_cached_ttl(&refreshed).await;
                    return refreshed;
                }
                false
            }
        };
        if !need_reload {
            return current;
        }

        let key = self.master_key_bytes().ok();
        match config::load_config(current_path.clone(), key.as_ref()).await {
            Ok(new_config) => {
                *slot = Some(new_config.clone());
                self.apply_cached_ttl(&new_config).await;
                new_config
            }
            Err(e) => {
                logger::error(&format!("Failed to reload config: {}", e));
                if is_unusable_config(&e) {
                    let rejected =
                        readonly_default_config(current_path, observed_mtime.unwrap_or(0));
                    *slot = Some(rejected.clone());
                    self.apply_cached_ttl(&rejected).await;
                    rejected
                } else {
                    current
                }
            }
        }
    }

    /// Current config, reloaded from disk when externally modified.
    pub async fn cfg(&self) -> Arc<AppConfig> {
        let current = self
            .config
            .read()
            .await
            .clone()
            .unwrap_or_else(|| panic!("No config loaded; call init_config first"));

        // Fast path: keep concurrent reads lock-free while the file is
        // unchanged; the write-lock path re-checks the mtime.
        let unchanged = match config_file_mtime(&current.path).await {
            Some(mtime) => mtime == current.mtime,
            None => current.writable || current.mtime == 0,
        };
        if unchanged {
            return current;
        }

        let mut write = self.config.write().await;
        self.reload_if_changed(&mut write).await
    }

    /// Refreshes any external config edits before applying `update`, then
    /// persists it while holding the config write lock, refreshing the
    /// in-memory copy and applying the saved archive cache TTL before
    /// releasing the lock.
    pub async fn update_config<F>(&self, update: F) -> anyhow::Result<SaveOutcome>
    where
        F: FnOnce(&mut Value) -> anyhow::Result<()>,
    {
        let mut guard = self.config.write().await;
        if guard.is_none() {
            anyhow::bail!("Config not initialized");
        }
        let current = self.reload_if_changed(&mut guard).await;

        if !current.writable {
            logger::warn("Config is read-only; skipping save");
            return Ok(SaveOutcome::SkippedReadOnly);
        }

        let mut settings = current.value.clone();
        update(&mut settings)?;

        let key = self.master_key_bytes()?;
        config::save_config(&current.path, &settings, &key).await?;

        let new_config =
            config::load_config(current.path.to_string_lossy().into_owned(), Some(&key)).await?;
        *guard = Some(new_config.clone());
        self.apply_cached_ttl(&new_config).await;
        Ok(SaveOutcome::Saved)
    }

    /// Creates the pool, publishes it through [`Self::db`], waits for the
    /// torrent pre-clean, and restores categories/downloads.
    ///
    /// Callers must await this before serving requests, then spawn
    /// [`DatabaseManager::run_loop`] on the returned manager. This removes any
    /// window in which [`Self::db`] is missing.
    pub async fn init_database(
        self: &Arc<Self>,
        db_path: PathBuf,
        db_done_signal: Arc<Notify>,
    ) -> Result<Arc<DatabaseManager>, sqlx::Error> {
        let pool = DatabaseManager::init_db(&db_path).await?;
        let weak_ctx = Arc::downgrade(self);
        let db = DatabaseManager::new(pool, weak_ctx, self.shutdown_signal.clone(), db_done_signal)
            .await;

        *self.db.write().await = Some(db.clone());

        // Wait for the pre-clean so pruned rows aren't restored. Poll (not a
        // one-shot Notify) so an early publish can't be missed.
        {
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
            let pruned_count = dm
                .pruned_torrent_hashes
                .read()
                .await
                .as_ref()
                .map(|s| s.len())
                .unwrap_or(0);
            logger::debug(&format!(
                "Torrent pre-clean reported {} pruned hash(es)",
                pruned_count
            ));
        }

        match db.load_categories().await {
            Ok(categories) => {
                logger::debug(&format!("Loaded {} categories from DB", categories.len()));
                let dm = self.dm().await;
                let mut cats = dm.categories.write().await;
                for (name, info) in categories {
                    cats.entry(name).or_insert(info);
                }
            }
            Err(e) => {
                logger::error(&format!("Failed to load categories from DB: {:?}", e));
            }
        }

        match db.load_downloads().await {
            Ok(downloads) => {
                logger::debug(&format!("Loaded {} downloads from DB", downloads.len()));
                let dm = self.dm().await;
                dm.load_snapshot(downloads).await;
            }
            Err(e) => {
                logger::error(&format!("Failed to load downloads from DB: {:?}", e));
            }
        }

        Ok(db)
    }

    pub async fn shutdown(&self) {
        self.shutdown_signal.notify_waiters();
        if let Some(dm) = self.dm.read().await.as_ref() {
            dm.shutdown().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utils::config as nk_config;

    const TEST_KEY: &str = "1111111111111111111111111111111111111111111111111111111111111111";

    fn test_settings() -> DMSettings {
        DMSettings {
            speed_limit: 0,
            download_threads: 1,
            concurrency_limit: 1,
            download_timeout: 1,
            download_retries: 1,
            seeding_ratio: 0.0,
            seeding_time: 0,
            download_dir: ".".to_string(),
            stalled_time: 1,
        }
    }

    fn bump_mtime(path: &std::path::Path) {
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

    #[tokio::test]
    async fn read_only_save_reports_skipped_outcome() {
        nk_config::init_defaults().expect("install schema");
        let home = tempfile::tempdir().expect("temp home");
        let config_path = home.path().join("config").join("config.toml");
        tokio::fs::create_dir_all(config_path.parent().expect("config parent"))
            .await
            .expect("create config dir");
        tokio::fs::write(&config_path, "[[[not toml")
            .await
            .expect("write broken config");

        let context = AppContext::new(
            reqwest::Client::new(),
            test_settings(),
            Arc::new(Notify::new()),
        )
        .await;
        context
            .init_config(config_path.to_string_lossy().into_owned())
            .await
            .expect("init config");

        let current = context.cfg().await.value.clone();
        assert_eq!(
            context
                .update_config(|cfg| {
                    *cfg = current;
                    Ok(())
                })
                .await
                .expect("save config"),
            SaveOutcome::SkippedReadOnly
        );
    }

    #[tokio::test]
    async fn update_config_preserves_external_edits() {
        nk_config::init_defaults().expect("install schema");
        let home = tempfile::tempdir().expect("temp home");
        let config_path = home.path().join("config").join("config.toml");
        tokio::fs::create_dir_all(config_path.parent().expect("config parent"))
            .await
            .expect("create config dir");

        let context = AppContext::new(
            reqwest::Client::new(),
            test_settings(),
            Arc::new(Notify::new()),
        )
        .await;
        context
            .set_master_key(TEST_KEY.to_string())
            .expect("set key");
        let key = context.master_key_bytes().expect("key");
        nk_config::save_config(
            &config_path,
            &serde_json::json!({"username": "initial"}),
            &key,
        )
        .await
        .expect("seed config");
        context
            .init_config(config_path.to_string_lossy().into_owned())
            .await
            .expect("init config");

        nk_config::save_config(
            &config_path,
            &serde_json::json!({"username": "external"}),
            &key,
        )
        .await
        .expect("external save");
        bump_mtime(&config_path);

        assert_eq!(
            context
                .update_config(|cfg| {
                    cfg["server_host"] = serde_json::json!("10.0.0.1");
                    Ok(())
                })
                .await
                .expect("update config"),
            SaveOutcome::Saved
        );

        let memory = context.cfg().await;
        assert_eq!(memory.value["username"], "external");
        assert_eq!(memory.value["server_host"], "10.0.0.1");

        let disk = nk_config::load_config(config_path.to_string_lossy().into_owned(), Some(&key))
            .await
            .expect("load config");
        assert_eq!(disk.value["username"], "external");
        assert_eq!(disk.value["server_host"], "10.0.0.1");
    }

    #[tokio::test]
    async fn update_config_reloads_repaired_config() {
        nk_config::init_defaults().expect("install schema");
        let home = tempfile::tempdir().expect("temp home");
        let config_path = home.path().join("config").join("config.toml");
        tokio::fs::create_dir_all(config_path.parent().expect("config parent"))
            .await
            .expect("create config dir");
        tokio::fs::write(&config_path, "[[[not toml")
            .await
            .expect("write broken config");

        let context = AppContext::new(
            reqwest::Client::new(),
            test_settings(),
            Arc::new(Notify::new()),
        )
        .await;
        context
            .set_master_key(TEST_KEY.to_string())
            .expect("set key");
        context
            .init_config(config_path.to_string_lossy().into_owned())
            .await
            .expect("init config");
        assert_eq!(
            context
                .update_config(|_| Ok(()))
                .await
                .expect("rejected config"),
            SaveOutcome::SkippedReadOnly
        );

        let key = context.master_key_bytes().expect("key");
        nk_config::save_config(
            &config_path,
            &serde_json::json!({"username": "repaired"}),
            &key,
        )
        .await
        .expect("repair config");
        bump_mtime(&config_path);

        assert_eq!(
            context
                .update_config(|cfg| {
                    cfg["server_port"] = serde_json::json!(9090);
                    Ok(())
                })
                .await
                .expect("repaired update"),
            SaveOutcome::Saved
        );

        let memory = context.cfg().await;
        assert_eq!(memory.value["username"], "repaired");
        assert_eq!(memory.value["server_port"], 9090);
    }
}
