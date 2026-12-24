use anyhow::Result;
use nadeko_core::redacted::Redacted;
use std::{
    path::{Component, PathBuf},
    sync::Arc,
};
use uuid::Uuid;

use crate::utils::logger;
use crate::utils::types::{DownloadInfo, DownloadState, DownloadType};
use nadeko_core::metrics::{DownloadOperationOutcome, record_download_operation};

use crate::downloader::manager::DownloadManager;
use crate::downloader::worker::DownloadWorker;

impl DownloadManager {
    pub async fn start(&self, id: Uuid) -> Result<()> {
        let worker_opt = { self.workers.lock().await.get(&id).cloned() };
        let worker = match worker_opt {
            Some(w) => w,
            None => return Err(anyhow::anyhow!("Worker not found")),
        };

        {
            self.active.lock().await.insert(id);
        }
        self.ongoing_add(id).await;

        let w = Arc::clone(&worker);

        tokio::spawn(async move {
            if let Err(e) = w.start().await {
                logger::error(&format!("Worker start encountered error: {:#?}", e));
            }
        });
        Ok(())
    }

    pub async fn add_download(
        self: &Arc<Self>,
        url: String,
        dest: PathBuf,
        cookie: Option<Redacted<String>>,
        user_agent: Option<String>,
        referer: Option<String>,
        category: Option<String>,
        headers: Option<Vec<(String, Redacted<String>)>>,
    ) -> Result<Uuid> {
        if dest.components().any(|c| matches!(c, Component::ParentDir)) {
            record_download_operation("internal", "add", DownloadOperationOutcome::Error);
            return Err(anyhow::anyhow!(
                "Path traversal is not allowed in destination"
            ));
        }

        let id = Uuid::new_v4();
        let worker = match DownloadWorker::new(
            id,
            self.client.clone(),
            self.settings.clone(),
            url,
            dest,
            self.sender.clone(),
            self.torrent_session.clone(),
            cookie,
            user_agent,
            referer,
            category,
            headers,
            std::sync::Arc::downgrade(self),
        )
        .await
        {
            Ok(worker) => worker,
            Err(e) => {
                record_download_operation("internal", "add", DownloadOperationOutcome::Error);
                return Err(anyhow::anyhow!("{}", e));
            }
        };
        self.workers.lock().await.insert(id, worker);
        self.persist(id).await;
        self.process_queue().await;
        record_download_operation("internal", "add", DownloadOperationOutcome::Success);
        Ok(id)
    }

    pub async fn load_snapshot(self: &Arc<Self>, downloads: Vec<DownloadInfo>) {
        // Drop downloads for pruned torrents — they can never resume.
        let pruned = self
            .pruned_torrent_hashes
            .read()
            .await
            .clone()
            .unwrap_or_default();
        let is_pruned_orphan = |info: &DownloadInfo| -> Vec<String> {
            if !matches!(info.download_type, DownloadType::Torrent) {
                return Vec::new();
            }
            let mut matched = Vec::new();
            if let Some(h) = &info.torrent_hash {
                if pruned.contains(h) {
                    matched.push(h.clone());
                }
            }
            let url_lower = info.url.to_lowercase();
            for h in &pruned {
                if url_lower.contains(&format!("btih:{}", h)) {
                    matched.push(h.clone());
                }
            }
            matched
        };

        // Never hold the workers lock across worker creation: `from_info` can
        // create categories (and therefore await the database write gate).
        let mut created = Vec::new();
        let mut orphans = Vec::new();
        let mut reset_ids = Vec::new();

        for info in downloads {
            let id = info.id;
            if info
                .dest
                .components()
                .any(|c| matches!(c, Component::ParentDir))
            {
                logger::warn(&format!(
                    "Download with id {} has path traversal, skipping.",
                    &id
                ));
                continue;
            }

            let matched_hashes = is_pruned_orphan(&info);
            if !matched_hashes.is_empty() {
                logger::warn(&format!(
                    "Removing orphaned download {} (torrent {} pruned from session; no restorable .torrent file)",
                    id,
                    matched_hashes.join(", ")
                ));
                orphans.push(id);
                continue;
            }

            // `from_info` resets active states back to `Paused`; those rows
            // need one reconciliation write so the DB matches memory.
            let reset = matches!(
                info.state,
                DownloadState::Running
                    | DownloadState::Queued
                    | DownloadState::Seeding
                    | DownloadState::StalledDL
                    | DownloadState::StalledUP
            );

            let result = DownloadWorker::from_info(
                info,
                self.client.clone(),
                self.settings.clone(),
                self.sender.clone(),
                self.torrent_session.clone(),
                std::sync::Arc::downgrade(self),
            )
            .await;

            match result {
                Ok(worker) => {
                    if reset {
                        reset_ids.push(id);
                    }
                    created.push((id, worker));
                }
                Err(e) => {
                    logger::error(&format!("Failed to create worker for {}: {}", id, e));
                }
            }
        }

        {
            let mut workers = self.workers.lock().await;
            for (id, worker) in created {
                workers.insert(id, worker);
            }
        }

        for id in orphans {
            self.delete_persisted(id).await;
        }
        for id in reset_ids {
            self.persist(id).await;
        }
    }

    pub async fn delete_worker(&self, id: Uuid, delete_file: bool) -> Result<()> {
        // First cancel if it exists (this handles stopping, active set, concurrency)
        let _ = self.cancel(id).await;

        // Retrieve info before removing worker to check type and paths
        let info_opt = {
            let workers = self.workers.lock().await;
            if let Some(w) = workers.get(&id) {
                Some(w.info().await)
            } else {
                None
            }
        };

        // Drop cached archives before removing the worker/record so a retry
        // can still resolve the download if cleanup is interrupted.
        if let Some(context) = self.context.upgrade() {
            context.purge_zip_cache(id).await;
        }

        // Then remove from workers map before deleting the row so an in-flight
        // save cannot re-insert it.
        self.workers.lock().await.swap_remove(&id);
        self.ongoing_remove(id).await;
        self.delete_persisted(id).await;

        if let Some(info) = info_opt {
            if matches!(info.download_type, DownloadType::Torrent) {
                let session_guard = self.torrent_session.read().await;
                if let Some(session) = session_guard.as_ref() {
                    // Try to delete using torrent_hash if available
                    if let Some(hash) = &info.torrent_hash {
                        let hash_to_delete = session.with_torrents(|torrents| {
                            for (id, torrent_handle) in torrents {
                                if hex::encode(torrent_handle.info_hash().0) == *hash {
                                    return Some(id);
                                }
                            }
                            None
                        });

                        if let Some(id) = hash_to_delete {
                            let _ = session
                                .delete(librqbit::api::TorrentIdOrHash::Id(id), delete_file)
                                .await;
                        }
                    }
                }
            } else {
                // Normal or HLS
                if delete_file {
                    if info.dest.exists() {
                        if info.dest.is_dir() {
                            tokio::fs::remove_dir_all(&info.dest).await.ok();
                        } else {
                            tokio::fs::remove_file(&info.dest).await.ok();
                        }
                    }
                    // Cleanup HLS temp dir
                    if matches!(info.download_type, DownloadType::HLS) {
                        let temp_dir = info
                            .dest
                            .parent()
                            .unwrap()
                            .join(format!("temp_{}", info.id));
                        if temp_dir.exists() {
                            tokio::fs::remove_dir_all(&temp_dir).await.ok();
                        }
                    }
                }
            }
        }

        if let Some(context) = self.context.upgrade() {
            context.purge_zip_cache(id).await;
        }

        Ok(())
    }
}
