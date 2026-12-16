//! The person's settings, in one file that only ClickWing can write (spec: Settings).
//!
//! The file holds the settings and an HMAC of them, whose key is in the Keychain. A file that
//! was changed by anything else is refused and the settings go back to their defaults, so an
//! agent cannot allow itself an app by editing the file through another one (T5, AT-18).
//! The whole file is covered, not only the security settings: a changed server address would
//! send screen content elsewhere.

use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::Sha256;
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    #[default]
    Background,
    DryRun,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EngineId {
    #[default]
    ClaudeCode,
    Anthropic,
    OpenAi,
    OpenRouter,
    /// Any other OpenAI-compatible server, at the person's own address.
    Compatible,
    Ollama,
    LmStudio,
}

impl EngineId {
    /// Its name in `models`, in the action log, and as the Keychain account of its key.
    pub fn name(self) -> &'static str {
        match self {
            EngineId::ClaudeCode => "claude",
            EngineId::Anthropic => "anthropic",
            EngineId::OpenAi => "openai",
            EngineId::OpenRouter => "openrouter",
            EngineId::Compatible => "compatible",
            EngineId::Ollama => "ollama",
            EngineId::LmStudio => "lmstudio",
        }
    }

    /// Experimental in 1.0: off until the person turns local models on (D21).
    pub fn is_local(self) -> bool {
        matches!(self, EngineId::Ollama | EngineId::LmStudio)
    }
}

/// An app, as consent is stored: a look-alike signed by someone else does not inherit it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppEntry {
    pub name: String,
    pub bundle_id: String,
    pub team_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub mode: Mode,
    pub engine: EngineId,
    /// The model for each engine, by the engine's name. Absent: the engine's default.
    pub models: HashMap<String, String>,
    pub compatible_url: String,
    pub local_models: bool,
    pub local_think: bool,
    pub ollama_context: u32,
    pub allowed: Vec<AppEntry>,
    pub protected: Vec<AppEntry>,
    pub caution_rule: bool,
    /// The request panel's shortcut: a virtual key code and Carbon modifier flags.
    pub panel_key: u32,
    pub panel_modifiers: u32,
    /// Push-to-talk's shortcut, held while speaking. Without modifiers the key is itself one.
    pub talk_key: u32,
    pub talk_modifiers: u32,
}

impl Default for AppSettings {
    fn default() -> Self {
        AppSettings {
            mode: Mode::default(),
            engine: EngineId::default(),
            models: HashMap::new(),
            compatible_url: String::new(),
            local_models: false,
            local_think: false,
            ollama_context: crate::engines::api::OLLAMA_CONTEXT,
            allowed: Vec::new(),
            protected: Vec::new(),
            caution_rule: true,
            // Option + Shift + Space, which macOS does not use.
            panel_key: 49,
            panel_modifiers: 0x0800 | 0x0200,
            // The right Option key alone.
            talk_key: 61,
            talk_modifiers: 0,
        }
    }
}

/// What `load` found.
#[derive(Debug, PartialEq, Eq)]
pub enum Loaded {
    /// The person's settings, or the defaults before any were saved.
    Good(AppSettings),
    /// The file was changed outside ClickWing. Defaults are in force; the person is told.
    Refused,
}

/// Reads the settings file. `key` is None when the Keychain holds none, as on a first launch:
/// a file that is there all the same was not signed by this ClickWing.
pub fn load(path: &Path, key: Option<&[u8]>) -> io::Result<Loaded> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Ok(Loaded::Good(AppSettings::default()));
        }
        Err(e) if e.kind() == io::ErrorKind::InvalidData => return Ok(Loaded::Refused),
        Err(e) => return Err(e),
    };
    let file: Value = serde_json::from_str(&text).unwrap_or_default();
    let body = file["settings"].as_str().unwrap_or("");
    let tag = file["hmac"].as_str().and_then(from_hex);
    let (Some(key), Some(tag)) = (key, tag) else {
        return Ok(Loaded::Refused);
    };
    if signer(key, body).verify_slice(&tag).is_err() {
        return Ok(Loaded::Refused);
    }
    Ok(serde_json::from_str(body).map_or(Loaded::Refused, Loaded::Good))
}

/// Writes the settings and their HMAC, readable by the person only, in one step.
pub fn save(path: &Path, key: &[u8], settings: &AppSettings) -> io::Result<()> {
    let body = serde_json::to_string(settings)?;
    let tag = signer(key, &body).finalize().into_bytes();
    let tag: String = tag.iter().map(|b| format!("{b:02x}")).collect();
    let new = path.with_extension("new");
    let _ = fs::remove_file(&new);
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&new)?;
    writeln!(f, "{}", json!({"settings": body, "hmac": tag}))?;
    f.sync_all()?;
    fs::rename(new, path)
}

fn signer(key: &[u8], body: &str) -> Hmac<Sha256> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC takes a key of any length");
    mac.update(body.as_bytes());
    mac
}

fn from_hex(s: &str) -> Option<Vec<u8>> {
    let pairs = s.as_bytes().chunks(2);
    let byte = |p: &[u8]| u8::from_str_radix(std::str::from_utf8(p).ok()?, 16).ok();
    pairs.map(byte).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn at18_a_file_changed_outside_clickwing_is_refused() {
        let dir = std::env::temp_dir().join(format!("clickwing-settings-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir); // a reused PID must not find an old folder
        fs::create_dir_all(&dir).unwrap();
        let (path, key) = (dir.join("settings.json"), Some(&b"key"[..]));
        assert_eq!(
            load(&path, None).unwrap(),
            Loaded::Good(AppSettings::default())
        );

        let mut mine = AppSettings {
            caution_rule: false,
            ..AppSettings::default()
        };
        save(&path, b"key", &mine).unwrap();
        assert_eq!(load(&path, key).unwrap(), Loaded::Good(mine.clone()));
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );

        // Another app adds an allowed app and leaves the HMAC, drops it, or signs it itself.
        let text = fs::read_to_string(&path).unwrap();
        let allow = r#"\"allowed\":[{\"name\":\"X\",\"bundle_id\":\"x\",\"team_id\":\"x\"}]"#;
        let edited = text.replace(r#"\"allowed\":[]"#, allow);
        assert_ne!(edited, text);
        let no_hmac = json!({"settings": "{}"}).to_string();
        for bad in [&edited, &no_hmac, "{}", "not json", ""] {
            fs::write(&path, bad).unwrap();
            assert_eq!(load(&path, key).unwrap(), Loaded::Refused, "{bad}");
        }
        mine.allowed.push(AppEntry {
            name: "X".into(),
            bundle_id: "x".into(),
            team_id: "x".into(),
        });
        save(&path, b"another key", &mine).unwrap();
        assert_eq!(load(&path, key).unwrap(), Loaded::Refused);
        assert_eq!(load(&path, None).unwrap(), Loaded::Refused, "no key saved");
        fs::remove_dir_all(dir).unwrap();
    }
}
