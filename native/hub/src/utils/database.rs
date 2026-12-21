use crate::signals::server::{InitDatabase, InitDatabaseResponse};
use crate::utils::logger;

use nadekodon_core::app_context::AppContext;
use nadekodon_core::utils::paths;
use rinf::{DartSignal, RustSignal};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::spawn;

pub async fn init_database_handler(context: Arc<AppContext>) {
    let receiver = InitDatabase::get_dart_signal_receiver();
    while let Some(signal_pack) = receiver.recv().await {
        let id = signal_pack.message.id;
        let db_path = std::env::var("NADEKO_DATABASE_URL")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(format!("{}/config/nadekodon.db", paths::nadeko_home()))
            });

        let context_clone = context.clone();
        match context_clone.init_database(&db_path).await {
            Ok(()) => {
                InitDatabaseResponse {
                    id,
                    success: true,
                    error: None,
                }
                .send_signal_to_dart();

                spawn(async move { context_clone.run_database_loop().await });
            }
            Err(e) => {
                logger::error(&format!("Failed to start database manager: {:?}", e));
                InitDatabaseResponse {
                    id,
                    success: false,
                    error: Some(e.to_string()),
                }
                .send_signal_to_dart();
            }
        }
    }
}
