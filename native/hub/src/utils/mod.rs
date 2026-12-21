pub mod database;
pub mod logger;
pub mod master_key;
pub mod security;
pub mod server;
pub mod tagging;
pub mod ytdlp;

use nadeko_core::master_key::KeyBytes;
use nadekodon_core::app_context::AppContext;

/// Returns a zeroized-on-drop copy of the master key, logging when it is
/// unavailable so every signal handler can answer or skip consistently.
pub fn master_key_or_log(context: &AppContext) -> Option<KeyBytes> {
    match context.master_key_bytes() {
        Ok(key) => Some(key),
        Err(e) => {
            logger::error(&format!("master key unavailable: {e}"));
            None
        }
    }
}
