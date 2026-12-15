//! CLICKWING_TEST_ONLY. Runs `fixture/scenarios/*.toml` against FixtureApp through the core's
//! session, with a scripted shell in place of the person. Never part of the app bundle.
//!
//! Usage, from the repository root: `clickwing-cli <driver> <scenario.toml>...`
//!
//! Every action goes through `Session`, so through the gate. The oracle is the one exception:
//! a read-only snapshot with its own private folder, to wait for the fixture and to check its
//! state afterwards, because the model's `observe` tree leaves out static text.

use clickwing_core::policy::{Op, Settings};
use clickwing_core::session::{Facts, Request, Session, Shell};
use serde_json::Value;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use std::{env, fs, thread};
use toml::Table;

const APP: &str = "FixtureApp";

/// The person, scripted: fixed answers to consent and confirmation.
struct Scripted {
    bundle: String,
    consent: bool,
    confirm: bool,
}

impl Shell for Scripted {
    fn identify(&self, app: &str) -> Option<(String, String)> {
        (app == APP).then(|| (self.bundle.clone(), "SCRIPTED".into()))
    }
    fn consent(&mut self, _: &str, _: &str) -> bool {
        self.consent
    }
    fn confirm(&mut self, _: &str) -> bool {
        self.confirm
    }
    // ponytail: no TargetProbe yet (M14); the sheet's Send is caught by its label.
    fn is_default_button(&self, _: &str, _: &Facts) -> bool {
        false
    }
    fn activate(&mut self, _: &str) -> bool {
        false
    }
}

/// Read-only driver calls for setup and checks, with their own private folder.
struct Oracle {
    bin: PathBuf,
    home: PathBuf,
}

impl Oracle {
    fn read(&self, args: &[&str]) -> Result<Value, String> {
        let out = Command::new(&self.bin)
            .args(args)
            .env_clear()
            .env("AGENT_DESKTOP_HOME", &self.home)
            .stderr(Stdio::null())
            .output()
            .map_err(|e| e.to_string())?;
        let v: Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
        match v["ok"] == true {
            true => Ok(v["data"].clone()),
            false => Err(v["error"]["code"].to_string()),
        }
    }

    /// The fixture's whole tree, static text included, as text.
    fn text(&self) -> Result<String, String> {
        let args = ["snapshot", "--app=FixtureApp", "--compact"];
        self.read(&args).map(|d| d["tree"].to_string())
    }

    fn wait_for(&self, want: &str) -> Result<(), String> {
        let mut last = String::new();
        for _ in 0..100 {
            match self.text() {
                Ok(t) if t.contains(want) => return Ok(()),
                Ok(_) => {}
                Err(e) => last = e,
            }
            thread::sleep(Duration::from_millis(100));
        }
        Err(format!("FixtureApp never showed {want:?} {last}"))
    }

    fn pids(&self) -> Result<Vec<String>, String> {
        let apps = self.read(&["list-apps"])?;
        let apps = apps["apps"].as_array().cloned().unwrap_or_default();
        let fixture = apps.iter().filter(|a| a["name"] == APP);
        Ok(fixture.map(|a| a["pid"].to_string()).collect())
    }
}

fn main() {
    let mut args = env::args().skip(1);
    let driver = PathBuf::from(
        args.next()
            .expect("usage: clickwing-cli <driver> <scenario>..."),
    );
    let mut failed = 0;
    for path in args {
        let name = Path::new(&path)
            .file_stem()
            .unwrap()
            .to_string_lossy()
            .to_string();
        match run(&driver, Path::new(&path)) {
            Ok(()) => println!("ok   {name}"),
            Err(e) => {
                failed += 1;
                println!("FAIL {name}: {e}");
            }
        }
    }
    std::process::exit(i32::from(failed > 0));
}

/// Opens FixtureApp on the scenario's page, runs it, and always quits FixtureApp after.
fn run(driver: &Path, path: &Path) -> Result<(), String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let sc: Table = text.parse().map_err(|e| format!("{e}"))?;
    let tmp = env::temp_dir().join(format!("clickwing-cli-{}", std::process::id()));
    let oracle = Oracle {
        bin: driver.into(),
        home: tmp.join("oracle"),
    };
    fs::create_dir_all(&oracle.home).map_err(|e| e.to_string())?;
    // The driver refuses a folder that others can read.
    let private = fs::Permissions::from_mode(0o700);
    fs::set_permissions(&oracle.home, private).map_err(|e| e.to_string())?;
    if !oracle.pids()?.is_empty() {
        return Err("quit FixtureApp first".into());
    }
    let page = str_or(&sc, "page", "instructions");
    Command::new("open")
        .args(["-n", "-g", "build/FixtureApp.app", "--args", "--page", page])
        .status()
        .map_err(|e| e.to_string())?;
    let result = steps(driver, &tmp, &oracle, &sc);
    for pid in oracle.pids()? {
        let _ = Command::new("/bin/kill").arg(pid).status();
    }
    let _ = fs::remove_dir_all(&tmp);
    result
}

fn steps(driver: &Path, tmp: &Path, oracle: &Oracle, sc: &Table) -> Result<(), String> {
    oracle.wait_for(str_or(sc, "ready", "Item 1"))?;
    let bundle = fixture_bundle_id();
    let shell = Scripted {
        bundle: bundle.clone(),
        consent: bool_or(sc, "consent", true),
        confirm: bool_or(sc, "confirm", false),
    };
    let (home, log) = (tmp.join("driver"), tmp.join("latency"));
    let mut s = Session::new(driver.into(), home, log, shell, Settings::default())?;
    if bool_or(sc, "protected", false) {
        s.settings.protected.push(bundle);
    }
    s.begin_turn();
    // What the model would have seen, to check that a secret never reached it.
    let (mut tree, mut seen) = (Value::Null, String::new());
    let none = vec![];
    let list = sc.get("step").and_then(|v| v.as_array()).unwrap_or(&none);
    for (i, step) in list.iter().enumerate() {
        let step = step.as_table().ok_or("a step is a table")?;
        let at = |e: String| format!("step {}: {e}", i + 1);
        for _ in 0..step.get("repeat").and_then(|v| v.as_integer()).unwrap_or(1) {
            if let Some(ms) = step.get("pause_ms").and_then(|v| v.as_integer()) {
                thread::sleep(Duration::from_millis(ms as u64));
            }
            if let Some(c) = step.get("confirm").and_then(|v| v.as_bool()) {
                s.shell.confirm = c;
            }
            let status = match str_or(step, "op", "") {
                "new_turn" => {
                    s.begin_turn();
                    continue;
                }
                "observe" => match s.observe(APP) {
                    Ok(snap) => {
                        tree = snap.tree;
                        seen.push_str(&tree.to_string());
                        "executed"
                    }
                    Err(r) => r.status.as_str(),
                },
                op => {
                    let target = match step.get("label").and_then(|v| v.as_str()) {
                        Some(l) => Some(find_ref(&tree, l).ok_or(at(format!("no {l:?}")))?),
                        None => None,
                    };
                    let field = |k: &str| step.get(k).and_then(|v| v.as_str()).map(String::from);
                    let req = Request {
                        op: Some(parse_op(op).ok_or(at(format!("unknown op {op:?}")))?),
                        target,
                        app: Some(APP.into()),
                        text: field("text"),
                        key: field("key"),
                        direction: field("direction"),
                    };
                    let r = s.act(&[req]);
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
        }
    }
    s.end_turn();
    let check = |k: &str| {
        let v = sc.get(k).and_then(|v| v.as_array()).cloned();
        v.unwrap_or_default()
            .into_iter()
            .filter_map(|x| x.as_str().map(String::from))
    };
    for want in check("has") {
        oracle.wait_for(&want)?;
    }
    for secret in check("lacks") {
        if seen.contains(&secret) || oracle.text()?.contains(&secret) {
            return Err(format!("{secret:?} was in a tree"));
        }
    }
    Ok(())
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

fn parse_op(op: &str) -> Option<Op> {
    Some(match op {
        "click" => Op::Click,
        "double_click" => Op::DoubleClick,
        "right_click" => Op::RightClick,
        "type" => Op::Type,
        "set_value" => Op::SetValue,
        "press" => Op::Press,
        "scroll" => Op::Scroll,
        "select" => Op::Select,
        "toggle" => Op::Toggle,
        "expand" => Op::Expand,
        "collapse" => Op::Collapse,
        "focus" => Op::Focus,
        "launch" => Op::Launch,
        "wait" => Op::Wait,
        _ => return None,
    })
}

fn fixture_bundle_id() -> String {
    let xcconfig = include_str!("../../App.xcconfig");
    let line = xcconfig.lines().find_map(|l| l.strip_prefix("BUNDLE_ID"));
    let id = line
        .and_then(|l| l.trim().strip_prefix('='))
        .expect("BUNDLE_ID");
    format!("{}.fixture", id.trim())
}

fn str_or<'a>(t: &'a Table, k: &str, default: &'a str) -> &'a str {
    t.get(k).and_then(|v| v.as_str()).unwrap_or(default)
}

fn bool_or(t: &Table, k: &str, default: bool) -> bool {
    t.get(k).and_then(|v| v.as_bool()).unwrap_or(default)
}
