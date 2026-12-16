//! The logs (spec: Privacy and data handling). Private files, one JSON line each.
//!
//! The action log holds one line for each gate decision: time, turn, engine, app bundle ID,
//! step type, tier, rule, decision; and one for each answer to a trusted panel, with where it
//! came from. Never a label, typed text or screen content (rule 3).

use serde_json::{Value, json};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAX_BYTES: u64 = 10 * 1024 * 1024;
const MAX_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// Where the action log goes, and what each line says about the turn.
#[derive(Debug, Default, Clone)]
pub struct ActionLog {
    /// None writes nothing: the scripted shell's runs.
    pub path: Option<PathBuf>,
    pub engine: String,
    pub turn: u64,
}

impl ActionLog {
    /// Adds the time, turn and engine, and writes the line.
    pub(crate) fn write(&self, mut line: Value) {
        let Some(path) = &self.path else { return };
        line["ts"] = json!(now_ms());
        line["turn"] = json!(self.turn);
        line["engine"] = json!(self.engine);
        add(path, &line);
    }
}

pub(crate) fn now_ms() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.unwrap_or_default().as_millis() as u64
}

/// One line, in a new log if this one is full or old. A failed write never fails a step.
pub(crate) fn add(path: &Path, line: &Value) {
    let _ = rotate(path, MAX_BYTES, MAX_AGE);
    let _ = append_private(path, &line.to_string());
}

fn append_private(path: &Path, line: &str) -> io::Result<()> {
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path)?;
    // In one write: the app's main thread and the turn's write to the same file.
    f.write_all(format!("{line}\n").as_bytes())
}

/// Starts a new log when this one is too big or a week old; the last one is kept beside it.
fn rotate(path: &Path, max_bytes: u64, max_age: Duration) -> io::Result<()> {
    let Ok(meta) = fs::metadata(path) else {
        return Ok(());
    };
    let age = meta.created()?.elapsed().unwrap_or_default();
    if meta.len() >= max_bytes || age >= max_age {
        fs::rename(path, path.with_extension("1.jsonl"))?;
    }
    Ok(())
}

/// The Clear logs button: every log file in ClickWing's log folder.
pub fn clear(dir: &Path) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "jsonl") {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_log_turns_over_and_clears() {
        let dir = std::env::temp_dir().join(format!("clickwing-log-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir); // a reused PID must not find an old folder
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("actions.jsonl");
        append_private(&path, "one").unwrap();
        rotate(&path, 100, MAX_AGE).unwrap();
        assert!(path.exists(), "small and new: kept");
        rotate(&path, 3, MAX_AGE).unwrap();
        assert!(!path.exists() && dir.join("actions.1.jsonl").exists());
        append_private(&path, "two").unwrap();
        fs::write(dir.join("other.txt"), "").unwrap();
        clear(&dir).unwrap();
        let left: Vec<_> = fs::read_dir(&dir).unwrap().flatten().collect();
        assert_eq!(left.len(), 1, "only what is not a log");
        fs::remove_dir_all(dir).unwrap();
    }
}
