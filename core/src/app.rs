//! What the Mac app calls: the person's settings, the engines, and one turn at a time. The
//! app gives a `Shell`; everything that decides or acts stays in the session.

use crate::bridge_server::{BridgeServer, PeerCheck, TOKEN, new_token};
use crate::engines::api::{self, Api, ApiConfig, ApiEngine, Key};
use crate::engines::claude_code::{self, ClaudeCode, Config};
use crate::engines::{Engine, EngineError, Status, TurnEnd, keys};
use crate::hands::{Hands, Input};
use crate::log::{self, ActionLog};
use crate::policy::{self, SELF_BUNDLE_ID};
use crate::session::{Session, Shell};
use crate::settings::{self, AppSettings, EngineId, Loaded, Mode};
use crate::tools::SessionTools;
use serde_json::json;
use std::fs::{self, DirBuilder};
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::thread;
use std::time::{Duration, Instant};

/// The Keychain account of the key that signs the settings file.
const SETTINGS_KEY: &str = "settings-hmac";
/// An engine with no turn for this long is shut down, and started again on next use.
const IDLE: Duration = Duration::from_secs(600);

pub struct Paths {
    /// Application Support: the settings file and `run/`, the private working folder.
    pub support: PathBuf,
    pub logs: PathBuf,
    /// The bundle's helper folder: the driver and the bridge.
    pub helpers: PathBuf,
}

pub struct App<S: Shell + Clone + Send + 'static> {
    paths: Paths,
    /// The team that signed the app. A release build serves only a bridge signed by it.
    team: String,
    shell: S,
    settings: Mutex<AppSettings>,
    refused: bool,
    live: Mutex<Option<Live<S>>>,
    stop: Arc<AtomicBool>,
    hands: Arc<Hands>,
    /// The apps allowed with "This session": until ClickWing quits, whatever engine runs.
    granted: Arc<Mutex<Vec<(String, String)>>>,
    /// The running turn's log, for what the app itself reports: the session is busy meanwhile.
    log: Mutex<ActionLog>,
}

/// The engine in use and its session: one conversation, kept until the engine changes or rests.
struct Live<S: Shell> {
    session: Arc<Mutex<Session<S>>>,
    engine: Box<dyn Engine + Send>,
    choice: Choice,
    last_turn: Instant,
    /// Serves Claude Code's bridge while it is here.
    _server: Option<BridgeServer>,
}

/// The settings an engine is made from. When one changes, so does the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Choice {
    engine: EngineId,
    model: String,
    url: String,
    think: bool,
    num_ctx: u32,
}

impl<S: Shell + Clone + Send + 'static> App<S> {
    /// Loads the settings and removes whatever an earlier run left in the working folder.
    pub fn new(paths: Paths, team: String, shell: S) -> io::Result<Self> {
        for dir in [&paths.support, &paths.logs] {
            DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
        }
        match fs::remove_dir_all(paths.support.join("run")) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let key = settings_key();
        let file = paths.support.join("settings.json");
        let (settings, refused) = match settings::load(&file, key.as_deref().map(str::as_bytes))? {
            Loaded::Good(s) => (s, false),
            Loaded::Refused => (AppSettings::default(), true),
        };
        Ok(App {
            paths,
            team,
            shell,
            settings: Mutex::new(settings),
            refused,
            live: Mutex::new(None),
            stop: Arc::default(),
            hands: Arc::default(),
            granted: Arc::default(),
            log: Mutex::default(),
        })
    }

    /// Whether the settings file had been changed outside ClickWing, so the defaults are in
    /// force. The person is told (AT-18).
    pub fn settings_refused(&self) -> bool {
        self.refused
    }

    pub fn settings(&self) -> AppSettings {
        lock(&self.settings).clone()
    }

    /// Signs and saves the settings. They count from the next request on.
    pub fn save_settings(&self, new: AppSettings) -> Result<(), String> {
        if !new.compatible_url.is_empty() && !api::allowed_url(&new.compatible_url) {
            return Err("The server address must start with https://, or be on this Mac.".into());
        }
        let mut now = lock(&self.settings);
        let key = match settings_key() {
            Some(key) => key,
            None => {
                let key = new_token().map_err(|e| e.to_string())?;
                keys::store(SETTINGS_KEY, &key)?;
                key
            }
        };
        let file = self.paths.support.join("settings.json");
        settings::save(&file, key.as_bytes(), &new).map_err(|e| e.to_string())?;
        *now = new;
        Ok(())
    }

    /// Whether an engine can run now. Starts `claude` or asks a local server, so it is slow.
    pub fn engine_status(&self, engine: EngineId) -> Status {
        let mut settings = self.settings();
        settings.engine = engine;
        status(&choice(&settings))
    }

    pub fn has_key(&self, engine: EngineId) -> bool {
        keys::read(engine.name()).is_some()
    }

    /// Saves the engine's API key in the Keychain; an empty one removes it.
    pub fn store_key(&self, engine: EngineId, key: &str) -> Result<(), String> {
        match key.trim() {
            "" => keys::delete(engine.name()),
            key => keys::store(engine.name(), key),
        }
    }

    pub fn clear_logs(&self) -> io::Result<()> {
        log::clear(&self.paths.logs)
    }

    /// Carries out one request, and returns when the turn is over. Call it from a thread of its
    /// own: the shell's answers may need the main one.
    pub fn run_turn(&self, text: &str) -> Result<TurnEnd, String> {
        let Some(mut live) = self.try_live() else {
            return Err("ClickWing is still working on the last request.".into());
        };
        self.stop.store(false, Ordering::SeqCst);
        let settings = self.settings();
        let choice = choice(&settings);
        if on_this_mac(&settings) && !settings.local_models {
            return Err("Local models are off. Turn them on in Settings, under Engine.".into());
        }
        if live.as_ref().is_none_or(|l| l.choice != choice) {
            // The old one first: both would use the same folder.
            *live = None;
            *live = Some(self.start(choice)?);
        }
        let l = live.as_mut().expect("started above");
        {
            let mut s = lock(&l.session);
            s.settings = rules(&settings);
            s.settings.allowed.extend(lock(&self.granted).clone());
            s.dry_run = settings.mode == Mode::DryRun;
            s.begin_turn();
            *lock(&self.log) = s.log.clone();
        }
        let end = l.engine.send_turn(text);
        lock(&l.session).end_turn();
        l.last_turn = Instant::now();
        end.map_err(|e| match e {
            EngineError::Failed(why) => why,
            EngineError::Conformance(why) => format!("This engine is off: {why}"),
        })
    }

    /// One line for an answer to a trusted panel, or an attempt at one: which panel and button,
    /// `hardware`, `process` (with its process and bundle IDs), `accessibility`, `timer` or
    /// `stop`, and whether it was `answered`, `refused` or `too_soon`. Never what it showed.
    pub fn log_answer(
        &self,
        panel: &str,
        button: &str,
        source: &str,
        pid: Option<i32>,
        bundle_id: Option<&str>,
        outcome: &str,
    ) {
        lock(&self.log).write(json!({ "event": "panel_answer", "panel": panel, "button": button,
            "source": source, "source_pid": pid, "source_bundle_id": bundle_id, "outcome": outcome }));
    }

    /// Stops the turn. Never waits: the gate refuses the next step, the running one is ended
    /// and the engine stops. `by` is the route, for the log: `escape`, `hotkey`, `menu`,
    /// `panel` or `quit`. Call it from any thread.
    pub fn stop(&self, by: &str) {
        if !self.stop.swap(true, Ordering::SeqCst) {
            lock(&self.log).write(json!({ "event": "stopped", "by": by }));
        }
    }

    /// The person used the real keyboard or pointer. Call it from any thread.
    pub fn person_input(&self, input: Input) {
        self.hands.input(input);
    }

    /// Shuts an engine down once it has had no turn for 10 minutes. The app calls it about
    /// once a minute.
    pub fn rest(&self) {
        if let Some(mut live) = self.try_live()
            && live.as_ref().is_some_and(|l| l.last_turn.elapsed() > IDLE)
        {
            *live = None;
        }
    }

    /// At quit: ends a running turn, stops the engine and empties the working folder.
    pub fn shut_down(&self) {
        self.stop.store(true, Ordering::SeqCst);
        for _ in 0..30 {
            if let Some(mut live) = self.try_live() {
                *live = None;
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        let _ = fs::remove_dir_all(self.paths.support.join("run"));
    }

    fn try_live(&self) -> Option<MutexGuard<'_, Option<Live<S>>>> {
        match self.live.try_lock() {
            Ok(live) => Some(live),
            Err(TryLockError::Poisoned(p)) => Some(p.into_inner()),
            Err(TryLockError::WouldBlock) => None,
        }
    }

    fn start(&self, choice: Choice) -> Result<Live<S>, String> {
        match status(&choice) {
            Status::Ready => {}
            other => return Err(not_ready(choice.engine, other)),
        }
        let (run, helpers) = (self.paths.support.join("run"), &self.paths.helpers);
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&run)
            .map_err(|e| e.to_string())?;
        let mut session = Session::new(
            Session::<S>::driver_in(helpers),
            run.join("driver"),
            self.paths.logs.join("latency.jsonl"),
            self.shell.clone(),
            policy::Settings::default(),
        )?;
        session.stop = self.stop.clone();
        session.hands = self.hands.clone();
        session.granted = self.granted.clone();
        session.log.path = Some(self.paths.logs.join("actions.jsonl"));
        session.log.engine = choice.engine.name().into();
        let session = Arc::new(Mutex::new(session));
        let tools = SessionTools(session.clone());
        let (engine, server): (Box<dyn Engine + Send>, _) = match api_config(&choice) {
            Some(cfg) => {
                let engine = ApiEngine::new(cfg, tools).map_err(|e| format!("{e:?}"))?;
                (Box::new(engine), None)
            }
            None => {
                let dir = run.join("bridge");
                let server = BridgeServer::start(&dir, peer_check(&self.team), tools)
                    .map_err(|e| e.to_string())?;
                let config = Config {
                    claude: claude_code::find().ok_or("Claude Code was not found.")?,
                    bridge: helpers.join("clickwing-mcp"),
                    token: dir.join(TOKEN),
                    run_dir: run.join("claude"),
                    model: choice.model.clone(),
                };
                let clock = session.clone();
                let turn_left = Box::new(move || lock(&clock).turn_left());
                (Box::new(ClaudeCode::new(config, turn_left)), Some(server))
            }
        };
        Ok(Live {
            session,
            engine,
            choice,
            last_turn: Instant::now(),
            _server: server,
        })
    }
}

/// The key that signs the settings file. Unit tests never touch the person's own.
fn settings_key() -> Option<String> {
    if cfg!(test) {
        return None;
    }
    keys::read(SETTINGS_KEY)
}

/// The model an engine uses until the person picks one. Empty: they have to.
pub fn default_model(engine: EngineId) -> &'static str {
    match engine {
        EngineId::ClaudeCode => "sonnet",
        EngineId::Anthropic => api::ANTHROPIC_MODEL,
        _ => "",
    }
}

/// Whether the chosen engine runs on this Mac: nothing leaves it, and it is Experimental.
pub fn on_this_mac(s: &AppSettings) -> bool {
    s.engine.is_local() || (s.engine == EngineId::Compatible && api::is_local(&s.compatible_url))
}

/// Whether this is a development build: it serves any bridge that holds the token, and the
/// menu says so.
pub fn is_development() -> bool {
    cfg!(debug_assertions)
}

fn peer_check(team: &str) -> PeerCheck {
    if is_development() {
        return PeerCheck::Development;
    }
    PeerCheck::Signed {
        identifier: format!("{}.mcp", *SELF_BUNDLE_ID),
        team: team.into(),
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

fn choice(s: &AppSettings) -> Choice {
    let model = s.models.get(s.engine.name()).map(|m| m.trim());
    let model = model.filter(|m| !m.is_empty());
    Choice {
        engine: s.engine,
        model: model.unwrap_or(default_model(s.engine)).into(),
        url: s.compatible_url.trim().trim_end_matches('/').into(),
        think: s.local_think,
        num_ctx: s.ollama_context,
    }
}

/// The gate's settings, from the person's.
fn rules(s: &AppSettings) -> policy::Settings {
    policy::Settings {
        allowed: s
            .allowed
            .iter()
            .map(|a| (a.bundle_id.clone(), a.team_id.clone()))
            .collect(),
        protected: s.protected.iter().map(|a| a.bundle_id.clone()).collect(),
        caution_rule: s.caution_rule,
        ..policy::Settings::default()
    }
}

/// None for Claude Code, which is not called over HTTP.
fn api_config(c: &Choice) -> Option<ApiConfig> {
    let keychain = || Key::Keychain(c.engine.name().into());
    let (api, url, key) = match c.engine {
        EngineId::ClaudeCode => return None,
        EngineId::Anthropic => (Api::Anthropic, api::ANTHROPIC_URL, keychain()),
        EngineId::OpenAi => (Api::OpenAi, api::OPENAI_URL, keychain()),
        EngineId::OpenRouter => (Api::OpenAi, api::OPENROUTER_URL, keychain()),
        // A server on this Mac usually has no key.
        EngineId::Compatible if api::is_local(&c.url) => (Api::OpenAi, &*c.url, Key::None),
        EngineId::Compatible => (Api::OpenAi, &*c.url, keychain()),
        EngineId::Ollama => {
            let num_ctx = c.num_ctx;
            (Api::Ollama { num_ctx }, api::OLLAMA_URL, Key::None)
        }
        EngineId::LmStudio => (Api::OpenAi, api::LM_STUDIO_URL, Key::None),
    };
    Some(ApiConfig {
        api,
        base_url: url.into(),
        model: c.model.clone(),
        key,
        think: c.think,
    })
}

fn status(c: &Choice) -> Status {
    if c.engine == EngineId::Compatible && c.url.is_empty() {
        return Status::Failed("Add the server's address in Settings, under Engine.".into());
    }
    if c.model.is_empty() {
        return Status::Failed("Choose a model in Settings, under Engine.".into());
    }
    match api_config(c) {
        Some(cfg) => api::status(&cfg),
        None => claude_code::find().map_or(Status::NotInstalled, |p| claude_code::status(&p)),
    }
}

fn not_ready(engine: EngineId, status: Status) -> String {
    match (engine, status) {
        (EngineId::ClaudeCode, Status::NotInstalled) => "Claude Code is not installed.".into(),
        (EngineId::ClaudeCode, Status::NotSignedIn) => {
            "Claude Code is not signed in. Run claude in Terminal and sign in.".into()
        }
        (_, Status::NotInstalled) => "The model's server is not running.".into(),
        (_, Status::NotSignedIn) => "Add an API key in Settings, under Engine.".into(),
        (_, Status::Failed(why)) => why,
        (_, Status::Ready) => String::new(),
    }
}

#[cfg(test)]
mod tests;
