use crate::secret;
use rinf::{DartSignal, RustSignal, SignalPiece};
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, DartSignal)]
pub struct QueryUrlRequest {
    pub id: String,
    pub url: String,
    pub cookie: Option<secret::String>,
    pub user_agent: Option<String>,
    pub referer: Option<String>,
    pub headers: Option<Vec<(String, secret::String)>>,
}

#[derive(Serialize, RustSignal)]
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

#[derive(Debug, Deserialize, DartSignal)]
pub struct DoDownloadRequest {
    pub id: String,
    pub url: Option<String>,
    pub dest: String,
    pub video_format: Option<YtdlFormat>,
    pub audio_format: Option<YtdlFormat>,
    pub is_ytdl: bool,
    pub cookie: Option<secret::String>,
    pub user_agent: Option<String>,
    pub referer: Option<String>,
    pub category: Option<String>,
    pub headers: Option<Vec<(String, secret::String)>>,
}

#[derive(Debug, Serialize, Deserialize, SignalPiece)]
pub struct YtdlFormat {
    pub format_id: String,
    pub ext: String,
    pub filesize: Option<u64>,
    pub url: String,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    pub note: String,
}

#[derive(Serialize, RustSignal)]
pub struct DoDownloadResponse {
    pub id: String,
    pub success: bool,
    pub download_ids: Vec<String>,
}

#[derive(Deserialize, DartSignal)]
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
    pub revision: Option<String>,
}

#[derive(Serialize, RustSignal)]
pub struct GetDownloadListResponse {
    pub id: String,
    pub list: Vec<DownloadGlance>,
    pub total_count: u64,
    pub start_index: u64,
    pub tag: Option<i32>,
    pub revision: String,
    pub ids: Option<Vec<String>>,
}

#[derive(Serialize, Deserialize, SignalPiece)]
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

#[derive(Deserialize, DartSignal)]
pub struct GetDownloadDetailsRequest {
    pub id: String,
}

#[derive(Serialize, RustSignal)]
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

#[derive(Serialize, Deserialize, SignalPiece)]
pub struct PartInfo {
    pub start: u64,
    pub end: u64,
    pub current: u64,
}

#[derive(Deserialize, DartSignal)]
pub struct PauseDownloadRequest {
    pub id: String,
}

#[derive(Serialize, RustSignal)]
pub struct PauseDownloadResponse {
    pub id: String,
    pub success: bool,
}

#[derive(Deserialize, DartSignal)]
pub struct ResumeDownloadRequest {
    pub id: String,
}

#[derive(Serialize, RustSignal)]
pub struct ResumeDownloadResponse {
    pub id: String,
    pub success: bool,
}

#[derive(Deserialize, DartSignal)]
pub struct CancelDownloadRequest {
    pub id: String,
}

#[derive(Serialize, RustSignal)]
pub struct CancelDownloadResponse {
    pub id: String,
    pub success: bool,
}

#[derive(Deserialize, DartSignal)]
pub struct DeleteDownloadRequest {
    pub id: String,
    pub delete_file: bool,
}

#[derive(Serialize, RustSignal)]
pub struct DeleteDownloadResponse {
    pub id: String,
    pub success: bool,
}

#[derive(Deserialize, DartSignal)]
pub struct UpdateDownloadUrlRequest {
    pub id: String,
    pub new_url: String,
}

#[derive(Serialize, RustSignal)]
pub struct UpdateDownloadUrlResponse {
    pub id: String,
    pub success: bool,
}

#[derive(Debug, Serialize, RustSignal)]
pub struct AddDownloadRequest {
    pub id: String,
    pub url: String,
    pub filename: Option<String>,
    pub user_agent: Option<String>,
    pub cookie: Option<secret::String>,
    pub referer: Option<String>,
}

#[derive(Deserialize, DartSignal)]
pub struct GetCategoriesRequest {
    pub id: String,
}

#[derive(Deserialize, DartSignal)]
pub struct UpdateCategoriesRequest {
    pub id: String,
    pub categories: Vec<CategoryDisplay>,
}

#[derive(Serialize, RustSignal)]
pub struct UpdateCategoriesResponse {
    pub id: String,
    pub success: bool,
}

#[derive(Serialize, RustSignal)]
pub struct GetCategoriesResponse {
    pub id: String,
    pub categories: Vec<CategoryDisplay>,
}

#[derive(Serialize, Deserialize, SignalPiece)]
pub struct CategoryDisplay {
    pub name: String,
    pub save_path: Option<String>,
}

#[derive(Deserialize, DartSignal)]
pub struct FfmpegResult {
    pub id: String,
    pub success: bool,
    pub log: String,
}

#[cfg(test)]
mod tests {
    use super::{AddDownloadRequest, DoDownloadRequest, QueryUrlRequest};

    fn query_request() -> QueryUrlRequest {
        QueryUrlRequest {
            id: "req".to_string(),
            url: "https://example.com/file".to_string(),
            cookie: Some("cookie-s3cret".into()),
            user_agent: None,
            referer: None,
            headers: Some(vec![(
                "Authorization".to_string(),
                "Bearer header-s3cret".into(),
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
            cookie: Some("cookie-s3cret".into()),
            user_agent: None,
            referer: None,
            category: None,
            headers: Some(vec![("X-API-Key".to_string(), "api-header-s3cret".into())]),
        }
    }

    fn add_download_request() -> AddDownloadRequest {
        AddDownloadRequest {
            id: "req".to_string(),
            url: "https://example.com/file".to_string(),
            filename: None,
            user_agent: None,
            cookie: Some("add-cookie-s3cret".into()),
            referer: None,
        }
    }

    #[test]
    fn download_requests_debug_redacts_credentials() {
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
        assert!(matches!(
            query,
            Ok(value)
                if value.cookie.as_ref().map(|v| v.as_str()) == Some("cookie-s3cret")
                    && value
                        .headers
                        .as_ref()
                        .and_then(|headers| headers.first())
                        .map(|(_, value)| value.as_str())
                        == Some("Bearer header-s3cret")
        ));
        assert!(matches!(
            download,
            Ok(value)
                if value.cookie.as_ref().map(|v| v.as_str()) == Some("cookie-s3cret")
                    && value
                        .headers
                        .as_ref()
                        .and_then(|headers| headers.first())
                        .map(|(_, value)| value.as_str())
                        == Some("api-header-s3cret")
        ));
    }
}
