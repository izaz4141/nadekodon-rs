use nadekodon_core::app_context::AppContext;
use nadekodon_core::utils::paths;
use nadekodon_server::utils::server::{AppState, run_server_loop};

use crate::signals::server::{
    InitConfig, InitConfigResponse, SaveConfigRequest, SaveConfigResponse, StartServer,
};
use crate::signals::settings::{GetGlobalSettingsRequest, GlobalSettingsResponse};
use crate::utils::logger;
use rinf::{DartSignal, RustSignal};
use std::sync::Arc;
use tokio::spawn;

pub async fn handle_init_config(context: Arc<AppContext>) {
    let receiver = InitConfig::get_dart_signal_receiver();
    while let Some(signal_pack) = receiver.recv().await {
        let msg = signal_pack.message;
        match context.init_config(paths::config_path()).await {
            Ok(is_first_run) => {
                let settings_json = serde_json::to_string(&context.client_config().await).ok();
                InitConfigResponse {
                    id: msg.id,
                    success: true,
                    error: None,
                    settings_json,
                    is_first_run,
                }
                .send_signal_to_dart();
            }
            Err(e) => {
                logger::error(&format!("init config failed: {}", e));
                InitConfigResponse {
                    id: msg.id,
                    success: false,
                    error: Some(e.to_string()),
                    settings_json: None,
                    is_first_run: false,
                }
                .send_signal_to_dart();
            }
        }
    }
}

pub async fn handle_get_global_settings(context: Arc<AppContext>) {
    let receiver = GetGlobalSettingsRequest::get_dart_signal_receiver();
    while let Some(signal_pack) = receiver.recv().await {
        let msg = signal_pack.message;
        if !context.is_config_loaded().await
            && let Err(e) = context.init_config(paths::config_path()).await
        {
            logger::error(&format!("init config failed: {}", e));
            GlobalSettingsResponse {
                id: msg.id,
                settings_json: None,
            }
            .send_signal_to_dart();
            continue;
        }
        let settings_json = serde_json::to_string(&context.client_config().await).ok();
        GlobalSettingsResponse {
            id: msg.id,
            settings_json,
        }
        .send_signal_to_dart();
    }
}

pub async fn handle_save_config(context: Arc<AppContext>) {
    let receiver = SaveConfigRequest::get_dart_signal_receiver();
    while let Some(signal_pack) = receiver.recv().await {
        let msg = signal_pack.message;
        let settings = match serde_json::from_str::<serde_json::Value>(&msg.settings_json) {
            Ok(value) => value,
            Err(e) => {
                logger::error(&format!("save config: invalid settings json: {}", e));
                SaveConfigResponse {
                    id: msg.id,
                    success: false,
                    error: Some(e.to_string()),
                }
                .send_signal_to_dart();
                continue;
            }
        };
        if !context.is_config_loaded().await
            && let Err(e) = context.init_config(paths::config_path()).await
        {
            logger::error(&format!("init config failed: {}", e));
            SaveConfigResponse {
                id: msg.id,
                success: false,
                error: Some(e.to_string()),
            }
            .send_signal_to_dart();
            continue;
        }
        match context.update_config(&settings).await {
            Ok(()) => SaveConfigResponse {
                id: msg.id,
                success: true,
                error: None,
            }
            .send_signal_to_dart(),
            Err(e) => {
                logger::error(&format!("save config failed: {}", e));
                SaveConfigResponse {
                    id: msg.id,
                    success: false,
                    error: Some(e.to_string()),
                }
                .send_signal_to_dart();
            }
        }
    }
}

pub async fn start_server_listener(context: Arc<AppContext>) {
    let mut current_server: Option<tokio::task::JoinHandle<()>> = None;
    let receiver = StartServer::get_dart_signal_receiver();

    while let Some(signal_pack) = receiver.recv().await {
        let msg = signal_pack.message;
        logger::debug(&format!("Starting server on port {}", msg.port));

        if let Some(old_handle) = current_server.take() {
            context.operation_signals.request_restart();
            let _ = old_handle.await;
        }

        if !context.is_config_loaded().await
            && let Err(e) = context.init_config(paths::config_path()).await
        {
            logger::error(&format!("Failed to initialize the config: {e:?}"));
            continue;
        }

        let configured_port = context
            .cfg()
            .await
            .value
            .get("server_port")
            .and_then(|value| value.as_u64())
            .and_then(|value| u16::try_from(value).ok())
            .unwrap_or(8080);
        if configured_port != msg.port {
            if context.cfg().await.writable {
                if let Err(e) = context
                    .update_config(&serde_json::json!({ "server_port": msg.port }))
                    .await
                {
                    logger::error(&format!("Failed to persist the server port: {e:?}"));
                }
            } else {
                logger::warn(&format!(
                    "Config is read-only; serving configured port {configured_port} instead of {}",
                    msg.port
                ));
            }
        }

        let state = AppState::new(context.clone());
        let new_handle = spawn(async move {
            run_server_loop(state).await;
        });
        current_server = Some(new_handle);
    }
}
