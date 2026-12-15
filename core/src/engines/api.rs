//! The API-key and local engines (spec: API keys and local models): an Anthropic Messages
//! client, and an OpenAI-compatible client for OpenAI, OpenRouter, Ollama and LM Studio.
//!
//! The core runs the loop: prompt and tools go out, each tool call goes to the same `Tools`
//! the bridge serves (so every step passes the gate), results go back, until the model
//! answers in text. Keys come from the Keychain at each request. HTTPS only, except loopback
//! for a local server; redirects are not followed.

use super::{Engine, EngineError, PROMPT, Status, TurnEnd, keys};
use crate::bridge_server::Tools;
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub const ANTHROPIC_URL: &str = "https://api.anthropic.com/v1";
pub const OPENAI_URL: &str = "https://api.openai.com/v1";
pub const OPENROUTER_URL: &str = "https://openrouter.ai/api/v1";
pub const OLLAMA_URL: &str = "http://localhost:11434/v1";
/// The Anthropic engine's model until the person picks another: speed and cost (D21).
pub const ANTHROPIC_MODEL: &str = "claude-sonnet-5-5";
/// The Messages API version this client is written against: no sampling fields.
const ANTHROPIC_VERSION: &str = "2026-10-21";
// ponytail: a fixed bound on model calls in one turn; the per-turn limits are M11's.
const MAX_ROUNDS: usize = 50;
const TIMEOUT: Duration = Duration::from_secs(120);

static TOOL_SCHEMAS: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../schema/tools.json")).expect("schema/tools.json")
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Api {
    Anthropic,
    OpenAi,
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
    /// Up to and including the version path: `ANTHROPIC_URL`, `OLLAMA_URL` and the like.
    pub base_url: String,
    pub model: String,
    pub key: Key,
}

/// Whether the engine can run: a key saved, or a local server answering.
pub fn status(cfg: &ApiConfig) -> Status {
    if !allowed_url(&cfg.base_url) {
        return Status::Failed("only HTTPS, or a server on this Mac".into());
    }
    match &cfg.key {
        Key::Keychain(account) if keys::read(account).is_none() => Status::NotSignedIn,
        Key::None => match agent().get(format!("{}/models", cfg.base_url)).call() {
            Ok(r) if r.status().is_success() => Status::Ready,
            _ => Status::NotInstalled,
        },
        _ => Status::Ready,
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
}

impl<T: Tools> ApiEngine<T> {
    pub fn new(cfg: ApiConfig, tools: T) -> Result<Self, EngineError> {
        if !allowed_url(&cfg.base_url) {
            return Err(EngineError::Failed(
                "only HTTPS, or a server on this Mac".into(),
            ));
        }
        Ok(ApiEngine {
            cfg,
            tools,
            history: Vec::new(),
            agent: agent(),
            stop: Arc::new(AtomicBool::new(false)),
            usage: Usage::default(),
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
        for _ in 0..MAX_ROUNDS {
            if self.stop.load(Ordering::SeqCst) {
                end.answer = "Stopped.".into();
                end.is_error = true;
                return Ok(());
            }
            let reply = self.post()?;
            self.count(&reply["usage"]);
            end.model = reply["model"].as_str().unwrap_or(&self.cfg.model).into();
            let (text, calls, cut) = match self.cfg.api {
                Api::Anthropic => read_anthropic(&reply),
                Api::OpenAi => read_openai(&reply),
            };
            if let Some(why) = cut {
                return Err(EngineError::Failed(format!("{} {why}", end.model)));
            }
            self.history.push(match self.cfg.api {
                // Sent back unchanged: thinking blocks must round-trip as they came.
                Api::Anthropic => json!({"role": "assistant", "content": reply["content"]}),
                Api::OpenAi => reply["choices"][0]["message"].clone(),
            });
            if calls.is_empty() {
                end.answer = text;
                return Ok(());
            }
            let mut results = Vec::new();
            for (id, name, args) in calls {
                end.tools_used.push(name.clone());
                let result = match args {
                    Some(args) => self.tools.call(&name, &args),
                    None => json!({"status": "invalid", "error": "arguments are not JSON"}),
                };
                results.push((id, result.to_string()));
            }
            match self.cfg.api {
                // All results in one user message.
                Api::Anthropic => self.history.push(json!({"role": "user", "content":
                    results.iter().map(|(id, r)| json!({"type": "tool_result",
                        "tool_use_id": id, "content": r})).collect::<Vec<_>>()})),
                Api::OpenAi => self.history.extend(
                    results
                        .iter()
                        .map(|(id, r)| json!({"role": "tool", "tool_call_id": id, "content": r})),
                ),
            }
        }
        Err(EngineError::Failed("the model did not finish".into()))
    }

    fn count(&mut self, u: &Value) {
        let n = |v: &Value| v.as_u64().unwrap_or(0);
        let used = &mut self.usage;
        match self.cfg.api {
            Api::Anthropic => {
                used.input += n(&u["input_tokens"]);
                used.cache_write += n(&u["cache_creation_input_tokens"]);
                used.cache_read += n(&u["cache_read_input_tokens"]);
                used.output += n(&u["output_tokens"]);
            }
            // Here the prompt count includes what came from the cache.
            Api::OpenAi => {
                let cached = n(&u["prompt_tokens_details"]["cached_tokens"]);
                used.input += n(&u["prompt_tokens"]).saturating_sub(cached);
                used.cache_read += cached;
                used.output += n(&u["completion_tokens"]);
            }
        }
    }

    /// One model call. The key is read now and dropped with the request.
    fn post(&self) -> Result<Value, EngineError> {
        let key = match &self.cfg.key {
            Key::None => None,
            Key::Keychain(account) => Some(keys::read(account).ok_or_else(|| {
                EngineError::Failed("no API key is saved for this engine".into())
            })?),
            #[cfg(test)]
            Key::Plain(k) => Some(k.clone()),
        };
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
            Api::OpenAi => {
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
                let body = json!({"model": self.cfg.model, "messages": messages,
                    "tools": tools});
                ("chat/completions", body)
            }
        };
        let mut req = self
            .agent
            .post(format!("{}/{path}", self.cfg.base_url))
            .header("content-type", "application/json");
        req = match (self.cfg.api, key) {
            (Api::Anthropic, Some(k)) => req.header("x-api-key", k),
            (Api::OpenAi, Some(k)) => req.header("authorization", format!("Bearer {k}")),
            (_, None) => req,
        };
        if self.cfg.api == Api::Anthropic {
            req = req.header("anthropic-version", ANTHROPIC_VERSION);
        }
        let failed =
            |e: ureq::Error| EngineError::Failed(format!("could not reach the model: {e}"));
        let mut res = req.send(body.to_string()).map_err(failed)?;
        let code = res.status();
        let text = res.body_mut().read_to_string().map_err(failed)?;
        let reply: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if !code.is_success() {
            // Limits are the person's: shown as they arrive, never retried.
            let why = reply["error"]["message"].as_str().unwrap_or("no message");
            return Err(EngineError::Failed(format!(
                "the model's server answered {}: {why}",
                code.as_u16()
            )));
        }
        Ok(reply)
    }
}

impl<T: Tools> Engine for ApiEngine<T> {
    fn send_turn(&mut self, text: &str) -> Result<TurnEnd, EngineError> {
        self.stop.store(false, Ordering::SeqCst);
        let start = self.history.len();
        self.history.push(match self.cfg.api {
            Api::Anthropic => json!({"role": "user", "content": [{"type": "text", "text": text}]}),
            Api::OpenAi => json!({"role": "user", "content": text}),
        });
        let mut end = TurnEnd::default();
        match self.turn(&mut end) {
            Ok(()) => Ok(end),
            Err(e) => {
                // A turn that failed half-way leaves no unanswered tool call behind.
                self.history.truncate(start);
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

fn read_openai(reply: &Value) -> Reply {
    let message = &reply["choices"][0]["message"];
    let calls = message["tool_calls"].as_array().into_iter().flatten();
    let calls = calls
        .map(|c| {
            let args = c["function"]["arguments"].as_str().unwrap_or("");
            (
                c["id"].as_str().unwrap_or("").to_string(),
                c["function"]["name"].as_str().unwrap_or("").to_string(),
                serde_json::from_str(args).ok(),
            )
        })
        .collect();
    let text = message["content"].as_str().unwrap_or("").to_string();
    let cut = match reply["choices"][0]["finish_reason"].as_str() {
        Some("content_filter") => Some("declined the request".into()),
        Some("length") => Some(CUT_OFF.into()),
        _ if message.is_null() => Some("sent no answer".into()),
        _ => None,
    };
    (text, calls, cut)
}

/// HTTPS anywhere; plain HTTP only to this Mac.
fn allowed_url(url: &str) -> bool {
    if url.starts_with("https://") {
        return true;
    }
    let Some(rest) = url.strip_prefix("http://") else {
        return false;
    };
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
        .timeout_global(Some(TIMEOUT))
        .build()
        .new_agent()
}

#[cfg(test)]
mod tests;
