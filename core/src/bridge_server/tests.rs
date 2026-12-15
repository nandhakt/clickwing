use super::*;
use std::io::Read;
use std::net::Shutdown;

struct Echo;

impl Tools for Echo {
    fn call(&mut self, name: &str, arguments: &Value) -> Value {
        json!({ "tool": name, "got": arguments })
    }
    fn turn_left(&mut self) -> Result<Duration, String> {
        Ok(Duration::from_secs(60))
    }
}

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("clickwing-bridge-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d); // a reused PID must not find an old folder
    d
}

/// Sends `lines` after `first`, closes the write side, and returns every reply line. A refused
/// peer can find the socket closed while it is still writing, so write errors are expected.
fn exchange(dir: &Path, first: &str, lines: &[&str]) -> Vec<Value> {
    let mut s = UnixStream::connect(dir.join(SOCKET)).unwrap();
    let _ = writeln!(s, "{first}");
    for l in lines {
        let _ = writeln!(s, "{l}");
    }
    let _ = s.shutdown(Shutdown::Write);
    let mut out = String::new();
    let _ = s.read_to_string(&mut out);
    out.lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

const INIT: &str =
    r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#;

#[test]
fn the_token_admits_a_peer_that_then_speaks_mcp() {
    let d = dir("ok");
    let server = BridgeServer::start(&d, PeerCheck::Development, Echo).unwrap();
    let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(&d), mode(&d.join(TOKEN))), (0o700, 0o600));
    let token = fs::read_to_string(d.join(TOKEN)).unwrap();
    assert_eq!(token.len(), 64);

    let replies = exchange(
        &d,
        &token,
        &[
            r#"{"jsonrpc":"2.0","id":0,"method":"server/discover"}"#,
            INIT,
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"observe","arguments":{"app":"Mail"}}}"#,
            "not json",
        ],
    );
    assert_eq!(replies.len(), 5, "no reply to a notification: {replies:?}");
    assert_eq!(
        replies[0]["error"]["code"], -32601,
        "unknown method, and it keeps going"
    );
    assert_eq!(replies[1]["result"]["serverInfo"]["name"], "clickwing");
    let names: Vec<&str> = replies[2]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["observe", "act", "annotate", "ask_user"]);
    let text = replies[3]["result"]["content"][0]["text"].as_str().unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(text).unwrap(),
        json!({ "tool": "observe", "got": { "app": "Mail" } })
    );
    assert_eq!(replies[4]["error"]["code"], -32700);

    drop(server);
    assert!(!d.join(SOCKET).exists() && !d.join(TOKEN).exists());
    fs::remove_dir_all(d).unwrap();
}

/// AT-14, first half: no token, or the wrong one, and nothing is answered.
#[test]
fn a_peer_without_the_token_gets_nothing() {
    let d = dir("token");
    let _server = BridgeServer::start(&d, PeerCheck::Development, Echo).unwrap();
    let token = fs::read_to_string(d.join(TOKEN)).unwrap();
    let mut wrong = token.clone().into_bytes();
    wrong[0] ^= 1;
    let wrong = String::from_utf8(wrong).unwrap();
    for first in [INIT, "", &wrong, &format!("{token}0")] {
        assert!(
            exchange(&d, first, &[INIT]).is_empty(),
            "admitted with {first:?}"
        );
    }
    // A peer that sends nothing is dropped after the wait, and the next one is served.
    let mut silent = UnixStream::connect(d.join(SOCKET)).unwrap();
    let mut buf = [0u8; 1];
    assert_eq!(silent.read(&mut buf).unwrap(), 0);
    assert_eq!(exchange(&d, &token, &[INIT]).len(), 1);
    fs::remove_dir_all(d).unwrap();
}

/// AT-14, second half, in part: the test binary is not the signed bridge, so even with the
/// token it is refused. `bridge/tests/` runs the signed bridge itself.
#[test]
fn an_unsigned_peer_is_refused_even_with_the_token() {
    let d = dir("signed");
    let check = PeerCheck::Signed {
        identifier: "com.example.clickwing.mcp".into(),
        team: "ABCDE12345".into(),
    };
    let _server = BridgeServer::start(&d, check, Echo).unwrap();
    let token = fs::read_to_string(d.join(TOKEN)).unwrap();
    assert!(exchange(&d, &token, &[INIT]).is_empty());
    fs::remove_dir_all(d).unwrap();
}

#[test]
fn schema_tools_json_is_the_specs_tool_contract() {
    let spec = include_str!("../../../specs/ClickWing build spec.md");
    let blocks: Vec<Value> = spec
        .split("```json\n")
        .skip(1)
        .filter_map(|b| b.split("\n```").next())
        .filter(|b| b.starts_with("{\n  \"name\""))
        .map(|b| serde_json::from_str(b).unwrap())
        .collect();
    let file: Value = serde_json::from_str(TOOLS).unwrap();
    assert_eq!(Value::Array(blocks), file);
}
