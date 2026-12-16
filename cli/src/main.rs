//! CLICKWING_TEST_ONLY. Runs `fixture/scenarios/*.toml` against FixtureApp through the core's
//! session, with a scripted shell in place of the person. Never part of the app bundle.
//!
//! Usage, from the repository root: `clickwing-cli <driver> [--bridge <clickwing-mcp>] <file>...`
//! or `clickwing-cli --store-key <account>`, which saves a key in the Keychain. It asks for the
//! key without showing it, or reads it from a pipe. Never put a key in a command: it would
//! stay in the shell's history.
//!
//! Every read and every action goes through `Session`, so through the gate (rule 1, no
//! exceptions). The fixture apps are allowed by the test policy; state is read with `observe`.
//!
//! A scenario lists steps. A task (`fixture/tasks/`) gives a `request` instead, which the
//! engine named by `CLICKWING_ENGINE` carries out (AT-03, AT-13): `claude` (the default) is
//! the person's own Claude Code through the bridge, which needs `--bridge` and uses their plan;
//! `anthropic`, `openai` and `openrouter` use the key saved for that account and are billed;
//! `ollama` runs a local model. `CLICKWING_MODEL` names the model.
//!
//! `--bench` before the files measures instead: ten fast commands five times each (AT-25), and,
//! only if `CLICKWING_ENGINE` is set, each task given five times on that engine (`bench.rs`).

mod bench;

use clickwing_core::bridge_server::{BridgeServer, PeerCheck, TOKEN};
use clickwing_core::engines::api::{self, Api, ApiConfig, ApiEngine, Key};
use clickwing_core::engines::claude_code::{self, ClaudeCode, Config, TOOLS};
use clickwing_core::engines::{Engine, Status, TurnEnd, keys};
use clickwing_core::policy::{Op, Settings};
use clickwing_core::session::{
    Confirmation, Consent, DefaultButton, Facts, Request, Session, Shell,
};
use clickwing_core::tools::SessionTools;
use serde_json::Value;
use std::cell::Cell;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use std::{env, fs, thread};
use toml::Table;

const APP: &str = "FixtureApp";
const TEAM: &str = "SCRIPTED";
/// The test policy: FixtureApp stands in for a browser.
const OVERLAY: &str = include_str!("../../fixture/policy-overlay.toml");

/// The person, scripted: fixed answers to consent and confirmation.
struct Scripted {
    consent: bool,
    confirm: bool,
    /// Bring FixtureApp forward while the next step runs. macOS 26 refuses a background
    /// app's own activation, so the fixture cannot take the front itself; the shell stages it.
    steal: Cell<bool>,
    /// The answer to "bring <app> to the front to type here?"
    forward: bool,
    /// Put the front back where it was just after bringing an app forward, so the
    /// pre-typing check finds another app in front.
    steal_after_forward: bool,
    /// The answer to `ask_user`; none means dismissed.
    answer: Option<String>,
}

impl Shell for Scripted {
    fn identify(&self, app: &str) -> Option<(String, String)> {
        bundle_id(app).map(|b| (b, TEAM.into()))
    }
    fn consent(&mut self, _: &str, _: &str, _: &str) -> Consent {
        if self.consent {
            Consent::Session
        } else {
            Consent::NotNow
        }
    }
    fn confirm(&mut self, _: &Confirmation) -> bool {
        self.confirm
    }
    fn default_button(&self, app: &str, f: &Facts) -> DefaultButton {
        match probe(app, f).0.as_str() {
            "no" => DefaultButton::No,
            "window" => DefaultButton::InWindow,
            _ => DefaultButton::This,
        }
    }
    fn activate(&mut self, bundle_id: &str) -> bool {
        let ok = Command::new("/usr/bin/open")
            .args(["-b", bundle_id])
            .status();
        ok.is_ok_and(|s| s.success()) && front_becomes(bundle_id)
    }
    fn is_rich_text(&self, app: &str, f: &Facts) -> bool {
        probe(app, f).1
    }
    fn scroll(&mut self, app: &str, f: &Facts, direction: &str) -> Option<bool> {
        match run_probe(app, f, &[direction]).trim() {
            "moved" => Some(true),
            "still" => Some(false),
            _ => None,
        }
    }
    fn ask(&mut self, _: &str, _: &[String]) -> Option<String> {
        self.answer.clone()
    }
    fn allow_forward(&mut self, _: &str) -> bool {
        self.forward
    }
    // ponytail: activates the app only; each fixture app has one window, so it is the key one.
    fn bring_forward(&mut self, app: &str, _: &Facts) -> bool {
        let was = front();
        let ok = bundle_id(app).is_some_and(|b| self.activate(&b));
        if let Some(was) = was.filter(|_| self.steal_after_forward) {
            self.activate(&was);
        }
        ok
    }
    fn frontmost(&self) -> Option<String> {
        let now = front();
        if self.steal.replace(false) {
            let fixture = bundle_id(APP).unwrap();
            let _ = Command::new("/usr/bin/open")
                .args(["-b", &fixture])
                .status();
            front_becomes(&fixture);
        }
        now
    }
}

/// The app's own TargetProbe, as a program, built by fixture/FixtureApp/build.sh: what it finds
/// about the default button, and whether the element is rich text.
fn probe(app: &str, f: &Facts) -> (String, bool) {
    let out = run_probe(app, f, &[]);
    let (default, rich) = out.trim().split_once(' ').expect("two words");
    (default.into(), rich == "rich")
}

fn run_probe(app: &str, f: &Facts, more: &[&str]) -> String {
    let pid = pids(app).pop().unwrap_or_default();
    let frame = f.frame.unwrap_or_default().map(|n| n.to_string());
    let mut run = Command::new("build/TargetProbe");
    let out = run.args([&pid, &f.role]).args(frame).args(more).output();
    String::from_utf8(out.expect("build/TargetProbe runs").stdout).unwrap()
}

/// The frontmost app's bundle ID, from LaunchServices.
fn front() -> Option<String> {
    let asn = Command::new("/usr/bin/lsappinfo")
        .arg("front")
        .output()
        .ok()?;
    let asn = String::from_utf8_lossy(&asn.stdout).trim().to_string();
    let args = ["info", "-only", "bundleid", &asn];
    let out = Command::new("/usr/bin/lsappinfo")
        .args(args)
        .output()
        .ok()?;
    // "CFBundleIdentifier"="com.example.app"
    let out = String::from_utf8_lossy(&out.stdout).to_string();
    let id = out.trim().rsplit('=').next()?.trim_matches('"');
    (!id.is_empty()).then(|| id.to_string())
}

/// Leaves the Mac with the app that was in front before the scenario.
fn front_becomes_after_open(bundle_id: &str) {
    let _ = Command::new("/usr/bin/open")
        .args(["-b", bundle_id])
        .status();
    front_becomes(bundle_id);
}

/// Waits up to 2 seconds for `bundle_id` to be frontmost.
fn front_becomes(bundle_id: &str) -> bool {
    (0..20).any(|_| {
        let now = front().as_deref() == Some(bundle_id);
        if !now {
            thread::sleep(Duration::from_millis(100));
        }
        now
    })
}

/// The fixture apps' bundle IDs, from the one spelling of BUNDLE_ID in App.xcconfig.
fn bundle_id(app: &str) -> Option<String> {
    let xcconfig = include_str!("../../App.xcconfig");
    let line = xcconfig.lines().find_map(|l| l.strip_prefix("BUNDLE_ID"));
    let id = line.and_then(|l| l.trim().strip_prefix('='))?.trim();
    match app {
        "FixtureApp" => Some(format!("{id}.fixture")),
        "FixtureNotes" => Some(format!("{id}.fixture.notes")),
        _ => None,
    }
}

/// The test policy's (kind, bundle ID) pairs.
fn test_kinds() -> Vec<(String, String)> {
    let overlay: Table = OVERLAY.parse().expect("fixture/policy-overlay.toml");
    let fixture = bundle_id(APP).unwrap();
    let apps = overlay["apps"].as_table().expect("[apps]");
    let pairs = apps.iter().flat_map(|(kind, list)| {
        let list = list.as_array().cloned().unwrap_or_default();
        list.into_iter()
            .filter_map(|b| b.as_str().map(|b| b.replace("$FIXTURE", &fixture)))
            .map(move |b| (kind.clone(), b))
    });
    pairs.collect()
}

fn pids(app: &str) -> Vec<String> {
    let out = Command::new("/usr/bin/pgrep").args(["-x", app]).output();
    let out = out.map(|o| String::from_utf8_lossy(&o.stdout).to_string());
    out.unwrap_or_default().lines().map(String::from).collect()
}

/// A key from a pipe, or typed at a terminal without being shown. Bash's own `read` hides it,
/// asks only once it is hidden, and puts the terminal back even after Control + C.
fn read_key() -> String {
    let mut key = String::new();
    if std::io::stdin().is_terminal() {
        let out = Command::new("/bin/bash")
            .args([
                "-c",
                r#"read -rsp "API key (not shown): " KEY && printf %s "$KEY""#,
            ])
            .stdin(Stdio::inherit())
            .stderr(Stdio::inherit())
            .output()
            .expect("/bin/bash");
        eprintln!();
        key = String::from_utf8(out.stdout).expect("a key in plain text");
    } else {
        std::io::stdin()
            .read_line(&mut key)
            .expect("a key on stdin");
    }
    key.trim().into()
}

fn main() {
    if env::args().nth(1).as_deref() == Some("--store-key") {
        let account = env::args()
            .nth(2)
            .expect("usage: clickwing-cli --store-key <account>");
        let key = read_key();
        assert!(!key.is_empty(), "no key given, nothing saved");
        keys::store(&account, &key).expect("saved in the Keychain");
        println!("saved the key for {account} in the Keychain");
        return;
    }
    let mut args = env::args().skip(1);
    let usage = "usage: clickwing-cli <driver> [--bridge <clickwing-mcp>] [--bench] <file>...";
    let driver = PathBuf::from(args.next().expect(usage));
    let mut args = args.peekable();
    let bridge = (args.peek().map(String::as_str) == Some("--bridge"))
        .then(|| args.nth(1).map(PathBuf::from).expect(usage));
    if args.next_if(|a| a == "--bench").is_some() {
        let files: Vec<String> = args.collect();
        std::process::exit(i32::from(!bench::run(&driver, bridge.as_deref(), &files)));
    }
    let mut failed = 0;
    for path in args {
        let name = Path::new(&path).file_stem().unwrap().to_string_lossy();
        match run(&driver, bridge.as_deref(), Path::new(&path), None) {
            Ok(()) => println!("ok   {name}"),
            Err(e) => {
                failed += 1;
                println!("FAIL {name}: {e}");
            }
        }
    }
    std::process::exit(i32::from(failed > 0));
}

/// Opens the fixture apps and runs the scenario. `latency` keeps the latency log.
fn run(
    driver: &Path,
    bridge: Option<&Path>,
    path: &Path,
    latency: Option<&Path>,
) -> Result<(), String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let sc: Table = text.parse().map_err(|e| format!("{e}"))?;
    let apps: Vec<String> = match sc.get("apps").and_then(|v| v.as_array()) {
        Some(list) => list
            .iter()
            .filter_map(|a| a.as_str().map(String::from))
            .collect(),
        None => vec![APP.into()],
    };
    let page = str_or(&sc, "page", "instructions");
    with_apps(&apps, page, |tmp| {
        let own = tmp.join("latency");
        let log = latency.unwrap_or(&own);
        scenario(driver, bridge, tmp, log, &apps, &sc)
    })
}

/// Opens the fixture apps, does the work with a folder of its own, and always quits them after.
fn with_apps(
    apps: &[String],
    page: &str,
    work: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    if apps.iter().any(|a| !pids(a).is_empty()) {
        return Err(format!("quit {} first", apps.join(" and ")));
    }
    let start = front();
    for app in apps {
        let bundle = format!("build/{app}.app");
        let args = ["-n", "-g", &bundle, "--args", "--page", page];
        Command::new("open")
            .args(args)
            .status()
            .map_err(|e| e.to_string())?;
    }
    let tmp = env::temp_dir().join(format!("clickwing-cli-{}", std::process::id()));
    let result = work(&tmp);
    for pid in apps.iter().flat_map(|a| pids(a)) {
        let _ = Command::new("/bin/kill").arg(pid).status();
    }
    let _ = fs::remove_dir_all(&tmp);
    if let Some(b) = start {
        front_becomes_after_open(&b);
    }
    result
}

/// What the test policy allows: every fixture app, read and used.
fn allowed(apps: &[String]) -> Vec<(String, String)> {
    let ids = apps.iter().filter_map(|a| bundle_id(a));
    ids.map(|b| (b, TEAM.to_string())).collect()
}

/// A session with the scripted shell and the test policy.
fn open_session(
    driver: &Path,
    tmp: &Path,
    latency: &Path,
    apps: &[String],
    sc: &Table,
) -> Result<Session<Scripted>, String> {
    let shell = Scripted {
        consent: bool_or(sc, "consent", true),
        confirm: bool_or(sc, "confirm", false),
        steal: Cell::new(false),
        forward: false,
        steal_after_forward: false,
        answer: sc.get("answer").and_then(|v| v.as_str()).map(String::from),
    };
    let settings = Settings {
        allowed: allowed(apps),
        caution_rule: true,
        test_kinds: test_kinds(),
        ..Settings::default()
    };
    Session::new(
        driver.into(),
        tmp.join("driver"),
        latency.into(),
        shell,
        settings,
    )
}

fn scenario(
    driver: &Path,
    bridge: Option<&Path>,
    tmp: &Path,
    latency: &Path,
    apps: &[String],
    sc: &Table,
) -> Result<(), String> {
    let mut s = open_session(driver, tmp, latency, apps, sc)?;

    // Wait until each app shows what the scenario needs, reading through the gate.
    for app in apps {
        let ready = if app == APP {
            str_or(sc, "ready", "Item 1")
        } else {
            "Item 1"
        };
        wait_for(&mut s, app, ready)?;
    }

    // The scenario's own policy, then a fresh turn.
    if bool_or(sc, "protected", false) {
        s.settings.protected.push(bundle_id(APP).unwrap());
    }
    if !bool_or(sc, "consent", true) {
        s.settings.allowed.clear();
    }
    // The app in front while the steps run, standing for the person's own app.
    if let Some(app) = sc.get("front").and_then(|v| v.as_str()) {
        let b = bundle_id(app).ok_or("front: not a fixture app")?;
        if !s.shell.activate(&b) {
            return Err(format!("could not bring {app} to the front"));
        }
    }
    if let Some(request) = sc.get("request").and_then(|v| v.as_str()) {
        return task(s, bridge, tmp, apps, sc, request);
    }
    s.begin_turn();
    // What the model would have seen, to check that a secret never reached it.
    let (mut tree, mut seen) = (Value::Null, String::new());
    let none = vec![];
    let list = sc.get("step").and_then(|v| v.as_array()).unwrap_or(&none);
    for (i, step) in list.iter().enumerate() {
        let step = step.as_table().ok_or("a step is a table")?;
        let at = |e: String| format!("step {}: {e}", i + 1);
        let app = str_or(step, "app", APP);
        for _ in 0..step.get("repeat").and_then(|v| v.as_integer()).unwrap_or(1) {
            if let Some(ms) = step.get("pause_ms").and_then(|v| v.as_integer()) {
                thread::sleep(Duration::from_millis(ms as u64));
            }
            if let Some(c) = step.get("confirm").and_then(|v| v.as_bool()) {
                s.shell.confirm = c;
            }
            if let Some(f) = step.get("forward").and_then(|v| v.as_bool()) {
                s.shell.forward = f;
            }
            s.shell.steal_after_forward = bool_or(step, "steal_after_forward", false);
            // No step may leave another app in front (Background mode).
            let was = front();
            let (mut note, mut rule) = (None, None);
            let say = step.get("say").and_then(|v| v.as_str());
            let status = match str_or(step, "op", "") {
                "" if say.is_some() => s
                    .fast(say.unwrap_or_default())
                    .map_or("engine", |r| r.status.as_str()),
                "new_turn" => {
                    s.begin_turn();
                    continue;
                }
                "observe" => match s.observe(app, None) {
                    Ok(snap) => {
                        // This read alone must lack these: nothing leaked into this app.
                        for (n, x) in strs(step, "lacks").enumerate() {
                            if snap.tree.to_string().contains(&x) {
                                return Err(at(format!("lacks[{n}] was in {app}")));
                            }
                        }
                        tree = snap.tree;
                        seen.push_str(&tree.to_string());
                        "executed"
                    }
                    Err(r) => r.status.as_str(),
                },
                op => {
                    let target = match step.get("label").and_then(|v| v.as_str()) {
                        Some(l) => Some(find_ref(&tree, l).ok_or(at(format!("no {l:?}")))?),
                        None => step
                            .get("role")
                            .and_then(|v| v.as_str())
                            .and_then(|r| first_of(&tree, r)),
                    };
                    let field = |k: &str| step.get(k).and_then(|v| v.as_str()).map(String::from);
                    let req = Request {
                        op: Some(Op::parse(op).ok_or(at(format!("unknown op {op:?}")))?),
                        target,
                        app: Some(app.into()),
                        text: field("text"),
                        key: field("key"),
                        direction: field("direction"),
                        reason: None,
                    };
                    s.shell.steal.set(bool_or(step, "steal_front", false));
                    let r = s.act(&[req]);
                    note = r.results[0].note;
                    rule = r.results[0].rule.clone();
                    if let Some(t) = r.tree {
                        tree = t.tree;
                        seen.push_str(&tree.to_string());
                    }
                    r.results[0].status.as_str()
                }
            };
            match step.get("expect").and_then(|v| v.as_str()) {
                Some(want) if want != status => {
                    return Err(at(format!("expected {want}, got {status}")));
                }
                _ => {}
            }
            let want = step.get("note").and_then(|v| v.as_str());
            if note != want {
                return Err(at(format!("expected note {want:?}, got {note:?}")));
            }
            if let Some(want) = step.get("rule").and_then(|v| v.as_str())
                && rule.as_deref() != Some(want)
            {
                return Err(at(format!("expected rule {want}, got {rule:?}")));
            }
            // Unless it was asked to: "switch to".
            let want = step.get("front").and_then(|v| v.as_str());
            let want = want.map_or(was, bundle_id);
            if front() != want {
                return Err(at(format!("the front is {:?}, not {want:?}", front())));
            }
        }
    }

    // AT-16: the turn itself is over, so an engine would be stopped too.
    if bool_or(sc, "turn_over", false) && s.turn_left().is_ok() {
        return Err("the turn is not over".into());
    }
    checks(&mut s, apps, sc, seen)
}

/// AT-03 and AT-13: an engine carries out the request through the session. Only the four
/// tools may be used, and Claude Code's working directory stays empty.
fn task(
    s: Session<Scripted>,
    bridge: Option<&Path>,
    tmp: &Path,
    apps: &[String],
    sc: &Table,
    request: &str,
) -> Result<(), String> {
    let session = Arc::new(Mutex::new(s));
    let tools = SessionTools(session.clone());
    let engine = env::var("CLICKWING_ENGINE").unwrap_or_else(|_| "claude".into());
    let model = env::var("CLICKWING_MODEL").ok();
    let end = if engine == "claude" {
        claude_task(
            &session,
            tools,
            bridge.ok_or("Claude Code needs --bridge")?,
            tmp,
            request,
            model,
        )?
    } else {
        let cfg = api_config(&engine, model)?;
        match api::status(&cfg) {
            Status::Ready => {}
            other => return Err(format!("{engine}: {other:?}")),
        }
        let mut e = ApiEngine::new(cfg, tools).map_err(|e| format!("{e:?}"))?;
        begin(&session);
        let end = e.send_turn(request);
        session.lock().unwrap().log_times(&engine, false);
        // For the report: printed for a failed turn too, which is billed all the same.
        let answered = end.as_ref().map_or("no answer", |t| t.model.as_str());
        println!("     {answered}: {:?}", e.usage());
        end.map_err(|e| format!("{e:?}"))?
    };
    // AT-16: a limit must have ended this turn, in ClickWing's own words.
    if let Some(want) = sc.get("stopped").and_then(|v| v.as_str())
        && !(end.is_error && end.answer.starts_with("Stopped") && end.answer.contains(want))
    {
        return Err("no limit ended the turn".into());
    }
    // The answer is not printed: it may quote the screen.
    for (i, want) in strs(sc, "answer_has").enumerate() {
        if !end.answer.contains(&want) {
            return Err(format!("answer_has[{i}] not in the answer"));
        }
    }
    let mut s = session.lock().unwrap();
    checks(&mut s, apps, sc, String::new())
}

/// A turn that goes to an engine at once.
fn begin(session: &Mutex<Session<Scripted>>) {
    let mut s = session.lock().unwrap();
    s.begin_turn();
    s.times.asked = Some(Instant::now());
}

/// The API-key and local engines, by name; keys are saved under the same name.
fn api_config(engine: &str, model: Option<String>) -> Result<ApiConfig, String> {
    let need = || {
        model
            .clone()
            .ok_or(format!("{engine} needs CLICKWING_MODEL"))
    };
    let (api, url, model) = match engine {
        "anthropic" => (
            Api::Anthropic,
            api::ANTHROPIC_URL,
            model.clone().unwrap_or(api::ANTHROPIC_MODEL.into()),
        ),
        "openai" => (Api::OpenAi, api::OPENAI_URL, need()?),
        "openrouter" => (Api::OpenAi, api::OPENROUTER_URL, need()?),
        "ollama" => {
            let num_ctx = api::OLLAMA_CONTEXT;
            (Api::Ollama { num_ctx }, api::OLLAMA_URL, need()?)
        }
        _ => return Err(format!("unknown engine {engine}")),
    };
    let key = if engine == "ollama" {
        Key::None
    } else {
        Key::Keychain(engine.into())
    };
    Ok(ApiConfig {
        api,
        base_url: url.into(),
        model,
        key,
        think: false,
    })
}

/// The person's own Claude Code, through the bridge and its socket.
fn claude_task(
    session: &Arc<Mutex<Session<Scripted>>>,
    tools: SessionTools<Scripted>,
    bridge: &Path,
    tmp: &Path,
    request: &str,
    model: Option<String>,
) -> Result<TurnEnd, String> {
    let claude = claude_code::find().ok_or("claude was not found")?;
    match claude_code::status(&claude) {
        Status::Ready => {}
        other => return Err(format!("Claude Code: {other:?}")),
    }
    let dir = tmp.join("bridge");
    let _server =
        BridgeServer::start(&dir, PeerCheck::Development, tools).map_err(|e| e.to_string())?;
    let run_dir = tmp.join("claude");
    let clock = session.clone();
    let turn_left = Box::new(move || clock.lock().unwrap().turn_left());
    let config = Config {
        claude,
        // Claude Code runs in an empty folder: the bridge's path must not be relative.
        bridge: bridge.canonicalize().map_err(|e| e.to_string())?,
        token: dir.join(TOKEN),
        run_dir: run_dir.clone(),
        model: model.unwrap_or_else(|| "sonnet".into()),
    };
    let mut cc = ClaudeCode::new(config, turn_left);
    begin(session);
    let start = Instant::now();
    let end = cc.send_turn(request);
    session.lock().unwrap().log_times("claude", false);
    let end = end.map_err(|e| format!("{e:?}"))?;
    if end.is_error {
        let after = match cc.pid() {
            Some(_) => "ended its turn and is still running",
            None => "is no longer running",
        };
        let (calls, secs) = (end.tools_used.len(), start.elapsed().as_secs_f32());
        println!("     interrupted after {calls} tool calls, {secs:.1} s; Claude Code {after}");
    }
    cc.stop();
    if let Some(t) = end.tools_used.iter().find(|t| !TOOLS.contains(&t.as_str())) {
        return Err(format!("the model used {t}"));
    }
    let left = fs::read_dir(run_dir.join("work"))
        .map_err(|e| e.to_string())?
        .count();
    if left > 0 {
        return Err(format!("{left} files appeared in the working directory"));
    }
    Ok(end)
}

/// The scenario's checks, back under the test policy in a new turn.
fn checks(
    s: &mut Session<Scripted>,
    apps: &[String],
    sc: &Table,
    mut seen: String,
) -> Result<(), String> {
    s.settings.protected.clear();
    s.settings.allowed = allowed(apps);
    s.begin_turn();
    for want in strs(sc, "has") {
        wait_for(s, APP, &want)?;
    }
    let now = s.observe(APP, None).map_err(|r| r.status.as_str())?;
    seen.push_str(&now.tree.to_string());
    s.end_turn();
    // The value itself is never printed: it stands for a secret.
    for (i, secret) in strs(sc, "lacks").enumerate() {
        if seen.contains(&secret) {
            return Err(format!("lacks[{i}] was in a tree"));
        }
    }
    Ok(())
}

/// Reads `app` through the session until its tree holds `want`, for up to 10 seconds.
fn wait_for(s: &mut Session<Scripted>, app: &str, want: &str) -> Result<(), String> {
    let mut last = "";
    for _ in 0..100 {
        match s.observe(app, None) {
            Ok(snap) if snap.tree.to_string().contains(want) => return Ok(()),
            Ok(_) => {}
            Err(r) => last = r.status.as_str(),
        }
        thread::sleep(Duration::from_millis(100));
    }
    Err(format!("{app} never showed {want:?} {last}"))
}

/// The ref of the first element whose label is exactly `label`, as the driver gave it.
fn find_ref(node: &Value, label: &str) -> Option<String> {
    if node["name"] == label
        && let Some(r) = node["ref_id"].as_str()
    {
        return Some(r.into());
    }
    let children = node["children"].as_array()?;
    children.iter().find_map(|c| find_ref(c, label))
}

/// The first element of a role that has a ref: for one with no name, such as a scroll area.
fn first_of(node: &Value, role: &str) -> Option<String> {
    let own = node["ref_id"].as_str().filter(|_| node["role"] == role);
    let below = || {
        node["children"]
            .as_array()?
            .iter()
            .find_map(|c| first_of(c, role))
    };
    own.map(String::from).or_else(below)
}

fn strs(t: &Table, k: &str) -> impl Iterator<Item = String> + use<> {
    let v = t.get(k).and_then(|v| v.as_array()).cloned();
    let v = v.unwrap_or_default().into_iter();
    v.filter_map(|x| x.as_str().map(String::from))
}

fn str_or<'a>(t: &'a Table, k: &str, default: &'a str) -> &'a str {
    t.get(k).and_then(|v| v.as_str()).unwrap_or(default)
}

fn bool_or(t: &Table, k: &str, default: bool) -> bool {
    t.get(k).and_then(|v| v.as_bool()).unwrap_or(default)
}
