use std::path::Path;

use nadeko_core::master_key::{
    KeyBytes, KeySource, MASTER_KEY_LEN, MasterKey, MasterKeyConfig, MasterKeyError, MasterKeySlot,
    MasterKeyStore,
};

const CONFIG: MasterKeyConfig = MasterKeyConfig {
    env_var: "NADEKO_SERVER_MASTER_KEY",
    key_file_prefix: "nadekodon-mk1:",
    tag_prefix: "nadekodon",
};

fn store(home: &Path) -> MasterKeyStore {
    MasterKeyStore::at_home(home, CONFIG)
}

/// Loads the master key for `home` or creates and persists a new one.
///
/// An existing file is never overwritten. Any read, decode or validation
/// failure is returned as an error so the caller cannot silently replace a key
/// that may still decrypt stored data.
pub fn resolve(home: &Path, device_id: &str) -> Result<(MasterKey, KeySource), MasterKeyError> {
    store(home).resolve(device_id)
}

/// Reads the master key for `home` without creating or replacing it.
pub fn read_existing(
    home: &Path,
    device_id: &str,
) -> Result<(MasterKey, KeySource), MasterKeyError> {
    store(home).read_existing(device_id)
}

/// Builds an owned key copy for tests that need a fixed key.
pub fn key_for_test(bytes: [u8; MASTER_KEY_LEN]) -> KeyBytes {
    let key = MasterKey::from_hex(&hex::encode(bytes)).expect("test key is valid hex");
    let slot = MasterKeySlot::new();
    slot.set(key).expect("an empty slot accepts the first key");
    slot.bytes().expect("the slot holds a key")
}
