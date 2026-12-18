extern crate nadekodon_core as ncore;
use nadeko_core::encryption;
use nadeko_core::security;
use nadekodon_server::{
    docs::create_docs_router,
    nadeko::{create_nadeko_router, system::handle_status},
    qbittorrent::get_router,
    security::check_api_key,
    server::{
        AppState, SharedState, normalize_secret, resolve_api_key, resolve_password,
        resolve_username, run_server,
    },
};
use ncore::app_context::{AppContext, SaveOutcome};

use crate::signals::{
    AddDownloadRequest, DecryptRequest, DecryptResponse, EncryptRequest, EncryptResponse,
    LoadLocalConfigRequest, LoadLocalConfigResponse, NewApiKeyRequest, NewApiKeyResponse,
    SaveLocalConfigRequest, SaveLocalConfigResponse, StartServerRequest, StartServerResponse,
};
use crate::utils::logger;
use axum::Router;
use axum::{
    Json,
    extract::State,
    http::StatusCode,
    middleware,
    response::IntoResponse,
    routing::{get, post},
};
use rinf::{DartSignal, RustSignal};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::{
    spawn,
    sync::{Notify, RwLock},
};
use uuid::Uuid;

/// Running embedded server, shared so key regeneration applies without restart.
pub type ServerStateSlot = Arc<RwLock<Option<Arc<AppState>>>>;

pub async fn handle_api_key_generation(context: Arc<AppContext>, state_slot: ServerStateSlot) {
    let receiver = NewApiKeyRequest::get_dart_signal_receiver();
    while let Some(signal_pack) = receiver.recv().await {
        let msg = signal_pack.message;

        // Prefer the loaded key; adopt the caller's only when none is loaded.
        let mut master_key = context.master_key_hex();
        if master_key.is_empty() {
            master_key = match &msg.master_key {
                Some(key) if encryption::is_valid_master_key(key) => key.clone(),
                _ => {
                    logger::warn("Invalid master key provided, generating new one");
                    ncore::utils::master_key::generate_master_key()
                }
            };
            if let Err(e) = context.set_master_key(master_key.clone()) {
                logger::warn(&format!("Failed to store the master key: {e}"));
            }
        }

        let api_key = Uuid::new_v4().to_string();
        let encrypted_api_key = ncore::utils::master_key::key_bytes(&master_key)
            .map_err(|e| e.to_string())
            .and_then(|key| key.encrypt(&api_key).map_err(|e| e.to_string()));
        let encrypted_api_key = match encrypted_api_key {
            Ok(encrypted) => encrypted,
            Err(e) => {
                logger::error(&format!("Encryption failed: {}", e));
                NewApiKeyResponse {
                    id: msg.id,
                    encrypted_api_key: String::new(),
                    decrypted_api_key: String::new(),
                    master_key: String::new(),
                }
                .send_signal_to_dart();
                continue;
            }
        };

        // Persist the key ourselves; on failure keep the old key active.
        if let Err(e) = context.init_config(msg.config_path).await {
            logger::error(&format!("Failed to initialize the config: {:?}", e));
            NewApiKeyResponse {
                id: msg.id,
                encrypted_api_key: String::new(),
                decrypted_api_key: String::new(),
                master_key: String::new(),
            }
            .send_signal_to_dart();
            continue;
        }
        let state = state_slot.read().await.clone();
        let mut cfg = context.cfg().await.value.clone();
        cfg["server_api_key"] = encrypted_api_key.as_str().into();
        let saved = match context.save_config(&cfg).await {
            Ok(SaveOutcome::Saved) => Ok(()),
            Ok(SaveOutcome::SkippedReadOnly) => {
                Err("Config is read-only; new API key was not saved".to_string())
            }
            Err(e) => Err(format!("Failed to persist the new API key: {e:?}")),
        };
        if let Err(message) = saved {
            logger::error(&message);
            NewApiKeyResponse {
                id: msg.id,
                encrypted_api_key: String::new(),
                decrypted_api_key: String::new(),
                master_key: String::new(),
            }
            .send_signal_to_dart();
            continue;
        }

        // Refresh the running server so the new key applies immediately.
        if let Some(state) = &state {
            *state.api_key.write().await = api_key.clone();
        }

        NewApiKeyResponse {
            id: msg.id,
            encrypted_api_key,
            decrypted_api_key: api_key,
            master_key,
        }
        .send_signal_to_dart();
    }
}

/// Persists a settings patch sent by Dart into the config document.
pub async fn handle_save_local_config(context: Arc<AppContext>) {
    let receiver = SaveLocalConfigRequest::get_dart_signal_receiver();
    while let Some(signal_pack) = receiver.recv().await {
        let msg = signal_pack.message;

        // Adopt the caller's key only when none is loaded; never clobber.
        if context.master_key_hex().is_empty()
            && let Some(key) = &msg.master_key
            && encryption::is_valid_master_key(key)
        {
            if let Err(e) = context.set_master_key(key.clone()) {
                logger::warn(&format!("Failed to store the master key: {e}"));
            }
        }

        if !context.is_config_loaded().await
            && let Err(e) = context.init_config(msg.config_path).await
        {
            logger::error(&format!("Failed to load the config: {:?}", e));
            SaveLocalConfigResponse {
                id: msg.id,
                success: false,
            }
            .send_signal_to_dart();
            continue;
        }

        let mut cfg = context.cfg().await.value.clone();
        if let Err(e) = ncore::utils::config::merge_settings_json(&mut cfg, &msg.settings_json) {
            logger::error(&format!("Invalid settings payload: {:?}", e));
            SaveLocalConfigResponse {
                id: msg.id,
                success: false,
            }
            .send_signal_to_dart();
            continue;
        }

        let success = match context.save_config(&cfg).await {
            Ok(SaveOutcome::Saved) => true,
            Ok(SaveOutcome::SkippedReadOnly) => {
                logger::warn("Config is read-only; settings were not saved");
                false
            }
            Err(e) => {
                logger::error(&format!("Failed to save the config: {:?}", e));
                false
            }
        };
        SaveLocalConfigResponse {
            id: msg.id,
            success,
        }
        .send_signal_to_dart();
    }
}

/// Reads this device's config document for Dart (first run: `settings_json` is
/// `None`). A legacy `config.json` is imported before the read.
pub async fn handle_load_local_config() {
    if let Err(e) = ncore::utils::config::init_defaults() {
        logger::error(&format!("Failed to install the config schema: {:?}", e));
    }

    let receiver = LoadLocalConfigRequest::get_dart_signal_receiver();
    while let Some(signal_pack) = receiver.recv().await {
        let msg = signal_pack.message;
        let path = PathBuf::from(&msg.config_path);
        let key = msg
            .master_key
            .as_deref()
            .and_then(|key| ncore::utils::master_key::key_bytes(key).ok());

        if !path.is_file()
            && key.is_some()
            && let Err(e) = ncore::utils::config::import_legacy(&path, key.as_ref()).await
        {
            logger::warn(&format!("Could not import the legacy config: {:?}", e));
        }

        let response = if !path.is_file() {
            LoadLocalConfigResponse {
                id: msg.id,
                success: true,
                error: None,
                settings_json: None,
            }
        } else {
            match ncore::utils::config::read_document(&path).await {
                Ok(document) => LoadLocalConfigResponse {
                    id: msg.id,
                    success: true,
                    error: None,
                    settings_json: serde_json::to_string(&document).ok(),
                },
                Err(e) => LoadLocalConfigResponse {
                    id: msg.id,
                    success: false,
                    error: Some(e.to_string()),
                    settings_json: None,
                },
            }
        };
        response.send_signal_to_dart();
    }
}

pub async fn handle_decrypt_request() {
    let receiver = DecryptRequest::get_dart_signal_receiver();
    while let Some(signal_pack) = receiver.recv().await {
        let msg = signal_pack.message;
        let decrypted_key = ncore::utils::master_key::key_bytes(&msg.master_key)
            .map_err(|e| e.to_string())
            .and_then(|key| key.decrypt(&msg.encrypted_key).map_err(|e| e.to_string()));
        let decrypted_key = match decrypted_key {
            Ok(key) => key,
            Err(e) => {
                logger::error(&format!("Decryption failed: {}", e));
                String::new()
            }
        };
        DecryptResponse {
            id: msg.id,
            decrypted_key,
        }
        .send_signal_to_dart();
    }
}

pub async fn handle_encrypt_request() {
    let receiver = EncryptRequest::get_dart_signal_receiver();
    while let Some(signal_pack) = receiver.recv().await {
        let msg = signal_pack.message;
        let master_key = msg
            .master_key
            .unwrap_or_else(ncore::utils::master_key::generate_master_key);
        let encrypted_key = ncore::utils::master_key::key_bytes(&master_key)
            .map_err(|e| e.to_string())
            .and_then(|key| key.encrypt(&msg.plain_key).map_err(|e| e.to_string()));
        let encrypted_key = match encrypted_key {
            Ok(encrypted) => encrypted,
            Err(e) => {
                logger::error(&format!("Encryption failed: {}", e));
                EncryptResponse {
                    id: msg.id,
                    encrypted_key: String::new(),
                    master_key: String::new(),
                }
                .send_signal_to_dart();
                continue;
            }
        };
        EncryptResponse {
            id: msg.id,
            encrypted_key,
            master_key,
        }
        .send_signal_to_dart();
    }
}

async fn handle_add_download(
    State(_state): State<SharedState>,
    Json(payload): Json<AddDownloadRequest>,
) -> impl IntoResponse {
    payload.send_signal_to_dart();
    (StatusCode::OK, "Download request sent".to_string())
}

pub async fn start_server_listener(context: Arc<AppContext>, state_slot: ServerStateSlot) {
    let mut current_server: Option<(
        tokio::task::JoinHandle<()>,
        Arc<tokio::sync::Notify>,
        Arc<AppState>,
    )> = None;
    let receiver = StartServerRequest::get_dart_signal_receiver();

    while let Some(signal_pack) = receiver.recv().await {
        let msg = signal_pack.message;
        logger::debug(&format!("Starting server on port {}", msg.port));

        if let Some((old_handle, old_notify, old_state)) = current_server.take() {
            old_state.restart_requested.store(true, Ordering::SeqCst);
            old_notify.notify_one();
            let _ = old_handle.await;
        }

        let config_path = msg.config_path;

        // Load through the context so all writers target the same file.
        if let Err(e) = context.set_master_key(msg.master_key) {
            logger::error(&format!("Invalid master key: {e}"));
            StartServerResponse {
                id: msg.id,
                success: false,
            }
            .send_signal_to_dart();
            continue;
        }
        if let Err(e) = context.init_config(config_path).await {
            logger::error(&format!("Failed to initialize the config: {:?}", e));
            StartServerResponse {
                id: msg.id,
                success: false,
            }
            .send_signal_to_dart();
            continue;
        }

        // Credentials live in the config document; resolve like the standalone
        // binary.
        let mut cfg = context.cfg().await.value.clone();
        let username = resolve_username(normalize_secret(
            cfg["username"].as_str().unwrap_or_default(),
        ));
        let password_raw = resolve_password(normalize_secret(
            cfg["password"].as_str().unwrap_or_default(),
        ));
        let api_key = resolve_api_key(normalize_secret(
            cfg["server_api_key"].as_str().unwrap_or_default(),
        ))
        .unwrap_or_else(|| Uuid::new_v4().to_string());

        let password = if security::is_valid_hash(&password_raw) {
            password_raw
        } else {
            match security::hash_password(&password_raw) {
                Ok(v) => v,
                Err(e) => {
                    logger::error(&format!("Error when hashing password: {:?}", e));
                    password_raw
                }
            }
        };

        // Persist: self-heals poisoned configs and encrypts the key at rest.
        cfg["username"] = username.as_str().into();
        cfg["password"] = password.as_str().into();
        cfg["server_api_key"] = api_key.as_str().into();
        match context.save_config(&cfg).await {
            Ok(SaveOutcome::Saved) => {}
            Ok(SaveOutcome::SkippedReadOnly) => {
                logger::warn("Config is read-only; resolved credentials were not persisted");
            }
            Err(e) => {
                logger::error(&format!(
                    "Failed to persist the resolved credentials: {:?}",
                    e
                ));
            }
        }

        let restart_signal = Arc::new(Notify::new());
        let shutdown_signal = Arc::new(Notify::new());
        let shutdown_requested = Arc::new(AtomicBool::new(false));

        let state = AppState::new(
            context.clone(),
            Arc::new(RwLock::new(api_key)),
            Arc::new(RwLock::new(username)),
            Arc::new(RwLock::new(password)),
            restart_signal.clone(),
            shutdown_signal.clone(),
            Arc::new(AtomicBool::new(false)),
            shutdown_requested.clone(),
        )
        .await;

        // Publish so a later key regeneration applies without restart.
        *state_slot.write().await = Some(state.clone());

        let qbt_router = get_router(state.clone());
        let nadeko_router = create_nadeko_router(state.clone());
        let docs_router = create_docs_router(state.clone());
        let ext_router = Router::new()
            .route("/api/nadeko/download/add", post(handle_add_download))
            .layer(middleware::from_fn_with_state(state.clone(), check_api_key))
            .with_state(state.clone());
        let router = Router::new()
            .nest("/api/v2", qbt_router)
            .nest("/api/nadeko", nadeko_router)
            .merge(ext_router)
            .merge(docs_router)
            .layer(state.rate_limiters.global_layer())
            .route("/api/nadeko/system/status", get(handle_status))
            .with_state(state.clone());

        let rs_clone = restart_signal.clone();
        let ss_clone = shutdown_signal.clone();
        let new_handle = spawn(async move {
            run_server(router, msg.port, rs_clone, ss_clone).await;
        });
        current_server = Some((new_handle, restart_signal, state));

        StartServerResponse {
            id: msg.id,
            success: true,
        }
        .send_signal_to_dart();
    }
}
