extern crate nadekodon_core as core;
use crate::signals::download::{
    AddDownloadRequest, CancelDownloadRequest, CancelDownloadResponse, CategoryDisplay,
    DeleteDownloadRequest, DeleteDownloadResponse, DoDownloadRequest, DoDownloadResponse,
    DownloadGlance, FfmpegResult, GetCategoriesRequest, GetCategoriesResponse,
    GetDownloadDetailsRequest, GetDownloadDetailsResponse, GetDownloadListRequest,
    GetDownloadListResponse, PauseDownloadRequest, PauseDownloadResponse, QueryUrlRequest,
    QueryUrlResponse, ResumeDownloadRequest, ResumeDownloadResponse, UpdateCategoriesRequest,
    UpdateCategoriesResponse, UpdateDownloadUrlRequest, UpdateDownloadUrlResponse,
};
use crate::utils::logger;
use core::app_context::AppContext;
use core::downloader;
use core::signals as csignals;
use core::utils::types::WorkerEvent;

use reqwest::Client;
use rinf::{DartSignal, RustSignal};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::oneshot;
use uuid::Uuid;

static FFMPEG_WAITERS: std::sync::OnceLock<
    std::sync::Mutex<HashMap<String, oneshot::Sender<FfmpegResult>>>,
> = std::sync::OnceLock::new();
static EVENT_LISTENER_STARTED: AtomicBool = AtomicBool::new(false);

async fn manager(context: &Arc<AppContext>) -> Arc<downloader::DownloadManager> {
    let manager = context.dm().await;
    if !EVENT_LISTENER_STARTED.swap(true, Ordering::SeqCst) {
        let listener_manager = manager.clone();
        tokio::spawn(async move {
            listen_worker_events(listener_manager).await;
        });
    }
    manager
}

pub async fn handle_ffmpeg_results() {
    let receiver = FfmpegResult::get_dart_signal_receiver();
    while let Some(signal_pack) = receiver.recv().await {
        let result = signal_pack.message;
        let waiters_lock = FFMPEG_WAITERS.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
        if let Ok(mut waiters) = waiters_lock.lock()
            && let Some(sender) = waiters.remove(&result.id)
        {
            let _ = sender.send(result);
        }
    }
}

// pub async fn perform_ffmpeg_request_android(args: Vec<String>) -> Result<bool, String> {
//     let id = Uuid::new_v4().to_string();
//     let (tx, rx) = oneshot::channel();

//     {
//         let waiters_lock = FFMPEG_WAITERS.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
//         if let Ok(mut waiters) = waiters_lock.lock() {
//             waiters.insert(id.clone(), tx);
//         }
//     }

//     signals::RequestFfmpeg {
//         id: id.clone(),
//         args,
//     }
//     .send_signal_to_dart();

//     match rx.await {
//         Ok(result) => {
//             if result.success {
//                 Ok(true)
//             } else {
//                 Err(result.log)
//             }
//         }
//         Err(e) => Err(format!("Failed to receive ffmpeg result: {:?}", e)),
//     }
// }

// async fn handle_merge_success(
//     manager: &Arc<downloader::DownloadManager>,
//     video_id: Option<Uuid>,
//     audio_id: Option<Uuid>,
//     dest: &std::path::PathBuf,
//     url: &Option<String>,
//     video_dest: Option<&std::path::PathBuf>,
//     audio_dest: Option<&std::path::PathBuf>,
//     referer: Option<String>,
// ) {
//     let mut total_size = 0;
//     if let Some(vid) = video_id {
//         if let Ok(info) = manager.info(vid).await {
//             total_size += info.downloaded;
//         }
//         let _ = manager.delete_worker(vid, true).await;
//     }
//     if let Some(aid) = audio_id {
//         if let Ok(info) = manager.info(aid).await {
//             total_size += info.downloaded;
//         }
//         let _ = manager.delete_worker(aid, true).await;
//     }

//     let final_info = DownloadInfo {
//         id: Uuid::new_v4(),
//         url: url.clone().unwrap_or_default(),
//         dest: dest.clone(),
//         total_size: Some(total_size),
//         downloaded: total_size,
//         uploaded: 0,
//         uspeed: None,
//         state: DownloadState::Completed,
//         history: Vec::new(),
//         parts: Vec::new(),
//         added_at: SystemTime::now()
//             .duration_since(UNIX_EPOCH)
//             .unwrap()
//             .as_millis() as u64,
//         updated_at: SystemTime::now()
//             .duration_since(UNIX_EPOCH)
//             .unwrap()
//             .as_millis() as u64,
//         download_type: DownloadType::YTDLP,
//         torrent_hash: None,
//         referer,
//         category: None,
//         seeding_ratio_override: None,
//         seeding_time_override: None,
//     };

//     manager.load_snapshot(vec![final_info]).await;

//     if let Some(v_path) = video_dest {
//         let _ = tokio::fs::remove_file(v_path).await;
//     }
//     if let Some(a_path) = audio_dest {
//         let _ = tokio::fs::remove_file(a_path).await;
//     }
// }

// async fn wait_for_download(
//     manager: Arc<downloader::DownloadManager>,
//     id: Uuid,
// ) -> Result<(), String> {
//     loop {
//         match manager.info(id).await {
//             Ok(info) => match info.state {
//                 DownloadState::Completed => return Ok(()),
//                 DownloadState::Error(e) => return Err(e),
//                 _ => (),
//             },
//             Err(e) => return Err(e.to_string()),
//         }
//         tokio::time::sleep(Duration::from_secs(1)).await;
//     }
// }

pub async fn handle_add_download_requests(context: Arc<AppContext>) {
    let mut receiver = context.subscribe_add_download();
    while let Ok(request) = receiver.recv().await {
        AddDownloadRequest {
            id: request.id,
            url: request.url,
            filename: request.filename,
            user_agent: request.user_agent,
            cookie: request.cookie.map(Into::into),
            referer: request.referer,
        }
        .send_signal_to_dart();
    }
}

pub async fn query_url_info(client: Client) {
    let receiver = QueryUrlRequest::get_dart_signal_receiver();
    while let Some(signal_pack) = receiver.recv().await {
        let data = signal_pack.message;
        let core_query = csignals::QueryUrlRequest {
            id: data.id.clone(),
            url: data.url,
            cookie: data.cookie.map(Into::into),
            user_agent: data.user_agent,
            referer: data.referer,
            headers: data.headers.map(|headers| {
                headers
                    .into_iter()
                    .map(|(name, value)| (name, value.into()))
                    .collect()
            }),
        };
        if let Ok(u) = downloader::query_url_info_internal(client.clone(), core_query).await {
            if u.error {
                logger::error(&u.name);
            }
            QueryUrlResponse {
                id: data.id,
                name: u.name,
                url: u.url,
                total_size: u.total_size,
                accept_ranges: u.accept_ranges,
                content_type: u.content_type,
                is_webpage: u.is_webpage,
                error: u.error,
            }
            .send_signal_to_dart()
        }
    }
}

pub async fn spawn_download_worker(context: Arc<AppContext>) {
    let receiver = DoDownloadRequest::get_dart_signal_receiver();
    while let Some(signal_pack) = receiver.recv().await {
        let drequest = signal_pack.message;
        let manager = manager(&context).await;
        let video_format: Option<csignals::YtdlFormat> =
            drequest.video_format.map(|vf| csignals::YtdlFormat {
                format_id: vf.format_id,
                ext: vf.ext,
                filesize: vf.filesize,
                url: vf.url,
                vcodec: vf.vcodec,
                acodec: vf.acodec,
                note: vf.note,
            });
        let audio_format: Option<csignals::YtdlFormat> =
            drequest.audio_format.map(|af| csignals::YtdlFormat {
                format_id: af.format_id,
                ext: af.ext,
                filesize: af.filesize,
                url: af.url,
                vcodec: af.vcodec,
                acodec: af.acodec,
                note: af.note,
            });
        let coredrequest = csignals::DoDownloadRequest {
            id: drequest.id.clone(),
            url: drequest.url.clone(),
            dest: drequest.dest,
            video_format,
            audio_format,
            is_ytdl: drequest.is_ytdl,
            cookie: drequest.cookie.map(Into::into),
            user_agent: drequest.user_agent,
            referer: drequest.referer,
            category: drequest.category,
            headers: drequest.headers.map(|headers| {
                headers
                    .into_iter()
                    .map(|(name, value)| (name, value.into()))
                    .collect()
            }),
        };
        match downloader::spawn_download_worker_internal(&manager, coredrequest).await {
            Ok(ids) => {
                logger::debug(&format!("Spawned worker for {:?}", &drequest.url));
                DoDownloadResponse {
                    id: drequest.id,
                    success: true,
                    download_ids: ids.into_iter().map(|id| id.to_string()).collect(),
                }
                .send_signal_to_dart()
            }
            Err(e) => {
                logger::error(&format!(
                    "Failed to spawn worker for {:?}: {:?}",
                    &drequest.url, e
                ));
                DoDownloadResponse {
                    id: drequest.id,
                    success: false,
                    download_ids: vec![],
                }
                .send_signal_to_dart()
            }
        };
    }
}

pub async fn pause_download(context: Arc<AppContext>) {
    let receiver = PauseDownloadRequest::get_dart_signal_receiver();
    while let Some(signal_pack) = receiver.recv().await {
        let data = signal_pack.message;

        let id = match Uuid::parse_str(&data.id) {
            Ok(uuid) => uuid,
            Err(e) => {
                logger::error(&format!("Invalid UUID from Dart: {:?}", e));
                continue;
            }
        };

        let manager = manager(&context).await;
        let result = manager.pause(id).await;
        match &result {
            Ok(_) => logger::debug(&format!("Paused worker with id {}", id)),
            Err(e) => logger::error(&format!("Failed to pause worker for {:?}", e)),
        }
        PauseDownloadResponse {
            id: data.id,
            success: result.is_ok(),
        }
        .send_signal_to_dart();
    }
}

pub async fn resume_download(context: Arc<AppContext>) {
    let receiver = ResumeDownloadRequest::get_dart_signal_receiver();
    while let Some(signal_pack) = receiver.recv().await {
        let data = signal_pack.message;

        let id = match Uuid::parse_str(&data.id) {
            Ok(uuid) => uuid,
            Err(e) => {
                logger::error(&format!("Invalid UUID from Dart: {:?}", e));
                continue;
            }
        };

        let manager = manager(&context).await;
        let result = manager.resume(id).await;
        match &result {
            Ok(_) => logger::debug(&format!("Resumed worker with id {}", id)),
            Err(e) => logger::error(&format!("Failed to resume worker for {:?}", e)),
        }
        ResumeDownloadResponse {
            id: data.id,
            success: result.is_ok(),
        }
        .send_signal_to_dart();
    }
}

pub async fn cancel_download(context: Arc<AppContext>) {
    let receiver = CancelDownloadRequest::get_dart_signal_receiver();
    while let Some(signal_pack) = receiver.recv().await {
        let data = signal_pack.message;

        let id = match Uuid::parse_str(&data.id) {
            Ok(uuid) => uuid,
            Err(e) => {
                logger::error(&format!("Invalid UUID from Dart: {:?}", e));
                continue;
            }
        };

        let manager = manager(&context).await;
        let result = manager.cancel(id).await;
        match &result {
            Ok(_) => logger::debug(&format!("Canceled worker with id {}", id)),
            Err(e) => logger::error(&format!("Failed to cancel worker for {:?}", e)),
        }
        CancelDownloadResponse {
            id: data.id,
            success: result.is_ok(),
        }
        .send_signal_to_dart();
    }
}

pub async fn delete_download(context: Arc<AppContext>) {
    let receiver = DeleteDownloadRequest::get_dart_signal_receiver();
    while let Some(signal_pack) = receiver.recv().await {
        let data = signal_pack.message;

        let id = match Uuid::parse_str(&data.id) {
            Ok(uuid) => uuid,
            Err(e) => {
                logger::error(&format!("Invalid UUID from Dart: {:?}", e));
                continue;
            }
        };

        let manager = manager(&context).await;
        let result = manager.delete_worker(id, data.delete_file).await;
        logger::debug(&format!("Deleted worker with id {}", id));
        DeleteDownloadResponse {
            id: data.id,
            success: result.is_ok(),
        }
        .send_signal_to_dart();
    }
}

pub async fn handle_update_download_url(context: Arc<AppContext>) {
    let receiver = UpdateDownloadUrlRequest::get_dart_signal_receiver();
    while let Some(signal_pack) = receiver.recv().await {
        let data = signal_pack.message;

        let id = match Uuid::parse_str(&data.id) {
            Ok(uuid) => uuid,
            Err(e) => {
                logger::error(&format!("Invalid UUID from Dart: {:?}", e));
                continue;
            }
        };

        let manager = manager(&context).await;
        let result = manager.update_download_url(id, data.new_url.clone()).await;
        match &result {
            Ok(_) => logger::debug(&format!("Updated URL for worker {}", id)),
            Err(e) => logger::error(&format!("Failed to update URL for worker {}: {:?}", id, e)),
        }
        UpdateDownloadUrlResponse {
            id: data.id,
            success: result.is_ok(),
        }
        .send_signal_to_dart();
    }
}

pub async fn get_download_details(context: Arc<AppContext>) {
    let receiver = GetDownloadDetailsRequest::get_dart_signal_receiver();
    while let Some(signal_pack) = receiver.recv().await {
        let data = signal_pack.message;
        let manager = manager(&context).await;
        if let Ok(Some(details)) =
            downloader::get_download_details_internal(&manager, &data.id).await
        {
            let part_info: Vec<crate::signals::download::PartInfo> = details
                .part_info
                .into_iter()
                .map(|p| crate::signals::download::PartInfo {
                    start: p.start,
                    end: p.end,
                    current: p.current,
                })
                .collect();
            GetDownloadDetailsResponse {
                id: details.id,
                name: details.name,
                url: details.url,
                dest: details.dest,
                total_size: details.total_size,
                downloaded: details.downloaded,
                uploaded: details.uploaded,
                speed: details.speed,
                upload_speed: details.upload_speed,
                state: details.state,
                part_info,
                peers: details.peers,
                ratio: details.ratio,
                eta: details.eta,
                referer: details.referer,
            }
            .send_signal_to_dart();
        }
    }
}

pub async fn get_download_list(context: Arc<AppContext>) {
    let receiver = GetDownloadListRequest::get_dart_signal_receiver();
    while let Some(dart_signal) = receiver.recv().await {
        let query = dart_signal.message;
        let cquery = csignals::GetDownloadListRequest {
            id: query.id.clone(),
            offset_index: query.offset_index,
            before: query.before,
            after: query.after,
            statuses: query.statuses,
            tag: query.tag,
            search_query: query.search_query,
            sort_by: query.sort_by,
            ascending: query.ascending,
            categories: query.categories,
            revision: query.revision,
        };
        let manager = manager(&context).await;
        match downloader::get_download_list_internal(&manager, cquery).await {
            Ok(list) => {
                let dl: Vec<DownloadGlance> = list
                    .list
                    .into_iter()
                    .map(|p| DownloadGlance {
                        id: p.id,
                        download_type: p.download_type,
                        name: p.name,
                        dest: p.dest,
                        total_size: p.total_size,
                        downloaded: p.downloaded,
                        uploaded: p.uploaded,
                        dspeed: p.dspeed,
                        uspeed: p.uspeed,
                        state: p.state,
                        referer: p.referer,
                    })
                    .collect();
                GetDownloadListResponse {
                    id: query.id,
                    list: dl,
                    total_count: list.total_count,
                    start_index: list.start_index,
                    tag: list.tag,
                    revision: list.revision,
                    ids: list.ids,
                }
                .send_signal_to_dart()
            }
            Err(e) => logger::error(&format!("Failed to get download list: {:?}", e)),
        }
    }
}

async fn listen_worker_events(manager: Arc<downloader::DownloadManager>) {
    let mut rx = manager.subscribe();
    while let Ok(event) = rx.recv().await {
        match &event {
            WorkerEvent::Completed(id) => logger::debug(&format!("Worker {:?} Completed", id)),
            WorkerEvent::Stalled(id) => logger::debug(&format!("Worker {:?} Stalled", id)),
            WorkerEvent::Cancelled(id) => logger::debug(&format!("Worker {:?} Cancelled", id)),
            WorkerEvent::Error(id, msg) => {
                logger::error(&format!("Worker {:?} Error - {}", id, msg))
            }
            WorkerEvent::SeedingStarted(id) => {
                logger::debug(&format!("Worker {:?} Started Seeding", id))
            }
            WorkerEvent::ProgressResumed(id) => {
                logger::debug(&format!("Worker {:?} Progress Resumed", id))
            }
        }
    }
}

pub async fn get_categories(context: Arc<AppContext>) {
    let receiver = GetCategoriesRequest::get_dart_signal_receiver();
    while let Some(signal_pack) = receiver.recv().await {
        let id = signal_pack.message.id;
        let manager = manager(&context).await;
        let categories = manager.list_categories().await;
        let category_list: Vec<CategoryDisplay> = categories
            .into_iter()
            .map(|c| CategoryDisplay {
                name: c.name,
                save_path: c.save_path.map(|p| p.to_string_lossy().to_string()),
            })
            .collect();
        GetCategoriesResponse {
            id,
            categories: category_list,
        }
        .send_signal_to_dart();
    }
}

pub async fn update_categories(context: Arc<AppContext>) {
    let receiver = UpdateCategoriesRequest::get_dart_signal_receiver();
    while let Some(signal_pack) = receiver.recv().await {
        let data = signal_pack.message;
        let manager = manager(&context).await;
        let category_infos: Vec<core::utils::types::CategoryInfo> = data
            .categories
            .into_iter()
            .map(|c| core::utils::types::CategoryInfo {
                name: c.name,
                save_path: c.save_path.map(std::path::PathBuf::from),
            })
            .collect();
        let result = manager.update_categories(category_infos).await;
        if let Err(e) = &result {
            logger::error(&format!("Failed to update categories: {:?}", e));
        }
        UpdateCategoriesResponse {
            id: data.id,
            success: result.is_ok(),
        }
        .send_signal_to_dart();
    }
}
