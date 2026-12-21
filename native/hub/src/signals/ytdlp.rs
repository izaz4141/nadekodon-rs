use rinf::{DartSignal, RustSignal, SignalPiece};
use serde::{Deserialize, Serialize};

use super::download::YtdlFormat;

#[derive(Deserialize, DartSignal)]
pub struct QueryYtdlRequest {
    pub id: String,
    pub url: String,
}

#[derive(Serialize, RustSignal)]
pub struct QueryYtdlResponse {
    pub id: String,
    pub items: Vec<YtdlItem>,
    pub error: Option<String>,
}

#[derive(Serialize, SignalPiece)]
pub struct YtdlItem {
    pub name: String,
    pub thumbnail: Option<String>,
    pub videos: Vec<YtdlFormat>,
    pub audios: Vec<YtdlFormat>,
}

#[derive(Deserialize, DartSignal)]
pub struct SearchYtdlRequest {
    pub id: String,
    pub query: String,
}

#[derive(Serialize, SignalPiece)]
pub struct YtdlSearchResult {
    pub id: String,
    pub title: String,
    pub url: String,
    pub thumbnail: Option<String>,
    pub duration: Option<f64>,
    pub channel: Option<String>,
    pub webpage_url: Option<String>,
}

#[derive(Serialize, RustSignal)]
pub struct SearchYtdlResponse {
    pub id: String,
    pub results: Vec<YtdlSearchResult>,
    pub error: Option<String>,
}
