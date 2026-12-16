//! The wrapper round the pinned `agent-desktop` CLI (spec: Desktop control).
//!
//! - Every call runs with an empty environment and `AGENT_DESKTOP_HOME` set to ClickWing's
//!   private folder (mode 0700), which `start` and `wipe` empty.
//! - Text to type goes on stdin, never in process arguments. Values a model chooses go after
//!   `=` or `--`, and refs are checked first, so none can be read as a flag.
//! - `act` re-reads its target with `snapshot --root <ref>` before every step and refuses with
//!   `Stale` if role, label, frame or window changed (gate step 5). Never `get`: it can answer
//!   from the saved ref map, and phase 0 saw it report a relabelled button's old label.
//! - Only refs from the newest snapshot of an app are accepted; the driver accepts old ones.
//!
//! Rule 1: this module is private to the core, and the policy gate (M5) is its only caller.

use crate::hands::Hands;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

const LOCK: &str = include_str!("../../../third_party/agent-desktop.lock");
const SLOW_SNAPSHOT_MS: u128 = 1_000;
/// Above this the model gets the skeleton and drills down with `root` (spec: Known limits).
const MAX_TREE_TOKENS: usize = 6_000;

/// What the gate needs to know about one element, as the snapshot reported it.
#[derive(Debug, Clone, PartialEq)]
pub struct Facts {
    pub role: String,
    pub label: String,
    /// x, y, width, height in screen points.
    pub frame: Option<[f64; 4]>,
    pub secure: bool,
    /// The driver's window ID (`w-<n>`); one window belongs to one process.
    pub window: String,
    pub window_title: String,
    /// Inside a sheet, dialog or alert.
    pub in_dialog: bool,
    pub focused: bool,
    /// A field's text, as the driver reports it. Never present for a secure field.
    pub value: Option<String>,
    /// Inside a web area: page content, not the app's own controls.
    pub in_web: bool,
}

impl Facts {
    /// What the re-read compares: role, label, frame and window. A field's text and focus
    /// change when the field is used, which does not make it another target.
    fn same_target(&self, other: &Facts) -> bool {
        (&self.role, &self.label, self.frame, &self.window)
            == (&other.role, &other.label, other.frame, &other.window)
    }
}

#[derive(Debug)]
pub struct Snapshot {
    pub id: String,
    pub app: String,
    pub complete: bool,
    /// Only the outline of the window, as the whole was too big.
    pub skeleton: bool,
    /// Screen content: goes to the model as untrusted data, never to a log.
    pub tree: Value,
}

#[derive(Debug)]
pub enum DriverError {
    /// The target changed or is gone (status `stale`), with a fresh snapshot when one was taken.
    Stale { fresh: Option<Snapshot> },
    /// Anything else (status `driver_error`, with the code). Ends the batch. Refs never match
    /// more than one element, so the driver's `AMBIGUOUS_TARGET` lands here too.
    Failed { code: String, message: String },
}

/// One step, as the tool contract's `act` ops name them. Refs are `@<snapshot_id>:e<n>`.
#[derive(Debug)]
pub enum Step {
    Click(String),
    DoubleClick(String),
    RightClick(String),
    Type {
        target: String,
        text: String,
    },
    SetValue {
        target: String,
        text: String,
    },
    /// Real key events, with the app already brought forward by the shell: the one use of
    /// `--headed`. The whole text in one call, never `--interval-ms`.
    TypeForward {
        target: String,
        text: String,
    },
    Press {
        app: String,
        key: String,
    },
    Scroll {
        target: String,
        direction: String,
    },
    Select {
        target: String,
        option: String,
    },
    Toggle(String),
    Expand(String),
    Collapse(String),
    Focus(String),
    Launch(String),
    /// Wait until `text` appears in the app, at most 5 seconds.
    Wait {
        app: String,
        text: String,
    },
}

impl Step {
    fn target(&self) -> Option<&str> {
        use Step::*;
        match self {
            Click(t) | DoubleClick(t) | RightClick(t) | Toggle(t) | Expand(t) | Collapse(t)
            | Focus(t) => Some(t),
            Type { target, .. }
            | TypeForward { target, .. }
            | SetValue { target, .. }
            | Scroll { target, .. }
            | Select { target, .. } => Some(target),
            Press { .. } | Launch(_) | Wait { .. } => None,
        }
    }

    /// Arguments, and text for stdin. Never `launch --arg/--env/--cwd/--cdp`.
    fn args(&self) -> (Vec<String>, Option<&str>) {
        use Step::*;
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        match self {
            Click(t) => (v(&["click", t]), None),
            DoubleClick(t) => (v(&["double-click", t]), None),
            RightClick(t) => (v(&["right-click", t]), None),
            Toggle(t) => (v(&["toggle", t]), None),
            Expand(t) => (v(&["expand", t]), None),
            Collapse(t) => (v(&["collapse", t]), None),
            Focus(t) => (v(&["focus", t]), None),
            Type { target, text } => (v(&["type", target, "--stdin"]), Some(text)),
            TypeForward { target, text } => {
                (v(&["type", target, "--headed", "--stdin"]), Some(text))
            }
            SetValue { target, text } => (v(&["set-value", target, "--stdin"]), Some(text)),
            Scroll { target, direction } => (
                v(&["scroll", target, &format!("--direction={direction}")]),
                None,
            ),
            Select { target, option } => (v(&["select", target, "--", option]), None),
            Press { app, key } => (v(&["press", &format!("--app={app}"), "--", key]), None),
            Launch(app) => (v(&["launch", &format!("--app={app}")]), None),
            Wait { app, text } => (
                v(&[
                    "wait",
                    &format!("--app={app}"),
                    &format!("--text={text}"),
                    "--timeout=5000",
                ]),
                None,
            ),
        }
    }
}

struct Newest {
    id: String,
    app: String,
    /// The driver's window ID (`w-<n>`).
    window: String,
    facts: HashMap<String, Facts>,
}

pub struct Driver {
    bin: PathBuf,
    home: PathBuf,
    latency_log: PathBuf,
    /// A read slower than this many milliseconds is logged. Tests set it, so timing on a
    /// loaded machine cannot change which driver calls they see.
    pub(crate) slow_after: u128,
    /// The newest snapshot per app.
    newest: HashMap<String, Newest>,
    /// The session's own: either one ends a command that is running.
    pub(crate) stop: Arc<AtomicBool>,
    pub(crate) hands: Arc<Hands>,
}

/// The codes of a command that was ended early: by Stop, and by the person's own keys, click or
/// pointer while real keys were being typed.
pub(crate) const STOPPED: &str = "STOPPED";
pub(crate) const INPUT: &str = "INPUT";

impl Driver {
    /// Makes `home` private and empty (the launch wipe covers a crash), then refuses to go on
    /// unless the driver is the pinned version and Accessibility is granted.
    pub fn start(bin: PathBuf, home: PathBuf, latency_log: PathBuf) -> Result<Self, DriverError> {
        fs::create_dir_all(&home).map_err(io_failed)?;
        fs::set_permissions(&home, fs::Permissions::from_mode(0o700)).map_err(io_failed)?;
        let mut d = Driver {
            bin,
            home,
            latency_log,
            slow_after: SLOW_SNAPSHOT_MS,
            newest: HashMap::new(),
            stop: Arc::default(),
            hands: Arc::default(),
        };
        d.wipe()?;
        let found = d.run(&["version"], None)?;
        let pin = pinned_version();
        if found["version"].as_str() != Some(pin) {
            return Err(failed(
                "VERSION_MISMATCH",
                &format!("driver is not the pinned {pin}"),
            ));
        }
        let status = d.run(&["status"], None)?;
        if status["permissions"]["accessibility"]["state"] != "granted" {
            return Err(failed(
                "PERM_DENIED",
                "macOS does not let ClickWing use other apps yet",
            ));
        }
        Ok(d)
    }

    /// Deletes everything in the driver's folder: after every turn, at quit and at launch.
    pub fn wipe(&mut self) -> Result<(), DriverError> {
        self.newest.clear();
        for entry in fs::read_dir(&self.home).map_err(io_failed)? {
            let entry = entry.map_err(io_failed)?;
            let is_dir = entry.file_type().map_err(io_failed)?.is_dir(); // a link is not followed
            let path = entry.path();
            if is_dir {
                fs::remove_dir_all(path)
            } else {
                fs::remove_file(path)
            }
            .map_err(io_failed)?;
        }
        Ok(())
    }

    /// Reads an app's tree, or the region under `root`, a ref from the app's newest snapshot.
    /// A tree too big for a model comes as its skeleton.
    pub fn snapshot(&mut self, app: &str, root: Option<&str>) -> Result<Snapshot, DriverError> {
        self.read(app, root, MAX_TREE_TOKENS)
    }

    /// The whole tree: for the fast path, which shows it to no model. The skeleton if it is more
    /// than the driver itself can hold.
    pub fn whole(&mut self, app: &str) -> Result<Snapshot, DriverError> {
        self.read(app, None, usize::MAX)
    }

    fn read(
        &mut self,
        app: &str,
        root: Option<&str>,
        most: usize,
    ) -> Result<Snapshot, DriverError> {
        if let Some(r) = root {
            self.current(r)?;
        }
        let started = Instant::now();
        let (mut data, mut skeleton) = self.see(app, root, View::Full)?;
        let window = data["window"]["id"].as_str().unwrap_or("").to_string();
        if !skeleton && tokens(&data["tree"]) > most {
            data = self.run(&snapshot_args(app, root, View::Skeleton), None)?;
            skeleton = true;
        }
        if skeleton {
            // The driver can call its skeleton complete; to the model it never is.
            data["complete"] = false.into();
        }
        let ms = started.elapsed().as_millis();
        let (mut snap, facts) = read_snapshot(app, data)?;
        snap.skeleton = skeleton;
        if ms > self.slow_after {
            self.log_slow(app, count_nodes(&snap.tree), ms);
        }
        match (root, self.newest.get_mut(app)) {
            // A drill keeps the snapshot ID and replaces the refs below the root.
            (Some(_), Some(n)) if n.id == snap.id => n.facts.extend(facts),
            _ => {
                let n = Newest {
                    id: snap.id.clone(),
                    app: app.to_string(),
                    window,
                    facts,
                };
                self.newest.insert(app.to_string(), n);
            }
        }
        Ok(snap)
    }

    /// A snapshot's data. A long web page in a busy window is more than the driver can hold
    /// (1 MB of refs); then the skeleton, with true.
    fn see(&self, app: &str, root: Option<&str>, view: View) -> Result<(Value, bool), DriverError> {
        match self.run(&snapshot_args(app, root, view), None) {
            Err(DriverError::Failed { code, .. }) if code == "TREE_TOO_LARGE" => self
                .run(&snapshot_args(app, root, View::Skeleton), None)
                .map(|data| (data, true)),
            r => r.map(|data| (data, false)),
        }
    }

    /// The name of the running app with this bundle ID, from `list-apps`.
    pub fn app_name(&self, bundle_id: &str) -> Option<String> {
        let apps = self.run(&["list-apps"], None).ok()?;
        let all = apps["apps"].as_array()?;
        let app = all.iter().find(|a| a["bundle_id"] == bundle_id)?;
        app["name"].as_str().map(str::to_string)
    }

    /// The facts recorded for a ref, if it is from its app's newest snapshot.
    pub fn facts(&self, target: &str) -> Option<(&str, &Facts)> {
        self.current(target).ok()
    }

    /// The window in an app's newest snapshot, by the system's number (`w-<n>`). None until
    /// the app has been read in this turn.
    pub fn window(&self, app: &str) -> Option<u32> {
        let id = &self.newest.get(app)?.window;
        id.strip_prefix("w-")?.parse().ok()
    }

    /// The focused element in an app's newest snapshot: what a key press lands on.
    pub fn focused(&self, app: &str) -> Option<(&str, &Facts)> {
        let mut all = self.newest.get(app)?.facts.iter();
        all.find(|(_, f)| f.focused).map(|(r, f)| (r.as_str(), f))
    }

    /// After the person confirmed a step that sends text or a key: the element is the same, has
    /// the same text and, if it had the focus, still has it. In a terminal the text is the line
    /// that runs. Otherwise what they read is no longer what would happen.
    pub fn unchanged(&mut self, target: &str) -> Result<(), DriverError> {
        let known = self.current(target)?.1.clone();
        let (app, now) = self.verify(target)?;
        if now.value == known.value && now.focused == known.focused {
            return Ok(());
        }
        Err(self.stale(&app))
    }

    /// Runs one step after re-reading its target. A click is never retried: its result is
    /// `delivered_unverified`, and the fresh tree after `act` is the only confirmation.
    pub fn act(&mut self, step: &Step) -> Result<(), DriverError> {
        let app = match step.target() {
            Some(t) => Some(self.verify(t)?.0),
            None => None,
        };
        let (args, stdin) = step.args();
        match (self.run(&args, stdin), app) {
            (Err(DriverError::Stale { .. }), Some(app)) => Err(self.stale(&app)),
            (r, _) => r.map(|_| ()),
        }
    }

    /// Gate step 5: a live read of the target, compared with what was classified.
    /// Returns the target's app and what the read found.
    fn verify(&mut self, target: &str) -> Result<(String, Facts), DriverError> {
        let (app, known) = self
            .current(target)
            .map(|(a, f)| (a.to_string(), f.clone()))?;
        // ponytail: a drill on a container also renews the refs below it; targets are controls.
        // All of a page is below its scroll area, and none of it says which area this is.
        let view = match known.role.as_str() {
            "scrollarea" => View::Skeleton,
            _ => View::Controls,
        };
        let now = match self.see(&app, Some(target), view) {
            Ok((data, _)) => read_snapshot(&app, data)?.1.remove(target),
            Err(DriverError::Stale { .. }) => None,
            Err(e) => return Err(e),
        };
        match now {
            Some(n) if n.same_target(&known) => Ok((app, n)),
            _ => Err(self.stale(&app)),
        }
    }

    /// What a live read finds of a target, after the same check as before an action.
    pub fn live(&mut self, target: &str) -> Result<Facts, DriverError> {
        self.verify(target).map(|(_, now)| now)
    }

    /// A field's text, read live after the same check as before an action, for typing by
    /// setting the value (D20). None is an empty field. A secure field is never read.
    pub fn live_value(&mut self, target: &str) -> Result<Option<String>, DriverError> {
        let (_, now) = self.verify(target)?;
        if now.secure {
            return Err(failed("NOT_READY", "the field is secure"));
        }
        Ok(now.value)
    }

    /// Whether the app has a window to read.
    pub fn has_window(&self, app: &str) -> bool {
        self.run(&["list-windows", &format!("--app={app}")], None)
            .is_ok_and(|w| w.as_array().is_some_and(|w| !w.is_empty()))
    }

    /// Part of the pre-typing check: a live read shows the field focused and not secure, and
    /// `list-windows` shows its window as the key window.
    pub fn ready_to_type(&mut self, target: &str) -> bool {
        let Ok((app, known)) = self
            .current(target)
            .map(|(a, f)| (a.to_string(), f.clone()))
        else {
            return false;
        };
        let now = self.run(&snapshot_args(&app, Some(target), View::Controls), None);
        let now = now
            .ok()
            .and_then(|d| read_snapshot(&app, d).ok()?.1.remove(target));
        let key_window = self.run(&["list-windows", &format!("--app={app}")], None);
        let key_window = key_window.ok().is_some_and(|w| {
            let mut all = w.as_array().into_iter().flatten();
            all.any(|w| w["id"] == known.window.as_str() && w["is_focused"] == true)
        });
        now.is_some_and(|n| n.focused && !n.secure) && key_window
    }

    fn stale(&mut self, app: &str) -> DriverError {
        DriverError::Stale {
            fresh: self.snapshot(app, None).ok(),
        }
    }

    /// The app and facts for a ref from its app's newest snapshot; any other ref is stale.
    fn current(&self, target: &str) -> Result<(&str, &Facts), DriverError> {
        if !is_ref(target) {
            return Err(failed("INVALID_REF", "not a snapshot ref"));
        }
        let id = &target[1..target.find(':').unwrap_or(0)];
        self.newest
            .values()
            .find(|n| n.id == id)
            .and_then(|n| Some((n.app.as_str(), n.facts.get(target)?)))
            .ok_or(DriverError::Stale { fresh: None })
    }

    /// One retry, and only when the driver says it is safe. Never after a timeout.
    fn run<S: AsRef<OsStr>>(&self, args: &[S], stdin: Option<&str>) -> Result<Value, DriverError> {
        let first = args.first().map_or(OsStr::new(""), |a| a.as_ref());
        let limit = deadline(&first.to_string_lossy());
        match self.run_once(args, stdin, limit) {
            Err((_, true)) => self.run_once(args, stdin, limit),
            r => r,
        }
        .map_err(|(e, _)| e)
    }

    fn run_once<S: AsRef<OsStr>>(
        &self,
        args: &[S],
        stdin: Option<&str>,
        limit: Duration,
    ) -> Result<Value, (DriverError, bool)> {
        let io = |e| (io_failed(e), false);
        let has = |flag: &str| args.iter().any(|a| a.as_ref() == flag);
        // A key press that is running is left to finish: its keys must come up again.
        let (typing, press) = (has("--headed"), has("press"));
        let ended = |running: bool| {
            let stop = self.stop.load(Ordering::SeqCst) && !(running && press);
            let input = || typing && self.hands.touched();
            stop.then_some(STOPPED).or_else(|| input().then_some(INPUT))
        };
        if let Some(code) = ended(false) {
            return Err((failed(code, "ended by the person"), false));
        }
        let mut child = Command::new(&self.bin)
            .args(args)
            .env_clear()
            .env("AGENT_DESKTOP_HOME", &self.home)
            .process_group(0) // its own group, so a timeout also ends the helper it starts
            .stdin(if stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(io)?;
        // Writing and reading on their own threads, so a driver that stops reading or
        // writing cannot hold this one past the deadline.
        if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
            let text = text.to_owned();
            thread::spawn(move || pipe.write_all(text.as_bytes()));
        }
        let mut stdout = child.stdout.take().expect("stdout is piped");
        let reader = thread::spawn(move || {
            let mut buf = Vec::new();
            stdout.read_to_end(&mut buf).map(|_| buf)
        });
        let started = Instant::now();
        // ponytail: polls every 5 ms, which adds up to 5 ms to a call; a child-exit
        // notification needs unsafe code or a new dependency.
        let status = loop {
            if let Some(status) = child.try_wait().map_err(io)? {
                break status;
            }
            let late = (started.elapsed() >= limit).then_some("TIMEOUT");
            if let Some(code) = ended(true).or(late) {
                let group = format!("-{}", child.id());
                let _ = Command::new("/bin/kill")
                    .args(["-s", "KILL", "--", &group])
                    .status();
                let _ = child.kill();
                let _ = child.wait();
                let why = if code == "TIMEOUT" {
                    "timeout"
                } else {
                    "ended by the person"
                };
                return Err((failed(code, why), false));
            }
            thread::sleep(Duration::from_millis(5));
        };
        let out = reader.join().unwrap_or(Ok(Vec::new())).map_err(io)?;
        let data = parse(&out)?;
        if !status.success() {
            return Err((failed("EXIT", "driver exited non-zero after ok"), false));
        }
        Ok(data)
    }

    /// One line in the latency log for a snapshot over 1 second: bundle ID, node count and
    /// time, never screen content. A failed write never fails the step.
    fn log_slow(&self, app: &str, nodes: usize, ms: u128) {
        let apps = self.run(&["list-apps"], None).unwrap_or_default();
        let bundle_id = find_app(&apps, app)
            .next()
            .and_then(|a| a["bundle_id"].as_str());
        self.log(json!({ "event": "slow_snapshot", "bundle_id": bundle_id,
                         "nodes": nodes, "ms": ms as u64 }));
    }

    /// One line in the latency log, with the time added. Bundle IDs, counts and timings only,
    /// never screen content. A failed write never fails the step.
    pub fn log(&self, mut line: Value) {
        line["ts"] = crate::log::now_ms().into();
        crate::log::add(&self.latency_log, &line);
    }
}

/// How long one driver call may take before its process group is killed: 5 seconds for
/// reads and for `wait` (the spec's wait bound), 10 seconds for actions.
fn deadline(command: &str) -> Duration {
    match command {
        "click" | "double-click" | "right-click" | "type" | "set-value" | "press" | "scroll"
        | "select" | "toggle" | "expand" | "collapse" | "focus" | "launch" => {
            Duration::from_secs(10)
        }
        _ => Duration::from_secs(5),
    }
}

/// The model's whole tree, static text included; its skeleton when that is too big; or the
/// controls only, for the re-read before an action.
#[derive(Clone, Copy)]
enum View {
    Full,
    Skeleton,
    Controls,
}

fn snapshot_args(app: &str, root: Option<&str>, view: View) -> Vec<String> {
    let mut a = vec![
        "snapshot".into(),
        format!("--app={app}"),
        "--compact".into(),
        "--include-bounds".into(),
    ];
    match view {
        View::Full => {}
        View::Skeleton => {
            a.push("--skeleton".into());
            // Below a root the driver's skeleton is the whole tree, so the depth is set here.
            a.extend(root.map(|_| "--max-depth=2".into()));
        }
        View::Controls => a.push("-i".into()),
    }
    a.extend(root.map(|r| format!("--root={r}")));
    a
}

// ponytail: 4 bytes of compact JSON to a token; a tokenizer if the cap proves too loose.
fn tokens(tree: &Value) -> usize {
    tree.to_string().len() / 4
}

/// The envelope's `data`, or a typed error and whether one retry is safe.
fn parse(stdout: &[u8]) -> Result<Value, (DriverError, bool)> {
    let Ok(mut env) = serde_json::from_slice::<Value>(stdout) else {
        return Err((
            failed("UNPARSEABLE", "driver output is not one JSON envelope"),
            false,
        ));
    };
    if env["ok"] == true {
        return Ok(env["data"].take());
    }
    let e = &mut env["error"];
    // These two are never retried as they are, whatever the disposition says.
    let again = e["code"] != "TIMEOUT" && e["code"] != "TREE_TOO_LARGE";
    let safe = e["disposition"]["retry"] == "safe" && again;
    let err = match e["code"].as_str().unwrap_or("UNKNOWN") {
        "STALE_REF" | "SNAPSHOT_NOT_FOUND" => DriverError::Stale { fresh: None },
        code => failed(code, e["message"].as_str().unwrap_or("")),
    };
    Err((err, safe))
}

fn read_snapshot(
    app: &str,
    mut data: Value,
) -> Result<(Snapshot, HashMap<String, Facts>), DriverError> {
    let (Some(id), Some(window)) = (data["snapshot_id"].as_str(), data["window"]["id"].as_str())
    else {
        return Err(failed("UNEXPECTED", "snapshot without an ID or a window"));
    };
    let window = Window {
        id: window.to_string(),
        title: data["window"]["title"].as_str().unwrap_or("").to_string(),
    };
    let id = id.to_string();
    let mut facts = HashMap::new();
    collect_facts(&data["tree"], &window, (false, false), &mut facts);
    let snap = Snapshot {
        id,
        app: app.to_string(),
        complete: data["complete"] == true,
        skeleton: false,
        tree: data["tree"].take(),
    };
    Ok((snap, facts))
}

struct Window {
    id: String,
    title: String,
}

fn collect_facts(
    node: &Value,
    window: &Window,
    (in_dialog, in_web): (bool, bool),
    out: &mut HashMap<String, Facts>,
) {
    let states = node["states"].as_array();
    let has = |state: &str| states.is_some_and(|s| s.iter().any(|x| x == state));
    if let Some(r) = node["ref_id"].as_str() {
        let b = &node["bounds"];
        let frame = [&b["x"], &b["y"], &b["width"], &b["height"]].map(Value::as_f64);
        out.insert(
            r.to_string(),
            Facts {
                role: node["role"].as_str().unwrap_or("").to_string(),
                label: node["name"].as_str().unwrap_or("").to_string(),
                frame: frame
                    .iter()
                    .all(Option::is_some)
                    .then(|| frame.map(Option::unwrap_or_default)),
                secure: has("secure"),
                window: window.id.clone(),
                window_title: window.title.clone(),
                in_dialog,
                focused: has("focused"),
                value: node["value"].as_str().map(str::to_string),
                in_web,
            },
        );
    }
    let role = node["role"].as_str();
    let dialog = in_dialog || matches!(role, Some("sheet" | "dialog" | "alert"));
    let web = in_web || role == Some("webarea");
    for child in node["children"].as_array().into_iter().flatten() {
        collect_facts(child, window, (dialog, web), out);
    }
}

/// `list-apps` data is `{"apps": [...]}`.
fn find_app<'a>(apps: &'a Value, name: &str) -> impl Iterator<Item = &'a Value> {
    let all = apps["apps"].as_array().into_iter().flatten();
    all.filter(move |a| a["name"] == name)
}

fn count_nodes(node: &Value) -> usize {
    1 + node["children"]
        .as_array()
        .map_or(0, |c| c.iter().map(count_nodes).sum())
}

/// `@<snapshot_id>:e<n>`, as the tool contract's pattern has it.
fn is_ref(s: &str) -> bool {
    let Some((id, n)) = s.strip_prefix('@').and_then(|r| r.split_once(":e")) else {
        return false;
    };
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && !n.is_empty()
        && n.bytes().all(|b| b.is_ascii_digit())
}

pub(crate) fn pinned_version() -> &'static str {
    LOCK.lines()
        .find_map(|l| l.strip_prefix("version v"))
        .expect("third_party/agent-desktop.lock has a version line")
}

fn failed(code: &str, message: &str) -> DriverError {
    DriverError::Failed {
        code: code.to_string(),
        message: message.to_string(),
    }
}

fn io_failed(e: io::Error) -> DriverError {
    failed("IO", &e.to_string())
}

#[cfg(test)]
mod tests;
