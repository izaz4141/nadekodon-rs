use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct QueryUrlRequest {
    pub id: String,
    pub url: String,
    pub cookie: Option<String>,
    pub user_agent: Option<String>,
    pub referer: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct QueryYtdlRequest {
    pub id: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct QueryUrlResponse {
    pub id: String,
    pub url: String,
    pub name: String,
    pub total_size: Option<u64>,
    pub accept_ranges: bool,
    pub content_type: Option<String>,
    pub is_webpage: bool,
    pub error: bool,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct QueryYtdlResponse {
    pub id: String,
    pub items: Vec<YtdlItem>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct YtdlItem {
    pub name: String,
    pub thumbnail: Option<String>,
    pub videos: Vec<YtdlFormat>,
    pub audios: Vec<YtdlFormat>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct YtdlFormat {
    pub format_id: String,
    pub ext: String,
    pub filesize: Option<u64>,
    pub url: String,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    pub note: String,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct SearchYtdlRequest {
    pub id: String,
    pub query: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct YtdlSearchResult {
    pub id: String,
    pub title: String,
    pub url: String,
    pub thumbnail: Option<String>,
    pub duration: Option<f64>,
    pub channel: Option<String>,
    pub webpage_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SearchYtdlResponse {
    pub id: String,
    pub results: Vec<YtdlSearchResult>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct DoDownloadRequest {
    pub id: String,
    pub url: Option<String>,
    pub dest: String,
    pub video_format: Option<YtdlFormat>,
    pub audio_format: Option<YtdlFormat>,
    pub is_ytdl: bool,
    pub cookie: Option<String>,
    pub user_agent: Option<String>,
    pub referer: Option<String>,
    pub category: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct DoDownloadResponse {
    pub id: String,
    pub success: bool,
    pub download_ids: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct GetDownloadListRequest {
    pub id: String,
    pub offset_index: u32,
    pub before: u32,
    pub after: u32,
    pub statuses: Vec<String>,
    pub tag: Option<i32>,
    pub search_query: Option<String>,
    pub sort_by: Option<i32>,
    pub ascending: Option<bool>,
    pub categories: Vec<String>,
    /// Revision the caller already holds. When it matches the current one the
    /// response omits the ordered id list.
    pub revision: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct GetDownloadListResponse {
    pub id: String,
    pub list: Vec<DownloadGlance>,
    pub total_count: u64,
    pub start_index: u64,
    pub tag: Option<i32>,
    /// Fingerprint of the ordered, filtered id sequence.
    pub revision: String,
    /// Ordered ids of the whole filtered list. Only sent when the caller's
    /// revision does not match.
    pub ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct DownloadGlance {
    pub id: String,
    pub download_type: String,
    pub name: String,
    pub dest: String,
    pub total_size: Option<u64>,
    pub downloaded: u64,
    pub uploaded: u64,
    pub dspeed: f64,
    pub uspeed: Option<f64>,
    pub state: String,
    pub referer: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct GetDownloadDetailsRequest {
    pub id: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct GetDownloadDetailsResponse {
    pub id: String,
    pub name: String,
    pub url: String,
    pub dest: String,
    pub total_size: Option<u64>,
    pub downloaded: u64,
    pub speed: f64,
    pub state: String,
    pub part_info: Vec<PartInfo>,
    pub uploaded: Option<u64>,
    pub upload_speed: Option<f64>,
    pub peers: Option<u64>,
    pub ratio: Option<f64>,
    pub eta: Option<String>,
    pub referer: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PartInfo {
    pub start: u64,
    pub end: u64,
    pub current: u64,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct PauseDownloadRequest {
    pub id: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PauseDownloadResponse {
    pub id: String,
    pub success: bool,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct ResumeDownloadRequest {
    pub id: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ResumeDownloadResponse {
    pub id: String,
    pub success: bool,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CancelDownloadRequest {
    pub id: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct CancelDownloadResponse {
    pub id: String,
    pub success: bool,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct DeleteDownloadRequest {
    pub id: String,
    pub delete_file: bool,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct DeleteDownloadResponse {
    pub id: String,
    pub success: bool,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct UpdateDownloadUrlRequest {
    pub id: String,
    pub new_url: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct UpdateDownloadUrlResponse {
    pub id: String,
    pub success: bool,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct AddDownloadRequest {
    pub id: String,
    pub url: String,
    pub filename: Option<String>,
    pub user_agent: Option<String>,
    pub cookie: Option<String>,
    pub referer: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct AddDownloadResponse {
    pub id: String,
    pub success: bool,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct GetCategoriesRequest {
    pub id: String,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct UpdateCategoriesRequest {
    pub id: String,
    pub categories: Vec<CategoryDisplay>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct UpdateCategoriesResponse {
    pub id: String,
    pub success: bool,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct GetCategoriesResponse {
    pub id: String,
    pub categories: Vec<CategoryDisplay>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CategoryDisplay {
    pub name: String,
    pub save_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct AuthResponse {
    pub access_token: String,
    pub csrf_token: String,
    pub expires_in: u64,
    pub refresh_token: String,
    pub refresh_expires_in: u64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct OkResponse {
    pub success: bool,
}

impl OkResponse {
    pub fn success() -> Self {
        OkResponse { success: true }
    }
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ErrorResponse {
    pub error: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ServerStatus {
    pub status: String,
    pub version: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct VersionCurrentResponse {
    pub version: String,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CompareVersionsRequest {
    pub versions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct CompareVersionsResponse {
    pub latest: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct VersionInfo {
    pub version: String,
    pub tag_name: String,
    pub release_notes: String,
    pub published_at: String,
    pub error: Option<String>,
}
