//! The Claude Code engine (spec: Engines, Claude Code). Runs the person's own, unmodified
//! `claude` on their plan login, boxed to ClickWing's four tools. ClickWing never reads Claude
//! Code's configuration or credentials: `claude` finds its own login.
//!
//! One long-lived process per session. A turn is one JSON line in; it ends at the `result`
//! event out. Every `system/init` is checked: exactly the four tools, and no hook event.

use serde_json::{Value, json};
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

/// The first version with `--permission-prompts`.
const MIN_VERSION: [u32; 3] = [2, 1, 259];
const PROMPT: &str = include_str!("../../../../prompts/planner.md");
/// The tool list every `system/init` must show, and nothing else.
pub const TOOLS: [&str; 4] = [
    "mcp__clickwing__act",
    "mcp__clickwing__annotate",
    "mcp__clickwing__ask_user",
    "mcp__clickwing__observe",
];
/// A harness with no turn for this long is stopped, and started again on next use.
const IDLE: Duration = Duration::from_secs(600);

#[derive(Debug, PartialEq, Eq)]
pub enum Status {
    NotInstalled,
    NotSignedIn,
    Ready,
    Failed(String),
}

/// Whether the person's `claude` can be used: new enough, and signed in.
pub fn status(claude: &Path) -> Status {
    let Ok(out) = Command::new(claude).arg("--version").output() else {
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
    match Command::new(claude).args(["auth", "status"]).output() {
        Ok(o) if o.status.success() => Status::Ready,
        _ => Status::NotSignedIn,
    }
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

#[derive(Debug, PartialEq, Eq)]
pub enum EngineError {
    /// The conformance check failed: the engine is now off.
    Conformance(String),
    Failed(String),
}

/// How a turn ended.
#[derive(Debug, Default)]
pub struct TurnEnd {
    /// The model's final answer, for the person.
    pub answer: String,
    pub is_error: bool,
    /// The tools it called, in order.
    pub tools_used: Vec<String>,
}

pub struct ClaudeCode {
    cfg: Config,
    running: Option<Running>,
    last_turn: Instant,
    /// Why the engine is off, once a conformance check failed.
    off: Option<String>,
}

struct Running {
    child: Child,
    stdin: ChildStdin,
    out: BufReader<ChildStdout>,
}

impl ClaudeCode {
    pub fn new(cfg: Config) -> Self {
        ClaudeCode {
            cfg,
            running: None,
            last_turn: Instant::now(),
            off: None,
        }
    }

    /// Sends the person's request and reads until the turn ends. Tool calls arrive meanwhile
    /// through the bridge, on the bridge server's thread.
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
        let mut end = TurnEnd::default();
        let mut line = String::new();
        loop {
            line.clear();
            match r.out.read_line(&mut line) {
                Ok(0) | Err(_) => {
                    self.running = None;
                    return Err(EngineError::Failed("Claude Code exited".into()));
                }
                Ok(_) => {}
            }
            let Ok(msg) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if let Err(why) = conforms(&msg) {
                self.off = Some(why.clone());
                self.stop();
                return Err(EngineError::Conformance(why));
            }
            match msg["type"].as_str() {
                Some("assistant") => {
                    let items = msg["message"]["content"].as_array().into_iter().flatten();
                    for item in items.filter(|i| i["type"] == "tool_use") {
                        end.tools_used
                            .push(item["name"].as_str().unwrap_or("").into());
                    }
                }
                Some("result") => {
                    end.answer = msg["result"].as_str().unwrap_or("").into();
                    end.is_error = msg["is_error"] == true;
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
        let mut cmd = Command::new(&self.cfg.claude);
        cmd.args(args(&self.cfg.model, &prompt, &mcp))
            .current_dir(&work)
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        for k in ["HOME", "PATH", "USER", "LANG", "TMPDIR"] {
            if let Some(v) = std::env::var_os(k) {
                cmd.env(k, v);
            }
        }
        let mut child = cmd.spawn()?;
        let stdin = child.stdin.take().expect("piped");
        let out = BufReader::new(child.stdout.take().expect("piped"));
        Ok(Running { child, stdin, out })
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
