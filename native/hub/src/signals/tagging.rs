use rinf::{DartSignal, RustSignal};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, DartSignal)]
pub struct CreateTaggingRequest {
    pub id: String,
    pub name: String,
    pub description: String,
}

#[derive(Serialize, RustSignal)]
pub struct CreateTaggingResponse {
    pub id: String,
    pub success: String,
}

#[derive(Deserialize, DartSignal)]
pub struct PutTaggingRequest {
    pub id: String,
    pub name: String,
    pub tag: String,
}

#[derive(Serialize, RustSignal)]
pub struct PutTaggingResponse {
    pub id: String,
    pub success: String,
}
