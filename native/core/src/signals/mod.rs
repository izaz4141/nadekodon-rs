use nadeko_core::redacted::Redacted;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct QueryUrlRequest {
    pub id: String,
    pub url: String,
    #[schema(value_type = Option<String>)]
    pub cookie: Option<Redacted<String>>,
    pub user_agent: Option<String>,
    pub referer: Option<String>,
    #[serde(default)]
    #[schema(value_type = Option<Vec<(String, String)>>)]
    pub headers: Option<Vec<(String, Redacted<String>)>>,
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
    #[schema(value_type = Option<String>)]
    pub cookie: Option<Redacted<String>>,
    pub user_agent: Option<String>,
    pub referer: Option<String>,
    pub category: Option<String>,
    #[serde(default)]
    #[schema(value_type = Option<Vec<(String, String)>>)]
    pub headers: Option<Vec<(String, Redacted<String>)>>,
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
    #[schema(value_type = Option<String>)]
    pub cookie: Option<Redacted<String>>,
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
    #[schema(value_type = String)]
    pub access_token: Redacted<String>,
    #[schema(value_type = String)]
    pub csrf_token: Redacted<String>,
    pub expires_in: u64,
    #[schema(value_type = String)]
    pub refresh_token: Redacted<String>,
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

#[cfg(test)]
mod tests {
    use super::{AddDownloadRequest, AuthResponse, DoDownloadRequest, QueryUrlRequest};
    use nadeko_core::redacted::Redacted;

    fn auth_response() -> AuthResponse {
        AuthResponse {
            access_token: Redacted::new("access-s3cret".to_string()),
            csrf_token: Redacted::new("csrf-s3cret".to_string()),
            expires_in: 900,
            refresh_token: Redacted::new("refresh-s3cret".to_string()),
            refresh_expires_in: 1209600,
        }
    }

    fn query_request() -> QueryUrlRequest {
        QueryUrlRequest {
            id: "req".to_string(),
            url: "https://example.com/file".to_string(),
            cookie: Some(Redacted::new("cookie-s3cret".to_string())),
            user_agent: None,
            referer: None,
            headers: Some(vec![(
                "Authorization".to_string(),
                Redacted::new("Bearer header-s3cret".to_string()),
            )]),
        }
    }

    fn download_request() -> DoDownloadRequest {
        DoDownloadRequest {
            id: "req".to_string(),
            url: Some("https://example.com/file".to_string()),
            dest: "/tmp".to_string(),
            video_format: None,
            audio_format: None,
            is_ytdl: false,
            cookie: Some(Redacted::new("cookie-s3cret".to_string())),
            user_agent: None,
            referer: None,
            category: None,
            headers: Some(vec![(
                "X-API-Key".to_string(),
                Redacted::new("api-header-s3cret".to_string()),
            )]),
        }
    }

    fn add_download_request() -> AddDownloadRequest {
        AddDownloadRequest {
            id: "req".to_string(),
            url: "https://example.com/file".to_string(),
            filename: None,
            user_agent: None,
            cookie: Some(Redacted::new("add-cookie-s3cret".to_string())),
            referer: None,
        }
    }

    #[test]
    fn auth_response_debug_redacts_tokens() {
        let debug = format!("{:?}", auth_response());

        assert!(!debug.contains("access-s3cret"));
        assert!(!debug.contains("csrf-s3cret"));
        assert!(!debug.contains("refresh-s3cret"));
        assert!(debug.contains("Redacted(<redacted>)"));
    }

    #[test]
    fn auth_response_serialises_tokens_as_strings() {
        let json = serde_json::to_value(auth_response()).ok();

        assert!(matches!(
            json,
            Some(value)
                if value.get("access_token").and_then(|v| v.as_str()) == Some("access-s3cret")
                    && value.get("csrf_token").and_then(|v| v.as_str()) == Some("csrf-s3cret")
                    && value.get("refresh_token").and_then(|v| v.as_str())
                        == Some("refresh-s3cret")
        ));
    }

    #[test]
    fn download_request_debug_redacts_credentials() {
        let debug = format!(
            "{:?} {:?} {:?}",
            query_request(),
            download_request(),
            add_download_request()
        );

        assert!(!debug.contains("cookie-s3cret"));
        assert!(!debug.contains("add-cookie-s3cret"));
        assert!(!debug.contains("header-s3cret"));
        assert!(!debug.contains("api-header-s3cret"));
        assert!(debug.contains("Redacted(<redacted>)"));
    }

    #[test]
    fn download_requests_deserialise_secret_fields() {
        let query = serde_json::from_value::<QueryUrlRequest>(serde_json::json!({
            "id": "req",
            "url": "https://example.com/file",
            "cookie": "cookie-s3cret",
            "user_agent": null,
            "referer": null,
            "headers": [["Authorization", "Bearer header-s3cret"]],
        }));
        let download = serde_json::from_value::<DoDownloadRequest>(serde_json::json!({
            "id": "req",
            "url": "https://example.com/file",
            "dest": "/tmp",
            "video_format": null,
            "audio_format": null,
            "is_ytdl": false,
            "cookie": "cookie-s3cret",
            "user_agent": null,
            "referer": null,
            "category": null,
            "headers": [["X-API-Key", "api-header-s3cret"]],
        }));
        let add = serde_json::from_value::<AddDownloadRequest>(serde_json::json!({
            "id": "req",
            "url": "https://example.com/file",
            "filename": null,
            "user_agent": null,
            "cookie": "add-cookie-s3cret",
            "referer": null,
        }));

        assert!(matches!(
            query,
            Ok(value)
                if value.cookie.as_ref().map(|v| v.expose().as_str()) == Some("cookie-s3cret")
                    && value
                        .headers
                        .as_ref()
                        .and_then(|headers| headers.first())
                        .map(|(_, value)| value.expose().as_str())
                        == Some("Bearer header-s3cret")
        ));
        assert!(matches!(
            download,
            Ok(value)
                if value.cookie.as_ref().map(|v| v.expose().as_str()) == Some("cookie-s3cret")
                    && value
                        .headers
                        .as_ref()
                        .and_then(|headers| headers.first())
                        .map(|(_, value)| value.expose().as_str())
                        == Some("api-header-s3cret")
        ));
        assert!(matches!(
            add,
            Ok(value)
                if value.cookie.as_ref().map(|v| v.expose().as_str())
                    == Some("add-cookie-s3cret")
        ));
    }
}
