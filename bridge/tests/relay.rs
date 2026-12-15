//! The bridge against the core's real socket server.

use clickwing_core::bridge_server::{BridgeServer, PeerCheck, SOCKET, TOKEN, Tools};
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use std::{env, fs};

struct Echo;

impl Tools for Echo {
    fn call(&mut self, name: &str, _: &Value) -> Value {
        json!({ "tool": name })
    }
    fn turn_left(&mut self) -> Result<Duration, String> {
        Ok(Duration::from_secs(60))
    }
}

const LINES: [&str; 3] = [
    r#"{"jsonrpc":"2.0","id":0,"method":"server/discover"}"#,
    r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#,
    r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
];

fn dir(name: &str) -> PathBuf {
    let d = env::temp_dir().join(format!("clickwing-mcp-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d); // a reused PID must not find an old folder
    fs::create_dir_all(&d).unwrap();
    d
}

/// Runs a bridge binary as Claude Code would, and returns the ids it got answers for.
fn ask(bridge: &Path, token_file: &Path) -> Vec<i64> {
    let mut child = Command::new(bridge)
        .arg(token_file)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for l in LINES {
        let _ = writeln!(stdin, "{l}"); // a refused bridge may already have exited
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let replies = text
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap());
    replies.map(|r| r["id"].as_i64().unwrap()).collect()
}

#[test]
fn the_bridge_relays_both_ways_and_an_unknown_method_does_not_stop_it() {
    let d = dir("relay");
    let _server = BridgeServer::start(&d, PeerCheck::Development, Echo).unwrap();
    let bridge = Path::new(env!("CARGO_BIN_EXE_clickwing-mcp"));
    assert_eq!(ask(bridge, &d.join(TOKEN)), [0, 1, 2]);
    fs::remove_dir_all(d).unwrap();
}

/// AT-14: a bridge holding the wrong token reaches the socket and gets nothing.
#[test]
fn a_bridge_with_the_wrong_token_gets_nothing() {
    let d = dir("real");
    let _server = BridgeServer::start(&d, PeerCheck::Development, Echo).unwrap();
    let fake = dir("fake");
    std::os::unix::fs::symlink(d.join(SOCKET), fake.join(SOCKET)).unwrap();
    fs::write(fake.join(TOKEN), "0".repeat(64)).unwrap();
    let bridge = Path::new(env!("CARGO_BIN_EXE_clickwing-mcp"));
    assert!(ask(bridge, &fake.join(TOKEN)).is_empty());
    fs::remove_dir_all(d).unwrap();
    fs::remove_dir_all(fake).unwrap();
}

/// AT-14 on the build Mac: the bridge signed by the team is served; the same binary signed ad
/// hoc, with the right identifier and the token, is refused. Needs `SIGN_ID`, the hash of a
/// codesigning identity with a team, in the keychain.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "needs a codesigning identity: SIGN_ID=<hash>"]
fn at14_only_the_bridge_signed_by_the_team_is_served() {
    let sign_id = env::var("SIGN_ID").expect("set SIGN_ID to a codesigning identity's hash");
    let xcconfig = include_str!("../../App.xcconfig");
    let bundle = xcconfig
        .lines()
        .find_map(|l| l.strip_prefix("BUNDLE_ID"))
        .and_then(|l| l.trim().strip_prefix('='))
        .unwrap()
        .trim();
    let identifier = format!("{bundle}.mcp");
    let d = dir("at14");
    let sign = |name: &str, id: &str| {
        let path = d.join(name);
        fs::copy(env!("CARGO_BIN_EXE_clickwing-mcp"), &path).unwrap();
        let ok = Command::new("codesign")
            .args(["--force", "--sign", id, "--identifier", &identifier])
            .arg(&path)
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(ok.success(), "codesign {name}");
        path
    };
    let (signed, ad_hoc) = (sign("signed", &sign_id), sign("ad-hoc", "-"));
    let info = Command::new("codesign")
        .args(["-dv", "--verbose=2"])
        .arg(&signed)
        .output()
        .unwrap();
    let info = String::from_utf8_lossy(&info.stderr).to_string();
    let team = info
        .lines()
        .find_map(|l| l.strip_prefix("TeamIdentifier="))
        .expect("the identity has a team")
        .to_string();
    let run = d.join("run");
    let check = PeerCheck::Signed { identifier, team };
    let _server = BridgeServer::start(&run, check, Echo).unwrap();
    assert_eq!(
        ask(&signed, &run.join(TOKEN)),
        [0, 1, 2],
        "the team's bridge is served"
    );
    assert!(
        ask(&ad_hoc, &run.join(TOKEN)).is_empty(),
        "ad hoc is refused"
    );
    fs::remove_dir_all(d).unwrap();
}
