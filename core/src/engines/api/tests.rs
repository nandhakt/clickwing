use super::*;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::Mutex;
use std::thread;

/// What the model's server received: headers (lower-cased names) and the body.
type Seen = Arc<Mutex<Vec<(Vec<(String, String)>, Value)>>>;

/// A model server on loopback that gives these answers in order, one per connection.
fn server(answers: Vec<(u16, Value)>) -> (String, Seen) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!(
        "http://127.0.0.1:{}/v1",
        listener.local_addr().unwrap().port()
    );
    let seen: Seen = Arc::default();
    let log = seen.clone();
    thread::spawn(move || {
        for (code, answer) in answers {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let (mut headers, mut line) = (Vec::new(), String::new());
            reader.read_line(&mut line).unwrap();
            loop {
                line.clear();
                reader.read_line(&mut line).unwrap();
                match line.trim_end().split_once(": ") {
                    Some((k, v)) => headers.push((k.to_lowercase(), v.to_string())),
                    None => break,
                }
            }
            let len = headers.iter().find(|(k, _)| k == "content-length");
            let mut body = vec![0; len.map_or(0, |(_, v)| v.parse().unwrap())];
            reader.read_exact(&mut body).unwrap();
            log.lock()
                .unwrap()
                .push((headers, serde_json::from_slice(&body).unwrap()));
            let text = answer.to_string();
            let reply = format!(
                "HTTP/1.1 {code} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{text}",
                text.len()
            );
            stream.write_all(reply.as_bytes()).unwrap();
        }
    });
    (url, seen)
}

/// Records each call and answers as the session would.
#[derive(Clone, Default)]
struct Recorder(Arc<Mutex<Vec<(String, Value)>>>);

impl Tools for Recorder {
    fn call(&mut self, name: &str, args: &Value) -> Value {
        self.0.lock().unwrap().push((name.into(), args.clone()));
        json!({"status": "executed"})
    }
}

fn engine(api: Api, url: String, tools: Recorder) -> ApiEngine<Recorder> {
    let cfg = ApiConfig {
        api,
        base_url: url,
        model: if api == Api::Anthropic {
            ANTHROPIC_MODEL.into()
        } else {
            "local".into()
        },
        key: Key::Plain("test-key".into()),
    };
    ApiEngine::new(cfg, tools).unwrap()
}

fn header<'a>(h: &'a [(String, String)], name: &str) -> Option<&'a str> {
    h.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

#[test]
fn anthropic_turn_runs_tools_through_the_session_and_returns_the_answer() {
    let (url, seen) = server(vec![
        (
            200,
            json!({"stop_reason": "tool_use", "content": [
            {"type": "thinking", "thinking": "", "signature": "sig"},
            {"type": "tool_use", "id": "toolu_1", "name": "observe", "input": {"app": "Notes"}}]}),
        ),
        (
            200,
            json!({"model": "claude-other", "stop_reason": "end_turn",
                "usage": {"input_tokens": 5, "cache_read_input_tokens": 100, "output_tokens": 7},
                "content": [{"type": "text", "text": "Done."}]}),
        ),
    ]);
    let tools = Recorder::default();
    let mut e = engine(Api::Anthropic, url, tools.clone());
    let end = e.send_turn("read Notes").unwrap();
    assert_eq!(
        (end.answer.as_str(), end.tools_used),
        ("Done.", vec!["observe".to_string()])
    );
    assert_eq!(end.model, "claude-other", "the model that answered");
    let used = Usage {
        input: 5,
        cache_read: 100,
        output: 7,
        ..Usage::default()
    };
    assert_eq!(e.usage(), used);
    assert_eq!(
        *tools.0.lock().unwrap(),
        [("observe".into(), json!({"app": "Notes"}))]
    );

    let seen = seen.lock().unwrap();
    let (h, first) = &seen[0];
    assert_eq!(header(h, "x-api-key"), Some("test-key"));
    assert_eq!(header(h, "anthropic-version"), Some("2026-10-21"));
    // No fallback to another model unless the maintainer decides so (D21).
    assert!(header(h, "anthropic-beta").is_none() && first.get("fallbacks").is_none());
    assert_eq!(first["system"], PROMPT);
    let names: Vec<_> = first["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| &t["name"])
        .collect();
    assert_eq!(names, ["observe", "act", "annotate", "ask_user"]);
    assert!(first.get("temperature").is_none());
    // The assistant's blocks go back unchanged, then every result in one user message.
    let second = &seen[1].1["messages"];
    assert_eq!(second[1]["content"][0]["signature"], "sig");
    assert_eq!(second[2]["content"][0]["tool_use_id"], "toolu_1");
    assert_eq!(
        second[2]["content"][0]["content"],
        r#"{"status":"executed"}"#
    );
}

#[test]
fn openai_compatible_turn_runs_tools_and_bad_arguments_are_invalid() {
    let call = |id: &str, args: &str| {
        json!({"id": id, "type": "function",
        "function": {"name": "act", "arguments": args}})
    };
    let (url, seen) = server(vec![
        (
            200,
            json!({"choices": [{"finish_reason": "tool_calls", "message": {"role": "assistant",
            "content": null, "tool_calls": [call("c1", r#"{"steps":[]}"#), call("c2", "{not json")]}}]}),
        ),
        (
            200,
            json!({"choices": [{"finish_reason": "stop", "message": {"role": "assistant",
            "content": "All set."}}]}),
        ),
    ]);
    let tools = Recorder::default();
    let mut e = engine(Api::OpenAi, url, tools.clone());
    let end = e.send_turn("do it").unwrap();
    assert_eq!(end.answer, "All set.");
    assert_eq!(
        tools.0.lock().unwrap().len(),
        1,
        "the unparseable call never reached the session"
    );

    let seen = seen.lock().unwrap();
    assert_eq!(header(&seen[0].0, "authorization"), Some("Bearer test-key"));
    assert_eq!(seen[0].1["messages"][0]["role"], "system");
    assert_eq!(seen[0].1["tools"][0]["function"]["name"], "observe");
    let msgs = &seen[1].1["messages"];
    assert_eq!(
        (&msgs[3]["tool_call_id"], &msgs[4]["tool_call_id"]),
        (&json!("c1"), &json!("c2"))
    );
    assert!(msgs[4]["content"].as_str().unwrap().contains("invalid"));
}

#[test]
fn a_failed_turn_leaves_nothing_half_done_and_shows_the_servers_reason() {
    let (url, seen) = server(vec![
        (
            429,
            json!({"error": {"type": "rate_limit_error", "message": "slow down"}}),
        ),
        (
            200,
            json!({"stop_reason": "end_turn", "content": [{"type": "text", "text": "ok"}]}),
        ),
    ]);
    let mut e = engine(Api::Anthropic, url, Recorder::default());
    let err = e.send_turn("first").unwrap_err();
    assert_eq!(
        err,
        EngineError::Failed("the model's server answered 429: slow down".into())
    );
    e.send_turn("second").unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(
        seen[1].1["messages"].as_array().unwrap().len(),
        1,
        "only the new request"
    );
}

#[test]
fn only_https_or_this_mac() {
    for ok in [
        "https://api.anthropic.com/v1",
        OLLAMA_URL,
        "http://127.0.0.1:1234/v1",
        "http://[::1]:8080/v1",
    ] {
        assert!(allowed_url(ok), "{ok}");
    }
    for no in [
        "http://example.com/v1",
        "http://localhost.example.com/v1",
        "http://localhost@example.com/",
        "ftp://localhost/",
    ] {
        assert!(!allowed_url(no), "{no}");
    }
}

/// Files under `dir` whose bytes hold `needle`, links not followed.
fn files_holding(dir: &std::path::Path, needle: &[u8], skip: &[&str], found: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let (path, Ok(kind)) = (e.path(), e.file_type()) else {
            continue;
        };
        if skip.iter().any(|s| e.file_name() == *s) {
            continue;
        }
        if kind.is_dir() {
            files_holding(&path, needle, skip, found);
        } else if kind.is_file()
            && let Ok(bytes) = std::fs::read(&path)
            && bytes.windows(needle.len()).any(|w| w == needle)
        {
            found.push(path.display().to_string());
        }
    }
}

#[test]
#[ignore = "AT-24: needs the login Keychain, so make test-integration runs it"]
fn at24_the_key_is_found_only_in_the_keychain() {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let (account, key) = (
        format!("at24-{}", std::process::id()),
        format!("cw-at24-{nanos:x}"),
    );
    keys::store(&account, &key).unwrap();
    let (url, seen) = server(vec![(
        200,
        json!({"stop_reason": "end_turn", "content": [{"type": "text", "text": "ok"}]}),
    )]);
    let cfg = ApiConfig {
        api: Api::Anthropic,
        base_url: url,
        model: ANTHROPIC_MODEL.into(),
        key: Key::Keychain(account.clone()),
    };
    assert_eq!(status(&cfg), Status::Ready);
    let mut e = ApiEngine::new(cfg.clone(), Recorder::default()).unwrap();
    e.send_turn("hello").unwrap();
    assert_eq!(
        header(&seen.lock().unwrap()[0].0, "x-api-key"),
        Some(key.as_str())
    );

    // Not in any file the core or a temporary file could have written.
    let mut found = Vec::new();
    files_holding(&std::env::temp_dir(), key.as_bytes(), &[], &mut found);
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    files_holding(&repo, key.as_bytes(), &["target", ".git"], &mut found);
    keys::delete(&account).unwrap();
    assert!(found.is_empty(), "the key was in {found:?}");
    assert_eq!(status(&cfg), Status::NotSignedIn);
}

#[test]
fn a_refusal_or_a_cut_off_reply_is_an_error_and_leaves_no_open_tool_call() {
    let (url, seen) = server(vec![
        (
            200,
            json!({"model": "m", "stop_reason": "refusal", "content": [],
                "stop_details": {"type": "refusal", "category": null, "explanation": "not this"}}),
        ),
        (
            200,
            json!({"model": "m", "stop_reason": "max_tokens", "content": [
                {"type": "tool_use", "id": "toolu_1", "name": "act", "input": {}}]}),
        ),
        (
            200,
            json!({"stop_reason": "end_turn", "content": [{"type": "text", "text": "ok"}]}),
        ),
    ]);
    let tools = Recorder::default();
    let mut e = engine(Api::Anthropic, url, tools.clone());
    let why = |r: Result<TurnEnd, EngineError>| match r {
        Err(EngineError::Failed(why)) => why,
        other => panic!("{other:?}"),
    };
    assert_eq!(why(e.send_turn("a")), "m declined the request: not this");
    assert_eq!(why(e.send_turn("b")), format!("m {CUT_OFF}"));
    assert!(tools.0.lock().unwrap().is_empty());
    e.send_turn("c").unwrap();
    let last = &seen.lock().unwrap()[2].1["messages"];
    assert_eq!(last.as_array().unwrap().len(), 1);
}
