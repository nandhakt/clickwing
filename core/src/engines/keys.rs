//! API keys, in the Keychain only (spec: API keys and local models). A key is read when a
//! request is sent and dropped after it; it is never written to a file, a log or the
//! environment. One generic password per account, under ClickWing's own service name.

#[cfg(target_os = "macos")]
use security_framework::passwords::{
    delete_generic_password, get_generic_password, set_generic_password,
};

#[cfg(target_os = "macos")]
fn service() -> String {
    format!("{}.api-key", *crate::policy::SELF_BUNDLE_ID)
}

#[cfg(target_os = "macos")]
/// Saves or replaces the key for an account, such as `anthropic` or `openrouter`.
pub fn store(account: &str, key: &str) -> Result<(), String> {
    set_generic_password(&service(), account, key.as_bytes()).map_err(|e| e.to_string())
}

#[cfg(target_os = "macos")]
/// The key, if the person saved one.
pub fn read(account: &str) -> Option<String> {
    let bytes = get_generic_password(&service(), account).ok()?;
    String::from_utf8(bytes).ok()
}

#[cfg(target_os = "macos")]
pub fn delete(account: &str) -> Result<(), String> {
    delete_generic_password(&service(), account).map_err(|e| e.to_string())
}

// Elsewhere (CI's Linux) there is no Keychain: no key is ever found or kept.
#[cfg(not(target_os = "macos"))]
pub fn store(_: &str, _: &str) -> Result<(), String> {
    Err("no Keychain on this platform".into())
}
#[cfg(not(target_os = "macos"))]
pub fn read(_: &str) -> Option<String> {
    None
}
#[cfg(not(target_os = "macos"))]
pub fn delete(_: &str) -> Result<(), String> {
    Err("no Keychain on this platform".into())
}
