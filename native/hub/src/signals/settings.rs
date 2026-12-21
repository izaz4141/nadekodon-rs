use rinf::{DartSignal, RustSignal};
use serde::{Deserialize, Serialize};

#[derive(Serialize, RustSignal)]
pub struct GlobalSettingsResponse {
    pub id: String,
    pub settings_json: Option<String>,
}

#[derive(Deserialize, DartSignal)]
pub struct GetGlobalSettingsRequest {
    pub id: String,
}
