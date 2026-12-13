use nadeko_core::master_key::{KeyBytes, MasterKey, MasterKeyError, MasterKeySlot};
use uuid::Uuid;

/// Builds an owned key copy from the 64-character hex key the app stores.
pub fn key_bytes(hex_key: &str) -> Result<KeyBytes, MasterKeyError> {
    let key = MasterKey::from_hex(hex_key)?;
    let slot = MasterKeySlot::new();
    slot.set(key)?;
    slot.bytes()
}

/// Generates a fresh 64-character hex master key.
pub fn generate_master_key() -> String {
    let mut key = String::with_capacity(64);
    key.push_str(&Uuid::new_v4().simple().to_string());
    key.push_str(&Uuid::new_v4().simple().to_string());
    key
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_bytes_accepts_a_hex_key() {
        let key = key_bytes(&"11".repeat(32)).expect("valid key");
        let encrypted = key.encrypt("secret").expect("encrypt");
        assert_eq!(key.decrypt(&encrypted).expect("decrypt"), "secret");
    }

    #[test]
    fn invalid_hex_is_rejected() {
        assert!(key_bytes("not-a-key").is_err());
    }

    #[test]
    fn generated_keys_are_valid_hex() {
        let key = generate_master_key();
        assert_eq!(key.len(), 64);
        assert!(key_bytes(&key).is_ok());
    }
}
