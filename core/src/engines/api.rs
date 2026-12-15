//! The API-key and local engines (spec: API keys and local models): an Anthropic Messages
//! client, an OpenAI-compatible client for OpenAI, OpenRouter and LM Studio, and Ollama's own
//! API, the only one that lets a request set the context length.
//!
//! The core runs the loop: prompt and tools go out, each tool call goes to the same `Tools`
//! the bridge serves (so every step passes the gate), results go back, until the model
//! answers in text. Keys come from the Keychain at each request. HTTPS only, except loopback
//! for a local server; redirects are not followed.
//!
//! No request is ever shortened to fit: a local model whose context is unknown or too small is
//! refused, and a reply that did not read the whole request ends the turn as an error.

use super::{Engine, EngineError, PROMPT, Status, TurnEnd, keys};
use crate::bridge_server::Tools;
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

pub const ANTHROPIC_URL: &str = "https://api.anthropic.com/v1";
pub const OPENAI_URL: &str = "https://api.openai.com/v1";
pub const OPENROUTER_URL: &str = "https://openrouter.ai/api/v1";
pub const LM_STUDIO_URL: &str = "http://localhost:1234/v1";
pub const OLLAMA_URL: &str = "http://localhost:11434/api";
/// The Anthropic engine's model until the person picks another: speed and cost (D21).
pub const ANTHROPIC_MODEL: &str = "claude-sonnet-5-5";
/// The Messages API version this client is written against: no sampling fields.
const ANTHROPIC_VERSION: &str = "2026-10-21";
/// How long a server on this Mac may take to say what it is running.
const ASK_TIMEOUT: Duration = Duration::from_secs(5);
/// How often a waiting request looks at whether the turn is over.
const POLL: Duration = Duration::from_millis(200);
/// The context asked of Ollama until the person sets another.
pub const OLLAMA_CONTEXT: u32 = 32_768;
/// The smallest context a local model may run with: the longest AT-03 task held 22,400 tokens.
const MIN_CONTEXT: u64 = 24_576;

static TOOL_SCHEMAS: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../schema/tools.json")).expect("schema/tools.json")
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Api {
    Anthropic,
    OpenAi,
    /// Ollama's own `/api/chat`, with the context length sent on every request.
    Ollama {
        num_ctx: u32,
    },
}

/// Where a request's key comes from.
#[derive(Debug, Clone)]
pub enum Key {
    /// A local server that needs none, such as Ollama.
    None,
    /// The Keychain account it is saved under (`keys`).
    Keychain(String),
    /// Tests only: never a shipped path.
    #[cfg(test)]
    Plain(String),
}

#[derive(Debug, Clone)]
pub struct ApiConfig {
    pub api: Api,
    /// All but the last part of the path: `ANTHROPIC_URL`, `OLLAMA_URL` and the like.
    pub base_url: String,
    pub model: String,
    pub key: Key,
    /// Whether a model on this Mac thinks before it answers. Off unless the person turns it
    /// on: thinking used up most of a turn's time (D21). Hosted models are not affected.
    pub think: bool,
}

/// Whether the engine can run: a key saved, and a local model with room for a turn.
pub fn status(cfg: &ApiConfig) -> Status {
    if !allowed_url(&cfg.base_url) {
        return Status::Failed("only HTTPS, or a server on this Mac".into());
    }
    if matches!(&cfg.key, Key::Keychain(account) if keys::read(account).is_none()) {
        return Status::NotSignedIn;
    }
    context(cfg).err().unwrap_or(Status::Ready)
}

/// The context a local model runs with, or why it may not run. None for a hosted model: its
/// server refuses a request that is too long.
fn context(cfg: &ApiConfig) -> Result<Option<u64>, Status> {
    let fail = |why: String| Err(Status::Failed(format!("{}: {why}", cfg.model)));
    let agent = agent();
    let ask = |url: String, body| {
        request(&agent, cfg, &url, body, ASK_TIMEOUT).map_err(|e| match e {
            Unsent::NoKey => Status::NotSignedIn,
            Unsent::Http(_) => Status::NotInstalled,
        })
    };
    let size = match cfg.api {
        Api::Ollama { num_ctx } => {
            let url = format!("{}/show", cfg.base_url);
            let (code, m) = ask(url, Some(json!({"model": cfg.model})))?;
            if code != 200 {
                return fail(format!("Ollama answered {code}: {}", reason(&m)));
            }
            if m["remote_host"].is_string() || m["remote_model"].is_string() {
                return fail("it runs on Ollama's servers, not on this Mac".into());
            }
            let tools = m["capabilities"].as_array().into_iter().flatten();
            if !tools.into_iter().any(|c| c == "tools") {
                return fail("it cannot use tools".into());
            }
            // Ollama quietly lowers a larger request to the model's own limit.
            let arch = m["model_info"]["general.architecture"].as_str();
            let key = format!("{}.context_length", arch.unwrap_or(""));
            m["model_info"][key].as_u64().map(|n| n.min(num_ctx.into()))
        }
        Api::OpenAi if is_local(&cfg.base_url) => {
            let root = cfg.base_url.trim_end_matches('/').trim_end_matches("/v1");
            // LM Studio names the context each loaded copy has; llama.cpp the one it runs with.
            let (_, lm) = ask(format!("{root}/api/v1/models"), None)?;
            let models = lm["models"].as_array().into_iter().flatten();
            let copies = models.flat_map(|m| {
                let all = m["loaded_instances"].as_array().into_iter().flatten();
                all.filter(|i| m["key"] == *cfg.model || i["id"] == *cfg.model)
            });
            match copies
                .map(|i| i["config"]["context_length"].as_u64().unwrap_or(0))
                .min()
            {
                Some(n) => Some(n),
                None => {
                    ask(format!("{root}/props"), None)?.1["default_generation_settings"]["n_ctx"]
                        .as_u64()
                }
            }
        }
        _ => return Ok(None),
    };
    match size {
        Some(n) if n >= MIN_CONTEXT => Ok(Some(n)),
        Some(n) => fail(format!(
            "its context is {n} tokens, and ClickWing needs {MIN_CONTEXT} or more"
        )),
        None => fail(format!(
            "its server does not say how much context it has; ClickWing needs {MIN_CONTEXT} \
             tokens or more. Load the model with that much first"
        )),
    }
}

/// Tokens used, as the replies report them.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Usage {
    /// Input outside the cache.
    pub input: u64,
    pub cache_write: u64,
    pub cache_read: u64,
    pub output: u64,
}

pub struct ApiEngine<T: Tools> {
    cfg: ApiConfig,
    tools: T,
    /// The conversation so far, in the API's own shape. Kept in memory only, for the session.
    history: Vec<Value>,
    agent: ureq::Agent,
    stop: Arc<AtomicBool>,
    usage: Usage,
    /// A local model's context, read again at the start of each turn.
    context: Option<u64>,
    /// How much of `history` the last reply covers, and the tokens it came to.
    read: (usize, u64),
}

impl<T: Tools> ApiEngine<T> {
    pub fn new(cfg: ApiConfig, tools: T) -> Result<Self, EngineError> {
        if !allowed_url(&cfg.base_url) {
            return Err(EngineError::Failed(
                "only HTTPS, or a server on this Mac".into(),
            ));
        }
        Ok(ApiEngine {
            agent: agent(),
            cfg,
            tools,
            history: Vec::new(),
            stop: Arc::new(AtomicBool::new(false)),
            usage: Usage::default(),
            context: None,
            read: (0, 0),
        })
    }

    /// Set from another thread to stop the turn before its next model call. The caller sets
    /// the session's abort flag first, so tool calls already sent are refused.
    pub fn stop_flag(&self) -> Arc<AtomicBool> {
        self.stop.clone()
    }

    /// Tokens used since the engine was made, failed turns included.
    pub fn usage(&self) -> Usage {
        self.usage
    }

    fn turn(&mut self, end: &mut TurnEnd) -> Result<(), EngineError> {
        self.context = context(&self.cfg).map_err(|s| match s {
            Status::Failed(why) => EngineError::Failed(why),
            Status::NotSignedIn => EngineError::Failed(NO_KEY.into()),
            _ => EngineError::Failed("the model's server is not running".into()),
        })?;
        let mut last_prompt = 0;
        loop {
            if self.stop.load(Ordering::SeqCst) {
                return over(end, "Stopped.".into());
            }
            let left = match self.tools.turn_left() {
                Ok(left) => left,
                Err(why) => return over(end, why),
            };
            if self.may_not_fit() {
                return Err(self.full());
            }
            let reply = match self.post(left) {
                Ok(reply) => reply,
                Err(e) => {
                    return match self.tools.turn_left() {
                        Ok(_) => Err(e),
                        Err(why) => over(end, why),
                    };
                }
            };
            let (prompt, output) = self.count(&reply);
            if self.context.is_some_and(|c| prompt + output >= c) {
                return Err(self.full());
            }
            end.model = reply["model"].as_str().unwrap_or(&self.cfg.model).into();
            let choice = &reply["choices"][0];
            let (text, calls, cut) = match self.cfg.api {
                Api::Anthropic => read_anthropic(&reply),
                Api::OpenAi => read_openai(&choice["message"], &choice["finish_reason"]),
                Api::Ollama { .. } => read_openai(&reply["message"], &reply["done_reason"]),
            };
            if let Some(why) = cut {
                return Err(EngineError::Failed(format!("{} {why}", end.model)));
            }
            // Within a turn the prompt only grows, and no text averages 8 characters a token.
            // ponytail: misses a cut that leaves more than both floors; Ollama and llama.cpp
            // refuse a long prompt themselves, and `may_not_fit` covers other local servers.
            let chars = |s: &str| s.chars().count();
            let sent = chars(PROMPT) + self.history.iter().map(|m| size(m, chars)).sum::<usize>();
            if prompt < last_prompt.max(sent as u64 / 8) {
                return Err(EngineError::Failed(format!(
                    "{} did not read the whole request: its server counted {prompt} tokens",
                    end.model
                )));
            }
            last_prompt = prompt;
            self.history.push(match self.cfg.api {
                // Sent back unchanged: thinking must round-trip as it came.
                Api::Anthropic => json!({"role": "assistant", "content": reply["content"]}),
                Api::OpenAi => choice["message"].clone(),
                Api::Ollama { .. } => reply["message"].clone(),
            });
            self.read = (self.history.len(), prompt + output);
            if calls.is_empty() {
                end.answer = text;
                return Ok(());
            }
            let mut results = Vec::new();
            for (id, name, args) in calls {
                end.tools_used.push(name.clone());
                let result = match args {
                    Some(args) => self.tools.call(&name, &args),
                    None => {
                        json!({"status": "invalid", "error": "the arguments are not valid JSON"})
                    }
                };
                results.push((id, name, result.to_string()));
            }
            match self.cfg.api {
                // All results in one user message.
                Api::Anthropic => self.history.push(json!({"role": "user", "content":
                    results.iter().map(|(id, _, r)| json!({"type": "tool_result",
                        "tool_use_id": id, "content": r})).collect::<Vec<_>>()})),
                Api::OpenAi => self.history.extend(
                    results.iter().map(
                        |(id, _, r)| json!({"role": "tool", "tool_call_id": id, "content": r}),
                    ),
                ),
                Api::Ollama { .. } => self.history.extend(results.iter().map(|(id, name, r)| {
                    json!({"role": "tool", "tool_call_id": id, "tool_name": name, "content": r})
                })),
            }
        }
    }

    /// Whether a local server other than Ollama could have to shorten the next request. Some do
    /// it without a word, so this errs towards no: 2 bytes a token for what it has not counted.
    fn may_not_fit(&self) -> bool {
        let (Some(context), Api::OpenAi) = (self.context, self.cfg.api) else {
            return false;
        };
        let (from, known) = self.read;
        let mut new: usize = self.history[from..].iter().map(|m| size(m, str::len)).sum();
        if from == 0 {
            new += PROMPT.len() + TOOL_SCHEMAS.to_string().len();
        }
        known + new as u64 / 2 >= context
    }

    /// The conversation filled the model's context. It ends here, and the person is told so:
    /// kept, it would fail every later turn; shortened, the model would miss part of it.
    fn full(&mut self) -> EngineError {
        self.history.clear();
        EngineError::Failed(format!(
            "this conversation no longer fits in {}'s context of {} tokens, so it has ended. \
             The next request starts a new one",
            self.cfg.model,
            self.context.unwrap_or(0)
        ))
    }

    /// Adds up a reply's tokens and returns its own: the whole prompt, cached part included,
    /// and the output.
    fn count(&mut self, reply: &Value) -> (u64, u64) {
        let (n, u) = (|v: &Value| v.as_u64().unwrap_or(0), &reply["usage"]);
        let (write, read, prompt, output) = match self.cfg.api {
            Api::Anthropic => {
                let write = n(&u["cache_creation_input_tokens"]);
                let read = n(&u["cache_read_input_tokens"]);
                let prompt = n(&u["input_tokens"]) + write + read;
                (write, read, prompt, n(&u["output_tokens"]))
            }
            Api::OpenAi => (
                0,
                n(&u["prompt_tokens_details"]["cached_tokens"]),
                n(&u["prompt_tokens"]),
                n(&u["completion_tokens"]),
            ),
            Api::Ollama { .. } => (
                0,
                n(&reply["prompt_eval_cached_count"]),
                n(&reply["prompt_eval_count"]),
                n(&reply["eval_count"]),
            ),
        };
        self.usage.input += prompt.saturating_sub(write + read);
        self.usage.cache_write += write;
        self.usage.cache_read += read;
        self.usage.output += output;
        (prompt, output)
    }

    /// One model call, given only the time the turn has left.
    fn post(&mut self, left: Duration) -> Result<Value, EngineError> {
        let tools = TOOL_SCHEMAS.as_array().expect("a list of tools");
        let (path, body) = match self.cfg.api {
            Api::Anthropic => {
                let tools: Vec<Value> = tools
                    .iter()
                    .map(|t| {
                        json!({"name": t["name"],
                    "description": t["description"], "input_schema": t["inputSchema"]})
                    })
                    .collect();
                let body = json!({
                    "model": self.cfg.model,
                    "max_tokens": 16000,
                    "system": PROMPT,
                    "tools": tools,
                    "messages": self.history,
                    "output_config": {"effort": "low"},
                    "cache_control": {"type": "ephemeral"},
                });
                ("messages", body)
            }
            Api::OpenAi | Api::Ollama { .. } => {
                let tools: Vec<Value> = tools
                    .iter()
                    .map(|t| {
                        json!({"type": "function",
                    "function": {"name": t["name"], "description": t["description"],
                    "parameters": t["inputSchema"]}})
                    })
                    .collect();
                let mut messages = vec![json!({"role": "system", "content": PROMPT})];
                messages.extend(self.history.iter().cloned());
                let mut body = json!({"model": self.cfg.model, "messages": messages,
                    "tools": tools});
                if let Api::Ollama { num_ctx } = self.cfg.api {
                    body["stream"] = json!(false);
                    body["options"] = json!({"num_ctx": num_ctx});
                    body["think"] = json!(self.cfg.think);
                    // Left out, Ollama drops the oldest messages and answers as if all was well.
                    body["truncate"] = json!(false);
                    body["shift"] = json!(false);
                    ("chat", body)
                } else {
                    if self.cfg.base_url == OPENROUTER_URL {
                        // On by default for small contexts: it cuts the middle of the prompt.
                        body["plugins"] = json!([{"id": "context-compression", "enabled": false}]);
                    }
                    if is_local(&self.cfg.base_url) && !self.cfg.think {
                        body["reasoning_effort"] = json!("none");
                    }
                    ("chat/completions", body)
                }
            }
        };
        let url = format!("{}/{path}", self.cfg.base_url);
        // On a thread of its own, so that Stop does not wait for the model.
        // ponytail: a stopped request is left to end by itself, at the turn's limit at the latest.
        let (tx, answer) = mpsc::channel();
        let (agent, cfg) = (self.agent.clone(), self.cfg.clone());
        thread::spawn(move || tx.send(request(&agent, &cfg, &url, Some(body), left)));
        let answer = loop {
            match answer.recv_timeout(POLL) {
                Ok(answer) => break answer,
                Err(RecvTimeoutError::Timeout) => self.tools.turn_left(),
                Err(_) => Err("the request ended without an answer".into()),
            }
            .map_err(EngineError::Failed)?;
        };
        let (code, reply) = answer.map_err(|e| {
            EngineError::Failed(match e {
                Unsent::NoKey => NO_KEY.into(),
                Unsent::Http(e) => format!("could not reach the model: {e}"),
            })
        })?;
        match (code, reason(&reply)) {
            (200..=299, _) => Ok(reply),
            (400, why) if self.context.is_some() && why.contains("context") => Err(self.full()),
            // Limits are the person's: shown as they arrive, never retried.
            (_, why) => Err(EngineError::Failed(format!(
                "the model's server answered {code}: {why}"
            ))),
        }
    }
}

/// A limit ended the turn: the person is told which, and the conversation stays.
fn over(end: &mut TurnEnd, why: String) -> Result<(), EngineError> {
    (end.answer, end.is_error) = (why, true);
    Ok(())
}

const NO_KEY: &str = "no API key is saved for this engine";

/// Why a request got no answer at all.
enum Unsent {
    NoKey,
    Http(ureq::Error),
}

/// One request, a POST when it has a body. The key is read now and dropped with the request.
fn request(
    agent: &ureq::Agent,
    cfg: &ApiConfig,
    url: &str,
    body: Option<Value>,
    timeout: Duration,
) -> Result<(u16, Value), Unsent> {
    let key = match &cfg.key {
        Key::None => None,
        Key::Keychain(account) => Some(keys::read(account).ok_or(Unsent::NoKey)?),
        #[cfg(test)]
        Key::Plain(k) => Some(k.clone()),
    };
    let mut req = ureq::http::Request::builder()
        .method(if body.is_some() { "POST" } else { "GET" })
        .uri(url)
        .header("content-type", "application/json");
    if cfg.api == Api::Anthropic {
        req = req.header("anthropic-version", ANTHROPIC_VERSION);
    }
    req = match (cfg.api, key) {
        (Api::Anthropic, Some(k)) => req.header("x-api-key", k),
        (_, Some(k)) => req.header("authorization", format!("Bearer {k}")),
        (_, None) => req,
    };
    let body = body.map_or(String::new(), |b| b.to_string());
    let req = req.body(body).map_err(|e| Unsent::Http(e.into()))?;
    let req = agent.configure_request(req);
    let req = req.timeout_global(Some(timeout)).build();
    let mut res = agent.run(req).map_err(Unsent::Http)?;
    let text = res.body_mut().read_to_string().map_err(Unsent::Http)?;
    let reply = serde_json::from_str(&text).unwrap_or(Value::Null);
    Ok((res.status().as_u16(), reply))
}

/// The server's own words for an error: Ollama sends text, the others an object.
fn reason(reply: &Value) -> &str {
    let e = &reply["error"];
    e.as_str().or(e["message"].as_str()).unwrap_or("no message")
}

/// The text a message carries to the model, by `f`. Thinking and tool calls are left out.
fn size(v: &Value, f: fn(&str) -> usize) -> usize {
    match v {
        Value::String(s) => f(s),
        Value::Array(a) => a.iter().map(|v| size(v, f)).sum(),
        Value::Object(_) => size(&v["content"], f) + size(&v["text"], f),
        _ => 0,
    }
}

impl<T: Tools> Engine for ApiEngine<T> {
    fn send_turn(&mut self, text: &str) -> Result<TurnEnd, EngineError> {
        self.stop.store(false, Ordering::SeqCst);
        let (start, read) = (self.history.len(), self.read);
        self.history.push(match self.cfg.api {
            Api::Anthropic => json!({"role": "user", "content": [{"type": "text", "text": text}]}),
            _ => json!({"role": "user", "content": text}),
        });
        let mut end = TurnEnd::default();
        match self.turn(&mut end) {
            Ok(()) => Ok(end),
            Err(e) => {
                // A turn that failed half-way leaves no unanswered tool call behind.
                self.history.truncate(start);
                self.read = if self.history.is_empty() {
                    (0, 0)
                } else {
                    read
                };
                Err(e)
            }
        }
    }

    // ponytail: no harness to end; the history stays for the session, without compaction.
    fn stop(&mut self) {}
}

/// Text, tool calls (id, name, arguments), and why the reply is no answer: the model declined,
/// or was cut off, perhaps inside a tool call.
type Reply = (String, Vec<(String, String, Option<Value>)>, Option<String>);

const CUT_OFF: &str = "was cut off before it finished";

fn read_anthropic(reply: &Value) -> Reply {
    let blocks = reply["content"].as_array().into_iter().flatten();
    let (mut text, mut calls) = (String::new(), Vec::new());
    for b in blocks {
        match b["type"].as_str() {
            Some("text") => text.push_str(b["text"].as_str().unwrap_or("")),
            Some("tool_use") => calls.push((
                b["id"].as_str().unwrap_or("").to_string(),
                b["name"].as_str().unwrap_or("").to_string(),
                Some(b["input"].clone()),
            )),
            _ => {}
        }
    }
    let cut = match reply["stop_reason"].as_str() {
        Some("end_turn" | "tool_use" | "stop_sequence") => None,
        // The explanation is for the person; its wording is not stable enough to act on.
        Some("refusal") => Some(format!(
            "declined the request: {}",
            reply["stop_details"]["explanation"]
                .as_str()
                .unwrap_or("no reason given")
        )),
        _ => Some(CUT_OFF.into()),
    };
    (text, calls, cut)
}

fn read_openai(message: &Value, finish: &Value) -> Reply {
    let calls = message["tool_calls"].as_array().into_iter().flatten();
    let calls = calls
        .map(|c| {
            let args = match &c["function"]["arguments"] {
                Value::String(s) => serde_json::from_str(s).ok(),
                // Ollama sends them parsed.
                v => v.is_object().then(|| v.clone()),
            };
            (
                c["id"].as_str().unwrap_or("").to_string(),
                c["function"]["name"].as_str().unwrap_or("").to_string(),
                args,
            )
        })
        .collect();
    let text = message["content"].as_str().unwrap_or("").to_string();
    let cut = match finish.as_str() {
        Some("content_filter") => Some("declined the request".into()),
        Some("length") => Some(CUT_OFF.into()),
        _ if message.is_null() => Some("sent no answer".into()),
        _ => None,
    };
    (text, calls, cut)
}

/// HTTPS anywhere; plain HTTP only to this Mac.
pub(crate) fn allowed_url(url: &str) -> bool {
    url.starts_with("https://") || (url.starts_with("http://") && is_local(url))
}

pub(crate) fn is_local(url: &str) -> bool {
    let rest = url.split_once("://").map_or("", |(_, rest)| rest);
    let host = rest.split('/').next().unwrap_or("");
    let host = match host.rsplit_once(':') {
        Some((h, port)) if port.bytes().all(|b| b.is_ascii_digit()) => h,
        _ => host,
    };
    matches!(host, "localhost" | "127.0.0.1" | "[::1]")
}

/// macOS's own TLS and trust store, no redirects, and error statuses read as answers. Other
/// platforms (CI's Linux) get no TLS at all: only loopback works there.
fn agent() -> ureq::Agent {
    let config = ureq::Agent::config_builder();
    #[cfg(target_os = "macos")]
    let config = {
        use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
        config.tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
    };
    config
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .new_agent()
}

#[cfg(test)]
mod tests;
