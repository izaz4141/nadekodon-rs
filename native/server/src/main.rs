use std::path::{Path, PathBuf};
use std::sync::Arc;

use nadeko_core::master_key::{KeySource, MasterKeyError};
use nadekodon_core::app_context::AppContext;
use nadekodon_core::utils::{config, logger, master_key, metrics, paths};

use nadekodon_server::utils::{observability, server};

fn main() {
    if let Err(error) = config::init_defaults() {
        logger::error(&format!("failed to install settings schema: {error}"));
        std::process::exit(1);
    }
    metrics::configure();
    observability::configure();
    observability::apply_env_aliases();

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("failed to build Tokio runtime");

    runtime.block_on(async {
        let (guard, tracing_ready) = observability::init();
        if tracing_ready {
            logger::enable_tracing();
        }

        let meter_provider = observability::init_metrics();

        run(guard, meter_provider).await;
    });
}

async fn run(
    guard: init_tracing_opentelemetry::Guard,
    meter_provider: Option<
        init_tracing_opentelemetry::opentelemetry_sdk::metrics::SdkMeterProvider,
    >,
) {
    let _guard = guard;

    logger::debug("Initializing Nadeko~don Server...");

    let device_id = std::env::var("NADEKO_DEVICE_ID").unwrap_or_default();
    let (master_key, source) =
        match master_key::resolve(Path::new(paths::nadeko_home()), &device_id) {
            Ok(value) => value,
            Err(MasterKeyError::MissingDeviceId) => {
                logger::error("NADEKO_SERVER_MASTER_KEY is not set and NADEKO_DEVICE_ID is empty");
                std::process::exit(1);
            }
            Err(e) => {
                logger::error(&format!("Failed to resolve master key: {e}"));
                std::process::exit(1);
            }
        };

    match source {
        KeySource::Created => logger::info(&format!(
            "created master key at {}",
            paths::master_key_path()
        )),
        KeySource::Environment => {
            logger::debug("loaded master key from NADEKO_SERVER_MASTER_KEY");
        }
        KeySource::File => logger::debug(&format!(
            "loaded master key from {}",
            paths::master_key_path()
        )),
    }

    logger::debug("Building HTTP client...");
    let client = nadeko_core::url::build_browser_client().await;
    logger::debug("HTTP client built");

    let context = AppContext::new(client);

    if let Err(e) = context.set_master_key(master_key) {
        logger::error(&format!("Failed to set master key: {e}"));
        std::process::exit(1);
    }

    let db_path = std::env::var("NADEKO_DATABASE_URL")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(format!("{}/config/nadekodon.db", paths::nadeko_home())));
    match context.init_database(&db_path).await {
        Ok(()) => {
            let loop_ctx = Arc::clone(&context);
            tokio::spawn(async move { loop_ctx.run_database_loop().await });
        }
        Err(e) => logger::error(&format!("Failed to start database manager: {:?}", e)),
    }

    if let Err(e) = context.init_config(paths::config_path()).await {
        logger::error(&format!("Failed to load config: {:?}", e));
    }

    let existing_download_folder = context
        .cfg()
        .await
        .value
        .get("download_folder")
        .and_then(|value| value.as_str())
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false);
    if !existing_download_folder {
        if let Err(e) = context
            .update_config(&serde_json::json!({ "download_folder": paths::downloads_dir() }))
            .await
        {
            logger::error(&format!("Failed to set the default download folder: {e:?}"));
        }
    }

    let port = context
        .cfg()
        .await
        .value
        .get("server_port")
        .and_then(|value| value.as_u64())
        .and_then(|value| u16::try_from(value).ok())
        .unwrap_or(8080);
    logger::debug(&format!("Server port: {port}"));

    let state = server::AppState::new(context);
    let context = state.context.clone();
    let server_task = tokio::spawn(async move {
        server::run_server_loop(state).await;
    });

    tokio::select! {
        _ = tokio::signal::ctrl_c() => {
            logger::debug("Ctrl-C received");
            context.operation_signals.request_shutdown();
        }
        _ = context.operation_signals.wait_for_shutdown() => {
            logger::debug("Shutdown notification received");
        }
    }

    let _ = server_task.await;

    if let Some(provider) = meter_provider {
        let _ = provider.force_flush();
        let _ = provider.shutdown();
    }
}
