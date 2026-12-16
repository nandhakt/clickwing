//! The core as the Mac app sees it (spec: Architecture, "linked into the app through UniFFI").
//! Types and calls only: every decision is made in the core.

use clickwing_core::annotate::{Area, Place, Shape, ShapeKind};
use clickwing_core::app::{self, App, Paths};
use clickwing_core::engines::Status;
use clickwing_core::hands::Input;
use clickwing_core::session::{Confirmation, Consent, DefaultButton, Facts, Shell};
use clickwing_core::settings::{AppEntry, AppSettings, EngineId, Mode};
use std::collections::HashMap;
use std::sync::Arc;

uniffi::setup_scaffolding!();

#[derive(Debug, uniffi::Error)]
pub enum CoreError {
    Failed { reason: String },
}

impl std::fmt::Display for CoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let CoreError::Failed { reason } = self;
        f.write_str(reason)
    }
}

fn failed(e: impl ToString) -> CoreError {
    CoreError::Failed {
        reason: e.to_string(),
    }
}

#[uniffi::remote(Enum)]
pub enum Mode {
    Background,
    DryRun,
}

#[uniffi::remote(Enum)]
pub enum EngineId {
    ClaudeCode,
    Anthropic,
    OpenAi,
    OpenRouter,
    Compatible,
    Ollama,
    LmStudio,
}

#[uniffi::remote(Record)]
pub struct AppEntry {
    pub name: String,
    pub bundle_id: String,
    pub team_id: String,
}

#[uniffi::remote(Record)]
pub struct AppSettings {
    pub mode: Mode,
    pub engine: EngineId,
    pub models: HashMap<String, String>,
    pub compatible_url: String,
    pub local_models: bool,
    pub local_think: bool,
    pub ollama_context: u32,
    pub allowed: Vec<AppEntry>,
    pub protected: Vec<AppEntry>,
    pub caution_rule: bool,
    pub panel_key: u32,
    pub panel_modifiers: u32,
    pub talk_key: u32,
    pub talk_modifiers: u32,
}

#[uniffi::remote(Record)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[uniffi::remote(Enum)]
pub enum Place {
    Screen { area: Area },
    Window { area: Area },
}

#[uniffi::remote(Enum)]
pub enum ShapeKind {
    Outline,
    Arrow,
    Label,
    Checklist,
}

#[uniffi::remote(Record)]
pub struct Shape {
    pub kind: ShapeKind,
    pub window: u32,
    pub place: Place,
    pub text: String,
    pub items: Vec<String>,
}

#[uniffi::remote(Enum)]
pub enum Consent {
    NotNow,
    Session,
    Always,
}

#[uniffi::remote(Enum)]
pub enum DefaultButton {
    No,
    InWindow,
    This,
}

#[uniffi::remote(Record)]
pub struct Confirmation {
    pub sentence: String,
    pub detail: Option<String>,
    pub reason: Option<String>,
    pub window: Option<u32>,
    pub target: Option<Area>,
}

#[uniffi::remote(Enum)]
pub enum Input {
    Key,
    Switch,
    Click,
    Move { x: f64, y: f64 },
}

#[derive(uniffi::Enum)]
pub enum EngineState {
    Ready,
    NotInstalled,
    NotSignedIn,
    Failed { reason: String },
}

/// An app, by bundle ID and signing team.
#[derive(uniffi::Record)]
pub struct AppIdentity {
    pub bundle_id: String,
    pub team_id: String,
}

/// What the app may need to know about an element the gate asks about.
#[derive(uniffi::Record)]
pub struct Element {
    pub role: String,
    pub frame: Option<Area>,
    pub window: Option<u32>,
}

impl From<&Facts> for Element {
    fn from(f: &Facts) -> Self {
        Element {
            role: f.role.clone(),
            frame: f.frame.map(Area::from),
            window: f.window.strip_prefix("w-").and_then(|n| n.parse().ok()),
        }
    }
}

#[derive(uniffi::Record)]
pub struct Answer {
    pub text: String,
    pub is_error: bool,
    /// ClickWing did it by its own fixed rules: no model was asked.
    pub fast: bool,
    /// The model that answered, as its reply names it.
    pub model: String,
}

/// The session's `Shell`, as the app implements it. Called from the turn's thread.
#[uniffi::export(with_foreign)]
pub trait MacShell: Send + Sync {
    fn identify(&self, app: String) -> Option<AppIdentity>;
    fn consent(&self, app: String, bundle_id: String, team_id: String) -> Consent;
    fn confirm(&self, about: Confirmation) -> bool;
    fn default_button(&self, app: String, element: Element) -> DefaultButton;
    fn activate(&self, bundle_id: String) -> bool;
    fn open_window(&self, bundle_id: String);
    fn is_rich_text(&self, app: String, element: Element) -> bool;
    fn scroll(&self, app: String, area: Element, direction: String) -> Option<bool>;
    fn frontmost(&self) -> Option<String>;
    fn allow_forward(&self, app: String) -> bool;
    fn bring_forward(&self, app: String, element: Element) -> bool;
    fn pause(&self, why: String);
    fn hold(&self) -> bool;
    fn ask(&self, question: String, choices: Vec<String>) -> Option<String>;
    fn progress(&self, line: String);
    fn working(&self, app: String, window: Option<u32>);
    fn preview(&self, window: u32, target: Area);
    fn draw(&self, clear: bool, shapes: Vec<Shape>);
}

#[derive(Clone)]
struct Forward(Arc<dyn MacShell>);

impl Shell for Forward {
    fn identify(&self, app: &str) -> Option<(String, String)> {
        let id = self.0.identify(app.into())?;
        Some((id.bundle_id, id.team_id))
    }
    fn consent(&mut self, app: &str, bundle_id: &str, team_id: &str) -> Consent {
        self.0.consent(app.into(), bundle_id.into(), team_id.into())
    }
    fn confirm(&mut self, about: &Confirmation) -> bool {
        self.0.confirm(about.clone())
    }
    fn default_button(&self, app: &str, facts: &Facts) -> DefaultButton {
        self.0.default_button(app.into(), facts.into())
    }
    fn activate(&mut self, bundle_id: &str) -> bool {
        self.0.activate(bundle_id.into())
    }
    fn open_window(&mut self, bundle_id: &str) {
        self.0.open_window(bundle_id.into())
    }
    fn is_rich_text(&self, app: &str, facts: &Facts) -> bool {
        self.0.is_rich_text(app.into(), facts.into())
    }
    fn scroll(&mut self, app: &str, area: &Facts, direction: &str) -> Option<bool> {
        self.0.scroll(app.into(), area.into(), direction.into())
    }
    fn frontmost(&self) -> Option<String> {
        self.0.frontmost()
    }
    fn allow_forward(&mut self, app: &str) -> bool {
        self.0.allow_forward(app.into())
    }
    fn bring_forward(&mut self, app: &str, facts: &Facts) -> bool {
        self.0.bring_forward(app.into(), facts.into())
    }
    fn pause(&mut self, why: &str) {
        self.0.pause(why.into())
    }
    fn hold(&mut self) -> bool {
        self.0.hold()
    }
    fn ask(&mut self, question: &str, choices: &[String]) -> Option<String> {
        self.0.ask(question.into(), choices.to_vec())
    }
    fn progress(&mut self, line: &str) {
        self.0.progress(line.into())
    }
    fn working(&mut self, app: &str, window: Option<u32>) {
        self.0.working(app.into(), window)
    }
    fn preview(&mut self, window: u32, target: Area) {
        self.0.preview(window, target)
    }
    fn draw(&mut self, clear: bool, shapes: &[Shape]) {
        self.0.draw(clear, shapes.to_vec())
    }
}

#[derive(uniffi::Object)]
pub struct Core(App<Forward>);

#[uniffi::export]
impl Core {
    #[uniffi::constructor]
    pub fn new(
        support: String,
        logs: String,
        helpers: String,
        team: String,
        shell: Arc<dyn MacShell>,
    ) -> Result<Self, CoreError> {
        let paths = Paths {
            support: support.into(),
            logs: logs.into(),
            helpers: helpers.into(),
        };
        App::new(paths, team, Forward(shell))
            .map(Core)
            .map_err(failed)
    }
    pub fn settings(&self) -> AppSettings {
        self.0.settings()
    }
    pub fn settings_refused(&self) -> bool {
        self.0.settings_refused()
    }
    pub fn save_settings(&self, settings: AppSettings) -> Result<(), CoreError> {
        self.0.save_settings(settings).map_err(failed)
    }
    pub fn engine_state(&self, engine: EngineId) -> EngineState {
        match self.0.engine_status(engine) {
            Status::Ready => EngineState::Ready,
            Status::NotInstalled => EngineState::NotInstalled,
            Status::NotSignedIn => EngineState::NotSignedIn,
            Status::Failed(reason) => EngineState::Failed { reason },
        }
    }
    pub fn has_key(&self, engine: EngineId) -> bool {
        self.0.has_key(engine)
    }
    pub fn store_key(&self, engine: EngineId, key: String) -> Result<(), CoreError> {
        self.0.store_key(engine, &key).map_err(failed)
    }
    pub fn clear_logs(&self) -> Result<(), CoreError> {
        self.0.clear_logs().map_err(failed)
    }
    /// Blocks until the turn is over: never call it on the main thread.
    pub fn run_turn(&self, text: String) -> Result<Answer, CoreError> {
        let end = self.0.run_turn(&text).map_err(failed)?;
        Ok(Answer {
            text: end.answer,
            is_error: end.is_error,
            fast: end.fast,
            model: end.model,
        })
    }
    /// Takes over 2 seconds: never call it on the main thread.
    pub fn read_ahead(&self) {
        self.0.read_ahead()
    }
    pub fn log_answer(
        &self,
        panel: String,
        button: String,
        source: String,
        pid: Option<i32>,
        bundle_id: Option<String>,
        outcome: String,
    ) {
        let bundle = bundle_id.as_deref();
        self.0
            .log_answer(&panel, &button, &source, pid, bundle, &outcome)
    }
    pub fn stop(&self, by: String) {
        self.0.stop(&by)
    }
    pub fn person_input(&self, input: Input) {
        self.0.person_input(input)
    }
    pub fn rest(&self) {
        self.0.rest()
    }
    pub fn shut_down(&self) {
        self.0.shut_down()
    }
}

/// The name an engine has in `AppSettings::models`.
#[uniffi::export]
pub fn engine_name(engine: EngineId) -> String {
    engine.name().into()
}

#[uniffi::export]
pub fn default_model(engine: EngineId) -> String {
    app::default_model(engine).into()
}

#[uniffi::export]
pub fn default_settings() -> AppSettings {
    AppSettings::default()
}

/// Whether the chosen engine runs on this Mac.
#[uniffi::export]
pub fn on_this_mac(settings: AppSettings) -> bool {
    app::on_this_mac(&settings)
}

#[uniffi::export]
pub fn is_development() -> bool {
    app::is_development()
}
