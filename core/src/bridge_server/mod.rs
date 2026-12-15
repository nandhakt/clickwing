//! The socket the MCP bridge connects to (spec: Architecture, boundary rules 2 and 3).
//!
//! A Unix socket, `bridge.sock`, in a 0700 folder beside a 0600 `token` file that holds a new
//! random token for each session. A connection is served only if its peer passes the check
//! (in release builds: the bridge, signed by ClickWing's team) and its first line is the
//! token. Then the core speaks MCP over newline-delimited JSON-RPC; the bridge only relays.

use serde_json::{Value, json};
use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

/// The four tools, from the spec's Tool contract (a test keeps the two the same).
const TOOLS: &str = include_str!("../../../schema/tools.json");
pub const SOCKET: &str = "bridge.sock";
pub const TOKEN: &str = "token";
/// A peer that has not sent the token by then is dropped.
const AUTH_WAIT: Duration = Duration::from_secs(2);
const TOKEN_BYTES: usize = 32;

/// What a tool call does. M9 connects it to the session, which validates the arguments
/// against the schema before anything runs.
pub trait Tools: Send + 'static {
    /// The tool's result, sent to the model as text.
    fn call(&mut self, name: &str, arguments: &Value) -> Value;
    /// The time left in the turn, or why it is over: then the model is not called again.
    fn turn_left(&mut self) -> Result<Duration, String>;
}

/// Who may connect besides holding the token.
#[derive(Clone)]
pub enum PeerCheck {
    /// Development builds: the token only. The menu shows "Development build" (M12).
    Development,
    /// Release builds: the peer must be signed with this identifier by this team.
    Signed { identifier: String, team: String },
}

/// Stops serving and removes the socket and the token file when dropped.
pub struct BridgeServer {
    dir: PathBuf,
}

impl BridgeServer {
    pub fn start(dir: &Path, check: PeerCheck, tools: impl Tools) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
        let token = new_token()?;
        let token_path = dir.join(TOKEN);
        let _ = fs::remove_file(&token_path);
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&token_path)?;
        file.write_all(token.as_bytes())?;
        let socket = dir.join(SOCKET);
        let _ = fs::remove_file(&socket);
        let listener = UnixListener::bind(&socket)?;
        fs::set_permissions(&socket, fs::Permissions::from_mode(0o600))?;
        // ponytail: one connection at a time; Claude Code runs one bridge per session.
        thread::spawn(move || {
            let mut tools = tools;
            for stream in listener.incoming().flatten() {
                let _ = serve(stream, &token, &check, &mut tools);
            }
        });
        Ok(BridgeServer { dir: dir.into() })
    }
}

impl Drop for BridgeServer {
    fn drop(&mut self) {
        // ponytail: the accept thread stays parked on the unlinked socket until the app quits.
        let _ = fs::remove_file(self.dir.join(SOCKET));
        let _ = fs::remove_file(self.dir.join(TOKEN));
    }
}

/// Checks the peer, then the token, then answers MCP until the peer hangs up.
fn serve(
    stream: UnixStream,
    token: &str,
    check: &PeerCheck,
    tools: &mut impl Tools,
) -> io::Result<()> {
    if !peer_ok(&stream, check) {
        return Ok(());
    }
    stream.set_read_timeout(Some(AUTH_WAIT))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    (&mut reader)
        .take(2 * TOKEN_BYTES as u64 + 1)
        .read_line(&mut line)?;
    if !same(line.trim_end_matches('\n').as_bytes(), token.as_bytes()) {
        return Ok(());
    }
    stream.set_read_timeout(None)?;
    let mut out = stream;
    for line in reader.lines() {
        if let Some(reply) = answer(&line?, tools) {
            writeln!(out, "{reply}")?;
        }
    }
    Ok(())
}

/// One JSON-RPC message in, at most one out. Notifications and responses get no reply;
/// unknown methods, such as Claude Code's `server/discover`, get an error.
fn answer(line: &str, tools: &mut impl Tools) -> Option<Value> {
    let Ok(msg) = serde_json::from_str::<Value>(line) else {
        return Some(error(Value::Null, -32700, "parse error"));
    };
    let (Some(id), Some(method)) = (msg.get("id").cloned(), msg["method"].as_str()) else {
        return None;
    };
    let params = &msg["params"];
    let result = match method {
        "initialize" => json!({
            "protocolVersion": params["protocolVersion"].as_str().unwrap_or("2025-06-18"),
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "clickwing", "version": env!("CARGO_PKG_VERSION") },
        }),
        "ping" => json!({}),
        "tools/list" => json!({ "tools": serde_json::from_str::<Value>(TOOLS).ok()? }),
        "tools/call" => {
            let name = params["name"].as_str().unwrap_or("");
            let out = tools.call(name, &params["arguments"]);
            json!({ "content": [{ "type": "text", "text": out.to_string() }] })
        }
        _ => return Some(error(id, -32601, "method not found")),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

fn error(id: Value, code: i32, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// 32 random bytes, in hex.
pub(crate) fn new_token() -> io::Result<String> {
    let mut bytes = [0u8; TOKEN_BYTES];
    fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Compares in time that does not depend on where the first difference is.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

fn peer_ok(stream: &UnixStream, check: &PeerCheck) -> bool {
    match check {
        PeerCheck::Development => true,
        PeerCheck::Signed { identifier, team } => {
            let plain = |s: &str| {
                !s.is_empty()
                    && s.chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
            };
            plain(identifier) && plain(team) && signed_by(stream, identifier, team)
        }
    }
}

/// Whether the peer process, named by its audit token (not its PID, which can be reused),
/// satisfies the code-signing requirement for the bridge.
#[cfg(target_os = "macos")]
fn signed_by(stream: &UnixStream, identifier: &str, team: &str) -> bool {
    use core_foundation::base::TCFType;
    use core_foundation::data::CFData;
    use nix::sys::socket::{getsockopt, sockopt::LocalPeerToken};
    use security_framework::os::macos::code_signing::{Flags, GuestAttributes, SecCode};
    let Ok(token) = getsockopt(stream, LocalPeerToken) else {
        return false;
    };
    let bytes: Vec<u8> = token.val.iter().flat_map(|v| v.to_ne_bytes()).collect();
    let data = CFData::from_buffer(&bytes);
    let mut attrs = GuestAttributes::new();
    attrs.set_audit_token(data.as_concrete_TypeRef());
    let requirement = format!(
        "identifier \"{identifier}\" and anchor apple generic and certificate leaf[subject.OU] = \"{team}\""
    );
    let (Ok(requirement), Ok(code)) = (
        requirement.parse(),
        SecCode::copy_guest_with_attribues(None, &attrs, Flags::NONE),
    ) else {
        return false;
    };
    code.check_validity(Flags::NONE, &requirement).is_ok()
}

/// Elsewhere there is no signature to check, so a release build refuses every peer.
#[cfg(not(target_os = "macos"))]
fn signed_by(_: &UnixStream, _: &str, _: &str) -> bool {
    false
}

#[cfg(test)]
mod tests;
