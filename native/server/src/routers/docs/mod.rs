pub mod security;

use axum::Router;
use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;

use crate::utils::server::SharedState;

use security::SecurityModifier;

#[derive(OpenApi)]
#[openapi(
    paths(
        crate::routers::nadeko::auth::login::handle_login,
        crate::routers::nadeko::auth::refresh::handle_refresh,
        crate::routers::nadeko::auth::logout::handle_logout,
        crate::routers::nadeko::auth::api::handle_generate_api,
        crate::routers::nadeko::auth::api::handle_get_api_key,
        crate::routers::nadeko::auth::token::handle_token,
        crate::routers::nadeko::auth::verify_password::handle_verify_password,
        crate::routers::nadeko::download::add::handle_add_download,
        crate::routers::nadeko::download::list::handle_get_download_list,
        crate::routers::nadeko::download::list::handle_get_download_list_stream,
        crate::routers::nadeko::download::details::handle_get_download_details,
        crate::routers::nadeko::download::create::handle_create_download,
        crate::routers::nadeko::download::pause::handle_pause_download,
        crate::routers::nadeko::download::resume::handle_resume_download,
        crate::routers::nadeko::download::cancel::handle_cancel_download,
        crate::routers::nadeko::download::delete::handle_delete_download,
        crate::routers::nadeko::download::update_url::handle_update_url,
        crate::routers::nadeko::download::file::handle_download_file,
        crate::routers::nadeko::system::status::handle_status,
        crate::routers::nadeko::system::restart::handle_restart,
        crate::routers::nadeko::system::settings::handle_get_settings,
        crate::routers::nadeko::system::settings::handle_update_settings,
        crate::routers::nadeko::utils::query_url::handle_query_url,
        crate::routers::nadeko::utils::query_ytdl::handle_query_ytdl,
        crate::routers::nadeko::utils::search_ytdl::handle_search_ytdl,
        crate::routers::nadeko::utils::img::handle_proxy_image,
        crate::routers::nadeko::version::latest::handle_version_latest,
        crate::routers::nadeko::version::current::handle_version_current,
        crate::routers::nadeko::version::compare::handle_compare_versions,
        crate::routers::qbittorrent::auth_login,
        crate::routers::qbittorrent::app::app_version,
        crate::routers::qbittorrent::app::app_webapi_version,
        crate::routers::qbittorrent::app::app_preferences,
        crate::routers::qbittorrent::add::torrents_add,
        crate::routers::qbittorrent::info::torrents_info,
        crate::routers::qbittorrent::properties::torrents_properties,
        crate::routers::qbittorrent::files::torrents_files,
        crate::routers::qbittorrent::delete::torrents_delete,
        crate::routers::qbittorrent::categories::torrents_set_category,
        crate::routers::qbittorrent::categories::torrents_create_category,
        crate::routers::qbittorrent::categories::torrents_categories,
        crate::routers::qbittorrent::misc::torrents_set_share_limits,
        crate::routers::qbittorrent::misc::torrents_top_prio,
        crate::routers::qbittorrent::misc::torrents_set_force_start,
    ),
    components(
        schemas(
            nadekodon_core::signals::AuthResponse,
            crate::routers::nadeko::auth::api::ApiKeyResponse,
            crate::routers::nadeko::auth::token::TokenResponse,
            crate::utils::security::SessionResponse,
            nadekodon_core::signals::AddDownloadRequest,
            nadekodon_core::signals::AddDownloadResponse,
            nadekodon_core::signals::OkResponse,
            nadekodon_core::signals::ErrorResponse,
            nadekodon_core::signals::ServerStatus,
            nadekodon_core::signals::VersionCurrentResponse,
            nadekodon_core::signals::CompareVersionsRequest,
            nadekodon_core::signals::CompareVersionsResponse,
            nadekodon_core::signals::VersionInfo,
            nadekodon_core::signals::DoDownloadRequest,
            nadekodon_core::signals::GetDownloadListRequest,
            nadekodon_core::signals::GetDownloadListResponse,
            nadekodon_core::signals::DownloadGlance,
            nadekodon_core::signals::GetDownloadDetailsRequest,
            nadekodon_core::signals::GetDownloadDetailsResponse,
            nadekodon_core::signals::PauseDownloadRequest,
            nadekodon_core::signals::ResumeDownloadRequest,
            nadekodon_core::signals::CancelDownloadRequest,
            nadekodon_core::signals::DeleteDownloadRequest,
            nadekodon_core::signals::UpdateDownloadUrlRequest,
            nadekodon_core::signals::QueryUrlRequest,
            nadekodon_core::signals::QueryYtdlRequest,
            nadekodon_core::signals::QueryUrlResponse,
            nadekodon_core::signals::QueryYtdlResponse,
            nadekodon_core::signals::YtdlItem,
            nadekodon_core::signals::YtdlFormat,
            nadekodon_core::signals::SearchYtdlRequest,
            nadekodon_core::signals::YtdlSearchResult,
            nadekodon_core::signals::SearchYtdlResponse,
            nadekodon_core::signals::PartInfo,
            crate::routers::nadeko::download::file::DownloadFilePath,
            crate::routers::nadeko::download::details::DownloadDetailsPath,
            crate::routers::nadeko::download::list::DownloadListStreamParams,
            crate::routers::nadeko::system::settings::SettingsResponse,
            crate::routers::qbittorrent::AuthQuery,
            crate::routers::qbittorrent::app::PreferencesResponse,
            crate::routers::qbittorrent::add::TorrentsAddMultipart,
            crate::routers::qbittorrent::info::TorrentsInfoResponse,
            crate::routers::qbittorrent::properties::TorrentsPropertiesResponse,
            crate::routers::qbittorrent::files::TorrentFileResponse,
            crate::routers::qbittorrent::delete::TorrentsDeleteQuery,
            crate::routers::qbittorrent::categories::TorrentsSetCategoryForm,
            crate::routers::qbittorrent::categories::TorrentsCreateCategoryForm,
            crate::routers::qbittorrent::categories::CategoryResponse,
            crate::routers::qbittorrent::misc::TorrentsSetShareLimitsForm,
            crate::routers::qbittorrent::misc::TorrentsTopPrioForm,
            crate::routers::qbittorrent::misc::TorrentsSetForceStartForm,
        )
    ),
    modifiers(&SecurityModifier),
    security(
        ("BasicAuth" = []),
        ("ApiKeyAuth" = []),
        ("SIDCookie" = [])
    )
)]
pub struct ApiDoc;

pub fn create_docs_router(_state: SharedState) -> Router<SharedState> {
    let api = ApiDoc::openapi();

    Router::new().merge(SwaggerUi::new("/api/docs").url("/api/openapi.json", api.clone()))
}
