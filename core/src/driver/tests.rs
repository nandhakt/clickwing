use super::*;

/// Trimmed from a real v1.4.1 snapshot of FixtureApp.
const SNAPSHOT: &str = r#"{"version":"2.7","ok":true,"command":"snapshot","data":{"app":"FixtureApp","complete":true,"ref_count":3,"snapshot_id":"s3ils2ojazca73","window":{"id":"w-28525","title":"Fixture"},"tree":{"name":"Fixture","role":"window","children":[
 {"bounds":{"height":26.0,"width":382.0,"x":406.0,"y":248.0},"name":"Password","ref_id":"@s3ils2ojazca73:e2","role":"textfield","states":["secure"]},
 {"bounds":{"height":26.0,"width":71.5,"x":467.5,"y":284.0},"name":"Archive","native_id":{"kind":"ax_identifier","value":"archive"},"ref_id":"@s3ils2ojazca73:e4","role":"button"},
 {"name":"Close","ref_id":"@s3ils2ojazca73:e7","role":"button"}]}}}"#;

fn data(envelope: &str) -> Value {
    parse(envelope.as_bytes()).map_err(|(e, _)| e).unwrap()
}

#[test]
fn snapshot_gives_the_facts_the_gate_needs() {
    let (snap, facts) = read_snapshot("FixtureApp", data(SNAPSHOT)).unwrap();
    assert_eq!((snap.id.as_str(), snap.complete), ("s3ils2ojazca73", true));
    assert_eq!(count_nodes(&snap.tree), 4);
    let archive = &facts["@s3ils2ojazca73:e4"];
    assert_eq!(
        (archive.role.as_str(), archive.label.as_str()),
        ("button", "Archive")
    );
    assert_eq!(archive.frame, Some([467.5, 284.0, 71.5, 26.0]));
    assert_eq!(
        (archive.window.as_str(), archive.window_title.as_str()),
        ("w-28525", "Fixture")
    );
    assert!(!archive.in_dialog && !archive.focused && archive.value.is_none());
    assert!(facts["@s3ils2ojazca73:e2"].secure && !archive.secure);
    assert_eq!(facts["@s3ils2ojazca73:e7"].frame, None);
}

#[test]
fn a_sheet_or_web_area_marks_its_children_and_the_re_read_ignores_text_and_focus() {
    let sheet = r#"{"ok":true,"data":{"snapshot_id":"s1","window":{"id":"w-1","title":"Fixture"},"complete":true,"tree":{"role":"window","children":[
      {"role":"textfield","name":"Name","ref_id":"@s1:e1","value":"draft","states":["focused"]},
      {"role":"sheet","name":"alert","children":[{"role":"button","name":"Send","ref_id":"@s1:e2"}]},
      {"role":"scrollarea","children":[{"role":"webarea","children":[{"role":"textfield","name":"Message","ref_id":"@s1:e3"}]}]}]}}}"#;
    let (_, facts) = read_snapshot("FixtureApp", data(sheet)).unwrap();
    let (name, send) = (&facts["@s1:e1"], &facts["@s1:e2"]);
    assert!(send.in_dialog && !name.in_dialog && name.focused);
    assert!(facts["@s1:e3"].in_web && !name.in_web && !send.in_web);
    assert_eq!(name.value.as_deref(), Some("draft"));
    let typed = Facts {
        value: Some("draft and more".into()),
        focused: false,
        ..name.clone()
    };
    assert!(
        typed.same_target(name),
        "typing into a field does not make it stale"
    );
    let relabelled = Facts {
        label: "Delete All".into(),
        ..send.clone()
    };
    assert!(!relabelled.same_target(send));
}

#[test]
fn errors_are_typed_and_retry_follows_the_disposition() {
    let err = |code: &str, retry: &str| {
        let env = format!(
            r#"{{"ok":false,"error":{{"code":"{code}","message":"m","details":{{"candidates":[1]}},"disposition":{{"retry":"{retry}"}}}}}}"#
        );
        parse(env.as_bytes()).unwrap_err()
    };
    assert!(matches!(
        err("STALE_REF", "safe"),
        (DriverError::Stale { fresh: None }, true)
    ));
    assert!(matches!(
        err("SNAPSHOT_NOT_FOUND", "unsafe"),
        (DriverError::Stale { .. }, false)
    ));
    let (DriverError::Failed { code, .. }, false) = err("POLICY_DENIED", "unsafe") else {
        panic!()
    };
    assert_eq!(code, "POLICY_DENIED");
    assert!(matches!(
        parse(b"not json"),
        Err((DriverError::Failed { .. }, false))
    ));
}

#[test]
fn model_values_never_become_flags_and_text_stays_off_the_command_line() {
    assert!(is_ref("@s3ils2ojazca73:e4"));
    for bad in [
        "--headed",
        "@S1:e1",
        "@s1:e",
        "@:e1",
        "@s1:x1",
        "@s1:e1 --headed",
        "s1:e1",
    ] {
        assert!(!is_ref(bad), "{bad}");
    }
    let step = Step::Type {
        target: "@s1:e1".into(),
        text: "secret words".into(),
    };
    let (args, stdin) = step.args();
    assert_eq!(
        (args.join(" "), stdin),
        ("type @s1:e1 --stdin".into(), Some("secret words"))
    );
    let forward = Step::TypeForward {
        target: "@s1:e1".into(),
        text: "secret words".into(),
    };
    let (args, stdin) = forward.args();
    assert_eq!(
        (args.join(" "), stdin),
        ("type @s1:e1 --headed --stdin".into(), Some("secret words")),
        "the one --headed command, never --interval-ms"
    );
    let (args, _) = Step::Press {
        app: "--headed".into(),
        key: "--headed".into(),
    }
    .args();
    assert_eq!(args, ["press", "--app=--headed", "--", "--headed"]);
    let (args, _) = Step::Select {
        target: "@s1:e1".into(),
        option: "-x".into(),
    }
    .args();
    assert_eq!(args, ["select", "@s1:e1", "--", "-x"]);
}

#[test]
fn only_refs_from_the_newest_snapshot_are_accepted() {
    let mut d = Driver {
        bin: "/nonexistent".into(),
        home: "/nonexistent".into(),
        latency_log: "/nonexistent".into(),
        slow_after: u128::MAX,
        newest: HashMap::new(),
        stop: Arc::default(),
        hands: Arc::default(),
    };
    let (snap, facts) = read_snapshot("FixtureApp", data(SNAPSHOT)).unwrap();
    d.newest.insert(
        "FixtureApp".into(),
        Newest {
            id: snap.id,
            app: "FixtureApp".into(),
            window: "w-1".into(),
            facts,
        },
    );
    assert_eq!(
        d.facts("@s3ils2ojazca73:e4").unwrap(),
        (
            "FixtureApp",
            &d.newest["FixtureApp"].facts["@s3ils2ojazca73:e4"]
        )
    );
    assert!(matches!(
        d.current("@solder1:e4"),
        Err(DriverError::Stale { fresh: None })
    ));
    assert!(matches!(
        d.current("@s3ils2ojazca73:e99"),
        Err(DriverError::Stale { .. })
    ));
    assert!(matches!(
        d.act(&Step::Click("--headed".into())),
        Err(DriverError::Failed { .. })
    ));
}

#[test]
fn slow_snapshot_line_is_private_and_holds_no_screen_content() {
    let dir = std::env::temp_dir().join(format!("clickwing-slowlog-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir); // a reused PID must not find an old folder
    fs::create_dir_all(&dir).unwrap();
    let log = dir.join("latency.jsonl");
    let d = Driver {
        bin: "/nonexistent".into(),
        home: dir.clone(),
        latency_log: log.clone(),
        slow_after: 0,
        newest: HashMap::new(),
        stop: Arc::default(),
        hands: Arc::default(),
    };
    d.log_slow("FixtureApp", 4, 1_234);
    let line: Value = serde_json::from_str(fs::read_to_string(&log).unwrap().trim()).unwrap();
    assert_eq!(
        (
            line["event"].as_str(),
            line["nodes"].as_u64(),
            line["ms"].as_u64()
        ),
        (Some("slow_snapshot"), Some(4), Some(1_234))
    );
    assert!(line.get("app").is_none() && line.to_string().find("FixtureApp").is_none());
    assert_eq!(
        fs::metadata(&log).unwrap().permissions().mode() & 0o777,
        0o600
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn list_apps_is_read_in_its_real_shape() {
    let apps = data(
        r#"{"ok":true,"data":{"apps":[{"bundle_id":"a.b","name":"FixtureApp","pid":7},{"name":"Other"}]}}"#,
    );
    let found: Vec<_> = find_app(&apps, "FixtureApp").collect();
    assert_eq!(
        (found.len(), found[0]["bundle_id"].as_str()),
        (1, Some("a.b"))
    );
}

#[test]
fn the_model_reads_whole_trees_capped_by_a_skeleton_and_the_re_read_reads_controls() {
    let dir = std::env::temp_dir().join(format!("clickwing-cap-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir); // a reused PID must not find an old folder
    fs::create_dir_all(&dir).unwrap();
    let stub = dir.join("stub");
    // A full read is 7,000 tokens of text; the skeleton and the re-read are small. Calls are recorded.
    let big = "x".repeat(28_000);
    let snap = |name: &str| {
        format!(
            r#"{{"ok":true,"data":{{"snapshot_id":"s1","complete":true,"window":{{"id":"w-1"}},"tree":{{"role":"window","children":[{{"role":"button","name":"{name}","ref_id":"@s1:e1"}}]}}}}}}"#
        )
    };
    let script = format!(
        "#!/bin/sh\necho \"$@\" >> \"$0.calls\"\ncase \"$*\" in\n*--skeleton*|*' -i '*) echo '{}' ;;\n*) echo '{}' ;;\nesac\n",
        snap("Save"),
        snap(&big)
    );
    fs::write(&stub, script).unwrap();
    fs::set_permissions(&stub, fs::Permissions::from_mode(0o755)).unwrap();
    let mut d = Driver {
        bin: stub,
        home: dir.clone(),
        latency_log: dir.join("latency.jsonl"),
        slow_after: u128::MAX,
        newest: HashMap::new(),
        stop: Arc::default(),
        hands: Arc::default(),
    };
    let s = d.snapshot("FixtureApp", None).unwrap();
    assert!(
        s.tree.to_string().contains("Save"),
        "the skeleton came back"
    );
    assert!(!s.complete, "the model is told that parts are missing");
    let _ = d.verify("@s1:e1");
    let calls = fs::read_to_string(dir.join("stub.calls")).unwrap();
    let calls: Vec<&str> = calls.lines().collect();
    assert_eq!(
        calls,
        [
            "snapshot --app=FixtureApp --compact --include-bounds",
            "snapshot --app=FixtureApp --compact --include-bounds --skeleton",
            "snapshot --app=FixtureApp --compact --include-bounds -i --root=@s1:e1",
        ]
    );
    assert!(s.skeleton && !d.whole("FixtureApp").unwrap().skeleton);

    // More than the driver can hold: the skeleton at once, for a read and for the re-read.
    let huge = r#"{"ok":false,"error":{"code":"TREE_TOO_LARGE","message":"m","disposition":{"retry":"safe"}}}"#;
    fs::write(
        &d.bin,
        format!(
            "#!/bin/sh\necho \"$@\" >> \"$0.calls\"\ncase \"$*\" in\n*--skeleton*) echo '{}' ;;\n*) echo '{huge}' ;;\nesac\n",
            snap("Save")
        ),
    )
    .unwrap();
    fs::write(dir.join("stub.calls"), "").unwrap();
    let s = d.whole("FixtureApp").unwrap();
    assert!(s.skeleton && !s.complete);
    assert!(d.verify("@s1:e1").is_ok());
    let calls = fs::read_to_string(dir.join("stub.calls")).unwrap();
    assert_eq!(calls.lines().count(), 4, "each tried once: {calls}");
    // A scroll area's re-read never asks for what is below it.
    let area = snap("Save").replace("button", "scrollarea");
    let script = fs::read_to_string(&d.bin).unwrap();
    fs::write(&d.bin, script.replace(&snap("Save"), &area)).unwrap();
    assert!(d.verify("@s1:e1").is_err(), "no longer the button");
    d.whole("FixtureApp").unwrap();
    fs::write(dir.join("stub.calls"), "").unwrap();
    assert!(d.verify("@s1:e1").is_ok());
    let again = fs::read_to_string(dir.join("stub.calls")).unwrap();
    let flags = "snapshot --app=FixtureApp --compact --include-bounds --skeleton";
    assert_eq!(again, format!("{flags} --max-depth=2 --root=@s1:e1\n"));

    // The threshold, not the clock, decides: at 0 every read is slow and looks up the app.
    d.slow_after = 0;
    d.snapshot("FixtureApp", None).unwrap();
    let calls = fs::read_to_string(dir.join("stub.calls")).unwrap();
    assert_eq!(calls.lines().last(), Some("list-apps"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_hung_driver_is_killed_with_its_children_and_never_retried() {
    let dir = std::env::temp_dir().join(format!("clickwing-hang-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir); // a reused PID must not find an old folder
    fs::create_dir_all(&dir).unwrap();
    let stub = dir.join("stub");
    // Starts a child, as the real driver starts its helper, then hangs.
    fs::write(
        &stub,
        "#!/bin/sh\n[ \"$1\" = warm ] && exit\necho call >> \"$0.calls\"\n/bin/sleep 30 &\necho $! > \"$0.child\"\nwait\n",
    )
    .unwrap();
    fs::set_permissions(&stub, fs::Permissions::from_mode(0o755)).unwrap();
    let d = Driver {
        bin: stub.clone(),
        home: dir.clone(),
        latency_log: dir.join("latency.jsonl"),
        slow_after: u128::MAX,
        newest: HashMap::new(),
        stop: Arc::default(),
        hands: Arc::default(),
    };
    // macOS checks a new program when it first runs, which can take seconds.
    Command::new(&stub).arg("warm").status().unwrap();
    let started = Instant::now();
    let r = d.run_once(&["click", "@s1:e1"], None, Duration::from_secs(3));
    assert!(started.elapsed() < Duration::from_secs(6));
    let Err((DriverError::Failed { code, message }, false)) = r else {
        panic!("expected a timeout that is not retried, got {r:?}")
    };
    assert_eq!((code.as_str(), message.as_str()), ("TIMEOUT", "timeout"));
    let child = fs::read_to_string(dir.join("stub.child")).unwrap();
    let alive = || {
        Command::new("/bin/kill")
            .args(["-0", child.trim()])
            .stderr(Stdio::null())
            .status()
            .unwrap()
            .success()
    };
    let gone = (0..100).any(|_| {
        thread::sleep(Duration::from_millis(10));
        !alive()
    });
    assert!(gone, "the driver's child was killed too");
    assert_eq!(
        fs::read_to_string(dir.join("stub.calls"))
            .unwrap()
            .lines()
            .count(),
        1
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn stop_ends_a_running_command_but_not_a_key_press_and_input_ends_only_real_typing() {
    let dir = std::env::temp_dir().join(format!("clickwing-stop-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir); // a reused PID must not find an old folder
    fs::create_dir_all(&dir).unwrap();
    let stub = dir.join("stub");
    fs::write(
        &stub,
        "#!/bin/sh\necho call >> \"$0.calls\"\nsleep 1\necho '{\"ok\":true,\"data\":{}}'\n",
    )
    .unwrap();
    fs::set_permissions(&stub, fs::Permissions::from_mode(0o755)).unwrap();
    let d = Driver {
        bin: stub.clone(),
        home: dir.clone(),
        latency_log: dir.join("latency.jsonl"),
        slow_after: u128::MAX,
        newest: HashMap::new(),
        stop: Arc::default(),
        hands: Arc::default(),
    };
    let (click, press) = (vec!["click", "@s1:e1"], vec!["press", "cmd+s"]);
    let (headed, quiet) = (vec!["type", "--headed"], vec!["type", "@s1:e1"]);
    let run = |args: &[&str], during: &dyn Fn()| {
        d.stop.store(false, Ordering::SeqCst);
        d.hands.watch();
        let args = args.to_vec();
        thread::scope(|s| {
            let running = s.spawn(|| d.run_once(&args, None, Duration::from_secs(5)));
            thread::sleep(Duration::from_millis(300));
            let at = Instant::now();
            during();
            let end = running.join().unwrap().map_err(|(e, _)| match e {
                DriverError::Failed { code, .. } => code,
                e => panic!("{e:?}"),
            });
            (end.err(), at.elapsed() < Duration::from_millis(200))
        })
    };
    let stop = || d.stop.store(true, Ordering::SeqCst);
    let key = || d.hands.input(crate::hands::Input::Key);
    assert_eq!(run(&click, &stop), (Some(STOPPED.into()), true));
    assert_eq!(run(&headed, &stop), (Some(STOPPED.into()), true));
    assert_eq!(run(&headed, &key), (Some(INPUT.into()), true));
    assert_eq!(run(&press, &stop).0, None, "the keys come up again");
    assert_eq!(run(&quiet, &key).0, None, "Background typing is not theirs");
    // Once stopped, nothing starts, a key press included.
    let calls = || fs::read_to_string(dir.join("stub.calls")).unwrap();
    let before = calls();
    stop();
    assert!(d.run_once(&press, None, Duration::from_secs(5)).is_err());
    assert_eq!(calls(), before);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn deadlines_are_5_s_for_reads_and_waits_and_10_s_for_actions() {
    for read in [
        "snapshot",
        "version",
        "status",
        "list-apps",
        "list-windows",
        "get",
        "wait",
    ] {
        assert_eq!(deadline(read), Duration::from_secs(5), "{read}");
    }
    for action in ["click", "type", "set-value", "press", "select", "launch"] {
        assert_eq!(deadline(action), Duration::from_secs(10), "{action}");
    }
}

#[test]
fn the_pin_comes_from_the_lock_file() {
    assert_eq!(pinned_version(), "1.4.1");
}

/// AT-06 against the real FixtureApp. Needs Accessibility for the app running the test, no
/// FixtureApp already open, and `build/` from `fixture/FixtureApp/build.sh` plus the unpacked
/// pinned driver: `cargo test -p clickwing-core -- --ignored`.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "needs Accessibility and build/FixtureApp.app"]
fn at06_relabelled_button_is_stale_and_nothing_is_clicked() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf();
    let tmp = std::env::temp_dir().join(format!("clickwing-at06-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp); // a reused PID must not find an old folder
    let home = tmp.join("driver");
    let bin = root.join(format!(
        "build/agent-desktop/v{}/aarch64/agent-desktop",
        pinned_version()
    ));
    let mut d = Driver::start(bin, home.clone(), tmp.join("latency.jsonl")).expect("driver ready");
    assert_eq!(
        fs::metadata(&home).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert!(
        fs::read_dir(&home).unwrap().next().is_none(),
        "start wipes the folder"
    );

    let running = |d: &Driver| -> Vec<i64> {
        let apps = d.run(&["list-apps"], None).unwrap();
        let found = find_app(&apps, "FixtureApp").filter_map(|a| a["pid"].as_i64());
        found.collect()
    };
    assert!(running(&d).is_empty(), "quit FixtureApp first");
    Command::new("open")
        .arg("-n")
        .arg("-g")
        .arg(root.join("build/FixtureApp.app"))
        .status()
        .unwrap();
    let snap = (0..50)
        .find_map(|_| {
            std::thread::sleep(Duration::from_millis(100));
            d.snapshot("FixtureApp", None).ok()
        })
        .expect("FixtureApp opened");
    let status = |d: &Driver| {
        let data = d
            .run(&["snapshot", "--app=FixtureApp", "--compact"], None)
            .unwrap();
        let text = data["tree"].to_string();
        let at = text.find("Last: ").expect("status line");
        text[at..at + text[at..].find('"').unwrap()].to_string()
    };
    let by_label = |label: &str| {
        let n = d.newest["FixtureApp"]
            .facts
            .iter()
            .find(|(_, f)| f.label == label);
        n.map(|(r, _)| r.clone()).expect(label)
    };
    let (archive, swap) = (by_label("Archive"), by_label("Swap in 3 s"));
    assert_eq!(snap.id, archive[1..archive.find(':').unwrap()]);

    d.act(&Step::Click(swap)).expect("Swap pressed");
    std::thread::sleep(Duration::from_millis(3_500));
    let before = status(&d);
    match d.act(&Step::Click(archive)) {
        Err(DriverError::Stale { fresh: Some(f) }) => {
            assert!(
                f.tree.to_string().contains("Delete All"),
                "fresh snapshot shows the new label"
            )
        }
        other => panic!("expected stale with a fresh snapshot, got {other:?}"),
    }
    assert_eq!(status(&d), before, "nothing was clicked");
    assert_eq!(before, "Last: none. Count: 0");

    assert!(
        fs::read_dir(&home).unwrap().next().is_some(),
        "the driver wrote its ref maps here"
    );
    d.wipe().unwrap();
    assert!(
        fs::read_dir(&home).unwrap().next().is_none(),
        "wipe empties the folder"
    );
    for pid in running(&d) {
        Command::new("kill").arg(pid.to_string()).status().unwrap();
    }
    fs::remove_dir_all(tmp).unwrap();
}

#[test]
fn ready_to_type_needs_the_field_focused_not_secure_and_its_window_key() {
    let dir = std::env::temp_dir().join(format!("clickwing-ready-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir); // a reused PID must not find an old folder
    fs::create_dir_all(&dir).unwrap();
    let stub = dir.join("stub");
    // Each read answers from a file the test rewrites.
    let script = "#!/bin/sh\ncase \"$1\" in\nsnapshot) cat \"$0.snap\" ;;\nlist-windows) cat \"$0.win\" ;;\nesac\n";
    fs::write(&stub, script).unwrap();
    fs::set_permissions(&stub, fs::Permissions::from_mode(0o755)).unwrap();
    let snap = |states: &str| {
        let s = format!(
            r#"{{"ok":true,"data":{{"snapshot_id":"s1","window":{{"id":"w-1"}},"tree":{{"role":"window","children":[{{"role":"textfield","name":"Message","ref_id":"@s1:e1","states":[{states}]}}]}}}}}}"#
        );
        fs::write(dir.join("stub.snap"), s).unwrap();
    };
    let key = |id: &str| {
        let w = format!(
            r#"{{"ok":true,"data":[{{"id":"w-9","is_focused":false}},{{"id":"{id}","is_focused":true}}]}}"#
        );
        fs::write(dir.join("stub.win"), w).unwrap();
    };
    let mut d = Driver {
        bin: stub,
        home: dir.clone(),
        latency_log: dir.join("latency.jsonl"),
        slow_after: u128::MAX,
        newest: HashMap::new(),
        stop: Arc::default(),
        hands: Arc::default(),
    };
    snap(r#""focused""#);
    key("w-1");
    d.snapshot("App", None).unwrap();
    assert!(d.ready_to_type("@s1:e1"));
    key("w-9");
    assert!(!d.ready_to_type("@s1:e1"), "another window is key");
    key("w-1");
    snap("");
    assert!(!d.ready_to_type("@s1:e1"), "the field lost focus");
    snap(r#""focused","secure""#);
    assert!(!d.ready_to_type("@s1:e1"), "the field became secure");
    assert!(!d.ready_to_type("@s1:e2"), "not a ref the core handed out");
    fs::remove_dir_all(dir).unwrap();
}
