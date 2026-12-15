use super::*;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::Mutex;
use std::thread;

/// What the model's server received: headers (lower-cased names, the path under `path`) and the
/// body.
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
            let path = line.split(' ').nth(1).unwrap().to_string();
            headers.push(("path".to_string(), path));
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
            log.lock().unwrap().push((
                headers,
                serde_json::from_slice(&body).unwrap_or(Value::Null),
            ));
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
    fn turn_left(&mut self) -> Result<Duration, String> {
        Ok(Duration::from_secs(60))
    }
}

fn engine<T: Tools>(api: Api, url: String, tools: T) -> ApiEngine<T> {
    let cfg = ApiConfig {
        api,
        base_url: url,
        model: if api == Api::Anthropic {
            ANTHROPIC_MODEL.into()
        } else {
            "local".into()
        },
        key: Key::Plain("test-key".into()),
        think: false,
    };
    ApiEngine::new(cfg, tools).unwrap()
}

/// What `/props` of a llama.cpp server says about its context.
fn llama_cpp(n_ctx: u64) -> Value {
    json!({"default_generation_settings": {"n_ctx": n_ctx}})
}

/// What Ollama's `/api/show` says about a model.
fn shown(context: u64) -> Value {
    json!({"capabilities": ["completion", "tools"], "model_info":
        {"general.architecture": "arch", "arch.context_length": context}})
}

/// An Ollama reply: the tokens it read and wrote, and a tool call or an answer.
fn ollama(read: u64, wrote: u64, call: bool) -> (u16, Value) {
    let mut message = json!({"role": "assistant", "content": "Done.", "thinking": "hm"});
    if call {
        message["tool_calls"] = json!([{"id": "c1", "function":
            {"index": 0, "name": "observe", "arguments": {"app": "Notes"}}}]);
    }
    let reply = json!({"model": "local", "message": message, "done_reason": "stop",
        "prompt_eval_count": read, "eval_count": wrote});
    (200, reply)
}

const OLLAMA: Api = Api::Ollama {
    num_ctx: OLLAMA_CONTEXT,
};

fn why(r: Result<TurnEnd, EngineError>) -> String {
    match r {
        Err(EngineError::Failed(why)) => why,
        other => panic!("{other:?}"),
    }
}

fn header<'a>(h: &'a [(String, String)], name: &str) -> Option<&'a str> {
    h.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

#[test]
fn anthropic_turn_runs_tools_through_the_session_and_returns_the_answer() {
    let (url, seen) = server(vec![
        (
            200,
            json!({"stop_reason": "tool_use", "usage": {"input_tokens": 1000}, "content": [
            {"type": "thinking", "thinking": "", "signature": "sig"},
            {"type": "tool_use", "id": "toolu_1", "name": "observe", "input": {"app": "Notes"}}]}),
        ),
        (
            200,
            json!({"model": "claude-other", "stop_reason": "end_turn",
                "usage": {"input_tokens": 5, "cache_read_input_tokens": 1000, "output_tokens": 7},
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
        input: 1005,
        cache_read: 1000,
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
        (404, json!({})),
        (200, llama_cpp(32_768)),
        (
            200,
            json!({"usage": {"prompt_tokens": 1000}, "choices": [{"finish_reason": "tool_calls", "message": {"role": "assistant",
            "content": null, "tool_calls": [call("c1", r#"{"steps":[]}"#), call("c2", "{not json")]}}]}),
        ),
        (
            200,
            json!({"usage": {"prompt_tokens": 1100}, "choices": [{"finish_reason": "stop", "message": {"role": "assistant",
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

    let seen = &seen.lock().unwrap()[2..];
    assert_eq!(header(&seen[0].0, "authorization"), Some("Bearer test-key"));
    assert_eq!(seen[0].1["messages"][0]["role"], "system");
    assert_eq!(seen[0].1["reasoning_effort"], "none");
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
            json!({"stop_reason": "end_turn", "usage": {"input_tokens": 1000}, "content": [{"type": "text", "text": "ok"}]}),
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
        json!({"stop_reason": "end_turn", "usage": {"input_tokens": 1000}, "content": [{"type": "text", "text": "ok"}]}),
    )]);
    let cfg = ApiConfig {
        api: Api::Anthropic,
        base_url: url,
        model: ANTHROPIC_MODEL.into(),
        key: Key::Keychain(account.clone()),
        think: false,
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
            json!({"stop_reason": "end_turn", "usage": {"input_tokens": 1000}, "content": [{"type": "text", "text": "ok"}]}),
        ),
    ]);
    let tools = Recorder::default();
    let mut e = engine(Api::Anthropic, url, tools.clone());
    assert_eq!(why(e.send_turn("a")), "m declined the request: not this");
    assert_eq!(why(e.send_turn("b")), format!("m {CUT_OFF}"));
    assert!(tools.0.lock().unwrap().is_empty());
    e.send_turn("c").unwrap();
    let last = &seen.lock().unwrap()[2].1["messages"];
    assert_eq!(last.as_array().unwrap().len(), 1);
}

#[test]
fn ollama_gets_the_context_length_on_every_request() {
    let (url, seen) = server(vec![
        (200, shown(262_144)),
        ollama(1000, 20, true),
        ollama(1100, 5, false),
    ]);
    let tools = Recorder::default();
    let mut e = engine(OLLAMA, url, tools.clone());
    assert_eq!(e.send_turn("read Notes").unwrap().answer, "Done.");
    assert_eq!(
        *tools.0.lock().unwrap(),
        [("observe".into(), json!({"app": "Notes"}))]
    );
    assert_eq!((e.usage().input, e.usage().output), (2100, 25));

    let seen = seen.lock().unwrap();
    assert_eq!(header(&seen[0].0, "path"), Some("/v1/show"));
    for (h, body) in &seen[1..] {
        assert_eq!(header(h, "path"), Some("/v1/chat"));
        assert_eq!(body["options"]["num_ctx"], 32_768);
        assert_eq!(body["think"], false, "off unless the person turns it on");
        assert_eq!(
            (&body["truncate"], &body["shift"], &body["stream"]),
            (&json!(false), &json!(false), &json!(false))
        );
    }
    let msgs = &seen[2].1["messages"];
    assert_eq!(msgs[2]["thinking"], "hm", "sent back unchanged");
    assert_eq!(
        msgs[3],
        json!({"role": "tool", "tool_call_id": "c1", "tool_name": "observe",
            "content": r#"{"status":"executed"}"#})
    );
}

#[test]
fn a_local_model_without_a_known_and_large_enough_context_is_refused() {
    let lm_studio = |n: u64| {
        json!({"models": [{"key": "local", "max_context_length": 262_144,
            "loaded_instances": [{"id": "local", "config": {"context_length": n}}]}]})
    };
    let mut cloud = shown(262_144);
    cloud["remote_host"] = json!("https://ollama.com:443");
    let mut no_tools = shown(262_144);
    no_tools["capabilities"] = json!(["completion"]);
    let small = Api::Ollama { num_ctx: 4096 };
    let missing = json!({"error": "model 'local' not found"});
    let (none, llama) = ((404, json!({})), |n| (200, llama_cpp(n)));
    // The answers the server gives, and what the reason must say. Empty: ready.
    for (api, answers, says) in [
        (OLLAMA, vec![(200, shown(262_144))], ""),
        (OLLAMA, vec![(200, shown(8192))], "is 8192 tokens"),
        (small, vec![(200, shown(262_144))], "is 4096 tokens"),
        (OLLAMA, vec![(200, cloud)], "not on this Mac"),
        (OLLAMA, vec![(200, no_tools)], "cannot use tools"),
        (OLLAMA, vec![(404, missing)], "'local' not found"),
        (
            OLLAMA,
            vec![(200, json!({"capabilities": ["tools"]}))],
            "does not say",
        ),
        (Api::OpenAi, vec![(200, lm_studio(32_768))], ""),
        (Api::OpenAi, vec![(200, lm_studio(4096))], "is 4096 tokens"),
        (Api::OpenAi, vec![none.clone(), llama(32_768)], ""),
        (
            Api::OpenAi,
            vec![none.clone(), llama(8192)],
            "is 8192 tokens",
        ),
        (Api::OpenAi, vec![none.clone(), none], "does not say"),
    ] {
        // Asked twice: by the status, and again when a turn starts.
        let (url, seen) = server([answers.clone(), answers.clone()].concat());
        let mut e = engine(api, url, Recorder::default());
        match status(&e.cfg) {
            Status::Ready => assert_eq!(says, ""),
            Status::Failed(w) => assert!(!says.is_empty() && w.contains(says), "{w}"),
            other => panic!("{other:?}"),
        }
        if !says.is_empty() {
            assert!(why(e.send_turn("hi")).contains(says));
            let asked = seen.lock().unwrap().len();
            assert_eq!(asked, 2 * answers.len(), "no request reached the model");
        }
    }
}

#[test]
fn a_shortened_prompt_or_a_full_context_ends_the_turn() {
    let too_long = json!({"error": "request (40000 tokens) exceeds the available context size"});
    let show = || (200, shown(262_144));
    let (url, seen) = server(vec![
        // Far fewer tokens than the text sent.
        show(),
        ollama(29, 2, true),
        // Fewer than the same turn's call before.
        show(),
        ollama(5000, 20, true),
        ollama(4000, 20, true),
        // A turn that works, then one that fills the context, then a new conversation.
        show(),
        ollama(5000, 20, false),
        show(),
        ollama(32_000, 768, true),
        show(),
        ollama(5000, 20, false),
        // The server itself says the prompt is too long.
        show(),
        (400, too_long),
        show(),
        ollama(5000, 20, false),
    ]);
    let tools = Recorder::default();
    let mut e = engine(OLLAMA, url, tools.clone());
    assert!(why(e.send_turn("a")).contains("did not read the whole request"));
    assert!(
        tools.0.lock().unwrap().is_empty(),
        "its tool call never ran"
    );
    assert!(why(e.send_turn("b")).contains("counted 4000 tokens"));
    e.send_turn("c").unwrap();
    assert!(why(e.send_turn("d")).contains("no longer fits"));
    e.send_turn("e").unwrap();
    assert!(why(e.send_turn("f")).contains("no longer fits"));
    e.send_turn("g").unwrap();
    assert_eq!(tools.0.lock().unwrap().len(), 1, "only the first call of b");
    let seen = seen.lock().unwrap();
    for i in [10, 14] {
        let msgs = seen[i].1["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 2, "the system prompt and the new request");
    }
}

#[test]
fn a_local_server_that_might_shorten_the_prompt_is_not_sent_one_that_may_not_fit() {
    let (url, seen) = server(vec![(404, json!({})), (200, llama_cpp(32_768))]);
    let mut e = engine(Api::OpenAi, url, Recorder::default());
    assert!(why(e.send_turn(&"word ".repeat(13_000))).contains("no longer fits"));
    assert_eq!(seen.lock().unwrap().len(), 2, "nothing reached the model");
}

/// A turn that is over after this many calls, or at this time.
struct Limited(usize, std::time::Instant);

impl Tools for Limited {
    fn call(&mut self, _: &str, _: &Value) -> Value {
        self.0 -= 1;
        json!({"status": "executed"})
    }
    fn turn_left(&mut self) -> Result<Duration, String> {
        let left = self.1.saturating_duration_since(std::time::Instant::now());
        match (self.0, left.is_zero()) {
            (0, _) => Err("calls".into()),
            (_, true) => Err("time".into()),
            _ => Ok(left),
        }
    }
}

#[test]
fn at16_a_limit_ends_the_turn_and_the_model_is_not_called_again() {
    use std::time::Instant;
    let in_secs = |n| Instant::now() + Duration::from_secs(n);
    let show = || (200, shown(262_144));
    // A model that would go on for ever: the turn ends right after the last call allowed.
    let on = |n| ollama(n, 20, true);
    let (url, seen) = server(vec![show(), on(1000), on(1100), on(1200), on(1300)]);
    let mut e = engine(OLLAMA, url, Limited(2, in_secs(60)));
    let end = e.send_turn("go on").unwrap();
    assert_eq!((end.answer.as_str(), end.is_error), ("calls", true));
    assert_eq!(end.tools_used.len(), 2);
    assert_eq!(
        seen.lock().unwrap().len(),
        3,
        "one look and two model calls"
    );

    // A model that does not answer: the request is dropped when the time is up.
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", silent.local_addr().unwrap());
    let mut e = engine(Api::Anthropic, url, Limited(9, in_secs(1)));
    let start = Instant::now();
    let end = e.send_turn("hello").unwrap();
    assert_eq!((end.answer.as_str(), end.is_error), ("time", true));
    assert!(start.elapsed() < Duration::from_secs(5));
}
