use super::*;
use crate::driver::pinned_version;
use std::fs;
use std::os::unix::fs::PermissionsExt;

/// Answers as the shell would, and records what it was asked.
struct Scripted {
    consent: bool,
    confirm: bool,
    asked: Vec<String>,
}

impl Shell for Scripted {
    fn identify(&self, app: &str) -> Option<(String, String)> {
        (app == "Fixture").then(|| ("test.fixture".into(), "TEAM".into()))
    }
    fn consent(&mut self, app: &str, _: &str) -> bool {
        self.asked.push(format!("consent {app}"));
        self.consent
    }
    fn confirm(&mut self, sentence: &str) -> bool {
        self.asked.push(sentence.to_string());
        self.confirm
    }
    fn is_default_button(&self, _: &str, _: &Facts) -> bool {
        false
    }
    fn activate(&mut self, _: &str) -> bool {
        true
    }
}

/// A stub driver: one window with Save, and a sheet holding Send. Actions are recorded.
fn session(dir: &std::path::Path) -> Session<Scripted> {
    let tree = r#"{"role":"window","children":[{"role":"button","name":"Save","ref_id":"@s1:e1"},{"role":"sheet","children":[{"role":"button","name":"Send","ref_id":"@s1:e2"}]}]}"#;
    let script = format!(
        "#!/bin/sh\ncase \"$1\" in\n\
         version) echo '{{\"ok\":true,\"data\":{{\"version\":\"{}\"}}}}' ;;\n\
         status) echo '{{\"ok\":true,\"data\":{{\"permissions\":{{\"accessibility\":{{\"state\":\"granted\"}}}}}}}}' ;;\n\
         snapshot) echo '{{\"ok\":true,\"data\":{{\"snapshot_id\":\"s1\",\"window\":{{\"id\":\"w-1\",\"title\":\"Main\"}},\"complete\":true,\"tree\":{tree}}}}}' ;;\n\
         *) echo \"$@\" >> \"$0.calls\"; echo '{{\"ok\":true,\"data\":{{}}}}' ;;\nesac\n",
        pinned_version()
    );
    fs::create_dir_all(dir).unwrap();
    let stub = dir.join("stub");
    fs::write(&stub, script).unwrap();
    fs::set_permissions(&stub, fs::Permissions::from_mode(0o755)).unwrap();
    let shell = Scripted {
        consent: true,
        confirm: false,
        asked: vec![],
    };
    let s = Session::new(
        stub,
        dir.join("home"),
        dir.join("latency"),
        shell,
        Settings::default(),
    );
    let mut s = s.unwrap();
    s.driver.slow_after = u128::MAX; // no slow-read log, however loaded the machine
    s
}

fn click(r: &str) -> Request {
    Request {
        op: Some(Op::Click),
        target: Some(r.into()),
        ..Request::default()
    }
}

fn statuses(r: &ActResult) -> Vec<(&str, u8)> {
    r.results
        .iter()
        .map(|x| (x.status.as_str(), x.tier))
        .collect()
}

#[test]
fn consent_confirmation_denials_and_batches_follow_the_gate() {
    let dir = std::env::temp_dir().join(format!("clickwing-session-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir); // a reused PID must not find an old folder
    let mut s = session(&dir);
    let calls = || fs::read_to_string(dir.join("stub.calls")).unwrap_or_default();
    s.begin_turn();

    // A ref the core never handed out is stale; nothing runs.
    let r = s.act(&[click("@s1:e1")]);
    assert_eq!(statuses(&r), [("stale", 0)]);
    assert!(
        s.observe("Nowhere", None).is_err(),
        "an app the shell cannot identify"
    );
    s.observe("Fixture", None).unwrap();
    assert_eq!(s.shell.asked, ["consent Fixture"]);

    // Save runs; Send in the sheet asks, is declined, and ends the batch.
    let r = s.act(&[click("@s1:e1"), click("@s1:e2"), click("@s1:e1")]);
    assert_eq!(statuses(&r), [("executed", 2), ("denied_by_user", 3)]);
    assert_eq!(r.results[1].rule.as_deref(), Some("C-LABEL"));
    assert_eq!(
        s.shell.asked[1],
        "Click button Send in Fixture, window Main"
    );
    assert_eq!(calls(), "click @s1:e1\n");

    // A second denial ends the turn: nothing more runs, not even a harmless click.
    s.act(&[click("@s1:e2")]);
    assert_eq!(statuses(&s.act(&[click("@s1:e1")])), [("aborted", 0)]);

    // A new turn: refs from the old one are gone; consent is not asked again.
    s.begin_turn();
    assert_eq!(statuses(&s.act(&[click("@s1:e1")])), [("stale", 0)]);
    s.observe("Fixture", None).unwrap();
    s.shell.confirm = true;
    let r = s.act(&[click("@s1:e2"), click("@s1:e1")]);
    assert_eq!(statuses(&r), [("executed", 3)]);
    assert!(r.results[0].confirmed && r.tree.is_some());
    assert_eq!(calls(), "click @s1:e1\nclick @s1:e2\n");
    assert_eq!(
        s.shell
            .asked
            .iter()
            .filter(|a| a.starts_with("consent"))
            .count(),
        1
    );

    // The protected list blocks reading.
    s.settings.protected.push("test.fixture".into());
    assert_eq!(
        s.observe("Fixture", None).unwrap_err().status,
        Status::Blocked
    );
    fs::remove_dir_all(dir).unwrap();
}
