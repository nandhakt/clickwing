use super::*;

/// A stub `claude`: `--version` and `auth status` answer as given; a session records its
/// arguments and, for each line it reads, prints `$0.out`.
fn stub(dir: &Path, version: &str, auth_ok: bool) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    let path = dir.join("claude");
    let auth = if auth_ok { 0 } else { 1 };
    let script = format!(
        "#!/bin/sh\ncase \"$1\" in\n--version) echo '{version} (Claude Code)' ;;\nauth) exit {auth} ;;\n\
         *) printf '%s\\n' \"$@\" > \"$0.args\"; ls -A > \"$0.cwd\"; while read l; do cat \"$0.out\"; done ;;\nesac\n"
    );
    fs::write(&path, script).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn lines(msgs: &[Value]) -> String {
    msgs.iter().map(|m| format!("{m}\n")).collect()
}

fn init(tools: &[&str]) -> Value {
    json!({"type": "system", "subtype": "init", "tools": tools})
}

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("clickwing-cc-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d); // a reused PID must not find an old folder
    d
}

#[test]
fn status_needs_the_version_and_a_login() {
    let d = dir("status");
    assert_eq!(status(&stub(&d, "2.1.346", true)), Status::Ready);
    assert_eq!(status(&stub(&d, "2.1.259", false)), Status::NotSignedIn);
    assert!(matches!(
        status(&stub(&d, "2.1.258", true)),
        Status::Failed(_)
    ));
    assert!(matches!(
        status(&stub(&d, "garbage", true)),
        Status::Failed(_)
    ));
    assert_eq!(status(&d.join("missing")), Status::NotInstalled);
    fs::remove_dir_all(d).unwrap();
}

#[test]
fn a_turn_runs_boxed_and_ends_at_the_result() {
    let d = dir("turn");
    let claude = stub(&d, "2.1.346", true);
    let out = [
        init(&TOOLS),
        json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "name": "mcp__clickwing__observe", "id": "t1", "input": {}}]}}),
        json!({"type": "rate_limit_event"}),
        json!({"type": "result", "subtype": "success", "is_error": false, "result": "Saved."}),
    ];
    fs::write(d.join("claude.out"), lines(&out)).unwrap();
    let mut cc = ClaudeCode::new(Config {
        claude,
        bridge: "/bridge".into(),
        token: "/run/token".into(),
        run_dir: d.join("run"),
        model: "sonnet".into(),
    });
    let end = cc.send_turn("save it").unwrap();
    assert_eq!(end.answer, "Saved.");
    assert_eq!(end.tools_used, ["mcp__clickwing__observe"]);
    // The same process takes the next turn; system/init comes again and is checked again.
    let pid = cc.pid();
    cc.send_turn("again").unwrap();
    assert_eq!(cc.pid(), pid);

    let args = fs::read_to_string(d.join("claude.args")).unwrap();
    let args: Vec<&str> = args.lines().collect();
    for flag in [
        "--restricted",
        "--strict-mcp-config",
        "--no-session-persistence",
        "--include-hook-events",
    ] {
        assert!(args.contains(&flag), "{flag}");
    }
    let after = |flag: &str| args[args.iter().position(|a| *a == flag).unwrap() + 1];
    assert_eq!(
        (
            after("--tools"),
            after("--setting-sources"),
            after("--permission-prompts")
        ),
        ("", "", "none")
    );
    for never in ["--bare", "--safe-mode", "--dangerously-skip-permissions"] {
        assert!(!args.contains(&never), "{never}");
    }
    assert_eq!(
        fs::read_to_string(d.join("claude.cwd")).unwrap(),
        "",
        "empty working directory"
    );
    let mcp: Value =
        serde_json::from_str(&fs::read_to_string(d.join("run/claude-mcp.json")).unwrap()).unwrap();
    assert_eq!(
        mcp["mcpServers"]["clickwing"]["args"],
        json!(["/run/token"])
    );
    assert_eq!(
        fs::read_to_string(d.join("run/planner.md")).unwrap(),
        PROMPT
    );
    drop(cc);
    fs::remove_dir_all(d).unwrap();
}

#[test]
fn another_tool_or_a_hook_turns_the_engine_off() {
    for (name, first) in [
        ("tool", init(&[&TOOLS[..], &["Bash"]].concat())),
        ("fewer", init(&TOOLS[..3])),
        (
            "hook",
            json!({"type": "system", "subtype": "hook_started", "hook_name": "x"}),
        ),
    ] {
        let d = dir(name);
        let claude = stub(&d, "2.1.346", true);
        let done = json!({"type": "result", "is_error": false, "result": "ok"});
        fs::write(d.join("claude.out"), lines(&[first, init(&TOOLS), done])).unwrap();
        let mut cc = ClaudeCode::new(Config {
            claude,
            bridge: "/b".into(),
            token: "/t".into(),
            run_dir: d.join("run"),
            model: "sonnet".into(),
        });
        assert!(
            matches!(cc.send_turn("hi"), Err(EngineError::Conformance(_))),
            "{name}"
        );
        assert!(cc.pid().is_none(), "{name}: the process is stopped");
        assert!(
            matches!(cc.send_turn("hi"), Err(EngineError::Conformance(_))),
            "{name}: stays off"
        );
        fs::remove_dir_all(d).unwrap();
    }
}

#[test]
fn the_prompt_is_under_600_tokens() {
    assert!(PROMPT.len() / 4 < 600, "{} tokens", PROMPT.len() / 4);
}
