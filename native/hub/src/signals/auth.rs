use crate::secret;
use rinf::{DartSignal, RustSignal};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, DartSignal)]
pub struct GenerateMasterKeyRequest {
    pub id: String,
}

#[derive(Serialize, RustSignal)]
pub struct GenerateMasterKeyResponse {
    pub id: String,
    pub success: bool,
    pub error: Option<String>,
}

#[derive(Debug, Deserialize, DartSignal)]
pub struct Login {
    pub id: String,
    pub iuser: String,
    pub ipass: secret::String,
    pub ruser: String,
    pub rpass: secret::String,
}

#[derive(Serialize, RustSignal)]
pub struct LoginResult {
    pub id: String,
    pub success: bool,
    pub user_id: String,
    pub username: String,
}

#[derive(Deserialize, DartSignal)]
pub struct SignInStoredAccount {
    pub id: String,
    pub host: String,
    pub port: u16,
    pub username: String,
}

#[derive(Debug, Serialize, RustSignal)]
pub struct SignInStoredAccountResult {
    pub id: String,
    pub success: bool,
    pub unauthorized: bool,
    pub access_token: secret::String,
    pub csrf_token: secret::String,
    pub expires_in: u64,
    pub refresh_token: secret::String,
    pub refresh_expires_in: u64,
    pub username: String,
    pub label: String,
    pub api_key: secret::String,
    pub error: Option<String>,
}

#[derive(Debug, Deserialize, DartSignal)]
pub struct TestLoginRequest {
    pub id: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: secret::String,
    pub api_key: secret::String,
}

#[derive(Serialize, RustSignal)]
pub struct TestLoginResponse {
    pub id: String,
    pub success: bool,
    pub error: Option<String>,
}

#[derive(Debug, Deserialize, DartSignal)]
pub struct AddAccountRequest {
    pub id: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: secret::String,
    pub api_key: secret::String,
    pub label: String,
}

#[derive(Serialize, RustSignal)]
pub struct AddAccountResponse {
    pub id: String,
    pub success: bool,
    pub api_key: secret::String,
    pub error: Option<String>,
}

#[derive(Deserialize, DartSignal)]
pub struct RemoveAccountRequest {
    pub id: String,
    pub host: String,
    pub port: u16,
    pub username: String,
}

#[derive(Serialize, RustSignal)]
pub struct RemoveAccountResponse {
    pub id: String,
    pub success: bool,
    pub error: Option<String>,
}

#[derive(Debug, Deserialize, DartSignal)]
pub struct UpdateCredentialsRequest {
    pub id: String,
    pub current_password: secret::String,
    pub new_username: Option<String>,
    pub new_password: Option<secret::String>,
    pub server_port: Option<u16>,
}

#[derive(Serialize, RustSignal)]
pub struct UpdateCredentialsResponse {
    pub id: String,
    pub success: bool,
    pub error: Option<String>,
}

#[derive(Deserialize, DartSignal)]
pub struct RegenerateApiKeyRequest {
    pub id: String,
}

#[derive(Serialize, RustSignal)]
pub struct RegenerateApiKeyResponse {
    pub id: String,
    pub success: bool,
    pub error: Option<String>,
}

#[derive(Deserialize, DartSignal)]
pub struct GetApiKeyRequest {
    pub id: String,
}

#[derive(Debug, Serialize, RustSignal)]
pub struct GetApiKeyResponse {
    pub id: String,
    pub success: bool,
    pub api_key: secret::String,
    pub error: Option<String>,
}

#[derive(Debug, Deserialize, DartSignal)]
pub struct UpdateAccountApiKeyRequest {
    pub id: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub api_key: secret::String,
}

#[derive(Serialize, RustSignal)]
pub struct UpdateAccountApiKeyResponse {
    pub id: String,
    pub success: bool,
    pub error: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::{Login, SignInStoredAccountResult};

    fn login() -> Login {
        Login {
            id: "req".to_string(),
            iuser: "alice".to_string(),
            ipass: "hash-s3cret".into(),
            ruser: "alice".to_string(),
            rpass: "pass-s3cret".into(),
        }
    }

    fn sign_in_result() -> SignInStoredAccountResult {
        SignInStoredAccountResult {
            id: "req".to_string(),
            success: true,
            unauthorized: false,
            access_token: "access-s3cret".into(),
            csrf_token: "csrf-s3cret".into(),
            expires_in: 900,
            refresh_token: "refresh-s3cret".into(),
            refresh_expires_in: 1209600,
            username: "alice".to_string(),
            label: "Local".to_string(),
            api_key: "api-s3cret".into(),
            error: None,
        }
    }

    #[test]
    fn login_debug_redacts_passwords() {
        let debug = format!("{:?}", login());

        assert!(!debug.contains("hash-s3cret"));
        assert!(!debug.contains("pass-s3cret"));
        assert!(debug.contains("Redacted(<redacted>)"));
    }

    #[test]
    fn login_deserialises_passwords() {
        let json = serde_json::json!({
            "id": "req",
            "iuser": "alice",
            "ipass": "hash-s3cret",
            "ruser": "alice",
            "rpass": "pass-s3cret",
        });

        let login = serde_json::from_value::<Login>(json);

        assert!(matches!(
            login,
            Ok(value)
                if value.ipass.as_str() == "hash-s3cret"
                    && value.rpass.as_str() == "pass-s3cret"
        ));
    }

    #[test]
    fn sign_in_result_debug_redacts_tokens() {
        let debug = format!("{:?}", sign_in_result());

        assert!(!debug.contains("access-s3cret"));
        assert!(!debug.contains("csrf-s3cret"));
        assert!(!debug.contains("refresh-s3cret"));
        assert!(debug.contains("Redacted(<redacted>)"));
    }

    #[test]
    fn sign_in_result_serialises_tokens() {
        let json = serde_json::to_value(sign_in_result()).ok();

        assert!(matches!(
            json,
            Some(value)
                if value.get("access_token").and_then(|v| v.as_str()) == Some("access-s3cret")
                    && value.get("csrf_token").and_then(|v| v.as_str()) == Some("csrf-s3cret")
                    && value.get("refresh_token").and_then(|v| v.as_str())
                        == Some("refresh-s3cret")
        ));
    }
}
