//! API keys, in the Keychain only (spec: API keys and local models). A key is read when a
//! request is sent and dropped after it; it is never written to a file, a log or the
//! environment. One generic password per account, under ClickWing's own service name.

use crate::policy::SELF_BUNDLE_ID;
use security_framework::passwords::{
    delete_generic_password, get_generic_password, set_generic_password,
};

fn service() -> String {
    format!("{}.api-key", *SELF_BUNDLE_ID)
}

/// Saves or replaces the key for an account, such as `anthropic` or `openrouter`.
pub fn store(account: &str, key: &str) -> Result<(), String> {
    set_generic_password(&service(), account, key.as_bytes()).map_err(|e| e.to_string())
}

/// The key, if the person saved one.
pub fn read(account: &str) -> Option<String> {
    let bytes = get_generic_password(&service(), account).ok()?;
    String::from_utf8(bytes).ok()
}

pub fn delete(account: &str) -> Result<(), String> {
    delete_generic_password(&service(), account).map_err(|e| e.to_string())
}
