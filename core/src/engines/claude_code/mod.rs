//! The Claude Code engine (spec: Engines, Claude Code). Runs the person's own, unmodified
//! `claude` on their plan login, boxed to ClickWing's four tools. ClickWing never reads Claude
//! Code's configuration or credentials: `claude` finds its own login.
//!
//! One long-lived process per session. A turn is one JSON line in; it ends at the `result`
//! event out. Every `system/init` is checked: exactly the four tools, and no hook event.

use super::{Engine, PROMPT, TurnLeft};
pub use super::{EngineError, Status, TurnEnd};
use serde_json::{Value, json};
use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

/// The first version with `--permission-prompts`.
const MIN_VERSION: [u32; 3] = [2, 1, 259];
/// The tool list every `system/init` must show, and nothing else.
pub const TOOLS: [&str; 4] = [
    "mcp__clickwing__act",
    "mcp__clickwing__annotate",
    "mcp__clickwing__ask_user",
    "mcp__clickwing__observe",
];
/// A harness with no turn for this long is stopped, and started again on next use.
const IDLE: Duration = Duration::from_secs(600);
/// How often a waiting turn looks at its limits.
const POLL: Duration = Duration::from_millis(200);
/// How long an interrupted harness has to end its turn before it is stopped.
const GRACE: Duration = Duration::from_secs(3);

/// Whether the person's `claude` can be used: new enough, and signed in.
pub fn status(claude: &Path) -> Status {
    let Ok(out) = command(claude).arg("--version").output() else {
        return Status::NotInstalled;
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let version: Vec<u32> = text
        .split_whitespace()
        .next()
        .unwrap_or("")
        .split('.')
        .map_while(|n| n.parse().ok())
        .collect();
    if version.len() != 3 || version[..] < MIN_VERSION[..] {
        return Status::Failed(format!(
            "Claude Code {} or later is needed",
            MIN_VERSION.map(|n| n.to_string()).join(".")
        ));
    }
    match command(claude).args(["auth", "status"]).output() {
        Ok(o) if o.status.success() => Status::Ready,
        _ => Status::NotSignedIn,
    }
}

/// The person's `claude`, with its own folder first on `PATH`: an app opened from Finder gets
/// a short one, and a `claude` installed with npm starts `node` from beside it.
fn command(claude: &Path) -> Command {
    let mut dirs: Vec<PathBuf> = claude.parent().map(PathBuf::from).into_iter().collect();
    dirs.extend(env::split_paths(&env::var_os("PATH").unwrap_or_default()));
    let mut cmd = Command::new(claude);
    cmd.env("PATH", env::join_paths(dirs).unwrap_or_default());
    cmd
}

/// The person's `claude`: on `PATH`, or where its installers put it. Never Claude Code's
/// configuration folder.
// ponytail: an npm prefix of the person's own is not found when ClickWing starts from Finder.
pub fn find() -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> =
        env::split_paths(&env::var_os("PATH").unwrap_or_default()).collect();
    dirs.extend(env::home_dir().map(|h| h.join(".local/bin")));
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    dirs.into_iter()
        .map(|d| d.join("claude"))
        .find(|c| c.is_file())
}

pub struct Config {
    /// The person's `claude`.
    pub claude: PathBuf,
    /// `clickwing-mcp`, inside the bundle.
    pub bridge: PathBuf,
    /// The session's token file, which the bridge takes as its argument.
    pub token: PathBuf,
    /// A private folder for the prompt, the MCP config and the empty working directory.
    pub run_dir: PathBuf,
    pub model: String,
}

pub struct ClaudeCode {
    cfg: Config,
    turn_left: TurnLeft,
    running: Option<Running>,
    last_turn: Instant,
    /// Why the engine is off, once a conformance check failed.
    off: Option<String>,
}

struct Running {
    child: Child,
    stdin: ChildStdin,
    /// Its lines, read on a thread of their own so that a silent harness cannot hold a turn.
    out: Receiver<String>,
}

impl ClaudeCode {
    pub fn new(cfg: Config, turn_left: TurnLeft) -> Self {
        ClaudeCode {
            cfg,
            turn_left,
            running: None,
            last_turn: Instant::now(),
            off: None,
        }
    }

    /// Sends the person's request and reads until the turn ends. Tool calls arrive meanwhile
    /// through the bridge, on the bridge server's thread. At a limit Claude Code is
    /// interrupted, so it makes no further model call.
    pub fn send_turn(&mut self, text: &str) -> Result<TurnEnd, EngineError> {
        if let Some(why) = &self.off {
            return Err(EngineError::Conformance(why.clone()));
        }
        if self.last_turn.elapsed() > IDLE {
            self.stop();
        }
        self.last_turn = Instant::now();
        let exited = |r: &mut Running| !matches!(r.child.try_wait(), Ok(None));
        if self.running.as_mut().is_none_or(exited) {
            self.running = Some(
                self.spawn()
                    .map_err(|e| EngineError::Failed(e.to_string()))?,
            );
        }
        let r = self.running.as_mut().expect("started above");
        let line = json!({"type": "user", "message": {"role": "user",
            "content": [{"type": "text", "text": text}]}});
        let sent = writeln!(r.stdin, "{line}").and_then(|_| r.stdin.flush());
        sent.map_err(|e| EngineError::Failed(e.to_string()))?;
        let pid = r.child.id();
        let mut end = TurnEnd::default();
        let mut listed = false;
        // Why the turn is over, and when to stop waiting for Claude Code to end it.
        let mut over: Option<(String, Instant)> = None;
        loop {
            if over.is_none()
                && let Err(why) = (self.turn_left)()
            {
                interrupt(pid);
                over = Some((why, Instant::now() + GRACE));
            }
            let late = over.as_ref().is_some_and(|(_, by)| Instant::now() >= *by);
            let r = self.running.as_ref().expect("started above");
            let line = match r.out.recv_timeout(POLL) {
                Ok(line) if !late => line,
                Err(RecvTimeoutError::Timeout) if !late => continue,
                _ => {
                    self.stop();
                    let Some((why, _)) = over else {
                        return Err(EngineError::Failed("Claude Code exited".into()));
                    };
                    (end.answer, end.is_error) = (why, true);
                    return Ok(end);
                }
            };
            let Ok(msg) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            listed |= msg["subtype"] == "init";
            let unlisted = msg["type"] == "assistant" && !listed;
            let checked = conforms(&msg).and(if unlisted {
                Err("Claude Code did not say which tools it offers".into())
            } else {
                Ok(())
            });
            if let Err(why) = checked {
                self.off = Some(why.clone());
                self.stop();
                return Err(EngineError::Conformance(why));
            }
            match msg["type"].as_str() {
                Some("assistant") => {
                    if let Some(model) = msg["message"]["model"].as_str() {
                        end.model = model.into();
                    }
                    let items = msg["message"]["content"].as_array().into_iter().flatten();
                    for item in items.filter(|i| i["type"] == "tool_use") {
                        end.tools_used
                            .push(item["name"].as_str().unwrap_or("").into());
                    }
                }
                Some("result") => {
                    end.answer = msg["result"].as_str().unwrap_or("").into();
                    end.is_error = msg["is_error"] == true;
                    if let Some((why, _)) = over {
                        (end.answer, end.is_error) = (why, true);
                    }
                    return Ok(end);
                }
                _ => {}
            }
        }
    }

    /// The process to interrupt; the caller sets the session's abort flag first.
    pub fn pid(&self) -> Option<u32> {
        self.running.as_ref().map(|r| r.child.id())
    }

    pub fn stop(&mut self) {
        if let Some(mut r) = self.running.take() {
            let _ = r.child.kill();
            let _ = r.child.wait();
        }
    }

    fn spawn(&self) -> io::Result<Running> {
        let run = &self.cfg.run_dir;
        let work = run.join("work");
        fs::create_dir_all(&work)?;
        fs::set_permissions(run, fs::Permissions::from_mode(0o700))?;
        let prompt = run.join("planner.md");
        fs::write(&prompt, PROMPT)?;
        let mcp = run.join("claude-mcp.json");
        let config = json!({"mcpServers": {"clickwing": {"type": "stdio",
            "command": self.cfg.bridge, "args": [self.cfg.token]}}});
        fs::write(&mcp, config.to_string())?;
        let mut cmd = command(&self.cfg.claude);
        let path = cmd
            .get_envs()
            .find_map(|(k, v)| (k == "PATH").then_some(v?));
        let path = path.map(OsString::from).unwrap_or_default();
        cmd.args(args(&self.cfg.model, &prompt, &mcp))
            .current_dir(&work)
            .env_clear()
            .env("PATH", path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        for k in ["HOME", "USER", "LANG", "TMPDIR"] {
            if let Some(v) = env::var_os(k) {
                cmd.env(k, v);
            }
        }
        let mut child = cmd.spawn()?;
        let stdin = child.stdin.take().expect("piped");
        let lines = BufReader::new(child.stdout.take().expect("piped")).lines();
        let (tx, out) = mpsc::channel();
        // Ends with the process, or once nothing reads the lines.
        thread::spawn(move || {
            for line in lines.map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        Ok(Running { child, stdin, out })
    }
}

impl Engine for ClaudeCode {
    fn send_turn(&mut self, text: &str) -> Result<TurnEnd, EngineError> {
        ClaudeCode::send_turn(self, text)
    }
    fn stop(&mut self) {
        ClaudeCode::stop(self)
    }
}

impl Drop for ClaudeCode {
    fn drop(&mut self) {
        self.stop();
    }
}

/// SIGINT, as the spec's interrupt says. If the process exits, the next turn starts another.
pub fn interrupt(pid: u32) {
    let _ = Command::new("/bin/kill")
        .args(["-INT", &pid.to_string()])
        .status();
}

/// The spec's flag set. Never `--bare`, `--safe-mode` or `--dangerously-skip-permissions`.
fn args(model: &str, prompt: &Path, mcp: &Path) -> Vec<String> {
    let mut a: Vec<String> = [
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--model",
        model,
        "--effort",
        "low",
        "--system-prompt-file",
    ]
    .map(String::from)
    .into();
    a.push(prompt.to_string_lossy().into());
    a.extend(["--tools", "", "--mcp-config"].map(String::from));
    a.push(mcp.to_string_lossy().into());
    a.extend(
        [
            "--strict-mcp-config",
            "--allowedTools",
            "mcp__clickwing__*",
            "--restricted",
            "--setting-sources",
            "",
            "--permission-prompts",
            "none",
            "--include-hook-events",
            "--disable-slash-commands",
            "--no-chrome",
            "--no-session-persistence",
        ]
        .map(String::from),
    );
    a
}

/// The conformance check: every `system/init` lists exactly the four tools, and no hook
/// event appears at all.
fn conforms(msg: &Value) -> Result<(), String> {
    let (kind, sub) = (
        msg["type"].as_str().unwrap_or(""),
        msg["subtype"].as_str().unwrap_or(""),
    );
    if kind.contains("hook") || sub.contains("hook") {
        return Err("a hook ran in Claude Code; ClickWing cannot switch it off".into());
    }
    if (kind, sub) == ("system", "init") {
        let mut tools: Vec<&str> = msg["tools"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        tools.sort_unstable();
        if tools != TOOLS {
            let servers = &msg["mcp_servers"];
            return Err(format!(
                "Claude Code offered other tools: {tools:?}; servers: {servers}"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
