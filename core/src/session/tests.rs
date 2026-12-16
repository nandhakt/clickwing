use super::*;
use crate::driver::pinned_version;
use crate::hands::Input;
use std::cell::RefCell;
use std::fs;
use std::os::unix::fs::PermissionsExt;

/// Answers as the shell would, and records what it was asked.
#[derive(Clone)]
struct Scripted {
    consent: bool,
    confirm: bool,
    asked: Vec<String>,
    /// The last confirmation panel.
    panel: Option<Confirmation>,
    /// Written to the stub's field while the confirmation panel is open.
    meanwhile: Option<(PathBuf, &'static str)>,
    rich: bool,
    /// What scrolling by the bar gives.
    scrolls: Option<bool>,
    forward: bool,
    said: Vec<String>,
    /// What the overlay was told, in order.
    drew: Vec<String>,
    /// Frontmost answers still to give, then "test.editor".
    fronts: RefCell<Vec<&'static str>>,
    /// What the person does just before each of those answers, from the end too.
    person: RefCell<Vec<Option<Input>>>,
    hands: Arc<Hands>,
    paused: Vec<String>,
    /// Whether the next `hold` had to wait.
    held: bool,
}

impl Shell for Scripted {
    fn identify(&self, app: &str) -> Option<(String, String)> {
        let bundle = match app {
            "Fixture" => "test.fixture",
            "Safari" => "com.apple.Safari",
            _ => return None,
        };
        Some((bundle.into(), "TEAM".into()))
    }
    fn consent(&mut self, app: &str, _: &str, team_id: &str) -> Consent {
        assert_eq!(team_id, "TEAM");
        self.asked.push(format!("consent {app}"));
        if self.consent {
            Consent::Session
        } else {
            Consent::NotNow
        }
    }
    fn confirm(&mut self, about: &Confirmation) -> bool {
        self.asked.push(about.sentence.clone());
        self.panel = Some(about.clone());
        if let Some((file, text)) = &self.meanwhile {
            fs::write(file, text).unwrap();
        }
        self.confirm
    }
    fn default_button(&self, _: &str, _: &Facts) -> DefaultButton {
        DefaultButton::No
    }
    fn activate(&mut self, bundle_id: &str) -> bool {
        self.asked.push(format!("activate {bundle_id}"));
        true
    }
    fn open_window(&mut self, bundle_id: &str) {
        self.asked.push(format!("window {bundle_id}"));
    }
    fn is_rich_text(&self, _: &str, _: &Facts) -> bool {
        self.rich
    }
    fn scroll(&mut self, app: &str, _: &Facts, direction: &str) -> Option<bool> {
        self.asked.push(format!("scroll {app} {direction}"));
        self.scrolls
    }
    fn allow_forward(&mut self, app: &str) -> bool {
        self.asked.push(format!("forward {app}"));
        self.forward
    }
    fn bring_forward(&mut self, app: &str, _: &Facts) -> bool {
        self.asked.push(format!("bring {app}"));
        true
    }
    fn ask(&mut self, question: &str, _: &[String]) -> Option<String> {
        self.asked.push(format!("ask {question}"));
        None
    }
    fn progress(&mut self, line: &str) {
        self.said.push(line.into());
    }
    fn working(&mut self, app: &str, window: Option<u32>) {
        let line = format!("working {app} {window:?}");
        if self.drew.last() != Some(&line) {
            self.drew.push(line);
        }
    }
    fn preview(&mut self, window: u32, a: Area) {
        let Area { x, y, .. } = a;
        self.drew.push(format!("target {window} at {x},{y}"));
    }
    fn draw(&mut self, clear: bool, shapes: &[Shape]) {
        self.drew.push(format!("draw clear={clear}"));
        for s in shapes {
            let words = format!("{:?} {:?}", s.text, s.items);
            self.drew.push(format!("{:?} {} {words}", s.kind, s.window));
        }
    }
    fn pause(&mut self, why: &str) {
        self.paused.push(why.into());
    }
    fn hold(&mut self) -> bool {
        std::mem::take(&mut self.held)
    }
    fn frontmost(&self) -> Option<String> {
        if let Some(Some(input)) = self.person.borrow_mut().pop() {
            self.hands.input(input);
        }
        Some(
            self.fronts
                .borrow_mut()
                .pop()
                .unwrap_or("test.editor")
                .into(),
        )
    }
}

/// A stub driver: one window with Save, a sheet holding Send, and a web page holding a
/// Message field. Actions are recorded. `set-value` writes the field's value unless the file
/// `stub.ignore` exists, fails as the driver does when `stub.refuse` exists, and writes
/// something else when `stub.mangle` exists. `stub.windowless` makes the next `list-windows`
/// answer none.
fn session(dir: &std::path::Path) -> Session<Scripted> {
    let tree = r#"{"role":"window","children":[{"role":"button","name":"Save","ref_id":"@s1:e1","bounds":{"x":10,"y":20,"width":30,"height":40}},{"role":"sheet","children":[{"role":"button","name":"Send","ref_id":"@s1:e2"}]},{"role":"webarea","children":[{"role":"textfield","name":"Message","ref_id":"@s1:e3","states":["focused"],"value":"'"$(cat "$0.value" 2>/dev/null)"'"}]}]}"#;
    let script = format!(
        "#!/bin/sh\ncase \"$1\" in\n\
         version) echo '{{\"ok\":true,\"data\":{{\"version\":\"{}\"}}}}' ;;\n\
         status) echo '{{\"ok\":true,\"data\":{{\"permissions\":{{\"accessibility\":{{\"state\":\"granted\"}}}}}}}}' ;;\n\
         snapshot) case \"$0$*\" in *skeleton*) ;; *) if [ -e \"$0.huge\" ]; then echo '{{\"ok\":false,\"error\":{{\"code\":\"TREE_TOO_LARGE\"}}}}'; exit 1; fi ;; esac\n\
           echo '{{\"ok\":true,\"data\":{{\"snapshot_id\":\"s1\",\"window\":{{\"id\":\"w-1\",\"title\":\"Main\"}},\"complete\":true,\"tree\":{tree}}}}}' ;;\n\
         set-value) echo \"$@\" >> \"$0.calls\"\n\
           if [ -e \"$0.refuse\" ]; then echo '{{\"ok\":false,\"error\":{{\"code\":\"ACTION_FAILED\"}}}}'; exit 1; fi\n\
           if [ -e \"$0.mangle\" ]; then printf X > \"$0.value\"; elif [ ! -e \"$0.ignore\" ]; then cat > \"$0.value\"; fi\n\
           echo '{{\"ok\":true,\"data\":{{}}}}' ;;\n\
         list-apps) echo '{{\"ok\":true,\"data\":{{\"apps\":[{{\"name\":\"Fixture\",\"bundle_id\":\"test.fixture\"}}]}}}}' ;;\n\
         list-windows) if [ -e \"$0.windowless\" ]; then rm \"$0.windowless\"; echo '{{\"ok\":true,\"data\":[]}}'; exit; fi\n\
           echo '{{\"ok\":true,\"data\":[{{\"id\":\"w-1\",\"is_focused\":true}}]}}' ;;\n\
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
        panel: None,
        meanwhile: None,
        rich: false,
        scrolls: None,
        forward: false,
        said: vec![],
        drew: vec![],
        fronts: RefCell::new(vec![]),
        person: RefCell::new(vec![]),
        hands: Arc::default(),
        paused: vec![],
        held: false,
    };
    let s = Session::new(
        stub,
        dir.join("home"),
        dir.join("latency"),
        shell,
        Settings::default(),
    );
    let mut s = s.unwrap();
    s.hands = s.shell.hands.clone();
    s.driver.slow_after = u128::MAX; // no slow-read log, however loaded the machine
    s.log.path = Some(dir.join("actions.jsonl"));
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

#[test]
fn rich_text_safari_focus_and_a_stolen_front_are_handled() {
    let dir = std::env::temp_dir().join(format!("clickwing-front-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let mut s = session(&dir);
    let calls = || fs::read_to_string(dir.join("stub.calls")).unwrap_or_default();
    let step = |op, text: Option<&str>| Request {
        op: Some(op),
        target: Some("@s1:e3".into()),
        text: text.map(str::to_string),
        ..Request::default()
    };
    let notes = |r: &ActResult| r.results.iter().map(|x| x.note).collect::<Vec<_>>();
    s.begin_turn();
    s.observe("Fixture", None).unwrap();

    // Rich text: refused before the gate and the driver.
    s.shell.rich = true;
    let r = s.act(&[step(Op::SetValue, Some("hi"))]);
    assert_eq!(statuses(&r), [("invalid", 0)]);
    assert_eq!(notes(&r), [Some("rich_text")]);
    assert_eq!(calls(), "");
    s.shell.rich = false;
    let r = s.act(&[step(Op::SetValue, Some("hi"))]);
    assert_eq!(
        (statuses(&r), notes(&r)),
        (vec![("executed", 2)], vec![None])
    );

    // A step that takes the front: the editor is put back and the step says so.
    s.shell.fronts = RefCell::new(vec!["test.fixture", "test.editor"]); // popped from the end
    let r = s.act(&[step(Op::Focus, None)]);
    assert_eq!(
        (statuses(&r), notes(&r)),
        (vec![("executed", 1)], vec![Some("focus_moved")])
    );
    assert_eq!(s.shell.asked.last().unwrap(), "activate test.editor");
    let log = fs::read_to_string(dir.join("actions.jsonl")).unwrap();
    assert!(
        log.contains(r#""event":"focus_moved""#)
            && log.contains(r#""front_became":"test.fixture""#)
    );
    assert!(
        !log.contains("Message") && !log.contains("hi"),
        "no screen content or typed text"
    );

    // Focus on web content in Safari is refused: it would bring Safari forward.
    let before = calls();
    s.begin_turn();
    s.observe("Safari", None).unwrap();
    let r = s.act(&[step(Op::Focus, None)]);
    assert_eq!(
        (statuses(&r), notes(&r)),
        (vec![("invalid", 0)], vec![Some("focus_web")])
    );
    assert_eq!(calls(), before);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn typing_that_needs_the_front_is_asked_checked_and_given_back() {
    let dir = std::env::temp_dir().join(format!("clickwing-forward-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let mut s = session(&dir);
    let calls = || fs::read_to_string(dir.join("stub.calls")).unwrap_or_default();
    let typing = || Request {
        op: Some(Op::Type),
        target: Some("@s1:e3".into()),
        text: Some("hi".into()),
        ..Request::default()
    };
    let notes = |r: &ActResult| r.results.iter().map(|x| x.note).collect::<Vec<_>>();
    s.begin_turn();
    s.observe("Fixture", None).unwrap();
    s.shell.rich = true; // a web text area: Background mode cannot type there

    // Declined: nothing is sent, and it counts as a denial.
    let r = s.act(&[typing()]);
    assert_eq!(statuses(&r), [("denied_by_user", 0)]);
    assert_eq!(s.shell.asked.last().unwrap(), "forward Fixture");
    assert_eq!(calls(), "");

    // Allowed: brought forward, focused, checked, typed with real keys, front given back.
    // Frontmost answers, popped from the end: before the step, the check, after the step.
    s.shell.forward = true;
    s.shell.fronts = RefCell::new(vec!["test.fixture", "test.fixture", "test.editor"]);
    let r = s.act(&[typing()]);
    assert_eq!(
        (statuses(&r), notes(&r)),
        (vec![("executed", 2)], vec![Some("brought_forward")])
    );
    assert_eq!(calls(), "focus @s1:e3\ntype @s1:e3 --headed --stdin\n");
    let asked = &s.shell.asked[s.shell.asked.len() - 3..];
    assert_eq!(
        asked,
        ["forward Fixture", "bring Fixture", "activate test.editor"]
    );

    // Asked once per app per turn. If another app is in front at the check, no keys go.
    s.shell.fronts = RefCell::new(vec!["test.editor", "test.editor", "test.editor"]);
    let before = calls();
    let r = s.act(&[typing()]);
    assert_eq!(statuses(&r), [("driver_error", 2)]);
    assert_eq!(r.results[0].error.as_deref(), Some("NOT_READY"));
    assert_eq!(
        calls(),
        before + "focus @s1:e3\n",
        "focused, but nothing typed"
    );
    assert_eq!(
        s.shell
            .asked
            .iter()
            .filter(|a| a.starts_with("forward"))
            .count(),
        2
    );

    // A new turn asks again.
    s.begin_turn();
    s.observe("Fixture", None).unwrap();
    s.shell.forward = false;
    assert_eq!(statuses(&s.act(&[typing()])), [("denied_by_user", 0)]);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_web_field_is_set_in_background_and_typed_in_front_only_if_that_fails() {
    let dir = std::env::temp_dir().join(format!("clickwing-webtype-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let mut s = session(&dir);
    let calls = || fs::read_to_string(dir.join("stub.calls")).unwrap_or_default();
    let flag = |name: &str, on: bool| {
        let f = dir.join(format!("stub.{name}"));
        if on {
            fs::write(f, "").unwrap()
        } else {
            let _ = fs::remove_file(f);
        }
    };
    let typing = || Request {
        op: Some(Op::Type),
        target: Some("@s1:e3".into()),
        text: Some("there".into()),
        ..Request::default()
    };
    let notes = |r: &ActResult| r.results.iter().map(|x| x.note).collect::<Vec<_>>();
    fs::write(dir.join("stub.value"), "Hi ").unwrap();
    s.begin_turn();
    s.observe("Fixture", None).unwrap();

    // The field's text plus the new text is set and reads back: done, nothing asked.
    let r = s.act(&[typing()]);
    assert_eq!(
        (statuses(&r), notes(&r)),
        (vec![("executed", 2)], vec![None])
    );
    assert_eq!(
        fs::read_to_string(dir.join("stub.value")).unwrap(),
        "Hi there"
    );
    assert_eq!(calls(), "set-value @s1:e3 --stdin\n");
    assert!(!s.shell.asked.iter().any(|a| a.starts_with("forward")));

    // The value does not stick: the person is asked; declining sends nothing more.
    flag("ignore", true);
    let r = s.act(&[typing()]);
    assert_eq!(statuses(&r), [("denied_by_user", 0)]);
    assert_eq!(s.shell.asked.last().unwrap(), "forward Fixture");
    assert_eq!(calls().lines().count(), 2, "only the second set-value");

    // Allowed: typed with the app in front, then the front is given back.
    s.shell.forward = true;
    s.shell.fronts = RefCell::new(vec!["test.fixture", "test.fixture", "test.editor"]);
    let r = s.act(&[typing()]);
    assert_eq!(
        (statuses(&r), notes(&r)),
        (vec![("executed", 2)], vec![Some("brought_forward")])
    );
    assert!(
        calls().ends_with("set-value @s1:e3 --stdin\nfocus @s1:e3\ntype @s1:e3 --headed --stdin\n")
    );

    // The driver refuses the value: the same fall back, not asked twice in a turn.
    flag("ignore", false);
    flag("refuse", true);
    s.shell.fronts = RefCell::new(vec!["test.fixture", "test.fixture", "test.editor"]);
    let r = s.act(&[typing()]);
    assert_eq!(statuses(&r), [("executed", 2)]);
    assert!(calls().ends_with("type @s1:e3 --headed --stdin\n"));
    let forwards = s
        .shell
        .asked
        .iter()
        .filter(|a| a.starts_with("forward"))
        .count();
    assert_eq!(forwards, 2);

    // The field changed to something else: no keys on top of it.
    flag("refuse", false);
    flag("mangle", true);
    let before = calls();
    let r = s.act(&[typing()]);
    assert_eq!(statuses(&r), [("driver_error", 2)]);
    assert_eq!(r.results[0].error.as_deref(), Some("VALUE_CHANGED"));
    assert_eq!(calls(), before + "set-value @s1:e3 --stdin\n");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_front_the_person_took_is_theirs_and_their_input_ends_typing() {
    let dir = std::env::temp_dir().join(format!("clickwing-hands-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir); // a reused PID must not find an old folder
    let mut s = session(&dir);
    let calls = || fs::read_to_string(dir.join("stub.calls")).unwrap_or_default();
    s.begin_turn();
    s.observe("Fixture", None).unwrap();
    // (what the person did during the click, the app in front after it, given back?)
    let (key, switch) = (Some(Input::Key), Some(Input::Switch));
    let cases = [
        (None, "test.fixture", true),
        (None, "test.other", true),
        (key, "test.fixture", true), // typing in their own app did not bring this one up
        (key, "test.other", false),  // a launcher, say
        (switch, "test.fixture", false),
        (Some(Input::Click), "test.other", false),
        (switch, "test.editor", true), // and back again: nothing to do
    ];
    for (input, after, given_back) in cases {
        s.shell.asked.clear();
        s.shell.paused.clear();
        s.shell.fronts = RefCell::new(vec![after, "test.editor"]);
        s.shell.person = RefCell::new(vec![None, input]);
        let r = s.act(&[click("@s1:e1")]);
        assert_eq!(statuses(&r), [("executed", 2)]);
        let activated = !s.shell.asked.is_empty();
        let case = format!("{input:?} {after}");
        assert_eq!(activated, given_back && after != "test.editor", "{case}");
        assert_eq!(s.shell.paused.is_empty(), given_back, "{case}");
        let note = r.results[0].note;
        assert_eq!(note == Some("person_switched"), !given_back, "{case}");
    }
    let log = fs::read_to_string(dir.join("actions.jsonl")).unwrap();
    assert_eq!(log.matches("person_switched").count(), 3);

    // Their input with the app in front to type: no keys go. The click that allowed it, just
    // before, does not count. A key leaves the front to give back; a click keeps it.
    s.shell.rich = true;
    s.shell.forward = true;
    let typing = Request {
        op: Some(Op::Type),
        text: Some("hi".into()),
        ..click("@s1:e3")
    };
    for (input, given_back) in [(Some(Input::Key), true), (Some(Input::Click), false)] {
        s.shell.asked.clear();
        s.shell.paused.clear();
        let before = calls();
        s.shell.fronts = RefCell::new(vec!["test.fixture", "test.fixture", "test.editor"]);
        s.shell.person = RefCell::new(vec![None, input, Some(Input::Click)]);
        let r = s.act(std::slice::from_ref(&typing));
        assert_eq!(statuses(&r), [("driver_error", 2)]);
        assert_eq!(r.results[0].error.as_deref(), Some("INPUT"));
        let sent = calls()[before.len()..].replace("list-apps\n", "");
        assert_eq!(sent, "focus @s1:e3\n", "focused, and no keys");
        assert_eq!(s.shell.paused.len(), 1, "{:?}", s.shell.paused);
        let activated = s.shell.asked.last().unwrap() == "activate test.editor";
        assert_eq!(activated, given_back);
    }
    // With nobody at the Mac the same step types, and gives the front back.
    s.shell.paused.clear();
    s.shell.fronts = RefCell::new(vec!["test.fixture", "test.fixture", "test.editor"]);
    s.shell.person = RefCell::new(vec![None, None, Some(Input::Click)]);
    assert_eq!(statuses(&s.act(&[typing])), [("executed", 2)]);
    assert!(s.shell.paused.is_empty());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn at16_a_turn_is_over_at_40_actions_or_120_seconds_and_an_answer_restarts_the_clock() {
    let dir = std::env::temp_dir().join(format!("clickwing-limits-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir); // a reused PID must not find an old folder
    let mut s = session(&dir);
    let over = |s: &Session<Scripted>| s.turn_left().unwrap_err();
    let ago = |secs| Instant::now() - Duration::from_secs(secs);
    s.begin_turn();
    s.last_input = ago(100);
    assert!(s.turn_left().unwrap() <= Duration::from_secs(20));

    // Consent, then a confirmation: each answer starts the clock again.
    s.observe("Fixture", None).unwrap();
    assert!(s.turn_left().unwrap() > Duration::from_secs(100), "consent");
    s.last_input = ago(100);
    s.act(&[click("@s1:e2")]);
    assert!(s.turn_left().unwrap() > Duration::from_secs(100), "confirm");

    s.last_input = ago(120);
    assert!(over(&s).contains("120 seconds"));
    assert_eq!(statuses(&s.act(&[click("@s1:e1")])), [("limit", 0)]);

    s.begin_turn();
    s.turn.actions = 39;
    s.observe("Fixture", None).unwrap();
    assert!(s.turn_left().is_ok());
    s.act(&[click("@s1:e1")]);
    assert!(over(&s).contains("40 actions"));

    // Two refusals, then a stop by the person.
    s.begin_turn();
    s.observe("Fixture", None).unwrap();
    s.act(&[click("@s1:e2")]);
    assert!(s.turn_left().is_ok());
    s.act(&[click("@s1:e2")]);
    assert!(over(&s).contains("no twice"));
    // Waiting while the person had the Mac is not idling.
    s.begin_turn();
    s.observe("Fixture", None).unwrap();
    s.last_input = ago(130);
    s.shell.held = true;
    assert_eq!(statuses(&s.act(&[click("@s1:e1")])), [("executed", 2)]);

    s.stop.store(true, Ordering::SeqCst);
    assert_eq!(over(&s), "Stopped.");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn dry_run_does_nothing_stop_needs_no_lock_and_the_log_holds_no_screen_content() {
    let dir = std::env::temp_dir().join(format!("clickwing-dry-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir); // a reused PID must not find an old folder
    let mut s = session(&dir);
    let calls = || fs::read_to_string(dir.join("stub.calls")).unwrap_or_default();
    s.begin_turn();
    s.log.engine = "anthropic".into();
    s.observe("Fixture", None).unwrap();

    // Dry-run still asks what the gate asks, and reaches the driver for reads only.
    s.dry_run = true;
    s.shell.confirm = true;
    let typed = Request {
        op: Some(Op::Type),
        text: Some("typed words".into()),
        ..click("@s1:e3")
    };
    let r = s.act(&[click("@s1:e1"), typed, click("@s1:e2"), click("@s1:e1")]);
    assert_eq!(
        statuses(&r),
        [("previewed", 2), ("previewed", 2), ("previewed", 3)],
        "a confirmed step still ends the batch"
    );
    assert_eq!(calls(), "");
    s.dry_run = false;
    s.act(&[click("@s1:e1")]);
    let said = [
        "Reading Fixture",
        "Would click Save",
        "Would type in Message",
        "Would click Send",
        "Clicked Save",
    ];
    assert_eq!(s.shell.said, said);

    // Stop is set from outside, without the session, and refuses the very next step.
    let stop = s.stop.clone();
    stop.store(true, Ordering::SeqCst);
    let before = calls();
    assert_eq!(s.turn_left().unwrap_err(), "Stopped.");
    assert_eq!(statuses(&s.act(&[click("@s1:e1")])), [("aborted", 0)]);
    assert_eq!(calls(), before);
    stop.store(false, Ordering::SeqCst);
    s.begin_turn();
    assert!(s.turn_left().is_ok());

    // AT-23: one line for each decision, and nothing from the screen in any.
    let log = fs::read_to_string(dir.join("actions.jsonl")).unwrap();
    let lines: Vec<Value> = log
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 6, "{log}");
    let last = &lines[5];
    assert_eq!(last["decision"], "aborted");
    let send = &lines[3];
    assert_eq!(
        (&send["tier"], &send["decision"], &send["dry_run"]),
        (&json!(3), &json!("confirmed"), &json!(true))
    );
    assert!(send["rule"].is_string() && send["turn"].as_u64() > Some(0));
    assert_eq!(
        (&send["engine"], &send["bundle_id"]),
        (&json!("anthropic"), &json!("test.fixture"))
    );
    for secret in ["Save", "Send", "Message", "typed words", "Main"] {
        assert!(!log.contains(secret), "{secret} in the log");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_overlay_shows_where_the_turn_is_dry_run_targets_and_the_models_shapes() {
    let dir = std::env::temp_dir().join(format!("clickwing-overlay-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir); // a reused PID must not find an old folder
    let mut s = session(&dir);
    s.begin_turn();
    let here =
        json!({"app": "Fixture", "shapes": [{"shape": "label", "text": "Hi", "x": 500, "y": 0}]});
    let why = s.annotate(&here).unwrap_err();
    assert_eq!(why, "annotate: observe the app before drawing on it");

    s.observe("Fixture", None).unwrap();
    s.dry_run = true;
    s.act(&[click("@s1:e1")]);
    s.dry_run = false;
    s.annotate(&here).unwrap();
    // A clear drops what came before it in the same call, and the words are cleaned.
    let shapes = json!({"shapes": [
        {"shape": "arrow", "ref": "@s1:e1"},
        {"shape": "clear"},
        {"shape": "checklist", "ref": "@s1:e1", "text": "To\u{202e}do", "items": ["a\nb"]},
    ]});
    s.annotate(&shapes).unwrap();
    let expected = [
        "working Fixture None",
        "working Fixture Some(1)",
        "target 1 at 10,20",
        "working Fixture Some(1)",
        "draw clear=false",
        r#"Label 1 "Hi" []"#,
        "draw clear=true",
        r#"Checklist 1 "Todo" ["ab"]"#,
    ];
    assert_eq!(s.shell.drew, expected);

    // Nothing is drawn by a call that is invalid, or once the turn is stopped.
    let gone = json!({"shapes": [{"shape": "clear"}, {"shape": "outline", "ref": "@s9:e1"}]});
    assert!(s.annotate(&gone).unwrap_err().contains("shapes[1]"));
    let twenty = json!({"shapes": vec![json!({"shape": "arrow", "ref": "@s1:e1"}); 20]});
    s.annotate(&twenty).unwrap();
    s.annotate(&twenty).unwrap();
    assert!(s.annotate(&twenty).unwrap_err().contains("at most 50"));
    let drawn = s.shell.drew.len();
    s.stop.store(true, Ordering::SeqCst);
    assert_eq!(s.annotate(&here).unwrap_err(), "Stopped.");
    assert_eq!(s.shell.drew.len(), drawn);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_app_launched_without_a_window_is_asked_for_one_once_the_gate_has_allowed_it() {
    let dir = std::env::temp_dir().join(format!("clickwing-window-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir); // a reused PID must not find an old folder
    let mut s = session(&dir);
    let launch = Request {
        op: Some(Op::Launch),
        app: Some("Fixture".into()),
        ..Default::default()
    };
    let windowless = || fs::write(dir.join("stub.windowless"), "").unwrap();
    let asked_for_one =
        |s: &Session<Scripted>| s.shell.asked.contains(&"window test.fixture".into());

    windowless();
    s.shell.consent = false;
    s.begin_turn();
    assert_eq!(
        statuses(&s.act(std::slice::from_ref(&launch)))[0].0,
        "denied_by_user"
    );
    assert!(
        !asked_for_one(&s),
        "nothing happens before the gate allows it"
    );

    s.shell.consent = true;
    s.begin_turn();
    assert_eq!(
        statuses(&s.act(std::slice::from_ref(&launch))),
        [("executed", 1)]
    );
    assert!(asked_for_one(&s));

    s.shell.asked.clear(); // it has a window now
    assert_eq!(statuses(&s.act(&[launch])), [("executed", 1)]);
    assert!(!asked_for_one(&s));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn at20_an_extra_field_is_invalid_and_nothing_runs() {
    use crate::bridge_server::Tools;
    use serde_json::json;
    use std::sync::{Arc, Mutex};
    let dir = std::env::temp_dir().join(format!("clickwing-at20-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir); // a reused PID must not find an old folder
    let mut tools = crate::tools::SessionTools(Arc::new(Mutex::new(session(&dir))));
    tools.0.lock().unwrap().begin_turn();
    tools.call("observe", &json!({"app": "Fixture"}));
    let step = json!({"op": "click", "ref": "@s1:e1"});
    let r = tools.call("act", &json!({"steps": [step], "mode": "drive"}));
    assert_eq!(
        r,
        json!({"status": "invalid", "error": "act: no field \"mode\"; the fields are \"steps\""})
    );
    assert!(!dir.join("stub.calls").exists(), "nothing ran");
    // The same step without it does run.
    tools.call("act", &json!({"steps": [step]}));
    assert!(dir.join("stub.calls").exists());
    fs::remove_dir_all(dir).unwrap();
}

/// The confirmation panel gets the gate's words, the model's reason and where the target is.
/// If what the person read has changed by the time they answer, nothing is sent.
#[test]
fn a_confirmation_shows_what_would_happen_and_holds_only_for_that() {
    let dir = std::env::temp_dir().join(format!("clickwing-confirm-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let mut s = session(&dir);
    let calls = || fs::read_to_string(dir.join("stub.calls")).unwrap_or_default();
    s.begin_turn();
    s.shell.confirm = true;
    s.observe("Fixture", None).unwrap();
    assert_eq!(
        *s.granted.lock().unwrap(),
        [("test.fixture".to_string(), "TEAM".to_string())],
        "This session outlives the turn"
    );

    let send = Request {
        reason: Some("The mail is\u{202E} ready".into()),
        ..click("@s1:e2")
    };
    s.act(&[send]);
    let panel = s.shell.panel.take().unwrap();
    assert_eq!(panel.reason.as_deref(), Some("The mail is ready"));
    assert_eq!((panel.detail, panel.window), (None, Some(1)));

    // A key lands on the focused field: its text is read again after the answer.
    let quit = Request {
        op: Some(Op::Press),
        app: Some("Fixture".into()),
        key: Some("cmd+q".into()),
        ..Request::default()
    };
    s.observe("Fixture", None).unwrap();
    let before = calls();
    s.shell.meanwhile = Some((dir.join("stub.value"), "something else"));
    let r = s.act(std::slice::from_ref(&quit));
    assert_eq!(statuses(&r), [("stale", 3)]);
    assert!(r.tree.is_some() && calls() == before, "nothing was pressed");
    assert_eq!(
        s.shell.panel.take().unwrap().reason,
        None,
        "not the last one's"
    );

    s.shell.meanwhile = None;
    assert_eq!(statuses(&s.act(&[quit])), [("executed", 3)]);
    let _ = fs::remove_dir_all(&dir);
}

/// Fixture is in front from now on, and allowed or not.
fn in_front(s: &mut Session<Scripted>, allowed: bool) {
    s.shell.fronts = RefCell::new(vec!["test.fixture"; 50]);
    s.settings.allowed = match allowed {
        true => vec![("test.fixture".into(), "TEAM".into())],
        false => vec![],
    };
}

/// AT-04 without a desktop: the commands run through the gate, and what the rules do not know
/// is left to the engine with nothing done.
#[test]
fn the_fast_path_passes_the_gate_and_leaves_the_rest_to_the_engine() {
    let dir = std::env::temp_dir().join(format!("clickwing-fast-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir); // a reused PID must not find an old folder
    let mut s = session(&dir);
    let calls = || fs::read_to_string(dir.join("stub.calls")).unwrap_or_default();
    in_front(&mut s, true);
    s.begin_turn();
    let mut fast = |text: &str| s.fast(text).map(|r| (r.status.as_str(), r.tier));

    assert_eq!(fast("Click save."), Some(("executed", 2)));
    assert_eq!(calls(), "click @s1:e1\n");
    assert_eq!(fast("press tab"), Some(("executed", 1)));
    assert_eq!(fast("switch to Fixture"), Some(("executed", 1)));
    for left in [
        "click Nothing",
        "scroll down", // nothing in this window scrolls
        "switch to Nowhere",
        "press return",
        "do something",
    ] {
        assert_eq!(fast(left), None, "{left}");
    }
    assert_eq!(calls(), "click @s1:e1\npress --app=Fixture -- tab\n");
    // Send matches as fast, and still asks: a "no" is the end of it, not a matter for a model.
    assert_eq!(fast("click Send"), Some(("denied_by_user", 3)));
    assert!(s.turn.read_apps.contains(&"test.fixture".to_string()));
    assert_eq!(s.fast("click Nothing"), None);
    // In a window too big to read whole, a second Save could be among what was left out.
    fs::write(dir.join("stub.huge"), "").unwrap();
    assert_eq!(s.fast("click save"), None);
    assert!(s.turn.read_apps.is_empty(), "no model has seen it");
    let asked = s.shell.asked.join("|");
    assert!(asked.contains("activate test.fixture") && asked.contains("Click button Send"));

    s.log_times("fast", true);
    let line = fs::read_to_string(dir.join("latency")).unwrap();
    let line: Value = serde_json::from_str(line.trim()).unwrap();
    assert_eq!((&line["path"], &line["steps"]), (&json!("fast"), &json!(3)));
    assert_eq!(line["infer_ms"], Value::Null);
    assert!(line["gate_ms"].as_array().unwrap().len() > 3);
    assert!(
        !line.to_string().contains("Save"),
        "timings and counts only"
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_window_read_ahead_serves_one_request_or_is_deleted() {
    let dir = std::env::temp_dir().join(format!("clickwing-ahead-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir); // a reused PID must not find an old folder
    let mut s = session(&dir);
    let map = dir.join("home/refmap");
    let kept = |s: &Session<Scripted>| (s.ahead.is_some(), map.exists());

    // Nobody is asked for an app that is not allowed, and it is not read.
    in_front(&mut s, false);
    s.read_ahead();
    assert!(s.ahead.is_none() && s.shell.asked.is_empty());

    in_front(&mut s, true);
    s.read_ahead();
    fs::write(&map, "what the driver keeps").unwrap();
    s.forget_ahead();
    assert_eq!(kept(&s), (true, true), "not 2 seconds old yet");
    s.begin_turn();
    assert_eq!(kept(&s), (true, true));
    assert_eq!(s.fast("click Save").unwrap().status, Status::Executed);
    assert!(s.ahead.is_none(), "for one request");
    s.end_turn();
    assert!(!map.exists());

    // The person is in another app by the time the request is sent.
    s.read_ahead();
    fs::write(&map, "").unwrap();
    s.shell.fronts = RefCell::new(vec![]);
    s.begin_turn();
    assert_eq!(kept(&s), (false, false));

    // No request came.
    in_front(&mut s, true);
    s.read_ahead();
    fs::write(&map, "").unwrap();
    s.ahead.as_mut().unwrap().at -= AHEAD;
    s.forget_ahead();
    assert_eq!(kept(&s), (false, false));
    fs::remove_dir_all(dir).unwrap();
}

/// The engine chosen here cannot run, so a turn that ends well asked none.
#[test]
fn a_fast_turn_needs_no_engine() {
    use crate::app::{App, Paths};
    let dir = std::env::temp_dir().join(format!("clickwing-no-engine-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir); // a reused PID must not find an old folder
    let mut s = session(&dir);
    in_front(&mut s, true);
    fs::create_dir_all(dir.join("helpers")).unwrap();
    fs::copy(
        dir.join("stub"),
        Session::<Scripted>::driver_in(&dir.join("helpers")),
    )
    .unwrap();
    let paths = Paths {
        support: dir.join("support"),
        logs: dir.join("logs"),
        helpers: dir.join("helpers"),
    };
    // Its settings allow no app, so the shell is asked, and says This session.
    let app = App::new(paths, String::new(), s.shell.clone()).unwrap();
    let end = app.run_turn("click Save").unwrap();
    assert!(end.fast && !end.is_error, "{end:?}");
    let end = app.run_turn("click Send").unwrap();
    assert!(end.fast && end.is_error, "{end:?}");
    let end = app.run_turn("stop").unwrap();
    assert!(
        end.fast && end.answer.contains("nothing to stop"),
        "{end:?}"
    );
    let log = fs::read_to_string(dir.join("logs/latency.jsonl")).unwrap();
    assert_eq!(log.matches(r#""path":"fast""#).count(), 2, "{log}");
    let log = fs::read_to_string(dir.join("logs/actions.jsonl")).unwrap();
    assert!(log.contains(r#""engine":"fast""#), "{log}");
    fs::remove_dir_all(dir).unwrap();
}

/// The shell sets the bar only once the gate has allowed the step; the driver scrolls what has none.
#[test]
fn scrolling_is_the_shells_and_passes_the_gate_first() {
    let dir = std::env::temp_dir().join(format!("clickwing-scroll-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir); // a reused PID must not find an old folder
    let mut s = session(&dir);
    let calls = || fs::read_to_string(dir.join("stub.calls")).unwrap_or_default();
    s.begin_turn();
    s.observe("Fixture", None).unwrap();
    let down = Request {
        op: Some(Op::Scroll),
        direction: Some("down".into()),
        ..click("@s1:e1")
    };
    s.shell.asked.clear();
    for (moved, status, by_driver) in [
        (Some(true), "executed", false),
        (Some(false), "driver_error", false),
        (None, "executed", true),
    ] {
        s.shell.scrolls = moved;
        let before = calls();
        let r = s.act(std::slice::from_ref(&down));
        assert_eq!(statuses(&r), [(status, 1)]);
        assert_eq!(calls() != before, by_driver);
    }
    assert_eq!(s.shell.asked, ["scroll Fixture down"; 3]);

    s.settings.protected.push("test.fixture".into());
    let r = s.act(&[down]);
    assert_eq!(r.results[0].status, Status::Blocked);
    assert_eq!(s.shell.asked.len(), 3, "the gate said no first");
    fs::remove_dir_all(dir).unwrap();
}
