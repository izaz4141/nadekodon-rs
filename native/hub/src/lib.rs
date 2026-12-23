mod downloader;
mod secret;
mod signals;
mod utils;

extern crate nadekodon_core as ncore;

use ncore::app_context::AppContext;
use ncore::utils as cutils;
use rinf::{dart_shutdown, write_interface};
use tokio::spawn;

write_interface!();

#[tokio::main(flavor = "current_thread")]
async fn main() {
    if let Err(error) = cutils::config::init_defaults() {
        utils::logger::error(&format!("failed to install settings schema: {error}"));
    }

    let client = reqwest::Client::new();
    let context = AppContext::new(client);

    spawn(utils::master_key::handle_set_nadeko_home(context.clone()));
    spawn(utils::master_key::handle_generate_master_key(
        context.clone(),
    ));
    spawn(utils::database::init_database_handler(context.clone()));
    spawn(utils::server::start_server_listener(context.clone()));
    spawn(utils::server::handle_init_config(context.clone()));
    spawn(utils::server::handle_save_config(context.clone()));
    spawn(utils::server::handle_get_global_settings(context.clone()));

    spawn(utils::security::handle_login(context.clone()));
    spawn(utils::security::handle_sign_in_stored_account(
        context.clone(),
    ));
    spawn(utils::security::handle_test_login(context.clone()));
    spawn(utils::security::handle_add_account(context.clone()));
    spawn(utils::security::handle_remove_account(context.clone()));
    spawn(utils::security::handle_update_credentials(context.clone()));
    spawn(utils::security::handle_regenerate_api_key(context.clone()));
    spawn(utils::security::handle_get_api_key(context.clone()));
    spawn(utils::security::handle_update_account_api_key(
        context.clone(),
    ));

    spawn(downloader::query_url_info(context.client().clone()));
    spawn(downloader::handle_add_download_requests(context.clone()));
    spawn(downloader::spawn_download_worker(context.clone()));
    spawn(downloader::get_download_list(context.clone()));
    spawn(downloader::get_download_details(context.clone()));
    spawn(downloader::pause_download(context.clone()));
    spawn(downloader::resume_download(context.clone()));
    spawn(downloader::cancel_download(context.clone()));
    spawn(downloader::delete_download(context.clone()));
    spawn(downloader::handle_update_download_url(context.clone()));
    spawn(downloader::get_categories(context.clone()));
    spawn(downloader::update_categories(context.clone()));
    spawn(downloader::handle_ffmpeg_results());

    spawn(utils::ytdlp::handle_ytdl_query());
    spawn(utils::ytdlp::handle_ytdl_search());
    spawn(utils::tagging::handle_tagging());

    dart_shutdown().await;
    context.shutdown().await;
}
